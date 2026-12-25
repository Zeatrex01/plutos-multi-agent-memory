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
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const VERSION: u32 = 1;
const GRAVITY: &str = "antigravity";
const DAY: u64 = 86_400;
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
    /// Offered name -> characters it adds to the start.
    skills: BTreeMap<String, usize>,
    /// Offered server -> (tools, characters).
    servers: BTreeMap<String, (usize, usize)>,
    /// Used name -> (times, last day).
    used_skills: BTreeMap<String, (usize, String)>,
    used_servers: BTreeMap<String, (usize, String)>,
    /// Calls in the form that newer Codex versions record a second time, as completed items.
    #[serde(skip)]
    raw: Option<Box<Log>>,
    #[serde(skip)]
    items: bool,
}
impl Log {
    fn skill(&mut self, name: &str, day: &str) {
        count(&mut self.used_skills, name, day)
    }
    fn server(&mut self, name: &str, day: &str) {
        count(&mut self.used_servers, name, day)
    }
}
fn count(uses: &mut BTreeMap<String, (usize, String)>, name: &str, day: &str) {
    if name.is_empty() || name.len() > 200 {
        return;
    }
    let entry = uses.entry(name.to_owned()).or_default();
    entry.0 += 1;
    if day > entry.1.as_str() {
        entry.1 = day.to_owned()
    }
}
fn server(tool: &str) -> Option<&str> {
    Some(tool.strip_prefix("mcp__")?.split_once("__")?.0)
}
/// The folder names in front of every SKILL.md that a command or a path names.
fn opened(text: &str) -> Vec<&str> {
    text.match_indices("SKILL.md")
        .filter_map(|(at, _)| {
            let folder = text[..at].trim_end_matches(['/', '\\']);
            if folder.len() == at {
                return None;
            }
            let name = folder.rsplit(['/', '\\']).next()?;
            (!name.is_empty() && !name.contains([' ', '"', '\'', '*', '$', '<', '{', '`', '\n']))
                .then_some(name)
        })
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
fn claude(log: &mut Log, r: &Value, day: &str) {
    let content = &r["message"]["content"];
    match r["type"].as_str() {
        Some("assistant") => {
            if log.start == 0 {
                log.start = number(
                    &r["message"]["usage"],
                    &[
                        "input_tokens",
                        "cache_creation_input_tokens",
                        "cache_read_input_tokens",
                    ],
                )
            }
            for call in content.as_array().into_iter().flatten() {
                let (name, input) = (call["name"].as_str().unwrap_or(""), &call["input"]);
                if call["type"] != "tool_use" {
                    continue;
                }
                if let Some(s) = server(name) {
                    log.server(s, day)
                }
                let path = match name {
                    "Skill" => {
                        log.skill(input["skill"].as_str().unwrap_or(""), day);
                        continue;
                    }
                    "Read" => &input["file_path"],
                    "Bash" | "PowerShell" => &input["command"],
                    _ => continue,
                };
                for s in opened(path.as_str().unwrap_or("")) {
                    log.skill(s, day)
                }
            }
        }
        // A typed /command; a command that is no skill never matches an offered one.
        Some("user") => {
            if let Some(name) = content
                .as_str()
                .and_then(|t| t.split_once("<command-name>")?.1.split_once('<'))
            {
                log.skill(name.0.trim().trim_start_matches('/'), day)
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
                    let mut now: BTreeMap<String, (usize, usize)> = BTreeMap::new();
                    for name in strings(&a["addedNames"]) {
                        if let Some(s) = server(name) {
                            let entry = now.entry(s.to_owned()).or_default();
                            entry.0 += 1;
                            entry.1 += name.chars().count() + 1
                        }
                    }
                    // The list is sent again after a compaction; the longest one counts.
                    for (name, (tools, size)) in now {
                        let entry = log.servers.entry(name).or_default();
                        if tools > entry.0 {
                            entry.1 = entry.1.max(size);
                            entry.0 = tools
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
                        log.servers.entry(format!("{name}\0")).or_default().1 = text.chars().count()
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}
fn codex(log: &mut Log, r: &Value, day: &str) {
    let p = &r["payload"];
    if r["type"] == "session_meta" {
        // Sub-agents and the automatic reviewer name another source than the user.
        log.helper = p["source"].get("subagent").is_some()
            || p["thread_source"].as_str().is_some_and(|s| s != "user");
        return;
    }
    if r["type"] == "world_state" {
        let tools = &p["state"]["tools"];
        for (name, about) in tools.as_object().into_iter().flatten() {
            if let Some(name) = name.strip_prefix("mcp__") {
                let size = name.len() + about.as_str().map_or(0, |a| a.chars().count());
                log.servers.insert(name.to_owned(), (0, size));
            }
        }
        return;
    }
    match p["type"].as_str() {
        Some("token_count") if log.start == 0 => {
            log.start = number(&p["info"]["last_token_usage"], &["input_tokens"])
        }
        Some("item_completed") => {
            let item = &p["item"];
            match item["type"].as_str() {
                Some("McpToolCall") => {
                    log.items = true;
                    let name = item["server"].as_str().unwrap_or("");
                    // Apps share one server; the app is the part before the dot.
                    match item["tool"].as_str().and_then(|t| t.split_once('.')) {
                        Some((app, _)) => log.server(&format!("{name}__{app}"), day),
                        None => log.server(name, day),
                    }
                }
                Some("CommandExecution") => {
                    log.items = true;
                    let text: Vec<_> = strings(&item["command"]).collect();
                    for s in opened(&text.join(" ")) {
                        log.skill(s, day)
                    }
                }
                _ => {}
            }
        }
        Some("function_call" | "custom_tool_call" | "local_shell_call") => {
            let raw = log.raw.get_or_insert_default();
            for name in ["namespace", "name"] {
                if let Some(s) = p[name].as_str().and_then(|n| n.strip_prefix("mcp__")) {
                    raw.server(s.split_once("__").map_or(s, |s| s.0), day);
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
                    for s in opened(&text) {
                        raw.skill(s, day)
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
fn antigravity(log: &mut Log, r: &Value, day: &str) {
    if log.start == 0 {
        log.start = number(r, &["input_tokens", "cache_read_tokens"])
    }
    for call in r["tool_calls"].as_array().into_iter().flatten() {
        let args = &call["args"];
        match call["name"].as_str() {
            Some("call_mcp_tool") => log.server(args["server_name"].as_str().unwrap_or(""), day),
            Some("read_file" | "view_file") => {
                for part in ["Path", "AbsolutePath"] {
                    for s in opened(args[part].as_str().unwrap_or("")) {
                        log.skill(s, day)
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
    let mut input = BufReader::with_capacity(1 << 18, fs::File::open(path).ok()?);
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
        let day = r["timestamp"].as_str().or(r["created_at"].as_str());
        let day = day.and_then(|t| t.get(..10));
        let day = day.unwrap_or("");
        match agent {
            "claude" => claude(&mut log, &r, day),
            "codex" => codex(&mut log, &r, day),
            _ => antigravity(&mut log, &r, day),
        }
    }
    if let (Some(raw), false) = (log.raw.take(), log.items) {
        (log.used_skills, log.used_servers) = (raw.used_skills, raw.used_servers)
    }
    // Instructions belong to the server of the same name, when its tools were offered.
    let notes: Vec<_> = log
        .servers
        .iter()
        .filter_map(|(n, v)| Some((n.strip_suffix('\0')?.to_owned(), v.1)))
        .collect();
    log.servers.retain(|n, _| !n.ends_with('\0'));
    for (name, size) in notes {
        if let Some(s) = log.servers.get_mut(&name) {
            s.1 += size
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
fn home() -> PathBuf {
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
        (
            "claude",
            at("CLAUDE_CONFIG_DIR", ".claude").join("projects"),
        ),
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
    let (mut logs, mut todo, mut packed) = (Logs::new(), Vec::new(), 0);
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
            if path.extension().is_some_and(|x| x == "zst") {
                packed += 1;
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
            let id = key(&own.file_name().unwrap().to_string_lossy());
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
    if let (true, Some(file)) = (new > 0 || !known.is_empty(), file) {
        // Older logs stay known, for a later question about more days.
        known.extend(logs.clone());
        let _ = save(&file, &serde_json::to_vec(&known).unwrap());
    }
    let newest = logs.values_mut().filter(|l| l.agent == GRAVITY);
    if let Some(log) = newest.max_by_key(|l| l.time) {
        log.skills = installed(&home().join(".gemini/config/skills"))
    }
    (logs, new, packed)
}
/// The name without its plugin: a skill opened by path has no plugin in its name.
fn short(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}
fn tokens(characters: usize) -> usize {
    characters.div_ceil(4)
}
#[derive(Default)]
struct Offer {
    sessions: usize,
    size: usize,
    tools: usize,
    newest: u64,
    uses: usize,
    last: String,
}
impl Offer {
    fn seen(&mut self, log: &Log, tools: usize, size: usize) {
        self.sessions += 1;
        if log.time >= self.newest {
            (self.newest, self.tools, self.size) = (log.time, tools, size)
        }
    }
    fn used(&mut self, (times, last): &(usize, String)) {
        self.uses += times;
        if *last > self.last {
            self.last = last.clone()
        }
    }
}
fn used(offers: &BTreeMap<String, Offer>) -> Value {
    let mut list: Vec<_> = offers.iter().filter(|o| o.1.uses > 0).collect();
    list.sort_by_key(|o| std::cmp::Reverse(o.1.uses));
    list.iter()
        .map(|(n, o)| json!({"name":n,"uses":o.uses,"last":o.last}))
        .collect()
}
fn report(agent: &str, logs: &[&Log]) -> Value {
    let (mut skills, mut servers) = (BTreeMap::new(), BTreeMap::new());
    let mut starts = Vec::new();
    for log in logs.iter().filter(|l| !l.helper) {
        if log.start > 0 {
            starts.push((log.time, log.start))
        }
        for (name, size) in &log.skills {
            let offer: &mut Offer = skills.entry(name.clone()).or_default();
            offer.seen(log, 0, *size)
        }
        for (name, (tools, size)) in &log.servers {
            let offer: &mut Offer = servers.entry(name.clone()).or_default();
            offer.seen(log, *tools, *size)
        }
    }
    for log in logs {
        for (name, uses) in &log.used_skills {
            if let Some(offer) = skills.get_mut(name) {
                offer.used(uses)
            } else {
                for (_, offer) in skills.iter_mut().filter(|s| short(s.0) == name) {
                    offer.used(uses)
                }
            }
        }
        for (name, uses) in &log.used_servers {
            servers.entry(name.clone()).or_default().used(uses)
        }
    }
    let latest = starts.iter().max().map(|s| s.1);
    let mut sizes: Vec<_> = starts.iter().map(|s| s.1).collect();
    sizes.sort_unstable();
    // Skills come in plugins, and a plugin is what a person turns off.
    let mut groups: BTreeMap<&str, Vec<(&str, &Offer)>> = BTreeMap::new();
    for (name, offer) in &skills {
        let group = name.split_once(':').map_or("", |n| n.0);
        groups.entry(group).or_default().push((name, offer))
    }
    let (mut plugins, mut single) = (Vec::new(), Vec::new());
    for (group, members) in groups {
        let size = |list: &[(&str, &Offer)]| tokens(list.iter().map(|m| m.1.size).sum());
        if !group.is_empty() && members.iter().all(|m| m.1.uses == 0) {
            plugins.push((
                size(&members),
                json!({"plugin":group,"skills":members.len(),"tokens":size(&members)}),
            ))
        } else {
            for m in members.into_iter().filter(|m| m.1.uses == 0) {
                single.push((size(&[m]), json!(m.0)))
            }
        }
    }
    let mut idle: Vec<_> = servers
        .iter()
        .filter(|s| s.1.uses == 0)
        .map(|(n, o)| {
            (
                tokens(o.size),
                json!({"server":n,"tools":o.tools,"tokens":tokens(o.size),"sessions":o.sessions}),
            )
        })
        .collect();
    let sum = |list: &[(usize, Value)]| list.iter().map(|l| l.0).sum::<usize>();
    let waste = sum(&plugins) + sum(&single) + sum(&idle);
    let single_tokens = sum(&single);
    for list in [&mut plugins, &mut single, &mut idle] {
        list.sort_by_key(|l| std::cmp::Reverse(l.0))
    }
    let values = |list: Vec<(usize, Value)>| list.into_iter().map(|l| l.1).collect::<Value>();
    json!({
        "agent":agent,
        "sessions":logs
            .iter()
            .filter(|l| !l.helper && (l.start > 0 || !l.skills.is_empty()))
            .count(),
        "startTokens":{"median":sizes.get(sizes.len() / 2),"latest":latest},
        "neverUsedTokens":waste,
        "neverUsed":{"servers":values(idle),"plugins":values(plugins),"skills":values(single),"skillsTokens":single_tokens},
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
    let from = now.map_or(0, |n| n.as_secs()).saturating_sub(days * DAY);
    let (mut logs, new, packed) = collect(from);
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
    let agents: Vec<_> = ["claude", "codex", GRAVITY]
        .iter()
        .filter_map(|agent| {
            let own: Vec<_> = logs.values().filter(|l| l.agent == *agent).collect();
            (!own.is_empty()).then(|| report(agent, &own))
        })
        .collect();
    Ok(json!({
        "days":days,
        "logs":{"here":here,"newlyRead":new,"fromOthers":logs.len() - here,"compressedSkipped":packed},
        "agents":agents,
        "note":"Tokens of single items are estimates (characters / 4). Never used means: not in these logs. A plugin can also bring agents, tools and hooks. Check scheduled jobs and other computers before you turn something off.",
    }))
}
