//! A bounded log of hook read receipts in the disposable index directory.
//! Only session keys, record IDs and times. The SQLite writer lock serializes
//! access. A receipt is visible on the next message even before a checkpoint.
use super::{Connection, Path, PathBuf, Result, err, graph};
use rusqlite::{TransactionBehavior, params};
use std::io::Write;

const ROWS: usize = 64;
const BYTES: u64 = 64 * 1024;
const HEADER: &str = "Plutos reads 1\n";

#[derive(serde::Deserialize, serde::Serialize, PartialEq)]
struct Mark(String, String, i64);

fn path(db: &Connection) -> Option<PathBuf> {
    let file = Path::new(db.path()?);
    file.is_absolute().then(|| file.with_extension("reads"))
}

// One ASCII JSON array per line. A torn append cannot invalidate older lines,
// even when a project's record IDs normally contain non-ASCII characters.
fn load(path: &Path) -> Option<Vec<Mark>> {
    let s = graph::read_small(path, BYTES)?;
    let mut marks = Vec::new();
    for line in s.strip_prefix(HEADER)?.lines().filter(|l| !l.is_empty()) {
        if let Ok(mark) = serde_json::from_str(line) {
            marks.push(mark);
        }
        if marks.len() > ROWS {
            return None;
        }
    }
    Some(marks)
}
fn encode(marks: &[Mark]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for mark in marks {
        bytes.push(b'\n');
        serde_json::to_writer(&mut bytes, mark).map_err(err)?;
    }
    if (HEADER.len() + bytes.len()) as u64 > BYTES {
        return Err("Receipt log too large".into());
    }
    Ok(bytes)
}
fn replace(path: &Path, marks: &[Mark]) -> Result<()> {
    let mut bytes = HEADER.as_bytes().to_vec();
    bytes.extend(encode(marks)?);
    graph::save(path, &bytes).map_err(err)
}
/// Called under the same transaction as SQLite's 30-day pruning.
pub(super) fn prune(db: &Connection, since: i64) {
    if let Some(path) = path(db)
        && let Some(mut marks) = load(&path)
    {
        let previous = marks.len();
        marks.retain(|r| r.2 >= since);
        if marks.len() != previous {
            let _ = replace(&path, &marks);
        }
    }
}
/// A different process or version may have rebuilt the index. Resolve pending
/// marks against the current links under the notification transaction.
pub(super) fn resolve(db: &Connection, reader: &str) -> Result<()> {
    let Some(marks) = path(db).and_then(|p| load(&p)) else {
        return Ok(());
    };
    for Mark(key, id, at) in marks.iter().filter(|m| m.0 == reader) {
        db.execute(
            "INSERT OR IGNORE INTO seen SELECT ?1,?2,?3
            WHERE EXISTS(SELECT 1 FROM links WHERE old=?2)",
            params![key, id, at],
        )
        .map_err(err)?;
    }
    Ok(())
}
/// If staging isn't available, the caller uses ordinary SQLite marks.
pub(super) fn stage(db: &mut Connection, reader: &str, ids: &[&str], at: i64) -> Result<bool> {
    let Some(path) = path(db) else {
        return Ok(false);
    };
    if ids.len() > ROWS
        || !reader.is_ascii()
        || ids.iter().any(|id| !id.is_ascii() || id.len() > 256)
    {
        return Ok(false);
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let exists = path.try_exists().map_err(err)?;
    let pending = if exists {
        let Some(rows) = load(&path) else {
            return Ok(false);
        };
        rows
    } else {
        Vec::new()
    };
    let added: Vec<_> = ids
        .iter()
        .filter(|&&id| !pending.iter().any(|m| m.0 == reader && m.1 == id))
        .map(|id| Mark(reader.into(), (*id).into(), at))
        .collect();
    if added.is_empty() {
        return Ok(true);
    }
    if pending.len() + added.len() > ROWS {
        // Commit both the old and new marks before the writer lock can drop.
        // Recycling is optional. Never clear a concurrent writer's new log.
        let mut put = tx
            .prepare("INSERT OR IGNORE INTO seen VALUES(?1,?2,?3)")
            .map_err(err)?;
        for Mark(key, id, seen) in pending.iter().chain(&added) {
            put.execute(params![key, id, seen]).map_err(err)?;
        }
        drop(put);
        tx.commit().map_err(err)?;
        if let Ok(guard) = db.transaction_with_behavior(TransactionBehavior::Immediate) {
            if load(&path).as_ref() == Some(&pending) {
                let _ = replace(&path, &[]);
            }
            let _ = guard.commit();
        }
    } else if exists {
        let bytes = encode(&added)?;
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(err)?;
        if log.metadata().map_err(err)?.len() + bytes.len() as u64 > BYTES {
            return Ok(false);
        }
        log.write_all(&bytes).map_err(err)?;
    } else {
        replace(&path, &added)?;
    }
    Ok(true)
}
