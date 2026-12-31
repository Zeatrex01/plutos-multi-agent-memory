//! All configuration edits are insertions. Keep only their byte ranges and checksums
//! in the private cache. Never copy a settings value, credential or path into the journal.
use super::*;
use crate::graph::{cache, link, read_small};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::{ErrorKind, Write},
};

const MAX: u64 = 8_000_000;
const MAX_BACKUP: u64 = 8192;
#[derive(Deserialize, Serialize)]
struct Original {
    before: Option<String>,
    installed: String,
    insertions: Vec<(usize, usize)>,
}

impl Original {
    fn undo(&self, file: &mut Option<String>) -> Result<()> {
        let current = file.as_deref().map(digest);
        if current == self.before {
            return Ok(());
        }
        if current.as_ref() != Some(&self.installed) {
            return Err("Settings changed since installation. Preserve these edits.".into());
        }
        if !(1..=EVENTS.len()).contains(&self.insertions.len()) {
            return Err("Invalid undo metadata".into());
        }
        let text = file.as_mut().ok_or("Missing managed settings")?;
        for &(start, len) in self.insertions.iter().rev() {
            let end = start.checked_add(len).ok_or("Invalid undo range")?;
            text.get(start..end).ok_or("Invalid undo range")?;
            text.replace_range(start..end, "");
        }
        match &self.before {
            Some(before) if digest(text) == *before => (),
            None if text.is_empty() || text == "{}" => *file = None,
            _ => return Err("Cannot verify original settings".into()),
        }
        Ok(())
    }
}
type Originals = [Option<Original>; 2];
pub(super) struct Edit {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}
pub(super) struct Journal {
    pub path: PathBuf,
    contents: Option<String>,
    originals: Originals,
}

fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

fn read(path: &Path, max: u64) -> Result<Option<(String, fs::Permissions)>> {
    let parent = path.parent().ok_or("Invalid settings folder")?;
    if !path.is_absolute()
        || parent
            .symlink_metadata()
            .is_ok_and(|m| link(&m) || !m.is_dir())
    {
        return Err("Settings folder is linked or invalid".into());
    }
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        _ => return Err("Cannot inspect settings".into()),
    };
    if !meta.is_file() || link(&meta) || meta.len() > max {
        return Err("Settings file is linked, not regular or too large".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err("Settings file has multiple links".into());
        }
    }
    read_small(path, max)
        .map(|text| Some((text, meta.permissions())))
        .ok_or_else(|| "Cannot read settings".into())
}
pub(super) fn settings(path: &Path) -> Result<Option<String>> {
    Ok(read(path, MAX)?.map(|(text, _)| text))
}

impl Journal {
    pub fn open(project: &Path, agent: &str) -> Result<Option<Self>> {
        let Some(dir) = cache() else { return Ok(None) };
        let base = dir
            .ancestors()
            .find_map(|p| p.canonicalize().ok())
            .ok_or("Invalid cache folder")?;
        if dir
            .components()
            .any(|part| part == std::path::Component::ParentDir)
            || base.starts_with(project)
            || dir.starts_with(project)
            || dir.symlink_metadata().is_ok_and(|m| link(&m))
        {
            return Err("Use a private user cache outside this project for undo metadata".into());
        }
        let key = digest(project.to_str().ok_or("Project must be UTF-8")?);
        let path = dir.join("wiring").join(format!("{agent}-{key}.json"));
        let contents = read(&path, MAX_BACKUP)?.map(|(text, _)| text);
        let originals: Originals = if let Some(s) = &contents {
            serde_json::from_str(s).map_err(|_| "Invalid settings undo metadata")?
        } else {
            [None, None]
        };
        Ok(Some(Self {
            path,
            contents,
            originals,
        }))
    }
    pub fn managed(&self) -> bool {
        self.contents.is_some()
    }
    pub fn verify(&self, current: &[Option<String>; 2]) -> Result<()> {
        for (old, now) in self.originals.iter().zip(current) {
            if let Some(old) = old {
                old.undo(&mut now.clone())?;
            }
        }
        Ok(())
    }
    pub fn prepare(
        mut self,
        before: [Option<String>; 2],
        mut after: [Option<String>; 2],
        spec: &Spec,
        remove: bool,
        plan: &mut Plan,
        mut added: Insertions,
    ) -> Result<()> {
        let mut changes = Vec::new();
        for (i, old) in before.into_iter().enumerate() {
            let original = &mut self.originals[i];
            if remove {
                let Some(original) = original else {
                    continue;
                };
                original.undo(&mut after[i])?;
            }
            if old == after[i] {
                continue;
            }
            if !remove {
                let text = after[i].as_ref().ok_or("Missing settings")?;
                if text.len() > MAX as usize {
                    return Err("Settings file would be too large".into());
                }
                let previous = old.as_deref().map(digest);
                let mut record = original
                    .take()
                    .filter(|r| Some(&r.installed) == previous.as_ref())
                    .unwrap_or_else(|| Original {
                        before: previous,
                        installed: String::new(),
                        insertions: Vec::new(),
                    });
                record.insertions.append(&mut added[i]);
                record.installed = digest(text);
                // Verify the inverse against the exact old bytes before writing anything.
                record.undo(&mut after[i].clone())?;
                *original = Some(record);
            }
            changes.push(Edit {
                path: spec.project.join(spec.files[i]),
                before: old,
                after: after[i].take(),
            });
            plan.changed.push(spec.files[i]);
        }
        if !remove && !changes.is_empty() {
            let text = serde_json::to_string(&self.originals)
                .map_err(|_| "Cannot prepare undo metadata")?;
            if text.len() > MAX_BACKUP as usize {
                return Err("Undo metadata is too large".into());
            }
            plan.edits.push(Edit {
                path: self.path,
                before: self.contents,
                after: Some(text),
            });
            plan.edits.extend(changes);
        } else if remove && self.contents.is_some() {
            plan.edits.extend(changes);
            plan.edits.push(Edit {
                path: self.path,
                before: self.contents,
                after: None,
            });
        }
        Ok(())
    }
}

fn write(
    path: &Path,
    next: &str,
    existing: bool,
    permissions: Option<fs::Permissions>,
) -> Result<()> {
    let parent = path.parent().ok_or("Missing parent")?;
    fs::create_dir_all(parent).map_err(|_| "Cannot create settings folder")?;
    let target = if existing {
        path.with_added_extension(format!("{}.tmp", std::process::id()))
    } else {
        path.to_owned()
    };
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(&target)
        .map_err(|_| "Cannot create settings safely")?;
    let result = (|| -> std::io::Result<()> {
        f.write_all(next.as_bytes())?;
        if let Some(permissions) = permissions {
            // Apply access bits to our open file before publishing it. Never
            // chmod a path after rename or copy setuid/setgid to changed bytes.
            #[cfg(unix)]
            let permissions = {
                use std::os::unix::fs::PermissionsExt;
                fs::Permissions::from_mode(permissions.mode() & 0o777)
            };
            f.set_permissions(permissions)?;
        }
        f.sync_all()?;
        drop(f);
        if existing {
            fs::rename(&target, path)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&target);
        return Err("Cannot save settings".into());
    }
    Ok(())
}

fn replace(
    path: &Path,
    old: &Option<String>,
    new: &Option<String>,
    restore: Option<fs::Permissions>,
) -> Result<Option<fs::Permissions>> {
    let current = read(path, MAX)?;
    if current.as_ref().map(|(text, _)| text) != old.as_ref() {
        return Err("Settings changed during installation. Run doctor.".into());
    }
    let previous = current.map(|(_, permissions)| permissions);
    if previous.as_ref().is_some_and(fs::Permissions::readonly) {
        return Err("Settings are read-only".into());
    }
    if let Some(next) = new {
        write(
            path,
            next,
            old.is_some(),
            restore.or_else(|| previous.clone()),
        )?;
    } else {
        fs::remove_file(path).map_err(|_| "Cannot remove managed settings")?;
    }
    Ok(previous)
}

pub(super) fn apply(edits: &[Edit]) -> Result<()> {
    // Keep even a deleted file's mode in memory until the whole operation succeeds.
    let mut done = Vec::new();
    let result = edits.iter().try_for_each(|e| {
        let permissions = replace(&e.path, &e.before, &e.after, None)?;
        done.push((e, permissions));
        if settings(&e.path)? != e.after {
            return Err("Cannot verify settings".into());
        }
        Ok(())
    });
    if let Err(error) = result {
        for (e, permissions) in done.into_iter().rev() {
            replace(&e.path, &e.after, &e.before, permissions)
                .map_err(|_| "Could not roll back settings. Check doctor and private backups.")?;
        }
        return Err(error);
    }
    Ok(())
}
