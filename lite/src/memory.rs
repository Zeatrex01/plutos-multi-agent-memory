use crate::graph::{self, Result};
use crate::rank::{Query, fold};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::Mutex,
    time::UNIX_EPOCH,
};

pub(crate) mod pins;
mod receipts;

/// The most memory files one project may hold.
const LIMIT: usize = 200_000;
/// Session summaries a normal search still looks at; older ones are found with `history`.
const SESSIONS: usize = 20;
/// How much of a record's text the index keeps, and how much of it a search shows.
const FULL: usize = 32_000;
const SHOWN: usize = 1200;
/// Match only the part of a note that the automatic hook will show.
pub fn hint_text(text: &str) -> &str {
    const LIMIT: usize = 156;
    if text.len() <= LIMIT {
        return text;
    }
    text.char_indices()
        .nth(LIMIT)
        .map_or(text, |(i, _)| &text[..i])
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn read_error(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        "Memory inaccessible. Verify the project root and authorized read access.".into()
    } else {
        err(e)
    }
}
fn dir(path: &Path, create: bool) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() && !graph::link(&m) => Ok(true),
        Ok(_) => Err("Unsafe memory directory".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !create {
                return Ok(false);
            }
            fs::create_dir(path).map_err(err)?;
            Ok(true)
        }
        Err(e) => Err(read_error(e)),
    }
}
fn folder(root: &Path, create: bool) -> Result<Option<PathBuf>> {
    let p = root.join(".plutos");
    if dir(&p, create)? && dir(&p.join("brain"), create)? {
        Ok(Some(p.join("brain")))
    } else {
        Ok(None)
    }
}
/// A child checkout is a boundary even if its parent already has memory.
/// Never infer a project from a shared OS temp root, user home or filesystem root.
pub fn home(dir: &Path) -> PathBuf {
    boundary(dir).unwrap_or(dir).to_path_buf()
}
pub(crate) fn boundary(dir: &Path) -> Option<&Path> {
    let temp = std::env::temp_dir();
    let physical_temp = temp.canonicalize().ok();
    let found = dir
        .ancestors()
        .take_while(|p| {
            *p != temp && Some(*p) != physical_temp.as_deref() && crate::project(p).is_ok()
        })
        .find(|p| boundary_at(p))?;
    // Some managed workspaces mount an empty, read-only .git on a shared
    // parent. Respect the boundary without saving sibling projects there.
    let marker = found.join(".git");
    if found != dir
        && marker
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && m.permissions().readonly())
        && !marker.join("HEAD").is_file()
    {
        return None;
    }
    Some(found)
}
/// An installed non-Git project may have no records yet. In that case its
/// first CLI save must target the same root as the scoped hook and MCP server.
pub(crate) fn boundary_at(p: &Path) -> bool {
    // Broken links or partially initialized projects must not fall through
    // into the parent when their own records are inaccessible.
    [".git", ".plutos"].iter().any(|name| {
        !matches!(p.join(name).symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    }) || has(p)
        || [".codex/hooks.json", ".claude/settings.local.json"]
            .iter()
            .any(|name| {
                let file = p.join(name);
                file.is_file()
                    && graph::read_small(&file, 8_000_000).is_some_and(|s| {
                        s.contains("UserPromptSubmit")
                            && s.contains("--agent")
                            && s.contains("--root")
                    })
            })
        || [".agents", ".claude", ".gemini"].iter().any(|folder| {
            p.join(folder)
                .join("skills/plutos-recall/SKILL.md")
                .is_file()
        })
        || ["AGENTS.md", "CLAUDE.md", "GEMINI.md"].iter().any(|name| {
            let file = p.join(name);
            file.is_file()
                && graph::read_small(&file, 256_000)
                    .is_some_and(|s| s.contains("<!-- plutos:project-memory "))
        })
}
pub fn has(root: &Path) -> bool {
    root.join(".plutos/brain").is_dir()
        || root.join("docs/handoff/CONTEXT.json").is_file()
        || root.join("docs/handoff/CONTINUITY.md").is_file()
}
/// Every memory file with what the folder listing says about it. On Windows the listing already
/// holds size and time, so 19,000 records cost one read of the folder.
fn sources(root: &Path, archive: bool) -> Result<Vec<(PathBuf, fs::Metadata)>> {
    let mut paths = vec![];
    let docs = root.join("docs");
    let hand = docs.join("handoff");
    let mut dirs = vec![];
    if dir(&docs, false)? && dir(&hand, false)? {
        for f in ["CONTEXT.json", "CONTINUITY.md"] {
            let p = hand.join(f);
            match p.symlink_metadata() {
                Ok(m) => paths.push((p, m)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(read_error(e)),
            }
        }
        if archive && dir(&hand.join("archive"), false)? {
            dirs.push((hand.join("archive"), true))
        }
    }
    if let Some(p) = folder(root, false)? {
        dirs.push((p, false))
    }
    // Handoff, archive, then brain. Each directory shares a prefix, so
    // sort only its slice without copying a path for every sort key.
    for (d, cold) in dirs {
        let start = paths.len();
        for f in fs::read_dir(d).map_err(read_error)?.take(LIMIT + 1) {
            let f = f.map_err(read_error)?;
            let p = f.path();
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            if if cold {
                (name.starts_with("SESSIONS-") && name.ends_with(".md"))
                    || (name.starts_with("CONTEXT-") && name.ends_with(".jsonl"))
            } else {
                name.ends_with(".json") || name.ends_with(".md")
            } {
                let m = f.metadata().map_err(read_error)?;
                paths.push((p, m))
            }
        }
        paths[start..].sort_unstable_by(|a, b| a.0.as_os_str().cmp(b.0.as_os_str()));
    }
    if paths.len() > LIMIT {
        return Err(format!(
            "More than {LIMIT} memory files. Move old ones out of .plutos/brain."
        ));
    }
    Ok(paths)
}
/// Parse independent files concurrently, then merge in source order. SQLite
/// writes stay on the caller thread. Small incremental updates need no workers.
fn load_records(
    paths: &[(PathBuf, fs::Metadata)],
    added: &[usize],
    rows: &mut Vec<Value>,
    unread: &mut Vec<String>,
) -> Result<()> {
    let batch = |chunk: &[usize]| {
        let mut records = Vec::new();
        let mut errors = Vec::new();
        for &i in chunk {
            let path = &paths[i].0;
            let start = records.len();
            if let Err(e) = parse(path, &mut records) {
                records.truncate(start);
                errors.push(format!(
                    "{}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
        }
        (records, errors)
    };
    if added.len() <= 64 {
        let (mut data, mut errors) = batch(added);
        rows.append(&mut data);
        unread.append(&mut errors);
        return Ok(());
    }
    // Windows first opens can stall independently. Let faster readers pick
    // up more work, bounded even on workstations with many cores.
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let cap = if cfg!(windows) {
        (cores * 3).min(48)
    } else {
        cores.min(12)
    };
    let workers = added.len().div_ceil(64).min(cap);
    let pending = Mutex::new(added.chunks(8).enumerate());
    let read = || {
        let mut done = Vec::new();
        loop {
            let next = pending.lock().unwrap().next();
            let Some((index, chunk)) = next else { break };
            done.push((index, batch(chunk)));
        }
        done
    };
    std::thread::scope(|scope| {
        // The caller also drains the queue if the OS cannot start a reader.
        let handles: Vec<_> = (1..workers)
            .map_while(|_| std::thread::Builder::new().spawn_scoped(scope, read).ok())
            .collect();
        let mut done = read();
        for handle in handles {
            done.extend(handle.join().map_err(|_| "Memory reader failed")?);
        }
        done.sort_unstable_by_key(|item| item.0);
        for (_, (mut data, mut errors)) in done {
            rows.append(&mut data);
            unread.append(&mut errors);
        }
        Ok(())
    })
}
fn parse(path: &Path, rows: &mut Vec<Value>) -> Result<()> {
    let s = graph::read_small(path, 16_000_000)
        .ok_or("Unreadable, linked or oversized memory source")?;
    let s = s.trim_start_matches('\u{feff}');
    let file = path.file_name().unwrap().to_string_lossy();
    if file.ends_with(".md") {
        for block in s.split("\n### ") {
            let text = block.trim();
            if text.is_empty() {
                continue;
            }
            if file == "CONTINUITY.md" && text.starts_with("# ") {
                continue;
            }
            rows.push(json!({"id":graph::key(text),"kind":"session","text":text,"file":file}));
        }
    } else if file == "CONTEXT.json" {
        let data: Value = serde_json::from_str(s).map_err(err)?;
        if !data.is_object() {
            return Err("Invalid memory registry".into());
        }
        for (group, kind) in [("decisions", "decision"), ("claims", "claim")] {
            if let Some(values) = data.get(group) {
                for record in values.as_array().ok_or("Invalid registry list")? {
                    let mut item = record.clone();
                    if !item.is_object() {
                        return Err("Invalid memory item".into());
                    }
                    item["kind"] = json!(kind);
                    item["file"] = json!(file);
                    rows.push(item)
                }
            }
        }
    } else {
        for line in if file.ends_with(".jsonl") {
            s.lines().collect::<Vec<_>>()
        } else {
            vec![s]
        } {
            if line.trim().is_empty() {
                continue;
            }
            let mut item: Value = serde_json::from_str(line).map_err(err)?;
            if !item.is_object() {
                return Err("Invalid record".into());
            }
            if item["record"].is_object() {
                item = item["record"].take()
            }
            item["file"] = json!(file);
            rows.push(item)
        }
    }
    Ok(())
}

fn prepare(db: Connection, ready: bool) -> Result<Connection> {
    db.busy_timeout(std::time::Duration::from_secs(3))
        .map_err(err)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")
        .map_err(err)?;
    if ready {
        return Ok(db);
    }
    // `links`: which record replaced which. `open`: proposals that wait for the owner, and what
    // they would replace. `meta`: one row per indexed record, with its time, so a record that
    // arrives late by sync keeps its place. `seen` and `told`: what each session was shown and
    // which replacements it has heard of.
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS manifest(stamp TEXT, hidden INTEGER, unread TEXT, digest TEXT);
         CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY, stamp TEXT);
         CREATE TABLE IF NOT EXISTS links(old TEXT, new TEXT, oldtext TEXT, PRIMARY KEY(old,new));
         CREATE TABLE IF NOT EXISTS open(old TEXT, new TEXT, PRIMARY KEY(old,new));
         CREATE TABLE IF NOT EXISTS meta(row INTEGER PRIMARY KEY, rid TEXT, kind TEXT, at INTEGER);
         CREATE INDEX IF NOT EXISTS meta_rid ON meta(rid);
         CREATE INDEX IF NOT EXISTS meta_kind ON meta(kind, at, row);
         CREATE TABLE IF NOT EXISTS seen(reader TEXT, id TEXT, at INTEGER, PRIMARY KEY(reader,id));
         CREATE TABLE IF NOT EXISTS told(reader TEXT, id TEXT, at INTEGER, PRIMARY KEY(reader,id));
         CREATE VIRTUAL TABLE IF NOT EXISTS items USING fts5(body, data UNINDEXED);",
    )
    .map_err(err)?;
    Ok(db)
}
fn open(cache: &Path, name: &str) -> Result<Connection> {
    // The number changes with the table layout.
    let p = cache.join(format!("brain5-{name}.sqlite"));
    if !cache.is_dir() {
        fs::create_dir_all(cache).map_err(err)?;
    }
    let db = Connection::open(&p).map_err(err)?;
    // The corruption check already reads the schema. Avoid repeating one
    // CREATE statement (and a read lock) per object on every warm lookup.
    let ready = db.query_row(
        "SELECT count(*)=10 FROM sqlite_master WHERE name IN
         ('manifest','files','links','open','meta','meta_rid','meta_kind','seen','told','items')",
        [],
        |row| row.get::<_, bool>(0),
    );
    match ready {
        Err(rusqlite::Error::SqliteFailure(code, _))
            if matches!(
                code.code,
                rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
            ) =>
        {
            drop(db);
            let t = UNIX_EPOCH.elapsed().map_err(err)?.as_nanos();
            fs::rename(&p, p.with_extension(format!("{t}.damaged"))).map_err(err)?;
            prepare(Connection::open(p).map_err(err)?, false)
        }
        Err(e) => Err(err(e)),
        Ok(ready) => prepare(db, ready),
    }
}
/// Indexes this process has already compared with the folder since the last `turn`.
static CHECKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Starts a new request: the next search looks at the memory folder again. One command, or one
/// request to the MCP server, lists the folder once however many lookups it makes.
pub fn turn() {
    if let Ok(mut checked) = CHECKED.lock() {
        checked.clear()
    }
}
fn index(root: &Path, archive: bool, force: bool) -> Result<Connection> {
    let name = graph::key(&format!("{root:?}-{archive}"));
    let fresh = !force && CHECKED.lock().is_ok_and(|c| c.contains(&name));
    // Without a writable cache (a sandbox, a read-only home) the index lives in memory.
    graph::cache()
        .and_then(|cache| {
            let db = open(&cache, &name).ok()?;
            if fresh {
                return Some(db);
            }
            let db = fill(db, root, archive, force).ok()?;
            if let Ok(mut checked) = CHECKED.lock() {
                checked.push(name.clone())
            }
            Some(db)
        })
        .map_or_else(
            || {
                let db = prepare(Connection::open_in_memory().map_err(err)?, false)?;
                fill(db, root, archive, force)
            },
            Ok,
        )
}
fn fill(mut db: Connection, root: &Path, archive: bool, force: bool) -> Result<Connection> {
    let paths = sources(root, archive)?;
    let version = format!("v6:{}:{archive}", root.display());
    let mut size = 0;
    let mut meta = Vec::with_capacity(paths.len());
    // One number for the whole listing: when it matches the last run, nothing changed and the
    // index is used as it is. This is every search but the first after a write.
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for (path, m) in &paths {
        if graph::link(m) || !m.is_file() {
            return Err("Unsafe memory source".into());
        }
        size += m.len();
        if size > 256_000_000 {
            return Err("Memory sources exceed 256 MB".into());
        }
        let at = m.modified().map_err(err)?;
        (path.as_os_str(), m.len(), at).hash(&mut hash);
        meta.push((m.len(), at));
    }
    let digest = format!("{:016x}", hash.finish());
    let state = |db: &Connection| -> (String, String) {
        db.query_row("SELECT stamp, digest FROM manifest", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap_or_default()
    };
    if !force && state(&db) == (version.clone(), digest.clone()) {
        return Ok(db);
    }
    // Two commands that start together must not both add the same new file: the second waits
    // here and then finds the work done.
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let (stamp, last) = state(&tx);
    let current = !force && stamp == version;
    if current && last == digest {
        drop(tx);
        return Ok(db);
    }
    let stamps: Vec<_> = meta
        .iter()
        .map(|(len, at)| format!("{len}:{at:?}"))
        .collect();
    let mut known = std::collections::HashMap::new();
    if current {
        let mut stmt = tx.prepare("SELECT path, stamp FROM files").map_err(err)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(err)?;
        for row in rows {
            let (path, stamp) = row.map_err(err)?;
            known.insert(path, stamp);
        }
    }
    // New record files are added to the index. Anything else (a file changed or removed, an
    // older layout) rebuilds it.
    let brain = root.join(".plutos");
    let mut rebuild = !current;
    let mut added = vec![];
    for (i, (path, _)) in paths.iter().enumerate() {
        match known.remove(path.to_string_lossy().as_ref()) {
            Some(stamp) if stamp == stamps[i] => {}
            Some(_) => rebuild = true,
            None => {
                rebuild |= !path.starts_with(&brain);
                added.push(i)
            }
        }
    }
    rebuild |= !known.is_empty();
    if rebuild {
        added = (0..paths.len()).collect();
    }
    let mut rows = vec![];
    // One damaged file (a merge conflict, a half-synced copy) must not hide every other record.
    let mut unread = if rebuild { vec![] } else { self::unread(&tx)? };
    loop {
        load_records(&paths, &added, &mut rows, &mut unread)?;
        // What a proposal may replace depends on records indexed earlier, so it needs them all.
        if rebuild || !unsettled(&tx, &rows)? {
            break;
        }
        rebuild = true;
        added = (0..paths.len()).collect();
        rows.clear();
        unread.clear();
    }
    if rebuild {
        tx.execute_batch(
            "DELETE FROM manifest; DELETE FROM files; DELETE FROM links; DELETE FROM open; DELETE FROM items; DELETE FROM meta;
             INSERT INTO manifest VALUES('',0,'[]','');",
        )
        .map_err(err)?;
    }
    let hidden = apply(&tx, &rows, &mut unread, rebuild)?;
    {
        let mut insert = tx
            .prepare("INSERT OR REPLACE INTO files VALUES(?1,?2)")
            .map_err(err)?;
        for &i in &added {
            insert
                .execute(params![paths[i].0.to_string_lossy(), stamps[i]])
                .map_err(err)?;
        }
    }
    tx.execute(
        "UPDATE manifest SET stamp=?1, hidden=hidden+?2, unread=?3, digest=?4",
        params![version, hidden, json!(unread).to_string(), digest],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(db)
}
/// Who a record says it comes from: `Some(true)` the owner, `Some(false)` an agent or a
/// measurement, `None` when it does not say. The field is `source`, in the record or one level down.
fn owner(r: &Value) -> Option<bool> {
    let read = |v: &Value| match v["source"].as_str()? {
        "owner" | "user" => Some(true),
        "agent" | "measurement" => Some(false),
        _ => None,
    };
    read(r).or_else(|| {
        r.as_object()?
            .values()
            .filter(|v| v.is_object())
            .find_map(read)
    })
}
/// Whether `new` may take the place of `old`. A decision is the owner's unless it says otherwise,
/// so a record that says it comes from an agent does not replace one.
fn replaces(old: &Value, new: &Value) -> bool {
    owner(new) != Some(false)
        || match owner(old) {
            Some(owner) => !owner,
            None => {
                old["claim"].is_string() || !matches!(old["kind"].as_str(), None | Some("decision"))
            }
        }
}
/// Whether these new records touch a proposal: one is a proposal, or answers one, or is what an
/// earlier one would replace.
fn unsettled(tx: &rusqlite::Transaction, rows: &[Value]) -> Result<bool> {
    for r in rows {
        let old = r["supersedes"].as_str().unwrap_or("");
        if !old.is_empty() && owner(r) == Some(false) {
            return Ok(true);
        }
        let id = r["id"].as_str().unwrap_or("");
        if tx
            .prepare_cached("SELECT 1 FROM open WHERE new=?1 OR old=?2")
            .and_then(|mut s| s.exists([old, id]))
            .map_err(err)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}
/// The replacements that wait for the owner, as (what stands, the proposal). A proposal is settled
/// when a record that may replace the decision replaces the proposal.
fn waiting(rows: &[Value]) -> BTreeSet<(&str, &str)> {
    let mut known = std::collections::HashMap::new();
    let mut next = std::collections::HashMap::<&str, Vec<&Value>>::new();
    for r in rows {
        if let Some(id) = r["id"].as_str() {
            known.entry(id).or_insert(r);
        }
        let old = r["supersedes"].as_str().filter(|old| !old.is_empty());
        if let (Some(old), true) = (old, r["archivedAt"].is_null()) {
            next.entry(old).or_default().push(r)
        }
    }
    let mut open = BTreeSet::new();
    for (id, news) in &next {
        // A decision that has not arrived yet may be the owner's, so its replacement waits.
        let old = known.get(id).copied().unwrap_or(&Value::Null);
        for new in news.iter().filter(|new| !replaces(old, new)) {
            let mut chain = BTreeSet::new();
            let mut queue = vec![*new];
            let mut settled = false;
            while let Some(r) = queue.pop() {
                let Some(new) = r["id"].as_str() else {
                    continue;
                };
                settled |= replaces(old, r);
                if !settled && chain.insert((*id, new)) {
                    queue.extend(next.get(new).into_iter().flatten())
                }
            }
            if !settled {
                open.append(&mut chain)
            }
        }
    }
    open
}
/// Adds records to the index and returns how many it keeps out of normal search.
fn apply(
    tx: &rusqlite::Transaction,
    rows: &[Value],
    unread: &mut Vec<String>,
    rebuild: bool,
) -> Result<i64> {
    let mut hidden = 0;
    let mut replaced = vec![];
    // Without a rebuild no new record touches a proposal: `unsettled` made sure.
    let open = if rebuild {
        waiting(rows)
    } else {
        BTreeSet::new()
    };
    for (old, new) in &open {
        tx.execute("INSERT INTO open VALUES(?1,?2)", [old, new])
            .map_err(err)?;
    }
    let open_for: std::collections::HashMap<_, _> = open.iter().map(|(o, n)| (*n, *o)).collect();
    for r in rows.iter().filter(|r| r["archivedAt"].is_null()) {
        if let (Some(old), Some(new)) = (r["supersedes"].as_str(), r["id"].as_str())
            && !old.is_empty()
            && !open.contains(&(old, new))
        {
            tx.execute(
                "INSERT OR IGNORE INTO links VALUES(?1,?2,NULL)",
                params![old, new],
            )
            .map_err(err)?;
            replaced.push(old)
        }
    }
    // Compile each statement once per batch, not once per record.
    let mut set_old = tx
        .prepare("UPDATE links SET oldtext=?1 WHERE old=?2")
        .map_err(err)?;
    let mut item_insert = tx.prepare("INSERT INTO items VALUES(?1,?2)").map_err(err)?;
    let mut meta_insert = tx
        .prepare("INSERT INTO meta VALUES(?1,?2,?3,?4)")
        .map_err(err)?;
    for r in rows {
        let id = r["id"].as_str().unwrap_or("");
        let file = r["file"].as_str().unwrap_or("");
        let cold = file.starts_with("SESSIONS-") || file.ends_with(".jsonl");
        let text = r["text"].as_str().or_else(|| r["claim"].as_str());
        if !cold {
            // A record that reaches this computer after its replacement stays hidden too.
            let old = set_old.execute(params![text, id]).map_err(err)? > 0;
            if old
                || matches!(
                    r["status"].as_str(),
                    Some("reversed" | "obsolete" | "stale" | "review" | "superseded")
                )
                || r["quarantinedAt"].is_string()
                || r["reversedAt"].is_string()
            {
                hidden += 1;
                continue;
            }
        }
        let Some(text) = text else {
            unread.push(format!("{file}: a record without text or claim"));
            continue;
        };
        let kind = r["kind"].as_str().unwrap_or(if r["claim"].is_string() {
            "claim"
        } else {
            "decision"
        });
        let refs: Vec<_> = r["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["path"].as_str())
            .take(8)
            .collect();
        let expected: Vec<_> = r["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| Some((s["path"].as_str()?, s["sha256"].as_str()?)))
            .take(8)
            .collect();
        // Empty fields are left out: an agent pays for every byte it reads.
        let mut item = json!({"id":id,"kind":kind,"text":text.chars().take(FULL).collect::<String>(),"file":file});
        if !refs.is_empty() {
            item["sources"] = json!(refs)
        }
        if !expected.is_empty() {
            item["expected"] = json!(expected)
        }
        if !r["capturedHead"].is_null() {
            item["revision"] = r["capturedHead"].clone()
        }
        if cold {
            item["archived"] = json!(true)
        } else if let Some(old) = open_for.get(id) {
            item["kind"] = json!("proposal");
            item["wouldReplace"] = json!(old)
        }
        item_insert
            .execute(params![
                fold(&format!("{text} {id} {}", refs.join(" "))),
                item.to_string()
            ])
            .map_err(err)?;
        meta_insert
            .execute(params![
                tx.last_insert_rowid(),
                id,
                kind,
                r["unixMs"].as_i64().unwrap_or(0)
            ])
            .map_err(err)?;
    }
    // Records indexed earlier that this batch replaces leave the search. A rebuild has none:
    // every record met its replacement above.
    for old in replaced.into_iter().filter(|_| !rebuild) {
        let found: Vec<(i64, String)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT m.row, i.data FROM meta m JOIN items i ON i.rowid=m.row WHERE m.rid=?1",
                )
                .map_err(err)?;
            let rows = stmt
                .query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(err)?;
            rows.collect::<rusqlite::Result<_>>().map_err(err)?
        };
        for (row, data) in found {
            let item: Value = serde_json::from_str(&data).map_err(err)?;
            if item["archived"] == true {
                continue;
            }
            tx.execute(
                "UPDATE links SET oldtext=?1 WHERE old=?2",
                params![item["text"].as_str(), old],
            )
            .map_err(err)?;
            tx.execute("DELETE FROM items WHERE rowid=?1", [row])
                .map_err(err)?;
            tx.execute("DELETE FROM meta WHERE row=?1", [row])
                .map_err(err)?;
            hidden += 1;
        }
    }
    Ok(hidden)
}
fn unread(db: &Connection) -> Result<Vec<String>> {
    let list: String = db
        .query_row("SELECT unread FROM manifest", [], |r| r.get(0))
        .map_err(err)?;
    serde_json::from_str(&list).map_err(err)
}
/// The matching records, and after them one `warning` when a memory file could not be read.
pub fn recall(root: &Path, q: &str, archive: bool, limit: usize) -> Result<Vec<Value>> {
    if !has(root) {
        return Ok(vec![]);
    }
    let db = index(root, archive, false)?;
    with_warnings(&db, select(&db, q, limit, !archive)?)
}

/// Keep the same local index for the change notice, question and read receipt.
/// A new prompt rechecks the filesystem. Never share a transaction across steps.
pub struct Prompt<'a> {
    root: &'a Path,
    db: Option<Connection>,
}
impl<'a> Prompt<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self { root, db: None }
    }
    fn connect(&mut self) -> Result<Option<&mut Connection>> {
        if self.db.is_none() && has(self.root) {
            self.db = Some(index(self.root, false, false)?);
        }
        Ok(self.db.as_mut())
    }
    pub fn search(&mut self, q: &str, limit: usize) -> Result<Vec<Value>> {
        let Some(db) = self.connect()? else {
            return Ok(vec![]);
        };
        with_warnings(db, select(db, q, limit, true)?)
    }

    // Only inspect the current lookup's index. Never search a parent to explain a miss.
    pub fn diagnostic(&self, rows: &[Value]) -> Result<Option<Value>> {
        // Linked evidence or a checkpoint must not hide a broken local store.
        if self.db.is_none() {
            // has() deliberately uses cheap predicates, which can mask denied access.
            folder(self.root, false)?;
            for path in ["docs/handoff/CONTEXT.json", "docs/handoff/CONTINUITY.md"] {
                if let Err(e) = self.root.join(path).try_exists()
                    && e.kind() == std::io::ErrorKind::PermissionDenied
                {
                    return Err(read_error(e));
                }
            }
        }
        if rows.iter().any(|r| r["kind"] != "warning") {
            return Ok(None);
        }
        let (code, next) = if !rows.is_empty() {
            (
                "unreadable",
                "Some records could not be read. Run plutos check at the verified root.",
            )
        } else if let Some(db) = &self.db {
            let any: bool = db
                .query_row("SELECT EXISTS(SELECT 1 FROM meta)", [], |r| r.get(0))
                .map_err(err)?;
            if any {
                (
                    "no_match",
                    "No match. Try short topic words with recall --keywords or check the source.",
                )
            } else {
                (
                    "empty",
                    "No indexed records. Check the original source. Unsaved chats are not searched.",
                )
            }
        } else {
            (
                "no_store",
                "No local store here. Verify the project root and run session-start --root ROOT.",
            )
        };
        Ok(Some(json!({"code":code,"next":next})))
    }

    pub fn question(&mut self, query: &Query, limit: usize) -> Result<Vec<Value>> {
        let Some(db) = self.connect()? else {
            return Ok(vec![]);
        };
        // Count, rank and read warning metadata from one short snapshot.
        let tx = db.transaction().map_err(err)?;
        let found = with_warnings(&tx, ranked(&tx, query, limit, true)?)?;
        tx.commit().map_err(err)?;
        Ok(found)
    }
    /// A strictly bounded second pass. It only runs when the usual search
    /// cannot supply an automatic hint. Never guess from a truncated pool.
    pub fn related(
        &mut self,
        question: &crate::rank::relations::Question<'_>,
        query: &Query,
    ) -> Result<Option<Value>> {
        if !question.can_expand() {
            return Ok(None);
        }
        let Some(db) = self.connect()? else {
            return Ok(None);
        };
        // Collect only row IDs until the entire candidate pool fits. This
        // also bounds the amount of memory used for long JSON records.
        const LIMIT: usize = 64;
        let snapshot = db.transaction().map_err(err)?;
        let mut select = snapshot
            .prepare(
                "SELECT items.rowid FROM items CROSS JOIN meta m ON m.row=items.rowid
            WHERE items MATCH ?1 AND m.kind IN ('decision','claim') LIMIT ?2",
            )
            .map_err(err)?;
        let mut narrow = false;
        let ids = loop {
            let Some(expr) = question.candidates(narrow) else {
                return Ok(None);
            };
            let ids = select
                .query_map(params![expr, LIMIT + 1], |row| row.get::<_, i64>(0))
                .map_err(err)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(err)?;
            if ids.len() <= LIMIT {
                break ids;
            }
            if narrow {
                return Ok(None);
            }
            narrow = true;
        };
        if ids.is_empty() {
            return Ok(None);
        }
        let mut stmt = snapshot
            .prepare("SELECT data FROM items WHERE rowid=?1")
            .map_err(err)?;
        let mut pool = crate::rank::relations::Matches::default();
        for id in ids {
            let mut rows = stmt.query([id]).map_err(err)?;
            let Some(row) = rows.next().map_err(err)? else {
                return Ok(None);
            };
            let raw = row.get_ref(0).map_err(err)?.as_str().map_err(err)?;
            #[derive(serde::Deserialize)]
            struct Body<'a> {
                #[serde(borrow, default)]
                text: std::borrow::Cow<'a, str>,
            }
            let body: Body<'_> = serde_json::from_str(raw).map_err(err)?;
            let excerpt = hint_text(&body.text);
            if query.check_excerpt() && !query.accepts_excerpt(&fold(excerpt)) {
                continue;
            }
            question.consider(excerpt, raw, narrow, &mut pool);
        }
        pool.choice().map(short).transpose()
    }
    /// Up to 64 active choices, read from the same cache as the primary query.
    /// A larger collection, unreadable record or conflicting evidence is a miss.
    pub fn preference(
        &mut self,
        policy: &crate::rank::preferences::Preference<'_>,
    ) -> Result<Option<Value>> {
        let Some(db) = self.connect()? else {
            return Ok(None);
        };
        let tx = db.transaction().map_err(err)?;
        if !unread(&tx)?.is_empty() {
            return Ok(None);
        }
        let expr = policy.candidates();
        if expr.is_empty() {
            return Ok(None);
        }
        let mut stmt = tx
            .prepare(
                "SELECT items.data FROM items CROSS JOIN meta m ON m.row=items.rowid
            WHERE items MATCH ?1 AND m.kind='decision' AND m.rid GLOB 'r-*' LIMIT 65",
            )
            .map_err(err)?;
        let mut rows = stmt.query([expr]).map_err(err)?;
        let mut count = 0;
        let mut choice = None;
        while let Some(item) = rows.next().map_err(err)? {
            count += 1;
            if count > 64 {
                return Ok(None);
            }
            let row = short(item.get_ref(0).map_err(err)?.as_str().map_err(err)?)?;
            if !row["file"]
                .as_str()
                .is_some_and(|s| s.starts_with("r-") && s.ends_with(".json"))
            {
                continue;
            }
            let body = row["text"].as_str().unwrap_or("");
            if body != hint_text(body) || !policy.accepts(body) {
                continue;
            }
            if choice.is_some() {
                return Ok(None);
            }
            choice = Some(row);
        }
        Ok(choice)
    }
    pub fn notice(&mut self, reader: &str) -> Option<String> {
        let (changed, rest) = changes(self.connect().ok()??, reader, 3).ok()?;
        (!changed.is_empty()).then(|| format_notice(&changed, rest))
    }
    pub fn mark(&mut self, reader: &str, shown: &[Value], batch: bool) -> Result<()> {
        let ids = shown
            .iter()
            .filter(|r| matches!(r["kind"].as_str(), Some("decision" | "claim" | "proposal")))
            .filter_map(|r| r["id"].as_str())
            .filter(|id| !id.is_empty())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(());
        }
        let Some(db) = self.connect()? else {
            return Ok(());
        };
        let at = now()?;
        if batch && receipts::stage(db, reader, &ids, at).unwrap_or(false) {
            return Ok(());
        }
        let tx = db.transaction().map_err(err)?;
        for id in ids {
            tx.execute(
                "INSERT OR IGNORE INTO seen VALUES(?1,?2,?3)",
                params![reader, id, at],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)
    }
}
fn with_warnings(db: &Connection, mut found: Vec<Value>) -> Result<Vec<Value>> {
    let bad = unread(db)?;
    if !bad.is_empty() {
        found.push(json!({"kind":"warning","text":format!("{} memory file(s) or record(s) skipped. {}",bad.len(),bad.iter().take(3).cloned().collect::<Vec<_>>().join("; "))}));
    }
    Ok(found)
}
/// The newest active records of one kind, newest first.
pub fn latest(root: &Path, kind: &str, limit: usize) -> Result<Vec<Value>> {
    if !has(root) {
        return Ok(vec![]);
    }
    newest(&index(root, false, false)?, kind, limit)
}
/// A record as a search shows it: a long text is cut, `show` reads all of it.
fn short(data: &str) -> Result<Value> {
    let mut item: Value = serde_json::from_str(data).map_err(err)?;
    let text = item["text"].as_str().unwrap_or("");
    if text.chars().count() > SHOWN {
        item["text"] = text.chars().take(SHOWN).collect::<String>().into()
    }
    Ok(item)
}
/// Newest by the time in the record, so a summary that arrives late by sync does not become the
/// latest one.
fn newest(db: &Connection, kind: &str, limit: usize) -> Result<Vec<Value>> {
    let mut stmt = db
        .prepare(
            "SELECT i.data FROM meta m JOIN items i ON i.rowid=m.row WHERE m.kind=?1
             ORDER BY m.at DESC, m.row DESC LIMIT ?2",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map(params![kind, limit], |r| r.get::<_, String>(0))
        .map_err(err)?;
    rows.map(|r| short(&r.map_err(err)?)).collect()
}
fn select(db: &Connection, q: &str, limit: usize, live: bool) -> Result<Vec<Value>> {
    if q.trim().is_empty() {
        return newest(db, "session", limit);
    }
    ranked(db, &Query::new(q), limit, live)
}
fn ranked(db: &Connection, query: &Query, limit: usize, live: bool) -> Result<Vec<Value>> {
    if query.is_empty() {
        return Ok(vec![]);
    }
    let total: usize = db
        .query_row("SELECT count(*) FROM meta", [], |r| r.get(0))
        .map_err(err)?;
    // Old session summaries leave the normal search; `history` still finds them.
    let oldest: (i64, i64) = if live {
        db.query_row(
            "SELECT at, row FROM meta WHERE kind='session' ORDER BY at DESC, row DESC LIMIT 1 OFFSET ?1",
            [SESSIONS - 1],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((i64::MIN, 0))
    } else {
        (i64::MIN, 0)
    };
    // A phrase such as "station 19" can have one posting while the number
    // alone has thousands. Fall back for "station number 19", other word
    // orders, or a phrase hit that does not answer the requested property.
    if let Some((phrase, input)) = query.numbered_phrase() {
        let preferred = ranked_rows(db, query, &phrase, oldest, total, limit)?;
        let request = crate::rank::relations::Question::new(input);
        if preferred.iter().any(|r| {
            matches!(r["kind"].as_str(), Some("decision" | "claim"))
                && query.topic_score(hint_text(r["text"].as_str().unwrap_or("")), &[], &request) > 0
        }) {
            return Ok(preferred);
        }
    }
    ranked_rows(db, query, &query.candidates(), oldest, total, limit)
}
fn ranked_rows(
    db: &Connection,
    query: &Query,
    expression: &str,
    oldest: (i64, i64),
    total: usize,
    limit: usize,
) -> Result<Vec<Value>> {
    let mut stmt = db
        .prepare(
            "SELECT items.body, items.data, m.at, m.row FROM items JOIN meta m ON m.row=items.rowid
             WHERE items MATCH ?1 AND (m.kind!='session' OR (m.at, m.row)>=(?2, ?3))",
        )
        .map_err(err)?;
    let mut rows = stmt
        .query(params![expression, oldest.0, oldest.1])
        .map_err(err)?;
    let mut matches = Vec::new();
    while let Some(row) = rows.next().map_err(err)? {
        if query.check_excerpt() {
            // Reject clock fragments before decoding thousands of records.
            // Check units against the visible text before truncating to the
            // top results. Internal IDs and references are never evidence.
            if let Some(numbers) = &query.numbers {
                let body = row.get_ref(0).map_err(err)?.as_str().map_err(err)?;
                if !numbers.present(body) {
                    continue;
                }
            }
            #[derive(serde::Deserialize)]
            struct Note<'a> {
                #[serde(borrow, default)]
                text: std::borrow::Cow<'a, str>,
            }
            let raw = row.get_ref(1).map_err(err)?.as_str().map_err(err)?;
            let note: Note<'_> = serde_json::from_str(raw).map_err(err)?;
            if !query.accepts_excerpt(&fold(hint_text(&note.text))) {
                continue;
            }
        }
        let at: i64 = row.get(2).map_err(err)?;
        let id: i64 = row.get(3).map_err(err)?;
        let body: String = row.get(0).map_err(err)?;
        let item: String = row.get(1).map_err(err)?;
        matches.push(((at, id), body, item));
    }
    // Newer records win a tie. Preserve the previous SQL order among survivors.
    matches.sort_unstable_by_key(|r| r.0);
    // The FTS writer already folded the text. Keep each body alive so
    // the scorer can borrow repeated words directly from these strings.
    let bodies = matches
        .iter()
        .map(|(_, body, _)| body.split_once('\n').unwrap_or(("", body.as_str())));
    query
        .best(bodies, total, limit)
        .into_iter()
        .map(|i| short(&matches[i].2))
        .collect()
}
pub fn check(root: &Path, init: bool) -> Result<Value> {
    if init {
        folder(root, true)?;
    }
    let db = index(root, false, true)?;
    let count: i64 = db
        .query_row("SELECT count(*) FROM meta", [], |r| r.get(0))
        .map_err(err)?;
    prune(&db)?;
    let hidden: i64 = db
        .query_row("SELECT hidden FROM manifest", [], |r| r.get(0))
        .map_err(err)?;
    let unread = unread(&db)?;
    let mut missing = BTreeSet::new();
    let mut changed = BTreeSet::new();
    let mut hashes = std::collections::BTreeMap::new();
    let mut budget = 64_000_000u64;
    let mut stmt = db.prepare("SELECT data FROM items").map_err(err)?;
    for row in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)? {
        let r: Value = serde_json::from_str(&row.map_err(err)?).map_err(err)?;
        for pair in r["expected"].as_array().into_iter().flatten() {
            use sha2::{Digest, Sha256};
            let p = pair[0].as_str().unwrap_or("");
            if !graph::valid(p) {
                continue;
            }
            let Ok(file) = root.join(p).canonicalize() else {
                continue;
            };
            if !file.starts_with(root) {
                continue;
            }
            let hash = hashes.entry(file.clone()).or_insert_with(|| {
                let text = graph::read_small(&file, budget.min(4_000_000))?;
                budget -= text.len() as u64;
                Some(format!("{:x}", Sha256::digest(text.as_bytes())))
            });
            if hash.as_deref() != pair[1].as_str() {
                changed.insert(p.to_string());
            }
        }
        for p in r["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !graph::valid(p)
                || !root
                    .join(p)
                    .canonicalize()
                    .is_ok_and(|f| f.starts_with(root) && f.is_file())
            {
                missing.insert(p.to_string());
            }
        }
    }
    Ok(
        json!({"records":count,"hidden":hidden,"conflicts":conflicts(&db)?,"missingOrUnsafeSources":missing,"changedOrUnchecked":changed,"unreadable":unread,"project":graph::plain(root),"memory":".plutos/brain"}),
    )
}
fn now() -> Result<i64> {
    Ok(UNIX_EPOCH.elapsed().map_err(err)?.as_millis() as i64)
}
/// Saves a record. A decision or fact close to an active one is not saved unless `fresh` says it
/// is a different matter: the caller replaces the old one or keeps what is there.
pub fn write(
    root: &Path,
    kind: &str,
    text: &str,
    replaces: Option<&str>,
    fresh: bool,
    reader: Option<&str>,
) -> Result<Value> {
    let text = text.trim();
    if text.is_empty() || text.len() > 4096 {
        return Err("Expected 1 to 4096 bytes".into());
    }
    let p = folder(root, true)?.unwrap();
    let db = index(root, false, false)?;
    let files: usize = db
        .query_row("SELECT count(*) FROM files", [], |r| r.get(0))
        .map_err(err)?;
    if files >= LIMIT {
        return Err(format!(
            "Memory holds {LIMIT} files, the most it reads. Move old ones out of .plutos/brain."
        ));
    }
    // A replacement keeps the kind of the record it replaces.
    let kind = match replaces {
        Some(id) => db
            .query_row(
                "SELECT kind FROM meta WHERE rid=?1 AND kind!='session'",
                [id],
                |r| r.get::<_, String>(0),
            )
            .map_err(|_| "Expected the ID of an active decision or fact")?,
        None => kind.to_owned(),
    };
    let kind = kind.as_str();
    // A replacement says what it is, so only a plain save is compared with what exists.
    if kind != "session" && !fresh && replaces.is_none() {
        let near: Vec<_> = select(&db, text, 6, true)?
            .into_iter()
            .filter(|r| r["kind"] == kind || r["kind"] == "proposal")
            .filter(|r| crate::rank::copy(text, r["text"].as_str().unwrap_or("")))
            .map(|r| json!({"id":r["id"],"text":r["text"],"kind":r["kind"]}))
            .take(3)
            .collect();
        if near.iter().any(|r| r["kind"] == "proposal") {
            return Ok(
                json!({"saved":false,"similar":near,"next":"Not saved: a proposal that waits for the owner holds these words. If the owner approved it, save again with its ID as the one to supersede. If it is a different matter, save again as new."}),
            );
        }
        if !near.is_empty() {
            return Ok(
                json!({"saved":false,"similar":near,"next":"Not saved: an active record already holds these words. If it says the same, do nothing. If this replaces it, save again with its ID as the one to supersede. If it is a different matter, save again as new."}),
            );
        }
    }
    let now = UNIX_EPOCH.elapsed().map_err(err)?.as_nanos();
    let id = format!("r-{now}-{}-{}", std::process::id(), graph::key(text));
    let file = p.join(format!("{id}.json"));
    if file.try_exists().map_err(err)? {
        return Err("Duplicate id".into());
    }
    let mut data = json!({"id":id,"kind":kind,"text":text,"unixMs":now/1_000_000});
    if let Some(old) = replaces {
        data["supersedes"] = json!(old)
    }
    graph::save(&file, data.to_string().as_bytes()).map_err(err)?;
    turn();
    // The session that replaced a decision does not need to be told about it.
    if let Some(reader) = reader {
        let at = self::now()?;
        for (table, id) in [("told", replaces), ("seen", Some(id.as_str()))] {
            if let Some(id) = id {
                let _ = db.execute(
                    &format!("INSERT OR REPLACE INTO {table} VALUES(?1,?2,?3)"),
                    params![reader, id, at],
                );
            }
        }
    }
    Ok(data)
}
/// One active record in full.
pub fn show(root: &Path, id: &str) -> Result<Option<Value>> {
    if !has(root) {
        return Ok(None);
    }
    let db = index(root, true, false)?;
    let data: Option<String> = db
        .query_row(
            "SELECT i.data FROM meta m JOIN items i ON i.rowid=m.row WHERE m.rid=?1",
            [id],
            |r| r.get(0),
        )
        .ok();
    data.map(|d| serde_json::from_str(&d).map_err(err))
        .transpose()
}
/// Read marks older than 30 days are dropped.
fn prune(db: &Connection) -> Result<()> {
    let old = now()? - 30 * 86_400_000;
    let tx = db.unchecked_transaction().map_err(err)?;
    for table in ["seen", "told"] {
        tx.execute(&format!("DELETE FROM {table} WHERE at<?1"), [old])
            .map_err(err)?;
    }
    receipts::prune(&tx, old);
    tx.commit().map_err(err)
}
/// A session starts: a good moment to drop old read marks.
pub fn begin(root: &Path) -> Result<()> {
    if !has(root) {
        return Ok(());
    }
    prune(&index(root, false, false)?)
}
/// Notes which decisions and facts a session was shown.
pub fn mark(root: &Path, reader: &str, shown: &[Value]) -> Result<()> {
    Prompt::new(root).mark(reader, shown, false)
}
/// The replaced decisions this reader was shown and has not heard about, at most `limit` of them,
/// each with what stands in its place now, and how many more wait for the next call. Every reader
/// stands alone: what one session read or was told says nothing about another.
fn changes(db: &mut Connection, reader: &str, limit: usize) -> Result<(Vec<Value>, usize)> {
    // Without replacements there can be no notices. Do not reserve a
    // writer or load receipts until a link actually exists.
    let possible: bool = db
        .query_row("SELECT EXISTS(SELECT 1 FROM links)", [], |row| row.get(0))
        .map_err(err)?;
    if !possible {
        return Ok((Vec::new(), 0));
    }
    // One reader asking twice at the same moment is told once: the second call waits here.
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    receipts::resolve(&tx, reader)?;
    let old: Vec<(String, Option<String>)> = {
        let mut stmt = tx
            .prepare(
                "SELECT DISTINCT s.id, l.oldtext FROM seen s JOIN links l ON l.old=s.id
                 WHERE s.reader=?1
                 AND NOT EXISTS(SELECT 1 FROM told t WHERE t.reader=?1 AND t.id=s.id)
                 ORDER BY s.at, s.id",
            )
            .map_err(err)?;
        let rows = stmt
            .query_map([reader], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)?
    };
    let rest = old.len().saturating_sub(limit);
    let mut result = vec![];
    let at = now()?;
    for (id, text) in old.into_iter().take(limit) {
        // Follow the chain to what is active now. Two ends mean two agents replaced the same record.
        let mut ends: Vec<Value> = vec![];
        let mut queue = vec![id.clone()];
        let mut walked = BTreeSet::new();
        while let Some(current) = queue.pop() {
            if !walked.insert(current.clone()) || walked.len() > 10_000 {
                continue;
            }
            let mut stmt = tx
                .prepare("SELECT new FROM links WHERE old=?1 ORDER BY new DESC")
                .map_err(err)?;
            let next: Vec<String> = stmt
                .query_map([&current], |r| r.get(0))
                .map_err(err)?
                .collect::<rusqlite::Result<_>>()
                .map_err(err)?;
            for new in next {
                match tx.query_row(
                    "SELECT i.data FROM meta m JOIN items i ON i.rowid=m.row WHERE m.rid=?1",
                    [&new],
                    |r| r.get::<_, String>(0),
                ) {
                    Ok(data) => {
                        let item = short(&data)?;
                        if !ends.iter().any(|e| e["id"] == item["id"]) {
                            ends.push(json!({"id":item["id"],"text":item["text"]}))
                        }
                    }
                    Err(_) => queue.push(new),
                }
            }
        }
        ends.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        tx.execute(
            "INSERT OR REPLACE INTO told VALUES(?1,?2,?3)",
            params![reader, id, at],
        )
        .map_err(err)?;
        for end in &ends {
            tx.execute(
                "INSERT OR IGNORE INTO seen VALUES(?1,?2,?3)",
                params![reader, end["id"].as_str(), at],
            )
            .map_err(err)?;
        }
        // No end: the record that replaced it was itself withdrawn.
        result.push(json!({"old":{"id":id,"text":text},"now":ends}))
    }
    tx.commit().map_err(err)?;
    Ok((result, rest))
}
/// Records replaced by more than one active record: two agents decided the same thing apart.
fn conflicts(db: &Connection) -> Result<Vec<Value>> {
    let mut stmt = db
        .prepare(
            "SELECT l.old, json_group_array(l.new) FROM links l JOIN meta i ON i.rid=l.new
             GROUP BY l.old HAVING count(*)>1",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?;
    rows.map(|row| {
        let (old, new) = row.map_err(err)?;
        Ok(json!({"replaced":old,"by":serde_json::from_str::<Value>(&new).map_err(err)?}))
    })
    .collect()
}

/// The name a session reads and writes under: the id its hook events carry, or the one its
/// shell or MCP server finds in the environment.
pub fn session(id: &str) -> Option<String> {
    let id = if id.is_empty() {
        // Any agent's shell can name its session; Claude Code's own variable is the fallback.
        std::env::var("PLUTOS_SESSION")
            .or_else(|_| std::env::var("CLAUDE_CODE_SESSION_ID"))
            .unwrap_or_default()
    } else {
        id.to_owned()
    };
    (!id.is_empty()).then(|| format!("s-{}", graph::key(&id)))
}
/// A reader for an MCP server whose client names no session.
pub fn anonymous() -> String {
    format!(
        "mcp-{}-{}",
        std::process::id(),
        UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos())
    )
}
/// What changed in the decisions this session read, as one short note that carries the new text.
/// Three at a time: the rest follow with the next message, so none is marked as told unseen.
pub fn notice(root: &Path, reader: &str) -> Option<String> {
    Prompt::new(root).notice(reader)
}
fn format_notice(changed: &[Value], rest: usize) -> String {
    let cut = |v: &Value| -> String { v.as_str().unwrap_or("").chars().take(240).collect() };
    let mut lines = vec![
        "Plutos: a decision this session read was replaced. Work from the new text and recheck what you based on the old one.".to_string(),
    ];
    for c in changed {
        let now = c["now"].as_array().unwrap();
        lines.push(format!(
            "Old {}: {}",
            c["old"]["id"],
            cut(&c["old"]["text"])
        ));
        match now.len() {
            0 => lines.push("Now: withdrawn, no active record replaces it.".into()),
            1 => {}
            _ => lines.push(
                "Now two records replace it and may conflict. Ask the owner which one holds:"
                    .into(),
            ),
        }
        for n in now {
            lines.push(format!("Now {}: {}", n["id"], cut(&n["text"])))
        }
    }
    if rest > 0 {
        lines.push(format!(
            "{rest} more changed; they follow with your next message."
        ))
    }
    lines.join("\n")
}
pub fn guide(root: &Path) -> Result<Value> {
    let file = folder(root, true)?.unwrap().join("GUIDE.txt");
    if !file.try_exists().map_err(err)? {
        graph::save(&file, crate::guide::text().as_bytes()).map_err(err)?;
    }
    Ok(json!(graph::plain(&file)))
}
