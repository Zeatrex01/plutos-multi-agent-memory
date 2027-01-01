//! Local counts describe what Plutos returned, never what the model understood.
//! No log of requests, session IDs, filenames, record IDs or client-supplied names.
use crate::{Result, graph, memory};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

pub(crate) fn now() -> u64 {
    UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as u64)
}
pub(crate) fn utc(ms: u64) -> String {
    let s = ms / 1000;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        crate::usage::date(s / 86400),
        s / 3600 % 24,
        s / 60 % 60,
        s % 60
    )
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Local checkout identity, not a credential. Use the same canonical root as the cache.
pub(crate) fn project_id(root: &Path) -> String {
    format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()))
}

pub(crate) fn verify(root: &Path, expected: Option<&str>) -> Result<()> {
    if expected.is_some_and(|id| id != project_id(root)) {
        return Err("Project mismatch. Reconnect the intended project.".into());
    }
    Ok(())
}

/// Opt-in switches belong to this computer, never the checkout supplied by another agent.
pub(crate) fn file(root: &Path, name: &str, create: bool) -> Result<Option<PathBuf>> {
    let Some(cache) = graph::cache() else {
        return Ok(None);
    };
    let dir = cache.join("lifecycle");
    let key = project_id(root);
    let path = dir.join(format!("{key}.{name}"));
    if !create && !path.try_exists().map_err(err)? {
        return Ok(None);
    }
    // A path through an existing link may point back inside the checkout
    // even when the final cache directory has not been created yet.
    if dir
        .components()
        .any(|c| c == std::path::Component::ParentDir)
        || dir.starts_with(root)
    {
        return Err("Use a local Plutos cache outside the project".into());
    }
    if create {
        for base in dir.ancestors() {
            match base.symlink_metadata() {
                Ok(m)
                    if m.is_dir()
                        && !graph::link(&m)
                        && !base.canonicalize().map_err(err)?.starts_with(root) =>
                {
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                _ => return Err("Use a local Plutos cache outside the project".into()),
            }
        }
        fs::create_dir_all(&dir).map_err(err)?;
    }
    let m = dir.symlink_metadata().map_err(err)?;
    if !m.is_dir() || graph::link(&m) || dir.canonicalize().map_err(err)?.starts_with(root) {
        return Err("Use a local Plutos cache outside the project".into());
    }
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && !graph::link(&m) => (),
        Err(e) if create && e.kind() == std::io::ErrorKind::NotFound => (),
        _ => return Err("Invalid local state file".into()),
    }
    Ok(Some(path))
}
/// Serialize short local read/modify/write operations. Slow storage must not stall the agent.
pub(crate) fn lock(path: &Path) -> Result<fs::File> {
    let path = path.with_added_extension("lock");
    if let Ok(m) = path.symlink_metadata()
        && (!m.is_file() || graph::link(&m))
    {
        return Err("Invalid local lock".into());
    }
    let mut opts = fs::OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let f = opts.open(path).map_err(err)?;
    // Stagger contending workers, notably when a host starts a group of
    // agents together. The uncontended path never waits.
    let offset = u64::from(std::process::id() % 7);
    for attempt in 0..80 {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_micros(
                800 + ((attempt * 19 + offset) % 7) * 400,
            )),
            Err(e) => return Err(err(e)),
        }
    }
    Err("Local state is busy".into())
}
pub(crate) fn options(args: &[String]) -> Result<(PathBuf, &str)> {
    let mut args = args.iter().map(String::as_str);
    let (mut root, mut action) = (None, None);
    while let Some(arg) = args.next() {
        if arg == "--root" && root.is_none() {
            root = Some(crate::project(Path::new(
                args.next().ok_or("Missing root")?,
            ))?);
        } else if action.replace(arg).is_some() {
            return Err("Unexpected argument".into());
        }
    }
    let root = match root {
        Some(p) => p,
        None => memory::home(&crate::project(Path::new("."))?),
    };
    Ok((root, action.unwrap_or("status")))
}

#[derive(Default, Deserialize, Serialize)]
struct Metric {
    count: u64,
    last: u64,
}
#[derive(Default, Deserialize, Serialize)]
struct Counts {
    enabled: bool,
    since: u64,
    #[serde(default)]
    installed: BTreeMap<String, u64>,
    agents: BTreeMap<String, BTreeMap<String, Metric>>,
}
impl Counts {
    fn read(path: &Path) -> Result<Self> {
        if !path.try_exists().map_err(err)? {
            return Ok(Self::default());
        }
        serde_json::from_str(
            &graph::read_small(path, 64 * 1024).ok_or("Cannot read local activity")?,
        )
        .map_err(|_| "Invalid activity file. Use activity reset.".to_string())
    }
    fn save(&self, path: &Path) -> Result<()> {
        graph::save(path, &serde_json::to_vec(self).map_err(err)?).map_err(err)
    }
    fn report(&self) -> Value {
        let mut agents = json!({});
        for (name, entries) in &self.agents {
            for (signal, m) in entries {
                agents[name][signal] = json!({"count":m.count,"lastUtc":utc(m.last)});
                if self.installed.get(name).is_some_and(|t| m.last < *t) {
                    agents[name][signal]["fromPreviousInstall"] = true.into();
                }
            }
        }
        let connections: BTreeMap<_, _> =
            self.installed.iter().map(|(k, t)| (k, utc(*t))).collect();
        json!({"enabled":self.enabled,"installedUtc":connections,"sinceUtc":(self.since>0).then(||utc(self.since)),"agents":agents,
        "scope":"Local invocations and returned context. Delivery does not prove model use."})
    }
}
pub fn state(root: &Path, action: &str) -> Result<Value> {
    if !matches!(action, "status" | "on" | "off" | "reset") {
        return Err("Expected activity [status|on|off|reset] [--root PATH]".into());
    }
    update(root, action, &[])
}
pub fn installed(root: &Path, changed: &Value) -> Result<Value> {
    let mut clients = vec![];
    for name in changed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if name.starts_with(".codex/") {
            clients.push("codex")
        }
        if name.starts_with(".claude/") || name == ".mcp.json" {
            clients.push("claude")
        }
    }
    update(root, "installed", &clients)
}
fn update(root: &Path, action: &str, clients: &[&str]) -> Result<Value> {
    let Some(path) = file(
        root,
        "activity",
        matches!(action, "on" | "off" | "installed"),
    )?
    else {
        return if matches!(action, "on" | "installed") {
            Err("Activity requires a writable local cache".into())
        } else {
            Ok(Counts::default().report())
        };
    };
    if action == "status" {
        return Ok(Counts::read(&path)?.report());
    }
    let _guard = lock(&path)?;
    let mut counts = match Counts::read(&path) {
        Ok(c) => c,
        Err(_) if action == "reset" => Counts::default(),
        Err(e) => return Err(e),
    };
    match action {
        "reset" => {
            counts.agents.clear();
            counts.since = now();
        }
        "on" => counts.enabled = true,
        "off" => counts.enabled = false,
        "installed" if counts.since == 0 => counts.enabled = true,
        _ => (),
    }
    for &client in clients {
        counts.installed.insert(client.into(), now());
    }
    if counts.since == 0 {
        counts.since = now()
    }
    counts.save(&path)?;
    Ok(counts.report())
}
pub fn record(root: &Path, agent: &'static str, signals: &[&'static str]) {
    if signals.is_empty() {
        return;
    }
    let Ok(Some(path)) = file(root, "activity", false) else {
        return;
    };
    let Ok(_guard) = lock(&path) else { return };
    let Ok(mut counts) = Counts::read(&path) else {
        return;
    };
    if !counts.enabled {
        return;
    }
    let at = now();
    let entries = counts.agents.entry(agent.into()).or_default();
    for &signal in signals {
        let m = entries.entry(signal.into()).or_default();
        m.last = at;
        m.count = m.count.saturating_add(1);
    }
    let _ = counts.save(&path);
}
/// A known client family is sufficient. Never persist a raw client label.
pub fn client(name: &str) -> &'static str {
    match name.to_ascii_lowercase().as_str() {
        "codex" | "codex-cli" | "codex_cli_rs" | "codex-mcp-client" | "codex_vscode"
        | "codex_desktop" => "codex",
        "claude" | "claude-code" | "claude-ai" | "claude_code" => "claude",
        "cursor" | "cursor-vscode" => "cursor",
        "gemini" | "gemini-cli" => "gemini",
        _ => "other",
    }
}
