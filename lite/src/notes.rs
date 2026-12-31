use crate::graph::{self, Result};
use crate::rank::{self, Query};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    thread,
};

const MAX_FILES: usize = 5000;
const MAX_FILE: u64 = 4_000_000;
const MAX_TOTAL: usize = 64_000_000;
const MAX_TEXT: usize = 2000;
/// Files read at once. A synced or network folder answers slowly but serves many reads together.
const READERS: usize = 16;

pub(crate) struct Note {
    file: String,
    pub(crate) line: usize,
    pub(crate) title: String,
    pub(crate) text: String,
}
/// Markdown files under `dir`. Hidden, linked and archive folders are left out.
fn walk(dir: &Path, depth: usize, files: &mut Vec<PathBuf>) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut paths: Vec<_> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
    paths.sort();
    let mut complete = true;
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Ok(meta) = path.symlink_metadata() else {
            complete = false;
            continue;
        };
        if name.starts_with('.') || graph::link(&meta) {
            continue;
        }
        if meta.is_dir() {
            if matches!(
                name.to_lowercase().as_str(),
                "archive" | "node_modules" | "target"
            ) {
                continue;
            }
            complete &= depth > 0 && walk(&path, depth - 1, files);
        } else if name.to_lowercase().ends_with(".md") {
            if files.len() == MAX_FILES {
                return false;
            }
            files.push(path);
        }
    }
    complete
}
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let title = line.get(level..)?.strip_prefix(' ')?.trim();
    ((1..=6).contains(&level) && !title.is_empty()).then_some((level, title))
}
fn retired(title: &str) -> bool {
    let folded = rank::fold(title);
    let tag = folded.strip_prefix('[').and_then(|t| t.split_once(']'));
    tag.is_some_and(|(tag, _)| rank::words().retired.contains(&tag.trim()))
}
/// One note per heading. A retired heading hides the headings nested under it as well.
pub(crate) fn split(file: &str, text: &str, notes: &mut Vec<Note>) -> usize {
    let mut hidden = 0;
    let mut parents: Vec<(usize, String)> = vec![];
    let mut off: Option<usize> = None;
    let mut fence: Option<&str> = None;
    let mut note = Note {
        file: file.into(),
        line: 1,
        title: file.into(),
        text: String::new(),
    };
    let lines: Vec<_> = text.trim_start_matches('\u{feff}').lines().collect();
    let start = if lines.first() == Some(&"---") {
        let end = lines.iter().skip(1).position(|l| *l == "---");
        end.map_or(0, |i| i + 2)
    } else {
        0
    };
    let keep = |note: Note, off: Option<usize>, notes: &mut Vec<Note>| {
        if off.is_none() && !note.text.trim().is_empty() {
            notes.push(note)
        }
    };
    for (i, line) in lines.iter().enumerate().skip(start) {
        let trimmed = line.trim_start();
        if let Some(mark) = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m)) {
            match fence {
                None => fence = Some(mark),
                Some(open) if open == mark => fence = None,
                _ => {}
            }
        } else if fence.is_none()
            && let Some((level, title)) = heading(line)
        {
            parents.retain(|(l, _)| *l < level);
            // The document's own title adds nothing to each of its notes.
            let mut path: Vec<_> = parents.iter().filter(|(l, _)| *l > 1).collect();
            let current = (level, title.to_string());
            path.push(&current);
            let next = Note {
                file: file.into(),
                line: i + 1,
                title: path
                    .iter()
                    .map(|(_, t)| t.as_str())
                    .collect::<Vec<_>>()
                    .join(" > "),
                text: String::new(),
            };
            keep(std::mem::replace(&mut note, next), off, notes);
            if off.is_some_and(|l| level <= l) {
                off = None
            }
            if off.is_none() && retired(title) {
                off = Some(level);
                hidden += 1;
            }
            parents.push(current);
            continue;
        }
        note.text.push_str(line);
        note.text.push('\n');
    }
    keep(note, off, notes);
    hidden
}
/// Dated copies of a file repeat its notes. Each note stays once, from the file nearest the top folder.
fn unique(notes: Vec<Note>) -> (Vec<Note>, usize) {
    let total = notes.len();
    let depth = |n: &Note| n.file.matches('/').count();
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    let mut kept: Vec<Note> = vec![];
    for note in notes {
        let key = (note.title.clone(), note.text.trim().to_string());
        match seen.get(&key) {
            Some(&i) if depth(&note) < depth(&kept[i]) => kept[i] = note,
            Some(_) => {}
            None => {
                seen.insert(key, kept.len());
                kept.push(note);
            }
        }
    }
    let copies = total - kept.len();
    (kept, copies)
}
/// Search the sections of a Markdown file or folder. Reads only; keeps no index.
pub fn search(path: &Path, query: &str) -> Result<Value> {
    let input = query;
    let query = Query::new(query);
    if query.is_empty() {
        return Err("Provide a query with at least one meaningful word".into());
    }
    let mut files = vec![];
    let folder = path.is_dir();
    let mut partial = false;
    if folder {
        partial = !walk(path, 12, &mut files);
    } else {
        files.push(path.to_path_buf());
    }
    let (mut notes, mut hidden, mut bytes) = (vec![], 0, 0);
    // Batches keep the memory in use near one batch above the total limit.
    let read = files.chunks(READERS).flat_map(|batch| {
        let texts: Vec<Option<String>> = thread::scope(|s| {
            let jobs: Vec<_> = batch
                .iter()
                .map(|f| s.spawn(move || graph::read_small(f, MAX_FILE)))
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap_or(None)).collect()
        });
        batch.iter().zip(texts)
    });
    for (file, text) in read {
        let Some(text) = text else {
            if !folder {
                return Err("Cannot read this file as text under 4 MB".into());
            }
            partial = true;
            continue;
        };
        bytes += text.len();
        if bytes > MAX_TOTAL {
            partial = true;
            break;
        }
        let name = if folder {
            file.strip_prefix(path).unwrap_or(file)
        } else {
            Path::new(file.file_name().unwrap_or_default())
        };
        let name = name.to_string_lossy().replace('\\', "/");
        hidden += split(&name, &text, &mut notes);
    }
    let (notes, copies) = unique(notes);
    let rows: Vec<_> = notes
        .iter()
        .map(|n| (rank::fold(&n.title), rank::fold(&n.text)))
        .collect();
    const LIMIT: usize = 5;
    let indices = query.best(
        rows.iter()
            .map(|(title, body)| (title.as_str(), body.as_str())),
        rows.len(),
        LIMIT,
    );
    let matches: Vec<_> = indices
        .into_iter()
        .map(|i| {
            let note = &notes[i];
            let text = note.text.trim();
            let shown: String = text.chars().take(MAX_TEXT).collect();
            json!({"file":note.file,"line":note.line,"title":note.title,"truncated":shown.len()<text.len(),"text":shown})
        })
        .collect();
    let mut out = json!({"matches":matches,"files":files.len(),"notes":notes.len(),"hidden":hidden,"copies":copies,"partial":partial});
    if matches.is_empty()
        && !partial
        && let Some(word) = rank::spelling(input, &rows)
    {
        out["suggestion"] = json!(word)
    }
    Ok(out)
}
