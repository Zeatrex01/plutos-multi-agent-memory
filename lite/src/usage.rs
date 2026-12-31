//! Which skills and tool servers the agents on this computer carry, and which they use.
//! It reads the logs the agents already keep, and stores names and counts, never text.
//! What to look for in the logs follows skillstat and mcp-usage (MIT, see NOTICE).
use crate::{
    Result,
    graph::{cache, key, save},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const VERSION: u32 = 4;
const GRAVITY: &str = "antigravity";
const DAY: u64 = 86_400;
/// How many hashes describe a server.
const MARK: usize = 12;
/// What no session was offered for this many days is gone already.
const RECENT: u64 = 7;
/// A longer line is a pasted file or an image, never a list of names.
const MAX_LINE: u64 = 32_000_000;
const MAX_SHARED: u64 = 64_000_000;
/// Only lines that hold one of these are parsed.
const MARKS: [&str; 14] = [
    "\"tool_use\"",
    "_delta\"",
    "\"skill_listing\"",
    "<command-name>",
    "\"usage\"",
    "\"session_meta\"",
    "\"token_count\"",
    "_call\"",
    "mcp_tool_call_end",
    "<skills_instructions>",
    "\"item_completed\"",
    "\"world_state\"",
    "\"tool_calls\"",
    "\"input_tokens\"",
];

/// One call: name, day, and a mark that is the same in a copy of the session.
type Use = (String, String, u64);
/// One tool server at the start of a session.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Server {
    tools: usize,
    size: usize,
    /// The smallest hashes of its tool names. Two servers that share most of them are one server
    /// under two names: a connector has a plain name in one app and a random ID in another.
    mark: Vec<u32>,
}
/// What one session log says.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Log {
    version: u32,
    agent: String,
    size: u64,
    time: u64,
    /// A helper started by another session: its calls count, its start does not.
    helper: bool,
    /// Input tokens of the first request.
    start: u64,
    /// When the first and the last request were made.
    first: String,
    last: String,
    /// Offered name -> characters it adds to the start.
    skills: BTreeMap<String, usize>,
    servers: BTreeMap<String, Server>,
    used_skills: Vec<Use>,
    used_servers: Vec<Use>,
    /// Calls in the form that newer Codex versions record a second time, as completed items.
    #[serde(skip)]
    raw: Option<Box<Log>>,
    #[serde(skip)]
    items: bool,
}
/// Where a call stands in the log: its day and its own ID.
#[derive(Clone, Copy)]
struct At<'a> {
    time: &'a str,
    id: &'a str,
}
impl At<'_> {
    fn call(self, name: &str) -> Use {
        let id = if self.id.is_empty() {
            0
        } else {
            u64::from_str_radix(&key(&format!("{} {name}", self.id)), 16).unwrap_or(0)
        };
        (
            name.to_owned(),
            self.time.get(..10).unwrap_or("").to_owned(),
            id,
        )
    }
}
impl Log {
    fn skill(&mut self, name: &str, at: At) {
        if !name.is_empty() && name.len() <= 200 {
            self.used_skills.push(at.call(name))
        }
    }
    fn server(&mut self, name: &str, at: At) {
        if !name.is_empty() && name.len() <= 200 {
            self.used_servers.push(at.call(name))
        }
    }
    fn request(&mut self, tokens: u64, at: At) {
        if tokens == 0 {
            return;
        }
        if self.start == 0 {
            self.start = tokens;
            self.first = at.time.to_owned()
        }
        if at.time > self.last.as_str() {
            self.last = at.time.to_owned()
        }
    }
}
fn server(tool: &str) -> Option<&str> {
    Some(tool.strip_prefix("mcp__")?.split_once("__")?.0)
}
/// The folder names in front of every SKILL.md in a path.
fn opened(text: &str) -> Vec<&str> {
    text.match_indices("SKILL.md")
        .filter_map(|(at, _)| {
            let folder = text[..at].trim_end_matches(['/', '\\']);
            if folder.len() == at {
                return None;
            }
            let name = folder.rsplit(['/', '\\', ' ', '"', '\'']).next()?;
            (!name.is_empty() && !name.contains(['*', '$', '<', '{', '`', '\n'])).then_some(name)
        })
        .collect()
}
/// The skills whose folder a program runs from, such as `python .../skills/pdf/scripts/fill.py`.
fn ran(command: &str) -> Vec<&str> {
    const RUN: [&str; 7] = ["python", "python3", "node", "bash", "sh", "uv", "npx"];
    const MOVE: [&str; 13] = [
        "cp",
        "mv",
        "rm",
        "ls",
        "git",
        "grep",
        "rg",
        "find",
        "zip",
        "tar",
        "copy-item",
        "remove-item",
        "get-childitem",
    ];
    let words = |text: &str, list: &[&str]| {
        let text = text.to_lowercase().replace(".exe", "");
        text.split(|c: char| !(c.is_alphanumeric() || c == '-'))
            .any(|w| list.contains(&w))
    };
    if !command.contains("skills") || !words(command, &RUN) {
        return Vec::new();
    }
    command
        .split(['\n', ';', '|', '&'])
        .filter(|part| !words(part, &MOVE))
        .flat_map(|part| part.split("skills").skip(1))
        .filter_map(|rest| {
            let path = rest.trim_start_matches(['/', '\\']);
            let end = path.find(|c: char| !(c.is_alphanumeric() || "-_.".contains(c)))?;
            // A file has to follow: the folder alone can be a working directory.
            let inside = path[end..].trim_start_matches(['/', '\\', '"', '\'']);
            (path.len() < rest.len() && end > 0 && end + inside.len() < path.len())
                .then_some(&path[..end])
        })
        .collect()
}
/// The skills whose text a shell command reads. Copying, searching or committing one is not using it.
fn shown(command: &str) -> Vec<&str> {
    const READ: [&str; 9] = [
        "cat",
        "head",
        "tail",
        "less",
        "more",
        "bat",
        "type",
        "get-content",
        "gc",
    ];
    command
        .split(['\n', ';', '|', '&'])
        .filter(|part| {
            let Some(at) = part.find("SKILL.md") else {
                return false;
            };
            let before = part[..at].to_lowercase();
            let mut words = before.split(|c: char| !(c.is_alphanumeric() || c == '-'));
            !part.replace("2>", "").contains('>')
                && (words.any(|w| READ.contains(&w)) || before.contains("sed -n"))
        })
        .flat_map(opened)
        .collect()
}
/// `- name: description` lines -> name and length.
fn listed(text: &str) -> impl Iterator<Item = (&str, usize)> {
    text.lines().filter_map(|line| {
        let rest = line.strip_prefix("- ")?;
        let end = rest
            .find(": ")
            .or_else(|| rest.strip_suffix(':').map(str::len))?;
        let name = rest[..end].split(" (").next()?;
        (!name.is_empty() && !name.contains(' ')).then_some((name, line.chars().count() + 1))
    })
}
fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}
fn number(v: &Value, names: &[&str]) -> u64 {
    names.iter().filter_map(|n| v[*n].as_u64()).sum()
}
fn claude(log: &mut Log, r: &Value, at: At) {
    let content = &r["message"]["content"];
    match r["type"].as_str() {
        Some("assistant") => {
            let sizes = [
                "input_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ];
            log.request(number(&r["message"]["usage"], &sizes), at);
            for call in content.as_array().into_iter().flatten() {
                let (name, input) = (call["name"].as_str().unwrap_or(""), &call["input"]);
                if call["type"] != "tool_use" {
                    continue;
                }
                let id = call["id"].as_str().unwrap_or("");
                let at = At { id, ..at };
                if let Some(s) = server(name) {
                    log.server(s, at)
                }
                let text = |part: &str| input[part].as_str().unwrap_or("");
                let read = match name {
                    "Skill" => vec![text("skill")],
                    "Read" => opened(text("file_path")),
                    // This agent has its own way to call a skill, so only a plain look at one counts here:
                    // scripts that compare, edit or measure skills name them too.
                    "Bash" | "PowerShell" => {
                        let command = text("command");
                        if command.matches("SKILL.md").count() == 1 {
                            shown(command)
                        } else {
                            Vec::new()
                        }
                    }
                    _ => continue,
                };
                for s in read {
                    log.skill(s, at)
                }
            }
        }
        // A typed /command; a command that is no skill never matches an offered one.
        Some("user") => {
            let id = r["uuid"].as_str().unwrap_or("");
            let at = At { id, ..at };
            if let Some(name) = content
                .as_str()
                .and_then(|t| t.split_once("<command-name>")?.1.split_once('<'))
            {
                log.skill(name.0.trim().trim_start_matches('/'), at)
            }
        }
        Some("attachment") => {
            let a = &r["attachment"];
            match a["type"].as_str() {
                Some("skill_listing") => {
                    for (name, size) in listed(a["content"].as_str().unwrap_or("")) {
                        log.skills.insert(name.to_owned(), size);
                    }
                }
                Some("deferred_tools_delta") => {
                    let mut now: BTreeMap<String, Server> = BTreeMap::new();
                    for name in strings(&a["addedNames"]) {
                        // A name can carry a hint after a colon.
                        let name = name.split(": ").next().unwrap_or(name);
                        if let Some(s) = server(name) {
                            let entry = now.entry(s.to_owned()).or_default();
                            entry.tools += 1;
                            entry.size += name.chars().count() + 1;
                            let tool = &name["mcp__".len() + s.len()..];
                            let hash = u64::from_str_radix(&key(tool), 16).unwrap_or(0);
                            entry.mark.push((hash >> 32) as u32)
                        }
                    }
                    // The list is sent again after a compaction; the longest one counts.
                    for (name, mut one) in now {
                        one.mark.sort_unstable();
                        one.mark.truncate(MARK);
                        let known = log.servers.entry(name).or_default();
                        if one.tools > known.tools {
                            *known = one
                        }
                    }
                }
                Some("mcp_instructions_delta") => {
                    for (name, text) in strings(&a["addedNames"]).zip(strings(&a["addedBlocks"])) {
                        let name: String = name
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || c == '-' {
                                    c
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        log.servers.entry(format!("{name}\0")).or_default().size =
                            text.chars().count()
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}
fn codex(log: &mut Log, r: &Value, at: At) {
    let p = &r["payload"];
    if r["type"] == "session_meta" {
        // Sub-agents and the automatic reviewer name another source than the user. The log of a
        // sub-agent can repeat the start of its parent after its own.
        log.helper |= p["source"].get("subagent").is_some()
            || p["thread_source"].as_str().is_some_and(|s| s != "user")
            || p["parent_thread_id"].is_string();
        return;
    }
    if r["type"] == "world_state" {
        let tools = &p["state"]["tools"];
        for (name, about) in tools.as_object().into_iter().flatten() {
            if let Some(name) = name.strip_prefix("mcp__") {
                let size = name.len() + about.as_str().map_or(0, |a| a.chars().count());
                let one = Server {
                    size,
                    ..Server::default()
                };
                log.servers.insert(name.to_owned(), one);
            }
        }
        return;
    }
    match p["type"].as_str() {
        Some("token_count") => log.request(
            number(&p["info"]["last_token_usage"], &["input_tokens"]),
            at,
        ),
        Some("item_completed") => {
            let item = &p["item"];
            let id = item["id"].as_str().unwrap_or("");
            let at = At { id, ..at };
            match item["type"].as_str() {
                Some("McpToolCall") => {
                    log.items = true;
                    let name = item["server"].as_str().unwrap_or("");
                    // Apps share one server; the app is the part before the dot.
                    match item["tool"].as_str().and_then(|t| t.split_once('.')) {
                        Some((app, _)) => log.server(&format!("{name}__{app}"), at),
                        None => log.server(name, at),
                    }
                }
                Some("CommandExecution") => {
                    log.items = true;
                    let text: Vec<_> = strings(&item["command"]).collect();
                    let text = text.join(" ");
                    for s in shown(&text).into_iter().chain(ran(&text)) {
                        log.skill(s, at)
                    }
                }
                _ => {}
            }
        }
        Some("function_call" | "custom_tool_call" | "local_shell_call") => {
            let raw = log.raw.get_or_insert_default();
            let id = p["call_id"].as_str().unwrap_or("");
            let at = At { id, ..at };
            for name in ["namespace", "name"] {
                if let Some(s) = p[name].as_str().and_then(|n| n.strip_prefix("mcp__")) {
                    raw.server(s.split_once("__").map_or(s, |s| s.0), at);
                    return;
                }
            }
            for part in ["arguments", "input", "action"] {
                let text = match &p[part] {
                    Value::Null => continue,
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                // A patch can hold the path of a skill without anyone reading it.
                if !text.contains("apply_patch") && p["name"] != "apply_patch" {
                    for s in shown(&text).into_iter().chain(ran(&text)) {
                        raw.skill(s, at)
                    }
                }
            }
        }
        Some("message") if p["role"] == "developer" => {
            for part in p["content"].as_array().into_iter().flatten() {
                let text = part["text"].as_str().unwrap_or("");
                if let Some((_, list)) = text.split_once("<skills_instructions>") {
                    let list = list.split("</skills_instructions>").next().unwrap_or("");
                    for (name, size) in listed(list) {
                        log.skills.insert(name.to_owned(), size);
                    }
                }
            }
        }
        _ => {}
    }
}
fn antigravity(log: &mut Log, r: &Value, at: At) {
    log.request(number(r, &["input_tokens", "cache_read_tokens"]), at);
    for call in r["tool_calls"].as_array().into_iter().flatten() {
        let args = &call["args"];
        match call["name"].as_str() {
            Some("call_mcp_tool") => {
                let name = args["ServerName"].as_str().or(args["server_name"].as_str());
                log.server(name.unwrap_or(""), at)
            }
            Some("read_file" | "view_file") => {
                for part in ["Path", "AbsolutePath"] {
                    for s in opened(args[part].as_str().unwrap_or("")) {
                        log.skill(s, at)
                    }
                }
            }
            _ => {}
        }
    }
}
fn read(path: &Path, agent: &str, size: u64, time: u64) -> Option<Log> {
    let mut log = Log {
        version: VERSION,
        agent: agent.to_owned(),
        size,
        time,
        helper: agent == "claude" && path.components().any(|c| c.as_os_str() == "subagents"),
        ..Log::default()
    };
    let marks = MARKS.map(|m| memchr::memmem::Finder::new(m.as_bytes()));
    let mut file = BufReader::with_capacity(1 << 18, fs::File::open(path).ok()?);
    let mut input: Box<dyn BufRead> = if path.extension().is_some_and(|x| x == "zst") {
        let text = ruzstd::decoding::StreamingDecoder::new(&mut file).ok()?;
        Box::new(BufReader::with_capacity(1 << 18, text))
    } else {
        Box::new(&mut file)
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut input)
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)
            .ok()?
            == 0
        {
            break;
        }
        if !marks.iter().any(|m| m.find(&line).is_some()) {
            continue;
        }
        let Ok(r) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        let time = r["timestamp"].as_str().or(r["created_at"].as_str());
        let at = At {
            time: time.unwrap_or(""),
            id: "",
        };
        match agent {
            "claude" => claude(&mut log, &r, at),
            "codex" => codex(&mut log, &r, at),
            _ => antigravity(&mut log, &r, at),
        }
    }
    if let (Some(raw), false) = (log.raw.take(), log.items) {
        (log.used_skills, log.used_servers) = (raw.used_skills, raw.used_servers)
    }
    // Instructions belong to the server of the same name, when its tools were offered.
    let notes: Vec<_> = log
        .servers
        .iter()
        .filter_map(|(n, v)| Some((n.strip_suffix('\0')?.to_owned(), v.size)))
        .collect();
    log.servers.retain(|n, _| !n.ends_with('\0'));
    for (name, size) in notes {
        if let Some(s) = log.servers.get_mut(&name) {
            s.size += size
        }
    }
    Some(log)
}
/// Skills in a folder, for an agent whose logs do not list what it was offered.
fn installed(folder: &Path) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(text) = fs::read_to_string(e.path().join("SKILL.md")) else {
            continue;
        };
        let about = text.lines().find_map(|l| l.strip_prefix("description:"));
        let name = e.file_name().to_string_lossy().into_owned();
        let size = name.chars().count() + about.map_or(0, |a| a.chars().count());
        found.insert(name, size);
    }
    found
}
fn walk(dir: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (e.path(), e.file_type()) else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            walk(&path, depth - 1, files)
        } else if kind.is_file() && path.extension().is_some_and(|x| x == "jsonl" || x == "zst") {
            files.push(path)
        }
    }
}
/// The installed Claude Code plugins that run something at every session, used or not.
fn hooked() -> BTreeSet<String> {
    fn look(dir: &Path, depth: usize, found: &mut BTreeSet<String>) {
        if let Ok(text) = fs::read(dir.join(".claude-plugin/plugin.json")) {
            let about: Value = serde_json::from_slice(&text).unwrap_or_default();
            if let Some(name) = about["name"].as_str()
                && (!about["hooks"].is_null() || dir.join("hooks/hooks.json").is_file())
            {
                found.insert(name.to_owned());
            }
            return;
        }
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let old = e.file_name().to_string_lossy().starts_with('.');
            if depth > 0 && !old && e.file_type().is_ok_and(|t| t.is_dir()) {
                look(&e.path(), depth - 1, found)
            }
        }
    }
    let mut found = BTreeSet::new();
    look(&claude_home().join("plugins"), 4, &mut found);
    found
}
pub(crate) fn claude_home() -> PathBuf {
    env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home().join(".claude"), PathBuf::from)
}
pub(crate) fn home() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}
fn homes() -> Vec<(&'static str, PathBuf)> {
    let home = home();
    let at = |name: &str, folder: &str| {
        env::var_os(name).map_or_else(|| home.join(folder), PathBuf::from)
    };
    let codex = at("CODEX_HOME", ".codex");
    vec![
        ("claude", claude_home().join("projects")),
        ("codex", codex.join("sessions")),
        ("codex", codex.join("archived_sessions")),
        (GRAVITY, home.join(".gemini/antigravity/brain")),
        (GRAVITY, home.join(".gemini/antigravity-cli/brain")),
        (GRAVITY, home.join(".gemini/antigravity-ide/brain")),
    ]
}
type Logs = BTreeMap<String, Log>;
fn stored(path: &Path) -> Logs {
    fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= MAX_SHARED)
        .and_then(|_| serde_json::from_slice::<BTreeMap<String, Value>>(&fs::read(path).ok()?).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| Some((k, serde_json::from_value::<Log>(v).ok()?)))
        .filter(|(_, log)| log.version == VERSION)
        .collect()
}
/// The logs of this computer that changed since `from`; unchanged ones come from the cache.
fn collect(from: u64) -> (Logs, usize, usize) {
    let file = cache().map(|c| c.join("usage.json"));
    let mut known = file.as_deref().map(stored).unwrap_or_default();
    let (mut logs, mut todo, mut seen) = (Logs::new(), Vec::new(), BTreeSet::new());
    for (agent, root) in homes() {
        let mut files = Vec::new();
        walk(&root, 6, &mut files);
        for path in files {
            let Ok(meta) = path.metadata() else { continue };
            let time = meta.modified().ok();
            let time = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let time = time.map_or(0, |t| t.as_secs());
            if time < from {
                continue;
            }
            // The name of a log is unique; its folder says where the owner works, so it stays out.
            let mut own = path.as_path();
            if agent == GRAVITY {
                if !path.ends_with(".system_generated/logs/transcript_full.jsonl") {
                    continue;
                }
                own = path.ancestors().nth(3).unwrap()
            }
            let name = own.file_name().unwrap().to_string_lossy();
            // Codex compresses a log later; it stays the same session.
            let id = key(name.trim_end_matches(".zst"));
            seen.insert(id.clone());
            match known.remove(&id) {
                Some(log) if log.size == meta.len() && log.time == time => {
                    logs.insert(id, log);
                }
                _ => todo.push((id, path, agent, meta.len(), time)),
            }
        }
    }
    let new = todo.len();
    // The longest first, so that one long log does not hold up the end.
    todo.sort_by_key(|t| t.3);
    let (todo, done) = (Mutex::new(todo), Mutex::new(logs));
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let next = todo.lock().unwrap().pop();
                    let Some((id, path, agent, size, time)) = next else {
                        break;
                    };
                    if let Some(log) = read(&path, agent, size, time) {
                        done.lock().unwrap().insert(id, log);
                    }
                }
            });
        }
    });
    let mut logs = done.into_inner().unwrap();
    let failed = seen.len() - seen.iter().filter(|id| logs.contains_key(*id)).count();
    if let (true, Some(file)) = (new > 0 || !known.is_empty(), file) {
        // Older logs stay known, for a later question about more days.
        known.extend(logs.clone());
        let _ = save(&file, &serde_json::to_vec(&known).unwrap());
    }
    let newest = logs.values_mut().filter(|l| l.agent == GRAVITY);
    if let Some(log) = newest.max_by_key(|l| l.time) {
        log.skills = installed(&home().join(".gemini/config/skills"))
    }
    (logs, new, failed)
}
/// The name without its plugin and its spelling, for a skill that moved or was opened by path.
fn short(name: &str) -> String {
    let name = name.rsplit(':').next().unwrap_or(name).to_lowercase();
    name.replace(['.', '_'], "-")
}
fn tokens(characters: usize) -> usize {
    characters.div_ceil(4)
}
/// The date a number of days after 1970-01-01.
pub(crate) fn date(days: u64) -> String {
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}
fn random(name: &str) -> bool {
    name.len() == 36 && name.matches('-').count() == 4
}
/// Every server name -> the name it is reported under.
fn aliases(logs: &[&Log]) -> BTreeMap<String, String> {
    let mut marks: BTreeMap<&str, &Server> = BTreeMap::new();
    for (name, one) in logs.iter().flat_map(|l| &l.servers) {
        let known = marks.entry(name).or_insert(one);
        if one.tools > known.tools {
            *known = one
        }
    }
    let mut names: Vec<&str> = marks.keys().copied().collect();
    let used = logs.iter().flat_map(|l| &l.used_servers);
    names.extend(
        used.map(|u| u.0.as_str())
            .filter(|n| !marks.contains_key(n)),
    );
    // Plain names first: they are the ones a person knows.
    names.sort_by_key(|n| (random(n), n.starts_with("claude_ai_"), *n));
    names.dedup();
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut heads: Vec<(&str, &str)> = Vec::new();
    for name in names {
        let plain = name.strip_prefix("claude_ai_").unwrap_or(name);
        let same = |head: &&(&str, &str)| {
            head.1 == plain
                || match (marks.get(head.0), marks.get(name)) {
                    (Some(a), Some(b)) if a.mark.len() > 1 && b.mark.len() > 1 => {
                        let both = a.mark.iter().filter(|m| b.mark.contains(m)).count();
                        both * 2 > a.mark.len().max(b.mark.len())
                    }
                    _ => false,
                }
        };
        let head = heads.iter().find(same).map(|h| h.1);
        if head.is_none() {
            heads.push((name, plain))
        }
        found.insert(name.to_owned(), head.unwrap_or(plain).to_owned());
    }
    found
}
#[derive(Default)]
struct Offer {
    sessions: usize,
    size: usize,
    tools: usize,
    seen: String,
    names: Vec<String>,
    uses: usize,
    last: String,
}
impl Offer {
    fn seen(&mut self, log: &Log, tools: usize, size: usize) {
        self.sessions += 1;
        if log.last >= self.seen {
            (self.seen, self.tools, self.size) = (log.last.clone(), tools, size)
        }
    }
    fn used(&mut self, day: &str) {
        self.uses += 1;
        if day > self.last.as_str() {
            self.last = day.to_owned()
        }
    }
}
type Offers = BTreeMap<String, Offer>;
fn used(offers: &Offers) -> Value {
    let mut list: Vec<_> = offers.iter().filter(|o| o.1.uses > 0).collect();
    list.sort_by_key(|o| std::cmp::Reverse(o.1.uses));
    list.iter()
        .map(|(n, o)| json!({"name":n,"uses":o.uses,"last":o.last}))
        .collect()
}
fn report(agent: &str, logs: &[&Log], from: &str, recent: &str, hooks: &BTreeSet<String>) -> Value {
    let (mut skills, mut servers) = (Offers::new(), Offers::new());
    let names = aliases(logs);
    let sessions: Vec<_> = logs
        .iter()
        .filter(|l| !l.helper && l.start > 0 && l.last.as_str() >= from)
        .collect();
    for log in &sessions {
        for (name, size) in &log.skills {
            let offer = skills.entry(name.clone()).or_default();
            offer.seen(log, 0, *size)
        }
        for (name, one) in &log.servers {
            let offer = servers.entry(names[name].clone()).or_default();
            offer.seen(log, one.tools, one.size);
            if !offer.names.contains(name) {
                offer.names.push(name.clone())
            }
        }
    }
    // A continued or copied session repeats the earlier calls.
    let mut counted = BTreeSet::new();
    let mut fresh = |u: &Use| u.1.as_str() >= from && (u.2 == 0 || counted.insert(u.2));
    let mut used_names = BTreeSet::new();
    for log in logs {
        for (name, day, _) in log.used_skills.iter().filter(|u| fresh(u)) {
            // What the session itself was offered decides; an unknown name can be a /command.
            let offered =
                log.skills.contains_key(name) || log.skills.is_empty() && skills.contains_key(name);
            let mut hit = false;
            for (n, offer) in &mut skills {
                if n == name || !offered && short(n) == short(name) {
                    offer.used(day);
                    hit = true
                }
            }
            if hit || offered {
                used_names.insert(short(name));
            }
        }
        for (name, day, _) in log.used_servers.iter().filter(|u| fresh(u)) {
            servers.entry(names[name].clone()).or_default().used(day)
        }
    }
    let idle = |o: &Offer| o.uses == 0 && o.seen.as_str() >= recent;
    let mut starts: Vec<_> = sessions
        .iter()
        .filter(|l| l.first.as_str() >= from)
        .collect();
    starts.sort_by_key(|l| &l.first);
    let latest = starts.last().map(|l| l.start);
    let median = |mut list: Vec<u64>| {
        list.sort_unstable();
        list.get(list.len() / 2).copied()
    };
    let carried = |l: &Log| {
        let a = l.skills.iter().filter(|s| idle(&skills[s.0])).map(|s| *s.1);
        let b = l.servers.iter().filter(|s| idle(&servers[&names[s.0]]));
        tokens(a.chain(b.map(|s| s.1.size)).sum()) as u64
    };
    let current = sessions.iter().filter(|l| l.last.as_str() >= recent);
    let waste = if agent == GRAVITY {
        // Its list of skills hangs on the newest log alone.
        current.map(|l| carried(l)).max()
    } else {
        median(current.map(|l| carried(l)).collect())
    };
    // Skills come in plugins, and a plugin is what a person turns off.
    let mut groups: BTreeMap<&str, Vec<(&str, &Offer)>> = BTreeMap::new();
    for (name, offer) in skills.iter().filter(|s| s.1.uses > 0 || idle(s.1)) {
        let group = name.split_once(':').map_or("", |n| n.0);
        groups.entry(group).or_default().push((name, offer))
    }
    let (mut plugins, mut single, mut twins) = (Vec::new(), Vec::new(), Vec::new());
    for (group, members) in groups {
        let twin = |name: &str| used_names.contains(&short(name));
        if !group.is_empty() && members.iter().all(|m| m.1.uses == 0) {
            let size = tokens(members.iter().map(|m| m.1.size).sum());
            let mut one = json!({"plugin":group,"skills":members.len(),"tokens":size});
            let same: Vec<_> = members.iter().map(|m| m.0).filter(|n| twin(n)).collect();
            if !same.is_empty() {
                one["sameNameUsed"] = json!(same)
            }
            if hooks.contains(group) {
                one["hooks"] = json!(true)
            }
            plugins.push((size, one))
        } else {
            for (name, offer) in members.into_iter().filter(|m| m.1.uses == 0) {
                if twin(name) {
                    twins.push(name)
                } else {
                    single.push((tokens(offer.size), json!(name)))
                }
            }
        }
    }
    let mut unused: Vec<_> = servers
        .iter()
        .filter(|s| idle(s.1))
        .map(|(n, o)| {
            let size = tokens(o.size);
            let mut one = json!({"server":n,"tools":o.tools,"tokens":size,"sessions":o.sessions});
            if o.names.len() > 1 {
                one["alsoNamed"] = o.names.iter().filter(|x| *x != n).cloned().collect()
            }
            (size, one)
        })
        .collect();
    let single_tokens: usize = single.iter().map(|l| l.0).sum();
    for list in [&mut plugins, &mut single, &mut unused] {
        list.sort_by_key(|l| std::cmp::Reverse(l.0))
    }
    let values = |list: Vec<(usize, Value)>| list.into_iter().map(|l| l.1).collect::<Value>();
    json!({
        "agent":agent,
        "sessions":sessions.len(),
        "startTokens":{"median":median(starts.iter().map(|l| l.start).collect()),"latest":latest},
        "neverUsedTokensPerSession":waste,
        "neverUsed":{"servers":values(unused),"plugins":values(plugins),"skills":values(single),"skillsTokens":single_tokens,"sameNameUsed":twins},
        "used":{"servers":used(&servers),"skills":used(&skills)},
    })
}
pub fn run(args: &[String]) -> Result<Value> {
    let (mut days, mut shared) = (30, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--days" => {
                days = rest
                    .next()
                    .and_then(|d| d.parse().ok())
                    .filter(|d| (1..=3650).contains(d))
                    .ok_or("Expected a number of days")?
            }
            "--shared" => {
                let folder = PathBuf::from(rest.next().ok_or("Missing shared folder")?);
                if !folder.is_dir() {
                    return Err("The shared folder does not exist".into());
                }
                shared = Some(folder)
            }
            _ => return Err(format!("Unknown option: {arg}")),
        }
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |n| n.as_secs());
    // Whole days, so that the answer does not change within a day.
    let from = now.saturating_sub(days * DAY) / DAY * DAY;
    let first = date(from / DAY);
    let recent = date(now.saturating_sub(days.min(RECENT) * DAY) / DAY);
    let (mut logs, new, failed) = collect(from);
    let here = logs.len();
    if let Some(folder) = shared {
        // One file per computer. Its name is stable as long as its first log is.
        if let Some(first) = logs.keys().next() {
            let file = folder.join(format!("usage-{first}.json"));
            save(&file, &serde_json::to_vec(&logs).unwrap()).map_err(|e| e.to_string())?
        }
        for e in fs::read_dir(&folder).map_err(|e| e.to_string())?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("usage-") || !name.ends_with(".json") {
                continue;
            }
            for (id, log) in stored(&e.path()).into_iter().filter(|l| l.1.time >= from) {
                if logs.get(&id).is_none_or(|l| l.size < log.size) {
                    logs.insert(id, log);
                }
            }
        }
    }
    let hooks = hooked();
    let agents: Vec<_> = ["claude", "codex", GRAVITY]
        .iter()
        .filter_map(|agent| {
            let own: Vec<_> = logs.values().filter(|l| l.agent == *agent).collect();
            (!own.is_empty()).then(|| report(agent, &own, &first, &recent, &hooks))
        })
        .collect();
    Ok(json!({
        "days":days,
        "logs":{"here":here,"newlyRead":new,"fromOthers":logs.len() - here,"unreadable":failed},
        "agents":agents,
        "note":"Tokens of single items are estimates (characters / 4). Never used means: not in these logs. neverUsedTokensPerSession is what a typical recent session carried of it. A plugin marked with hooks works in the background although nobody calls it. Check scheduled jobs and other computers before you turn something off.",
    }))
}
