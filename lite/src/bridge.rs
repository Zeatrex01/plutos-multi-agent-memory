//! Explicit local Markdown links. A project never supplies its own allow-list.
//! Keep only paths in the private cache. Read each card afresh and never follow links.
mod reference;
use crate::{
    Result, activity, capture, graph, memory, notes, project,
    rank::{self, Query, relations},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

const CARDS: usize = 8;
const BYTES: u64 = 64 * 1024;
const LINES: usize = 128;
const EXCERPT: usize = 240;
const RESULTS: usize = 5;
const PARAGRAPH: usize = 4 * EXCERPT;
const INACTIVE: &[&str] = &[
    "archive",
    "archived",
    "private",
    "draft",
    "drafts",
    "proposals",
    "proposal",
    "arsiv",
    "ozel",
    "taslak",
    "oneriler",
    "oneri",
];
const AUXILIARY: &[&str] = &[
    "proposal",
    "oneri",
    "words",
    "sozler",
    "replaces",
    "why",
    "neden",
    "reason",
    "source",
    "system",
    "assistant",
    "user",
    "promise",
    "kept",
];
const USAGE: &str =
    "Use brain link FILE | unlink FILE | status | clear | search QUERY [--root PATH]";
const BAD_LINKS: &str = "Invalid local Brain links. Use brain clear to revoke them.";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Links {
    project: PathBuf,
    cards: Vec<PathBuf>,
}

fn local(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(p.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return false;
        }
    }
    p.is_absolute() && !p.components().any(|c| c == Component::ParentDir)
}

// A final-component check alone misses parent directories replaced by symlinks or junctions.
fn parents(p: &Path) -> bool {
    p.ancestors().skip(1).all(|dir| {
        dir.symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !graph::link(&m))
    })
}

fn file_name(p: &Path) -> Result<&str> {
    p.file_name()
        .and_then(|s| s.to_str())
        .filter(|name| {
            name.len() <= 128
                && !name.starts_with('.')
                && name.to_ascii_lowercase().ends_with(".md")
                && !capture::sensitive(name)
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " ._-()".contains(c))
        })
        .ok_or_else(|| "Choose one named, non-sensitive Markdown (.md) card".into())
}

fn regular(path: &Path) -> bool {
    let Ok(m) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.nlink() != 1 {
            return false;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Offline or cloud-only placeholders must not cause a download in a prompt hook.
        if m.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0 {
            return false;
        }
    }
    m.is_file() && !graph::link(&m) && m.len() <= BYTES
}

fn card(path: &Path) -> Option<String> {
    file_name(path).ok()?;
    if !local(path) || !parents(path) || !regular(path) {
        return None;
    }
    graph::read_small(path, BYTES).filter(|text| !text.contains('\0'))
}

impl Links {
    fn empty(root: &Path) -> Self {
        Self {
            project: root.into(),
            cards: vec![],
        }
    }
    fn load(root: &Path, file: &Path) -> Result<Self> {
        if !regular(file) {
            return Err(BAD_LINKS.into());
        }
        let data = graph::read_small(file, BYTES).ok_or(BAD_LINKS)?;
        let links: Self = serde_json::from_str(&data).map_err(|_| BAD_LINKS)?;
        if links.project != root
            || links.cards.len() > CARDS
            || links
                .cards
                .iter()
                .any(|p| !local(p) || file_name(p).is_err())
        {
            return Err(BAD_LINKS.into());
        }
        Ok(links)
    }
    fn status(&self) -> Value {
        let cards: Vec<_> = self
            .cards
            .iter()
            .map(|p| {
                let file = p.file_name().and_then(|s| s.to_str());
                let source = card(p);
                let active = source.as_deref().and_then(visible).is_some();
                json!({"file":file, "available":source.is_some(),"active":active})
            })
            .collect();
        json!({"linked":cards.len(),"cards":cards})
    }
    fn write(&self, file: &Path) -> Result<()> {
        if self.cards.is_empty() {
            return match fs::remove_file(file) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                _ => Err("Cannot clear Brain links".into()),
            };
        }
        let bytes = serde_json::to_vec(self).map_err(|_| "Invalid Brain link")?;
        if bytes.len() > BYTES as usize {
            return Err("Brain paths too long".into());
        }
        graph::save(file, &bytes).map_err(|_| "Cannot save Brain links".into())
    }
}

fn plain_line(line: &str) -> bool {
    !line.is_empty()
        && !line.chars().any(|c| {
            c.is_control()
                || matches!(c, '/' | '\\' | '`' | '@' | '<' | '>' | '|' | '$' | '=' | '[' | ']'
                | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn active(meta: &str) -> bool {
    let Some((key, value)) = meta.split_once(':') else {
        return true;
    };
    match rank::fold(key.trim()).as_str() {
        "status" | "state" => matches!(
            rank::fold(value.trim().trim_matches(['"', '\''])).as_str(),
            "active" | "current" | "published" | "approved" | "guncel" | "aktif"
        ),
        "private" | "sensitive" | "archived" => matches!(value.trim(), "false" | "no"),
        _ => true,
    }
}

// Preserve original line numbers while hiding front matter, comments, code and inactive sections.
fn visible(source: &str) -> Option<String> {
    let mut lines = source.trim_start_matches('\u{feff}').lines().peekable();
    let mut result = String::with_capacity(source.len());
    if lines.peek() == Some(&"---") {
        lines.next();
        result.push('\n');
        loop {
            let line = lines.next()?;
            result.push('\n');
            if line == "---" {
                break;
            }
            if !active(line) {
                return None;
            }
        }
    }
    let mut fence: Option<&str> = None;
    let mut comment = false;
    for raw in lines {
        let line = raw.trim_start();
        if let Some(start) = fence {
            if line.starts_with(start)
                && line
                    .trim_end()
                    .trim_matches(start.chars().next()?)
                    .is_empty()
            {
                fence = None;
            }
        } else if comment || line.contains("<!--") {
            comment = line.rfind("<!--") > line.rfind("-->") || (comment && !line.contains("-->"));
        } else if line.starts_with("```") || line.starts_with("~~~") {
            let marker = line.chars().next()?;
            let count = line.len() - line.trim_start_matches(marker).len();
            fence = Some(&line[..count]);
        } else if let Some(title) = line.strip_prefix('#') {
            if title.len() > 256 {
                return None;
            }
            let label = title.trim_start_matches('#').trim();
            let tag = rank::fold(label);
            let inactive = tag
                .split_whitespace()
                .next()
                .is_some_and(|t| INACTIVE.contains(&t.trim_end_matches(':')));
            if inactive
                || label.chars().count() > EXCERPT
                || !plain_line(label)
                || capture::sensitive(label)
            {
                result.push_str(&line[..line.len() - line.trim_start_matches('#').len()]);
                result.push_str(" [retired]");
            } else {
                result.push_str(line);
            }
        } else if !raw.starts_with("    ") && !raw.starts_with('\t') {
            result.push_str(line);
        }
        result.push('\n');
    }
    Some(result)
}

struct Row<'a> {
    file: &'a str,
    line: usize,
    declared: bool,
    text: String,
    folded: String,
}
impl Row<'_> {
    fn sensitive(&self) -> bool {
        if self.text.chars().count() > EXCERPT {
            capture::sensitive_paragraph(&self.text)
        } else {
            capture::sensitive(&self.text)
        }
    }
    fn value(&self) -> Value {
        json!({"kind":"brain","file":self.file,"line":self.line,"text":self.text,"verify":true})
    }
}
struct Source<'a> {
    rows: Vec<Row<'a>>,
    automatic: usize,
    unavailable: usize,
    limited: bool,
}

// Longer paragraphs are for manual verification only. Give the original
// excerpts priority so they retain both their budget and their ranking.
fn rows(links: &Links, extended: bool) -> Source<'_> {
    let (mut out, mut unavailable, mut limited) = (vec![], 0, false);
    let mut extra = vec![];
    for path in &links.cards {
        let Some(source) = card(path) else {
            unavailable += 1;
            continue;
        };
        let Some(source) = visible(&source) else {
            continue;
        };
        let Ok(file) = file_name(path) else { continue };
        // A single matching document title often carries the project name.
        // Preserve it when the ordinary notes splitter omits level one.
        let mut titles = source.lines().filter_map(|s| s.strip_prefix("# "));
        let stem = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let project = titles
            .next()
            .filter(|name| titles.next().is_none() && rank::fold(name.trim()) == rank::fold(stem));
        let mut sections = vec![];
        notes::split("", &source, &mut sections);
        let start = out.len();
        let before = extra.len();
        'section: for note in sections {
            let mut heading = if note.title.contains(" > ") {
                note.title.replace(" > ", " · ")
            } else {
                note.title
            };
            if let Some(name) = project
                && !heading.is_empty()
                && !heading.starts_with(name)
            {
                heading = format!("{name} · {heading}");
            }
            let title = rank::fold(&heading);
            for (i, line) in note.text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.len() > PARAGRAPH * 4 {
                    continue;
                }
                let line = ["- ", "* ", "+ "]
                    .iter()
                    .find_map(|prefix| line.strip_prefix(prefix))
                    .unwrap_or(line);
                let cleaned;
                let line = if line.contains("**") {
                    cleaned = line.replace("**", "");
                    cleaned.as_str()
                } else {
                    line
                };
                // Do not present a quotation or the previous choice as current policy.
                let tag = line
                    .split_once(':')
                    .map(|(k, _)| rank::fold(k.trim()))
                    .unwrap_or_default();
                if AUXILIARY.contains(&tag.as_str()) {
                    continue;
                }
                let declared = matches!(
                    tag.as_str(),
                    "decision" | "karar" | "fact" | "lesson" | "policy" | "kural"
                );
                if !plain_line(line) {
                    continue;
                }
                if out.len() - start >= LINES {
                    limited = true;
                    break 'section;
                }
                let text = if heading.is_empty() {
                    line.to_owned()
                } else {
                    format!("{heading} · {line}")
                };
                let size = text.chars().count();
                let target = if size <= EXCERPT {
                    &mut out
                } else if extended && size <= PARAGRAPH {
                    &mut extra
                } else {
                    continue;
                };
                let folded = if title.is_empty() {
                    rank::fold(line)
                } else if line.is_ascii() {
                    let mut value = format!("{title} · {line}");
                    value.make_ascii_lowercase();
                    value
                } else {
                    format!("{title} · {}", rank::fold(line))
                };
                target.push(Row {
                    file,
                    declared,
                    folded,
                    line: note.line + i + usize::from(!heading.is_empty()),
                    text,
                });
            }
        }
        let cap = before + LINES - (out.len() - start);
        if extra.len() > cap {
            limited = true;
            extra.truncate(cap);
        }
    }
    let automatic = out.len();
    out.append(&mut extra);
    Source {
        rows: out,
        automatic,
        unavailable,
        limited,
    }
}

/// Reuse the notes ranker to discard low-evidence rows before applying
/// the full topic, name and sensitive-content checks. Keep this shortlist local.
fn shortlist<'a>(query: &Query, rows: &'a [Row<'a>]) -> Vec<&'a Row<'a>> {
    query
        .best(rows.iter().map(|r| ("", r.folded.as_str())), rows.len(), 48)
        .into_iter()
        .map(|i| &rows[i])
        .filter(|r| !r.sensitive())
        .collect()
}

/// A task can name a policy and add unrelated implementation details. Only
/// relax the full-question test for a named card plus two adjacent topics.
fn task_topic<'a>(input: &str, links: &'a Links) -> Option<(&'a str, String)> {
    if input.contains('?') || input.chars().any(char::is_numeric) {
        return None;
    }
    let words: Vec<_> = input.split_whitespace().collect();
    let first = *words.first()?;
    let last = words.last()?.trim_end_matches(['.', '!']);
    if !rank::words()
        .task
        .iter()
        .any(|stem| first == stem.trim() || last.starts_with(stem))
    {
        return None;
    }
    links.cards.iter().find_map(|path| {
        let name = rank::fold(path.file_stem()?.to_str()?);
        if name.len() < 4 {
            return None;
        }
        let phrase = words.windows(3).find(|w| w[0] == name)?;
        Some((file_name(path).ok()?, phrase.join(" ")))
    })
}

pub(crate) struct Reference {
    pub pointer: Value,
    // Only used by the local duplicate cursor. Never output the source digest.
    pub revision: String,
}

/// A project decision outranks any linked text. A code task can still
/// point to one source for verification, without changing the answers.
pub fn supplement(
    root: &Path,
    prompt: &str,
    hints: &mut Vec<Value>,
    task: bool,
) -> Option<Reference> {
    let answered = hints
        .iter()
        .any(|r| matches!(r["kind"].as_str(), Some("decision" | "claim")));
    if (answered && !task) || prompt.trim().is_empty() || prompt.len() > 4096 {
        return None;
    }
    let file = activity::file(root, "brain", false).ok()??;
    let links = Links::load(root, &file).ok()?;
    if links.cards.is_empty() {
        return None;
    }
    let folded = rank::fold(prompt);
    let (query, focus) = Query::question(&folded);
    if query.is_empty() {
        return None;
    }
    let source = rows(&links, task);
    let matches = if answered {
        Vec::new()
    } else {
        let choices = shortlist(&query, &source.rows[..source.automatic]);
        strict(prompt, &folded, &query, &focus, &links, &choices)
    };
    if task
        && let Some(reference) = reference::locate(
            prompt,
            &folded,
            &source,
            answered,
            matches.first().and_then(|v| v["text"].as_str()),
        )
    {
        return Some(reference);
    }
    hints.extend(matches);
    None
}

fn strict(
    prompt: &str,
    folded: &str,
    query: &Query,
    focus: &[&str],
    links: &Links,
    choices: &[&Row<'_>],
) -> Vec<Value> {
    let request = relations::Question::new(folded);
    let topic = task_topic(folded, links);
    let task = topic
        .as_ref()
        .map(|(name, text)| (*name, Query::question(text)));
    let mut best = 0;
    let mut matches = vec![];
    let mut candidates = vec![];
    for &row in choices {
        // A linked "Task: tag, tag — source" index can route a compound
        // question even if no single excerpt answers every part.
        if candidates.len() < 2
            && indexed_topic(&row.text, folded)
            && relations::names_match(prompt, &row.text)
        {
            candidates.push(row);
        }
        let mut score = query.topic_score(&row.text, focus, &request);
        if score == 0
            && let Some((file, (subquery, subject))) = &task
            && row.file == *file
            && subquery.topic_score(&row.text, subject, &request) >= 6
        {
            score = 1;
        }
        // Prefer a decision over discussion of the same heading.
        if score == 0 {
            continue;
        }
        score = 2 * score + usize::from(row.declared);
        if score < best
            || !query.accepts_excerpt(&row.folded)
            || !reference::supports_question(folded, &row.folded)
            || !relations::names_match(prompt, &row.text)
        {
            continue;
        }
        if score > best {
            best = score;
            matches.clear();
        }
        if matches.len() < 2 && !matches.iter().any(|v: &Value| v["text"] == row.text) {
            matches.push(row.value());
        }
    }
    if matches.is_empty() {
        matches.extend(candidates.into_iter().map(Row::value));
    }
    matches
}

fn indexed_topic(text: &str, folded: &str) -> bool {
    let Some((tags, _)) = text
        .rsplit(" · ")
        .next()
        .and_then(|line| line.strip_prefix("Task: "))
        .and_then(|line| line.split_once(" — "))
    else {
        return false;
    };
    let mut first = None;
    for tag in tags.split(',').map(|s| rank::fold(s.trim())) {
        if tag.chars().count() >= 3
            && folded
                .split(|c: char| !c.is_alphanumeric())
                .any(|s| s == tag)
        {
            if let Some(old) = &first {
                if old != &tag {
                    return true;
                }
            } else {
                first = Some(tag);
            }
        }
    }
    false
}

/// Read-only MCP path. Never interpret a search string as a CLI command.
pub fn search_linked(root: &Path, query: &str) -> Result<Value> {
    let links = match activity::file(root, "brain", false)? {
        Some(f) if f.exists() => Links::load(root, &f)?,
        _ => Links::empty(root),
    };
    search(&links, query)
}

// A unique, literal heading or opening phrase is an unambiguous way to
// locate a named rule. Defer broad ranking until another hit is requested.
// Both the verifier and the CLI use this iterator and the same text budget.
fn manual<'a>(
    query: &'a Query,
    topic: &str,
    rows: &'a [Row<'a>],
) -> impl Iterator<Item = &'a Row<'a>> {
    let anchor = if topic.split_whitespace().take(3).count() == 3 {
        let mut exact = rows.iter().filter(|row| {
            let (path, body) = row.folded.rsplit_once(" · ").unwrap_or(("", &row.folded));
            path.rsplit(" · ").next() == Some(topic)
                || body
                    .strip_prefix(topic)
                    .is_some_and(|tail| !tail.starts_with(char::is_alphanumeric))
        });
        exact
            .next()
            .filter(|row| exact.next().is_none() && !row.sensitive())
    } else {
        None
    };
    anchor.into_iter().chain(
        std::iter::once_with(move || shortlist(query, rows))
            .flatten()
            .filter(move |row| anchor.is_none_or(|a| !std::ptr::eq(a, *row))),
    )
}

/// Keep the total text budget of five short excerpts. Never cut a rule
/// midway through a condition or run the sensitive filter on fragments.
fn budgeted<'a>(
    query: &'a Query,
    topic: &str,
    rows: &'a [Row<'a>],
    overflow: &'a mut bool,
) -> impl Iterator<Item = &'a Row<'a>> {
    manual(query, topic, rows)
        .take(RESULTS)
        .scan(RESULTS * EXCERPT, move |left, row| {
            if let Some(rest) = left.checked_sub(row.text.chars().count()) {
                *left = rest;
                Some(row)
            } else {
                *overflow = true;
                None
            }
        })
}

fn search(links: &Links, query: &str) -> Result<Value> {
    if query.len() > 4096 {
        return Err("Query too long".into());
    }
    let topic = rank::fold(query.trim());
    let query = Query::new(&topic);
    if query.is_empty() {
        return Err("Provide a meaningful search word".into());
    }
    let Source {
        rows,
        unavailable,
        limited,
        ..
    } = rows(links, true);
    let mut overflow = false;
    let matches: Vec<_> = budgeted(&query, &topic, &rows, &mut overflow)
        .map(Row::value)
        .collect();
    Ok(
        json!({"linked":links.cards.len(),"matches":matches,"unavailable":unavailable,"partial":limited || overflow || unavailable>0}),
    )
}

pub fn run(args: &[String], expected: Option<&str>) -> Result<Value> {
    let mut args = args.iter().map(String::as_str);
    let (mut root, mut parts) = (None, vec![]);
    while let Some(arg) = args.next() {
        if arg == "--root" && root.is_none() {
            root = Some(project(Path::new(args.next().ok_or(USAGE)?))?);
        } else if arg.starts_with("--") {
            return Err(USAGE.into());
        } else {
            parts.push(arg);
        }
    }
    let root = match root {
        Some(root) => root,
        None => memory::home(&project(Path::new("."))?),
    };
    activity::verify(&root, expected)?;
    let link = matches!(parts.as_slice(), ["link", _]);
    let file = activity::file(&root, "brain", link)?;
    let writing = link || matches!(parts.as_slice(), ["clear"] | ["unlink", _]);
    let guard = if writing {
        file.as_deref().map(activity::lock).transpose()?
    } else {
        None
    };
    let mut links = match &file {
        Some(f) if parts != ["clear"] && f.exists() => Links::load(&root, f)?,
        _ => Links::empty(&root),
    };
    match parts.as_slice() {
        ["status"] => return Ok(links.status()),
        ["clear"] if file.is_none() => return Ok(links.status()),
        ["clear"] => {}
        ["link", name] => {
            if file.is_none() {
                return Err("Brain links require a private local cache".into());
            }
            let path = std::path::absolute(name).map_err(|_| "Choose a local card")?;
            // Inspect the user-supplied path before canonicalizing, so aliases are rejected too.
            #[cfg(windows)]
            if !local(&path) {
                return Err("Choose an offline card on a local drive".into());
            }
            if !parents(&path) || !regular(&path) {
                return Err(
                    "Choose a regular local Markdown file up to 64 KiB with no filesystem links"
                        .into(),
                );
            }
            let path = path.canonicalize().map_err(|_| "Cannot find this card")?;
            file_name(&path)?;
            if card(&path).is_none() {
                return Err("Choose one local UTF-8 Markdown card up to 64 KiB".into());
            }
            if links.cards.contains(&path) {
                drop(guard);
                return Ok(links.status());
            }
            if links.cards.len() >= CARDS {
                return Err("At most eight linked cards per project".into());
            }
            if links
                .cards
                .iter()
                .any(|p| p.file_name() == path.file_name())
            {
                return Err("Choose a distinct card filename for provenance".into());
            }
            links.cards.push(path);
        }
        ["unlink", name] => {
            let path = Path::new(name);
            // A removed card can still be addressed via a short Windows parent path.
            let canonical = path
                .canonicalize()
                .ok()
                .or_else(|| Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?)));
            let Some(at) = links.cards.iter().position(|p| {
                graph::plain(p) == graph::plain(path)
                    || canonical.as_ref() == Some(p)
                    || p.file_name() == Some(path.as_os_str())
            }) else {
                return Err("Unknown Brain card".into());
            };
            links.cards.remove(at);
        }
        ["search", query @ ..] if !query.is_empty() => return search(&links, &query.join(" ")),
        _ => return Err(USAGE.into()),
    }
    links.write(file.as_deref().ok_or("No local Brain links")?)?;
    drop(guard);
    Ok(links.status())
}
