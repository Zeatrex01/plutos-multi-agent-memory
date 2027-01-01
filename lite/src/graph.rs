use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
pub type Result<T> = std::result::Result<T, String>;
const MAX_FILES: usize = 12000;
const MAX_SOURCE: u64 = 4_000_000;
const MAX_TOTAL: u64 = 64_000_000;
const VERSION: u32 = 5;
pub fn key(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}
// A configured command hook may run under a different shell after a restart.
// Take an explicit path only from the reviewed command line, never from event JSON.
static HOOK_CACHE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
pub(crate) fn hook_cache(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err("Expected an absolute hook cache path".into());
    }
    HOOK_CACHE
        .set(path.into())
        .map_err(|_| "Duplicate hook cache".into())
}
pub fn cache() -> Option<PathBuf> {
    if let Some(p) = HOOK_CACHE.get() {
        return Some(p.clone());
    }
    if let Some(p) = env::var_os("PLUTOS_CACHE").or_else(|| env::var_os("PLUTOS_LITE_CACHE")) {
        return if p == "off" {
            None
        } else {
            Some(PathBuf::from(p)).filter(|path| path.is_absolute())
        };
    }
    let base = env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache")))?;
    base.is_absolute().then(|| base.join("plutos-lite"))
}
pub fn save(file: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap())?;
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut writer = opts.open(&temp)?;
    let result = writer.write_all(bytes);
    drop(writer);
    let result = result.and_then(|_| fs::rename(&temp, file));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
pub fn read_small(path: &Path, max: u64) -> Option<String> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > max || link(&meta) {
        return None;
    }
    let mut s = String::new();
    fs::File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() <= max as usize).then_some(s)
}
pub fn link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}
/// A Windows path without the `\\\\?\\` prefix `canonicalize` adds, for output and other programs.
pub fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}
fn skip(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.starts_with('.')
        || matches!(
            lower.as_str(),
            "node_modules"
                | "vendor"
                | "target"
                | "build"
                | "dist"
                | "out"
                | "bin"
                | "obj"
                | "coverage"
                | "library"
                | "temp"
                | "intermediate"
                | "external"
                | "third_party"
                | "third-party"
                | "pods"
                | "deriveddata"
                | "venv"
                | "__pycache__"
                | "package-lock.json"
                | "credentials"
                | "secrets"
        )
        || lower.contains(".min.")
        || ["secret.", "secrets.", "credentials.", "service-account."]
            .iter()
            .any(|s| lower.starts_with(s))
}
fn ext(f: &str) -> &str {
    f.rsplit_once('.').map(|x| x.1).unwrap_or("")
}
pub fn script(f: &str) -> bool {
    matches!(
        ext(f),
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts"
    )
}
fn asset(f: &str) -> bool {
    matches!(
        ext(f),
        "png"
            | "jpg"
            | "jpeg"
            | "avif"
            | "webp"
            | "svg"
            | "gif"
            | "glb"
            | "fbx"
            | "mp3"
            | "wav"
            | "ogg"
            | "mp4"
            | "webm"
            | "woff"
            | "woff2"
            | "atlas"
            | "bin"
    )
}
pub fn source(f: &str) -> bool {
    script(f)
        || matches!(
            ext(f),
            "css"
                | "html"
                | "htm"
                | "json"
                | "gd"
                | "lua"
                | "luau"
                | "tscn"
                | "tres"
                | "gltf"
                | "rs"
                | "py"
                | "cs"
                | "c"
                | "hpp"
                | "swift"
                | "kt"
                | "cpp"
                | "h"
                | "go"
                | "java"
                | "vue"
                | "svelte"
                | "sql"
                | "php"
                | "rb"
                | "dart"
                | "scala"
                | "zig"
                | "sh"
                | "scss"
        )
}
pub fn valid(f: &str) -> bool {
    !f.is_empty()
        && f.len() < 1024
        && !f.contains(['\\', ':', '\0'])
        && f.split('/').all(|s| !s.is_empty() && !skip(s))
}
#[derive(Default, Serialize, Deserialize)]
struct Record {
    size: u64,
    modified: u128,
    refs: Vec<(String, usize)>,
    symbols: Vec<String>,
    methods: Vec<String>,
    /// Name, the line its comments start on and its own line, counted from 0.
    definitions: Vec<(String, u32, u32)>,
    dynamic: usize,
    skipped: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    root: String,
    files: BTreeMap<String, Record>,
}
#[derive(Default)]
pub struct Graph {
    index: Index,
    pub back: BTreeMap<String, Vec<(String, usize)>>,
    pub out: BTreeMap<String, Vec<String>>,
    pub read: usize,
    pub skipped: usize,
    pub unresolved: usize,
    pub dynamic: usize,
    pub partial: bool,
    pub persistent: bool,
}
fn walk(
    root: &Path,
    dir: &str,
    depth: usize,
    files: &mut BTreeMap<String, (u64, u128)>,
    entries: &mut usize,
) -> Result<()> {
    if depth > 40 {
        return Err("Narrow the source root: nesting exceeds 40".into());
    }
    // Check project markers during the existing scan. Do not probe every
    // directory for every possible marker or enter a nested checkout first.
    let mut subdirs = Vec::new();
    let mut local = Vec::new();
    let path = root.join(dir);
    for child in fs::read_dir(&path).map_err(|e| e.to_string())? {
        let entry = child.map_err(|e| e.to_string())?;
        *entries += 1;
        if *entries > 50000 || files.len() + local.len() >= MAX_FILES {
            return Err("Too many files. Select a source subdirectory.".into());
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if depth != 0
            && matches!(
                name.as_str(),
                ".git"
                    | ".plutos"
                    | ".agents"
                    | ".gemini"
                    | ".codex"
                    | ".claude"
                    | "AGENTS.md"
                    | "CLAUDE.md"
                    | "GEMINI.md"
                    | "docs"
            )
            && crate::memory::boundary_at(&path)
        {
            return Ok(());
        }
        if skip(&name) || name.contains(['\\', ':']) {
            continue;
        }
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if link(&meta) {
            continue;
        }
        let file = format!("{dir}{name}");
        if meta.is_dir() {
            subdirs.push(format!("{file}/"));
        } else if meta.is_file() && (source(&file) || asset(&file)) {
            let stamp = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|t| t.as_nanos())
                .unwrap_or(0);
            local.push((file, (meta.len(), stamp)));
        }
    }
    files.extend(local);
    for subdir in subdirs {
        walk(root, &subdir, depth + 1, files, entries)?;
    }
    Ok(())
}
fn parse(file: &str, text: &str, record: &mut Record) {
    let js = script(file);
    let b = text.as_bytes();
    let mut i = 0;
    let mut line = 1;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if js && b[i..].starts_with(b"//") {
            i += memchr::memchr(b'\n', &b[i..]).unwrap_or(b.len() - i);
            continue;
        }
        if b[i..].starts_with(b"/*") {
            let end = memchr::memmem::find(&b[i + 2..], b"*/").map_or(b.len(), |n| i + n + 4);
            line += memchr::memchr_iter(b'\n', &b[i..end]).count();
            i = end;
            continue;
        }
        if !matches!(c, b'\'' | b'"' | 96) {
            i += 1;
            continue;
        }
        let start = i;
        let row = line;
        i += 1;
        while i < b.len() && b[i] != c {
            if b[i] == b'\\' {
                i = (i + 2).min(b.len());
                continue;
            }
            if b[i] == b'\n' {
                if c != 96 {
                    break;
                }
                line += 1
            }
            i += 1;
        }
        if i == b.len() || b[i] != c {
            continue;
        }
        let raw = &text[start + 1..i];
        i += 1;
        if raw.len() > 512 || raw.is_empty() {
            continue;
        }
        let before = text[..start].trim_end();
        let prefix = before.trim_end_matches('(').trim_end();
        let word = prefix
            .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .next()
            .unwrap_or("");
        let module = matches!(word, "import" | "from" | "require" | "load" | "preload");
        let path = raw.split(['?', '#']).next().unwrap_or("");
        let resource = asset(path)
            || before.ends_with("src=")
            || before.ends_with("href=")
            || path.starts_with("res://");
        if !module && !resource {
            continue;
        }
        if raw.contains("\u{24}{")
            || text[i..].trim_start().starts_with('+')
            || before.ends_with('+')
        {
            record.dynamic += 1;
            continue;
        }
        if path.starts_with("//")
            || path.contains("://") && !path.starts_with("res://")
            || path.starts_with("data:")
        {
            continue;
        }
        if module && !resource && !path.starts_with(['.', '/', '@']) {
            continue;
        }
        if path.contains(['\n', '\r', '\0']) {
            continue;
        }
        if !path.is_empty() {
            if record.refs.len() >= 4096 {
                record.skipped = true;
                break;
            }
            record.refs.push((path.to_owned(), row))
        }
    }
    let code = crate::mask::code(file, text);
    for row in code.lines() {
        let mut words = row.split_whitespace().skip_while(|w| {
            matches!(
                *w,
                "local"
                    | "private"
                    | "protected"
                    | "internal"
                    | "export"
                    | "default"
                    | "async"
                    | "pub"
                    | "public"
                    | "static"
            )
        });
        if matches!(
            words.next(),
            Some(
                "function"
                    | "class"
                    | "const"
                    | "let"
                    | "var"
                    | "fn"
                    | "func"
                    | "def"
                    | "interface"
                    | "enum"
                    | "struct"
                    | "type"
            )
        ) {
            let symbol = words
                .next()
                .unwrap_or("")
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .next()
                .unwrap_or("");
            if !symbol.is_empty() && symbol.len() <= 96 && record.symbols.len() < 200 {
                record.symbols.push(symbol.to_string())
            }
        }
    }
    let mut known: BTreeSet<&str> = record.symbols.iter().map(String::as_str).collect();
    let lines: Vec<_> = text.lines().zip(code.lines()).collect();
    for (name, row) in crate::script::definitions(file, &code) {
        // Comments and decorators right above a definition belong to it.
        let above = lines[..row].iter().rev().take_while(|(text, code)| {
            let code = code.trim();
            !text.trim().is_empty() && (code.is_empty() || code.starts_with(['@', '#']))
        });
        let from = row - above.count();
        record.definitions.push((name, from as u32, row as u32))
    }
    for (name, _, _) in &record.definitions {
        if record.methods.len() < 400 && known.insert(name) {
            record.methods.push(name.clone())
        }
    }
}
fn resolve(files: &BTreeMap<String, Record>, from: &str, raw: &str) -> Option<String> {
    let mut parts = Vec::new();
    if !raw.starts_with('/')
        && !raw.starts_with("res://")
        && let Some((dir, _)) = from.rsplit_once('/')
    {
        parts.extend(dir.split('/'))
    }
    for s in raw.trim_start_matches("res://").split('/') {
        match s {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    let name = parts.join("/");
    if files.contains_key(&name) {
        return Some(name);
    }
    for e in ["js", "ts", "jsx", "tsx", "mjs", "cjs", "lua", "luau"] {
        for target in [format!("{name}.{e}"), format!("{name}/index.{e}")] {
            if files.contains_key(&target) {
                return Some(target);
            }
        }
    }
    if let Some(stem) = name.strip_suffix(".js") {
        let alt = format!("{stem}.ts");
        if files.contains_key(&alt) {
            return Some(alt);
        }
    }
    None
}
impl Graph {
    pub fn refresh(&mut self, root: &Path) -> Result<()> {
        let name = root.to_string_lossy().into_owned();
        let path = cache().map(|p| p.join(format!("{}.json", key(&name))));
        let mut stamps = BTreeMap::new();
        walk(root, "", 0, &mut stamps, &mut 0)?;
        let mut old = std::mem::take(&mut self.index);
        if old.root != name {
            old = path
                .as_ref()
                .and_then(|p| read_small(p, 16_000_000))
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            self.persistent = old.root == name && old.version == VERSION;
        }
        if old.root != name || old.version != VERSION {
            old = Index::default()
        }
        self.read = 0;
        self.dynamic = 0;
        self.unresolved = 0;
        self.skipped = 0;
        self.partial = false;
        self.back.clear();
        self.out.clear();
        let mut changed = old.files.len() != stamps.len();
        let mut bytes = 0;
        self.index.root = name;
        self.index.version = VERSION;
        for (file, (size, modified)) in stamps {
            let mut rec = old.files.remove(&file).unwrap_or_default();
            if rec.modified != modified || modified == 0 || rec.size != size || rec.skipped {
                changed = true;
                rec = Record {
                    size,
                    modified,
                    ..Record::default()
                };
                if source(&file) {
                    if size > MAX_SOURCE || bytes + size > MAX_TOTAL {
                        rec.skipped = true
                    } else if let Some(text) = read_small(&root.join(&file), MAX_SOURCE) {
                        bytes += size;
                        self.read += 1;
                        parse(&file, &text, &mut rec)
                    } else {
                        rec.skipped = true
                    }
                }
            }
            self.dynamic += rec.dynamic;
            self.skipped += usize::from(rec.skipped);
            self.index.files.insert(file, rec);
        }
        self.partial = self.skipped > 0;
        for (file, rec) in &self.index.files {
            let mut seen = BTreeSet::new();
            for (raw, line) in &rec.refs {
                if let Some(target) = resolve(&self.index.files, file, raw) {
                    if seen.insert(target.clone()) {
                        self.out
                            .entry(file.clone())
                            .or_default()
                            .push(target.clone());
                        self.back
                            .entry(target)
                            .or_default()
                            .push((file.clone(), *line));
                    }
                } else {
                    self.unresolved += 1
                }
            }
        }
        if changed && let Some(p) = path {
            self.persistent = serde_json::to_vec(&self.index)
                .is_ok_and(|v| v.len() <= 16_000_000 && save(&p, &v).is_ok());
        }
        Ok(())
    }
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.index.files.keys()
    }
    pub fn symbols(&self, f: &str) -> &[String] {
        self.index.files.get(f).map_or(&[], |r| &r.symbols)
    }
    pub fn methods(&self, f: &str) -> &[String] {
        self.index.files.get(f).map_or(&[], |r| &r.methods)
    }
    pub fn definitions(&self, f: &str) -> &[(String, u32, u32)] {
        self.index.files.get(f).map_or(&[], |r| &r.definitions)
    }
    pub fn users(&self, f: &str) -> Vec<String> {
        self.back
            .get(f)
            .into_iter()
            .flatten()
            .map(|(s, n)| format!("{s}:{n}"))
            .collect()
    }
    pub fn query(&self, focus: &[String], impact: bool) -> Result<Value> {
        if focus.len() > 12
            || focus
                .iter()
                .any(|f| !valid(f) || !self.index.files.contains_key(f))
        {
            return Err("Use up to 12 exact root-relative paths in this project".into());
        }
        let results:Vec<_>=focus.iter().map(|f|json!({"file":f,"usedBy":self.users(f),"uses":self.out.get(f).cloned().unwrap_or_default()})).collect();
        let mut result = json!({"results":results,"files":self.index.files.len(),"read":self.read,"persistent":self.persistent,"partial":self.partial,"skipped":self.skipped,"unresolved":self.unresolved,"dynamic":self.dynamic});
        if impact {
            let mut seen = BTreeSet::new();
            let mut cycle = false;
            for first in focus {
                let mut todo = VecDeque::from([first.clone()]);
                let mut chain = BTreeSet::from([first.clone()]);
                while let Some(f) = todo.pop_front() {
                    for (u, _) in self.back.get(&f).into_iter().flatten() {
                        if first == u {
                            cycle = true
                        }
                        if chain.insert(u.clone()) {
                            todo.push_back(u.clone())
                        }
                    }
                }
                seen.extend(chain);
            }
            for f in focus {
                seen.remove(f);
            }
            result["affected"] = json!(seen);
            result["cycleToFocus"] = json!(cycle);
        }
        Ok(result)
    }
}
