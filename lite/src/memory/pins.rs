//! Up to three project-wide choices survive unrelated prompts and newer handoffs.
//! A pin points at an active decision. It never stores a second copy of its text.
use super::{Connection, Result, err, graph, index, short};
use crate::activity;
use serde_json::{Value, json};
use std::path::Path;
const MAX: usize = 3;

fn ids(path: &Path) -> Result<Vec<String>> {
    if !path.try_exists().map_err(err)? {
        return Ok(vec![]);
    }
    let list: Vec<String> =
        serde_json::from_str(&graph::read_small(path, 2048).ok_or("Cannot read pins")?)
            .map_err(err)?;
    if list.len() > MAX
        || list
            .iter()
            .any(|s| s.is_empty() || s.len() > 120 || s.chars().any(char::is_control))
    {
        return Err("Invalid pin list".into());
    }
    Ok(list)
}
/// Follow only a single chain. Do not choose between conflicting replacements.
fn active(db: &Connection, id: &str) -> Result<Option<Value>> {
    let mut target = id.to_string();
    let mut next = db
        .prepare("SELECT new FROM links WHERE old=?1 LIMIT 2")
        .map_err(err)?;
    for _ in 0..64 {
        let mut rows = next.query([&target]).map_err(err)?;
        if let Some(row) = rows.next().map_err(err)? {
            target = row.get(0).map_err(err)?;
            if rows.next().map_err(err)?.is_some() {
                return Ok(None);
            }
            continue;
        }
        let mut query=db.prepare("SELECT i.data FROM meta m JOIN items i ON i.rowid=m.row WHERE m.rid=?1 AND m.kind='decision' LIMIT 2").map_err(err)?;
        let mut hits = query.query([&target]).map_err(err)?;
        let Some(found) = hits.next().map_err(err)? else {
            return Ok(None);
        };
        let r = short(&found.get::<_, String>(0).map_err(err)?)?;
        if hits.next().map_err(err)?.is_some() || target.len() > 120 {
            return Ok(None);
        }
        return Ok(Some(
            json!({"kind":"decision","id":target,"pinned":true,"text":super::hint_text(r["text"].as_str().unwrap_or("")),"verify":true}),
        ));
    }
    Ok(None)
}
fn resolve(root: &Path, list: &[String]) -> Result<Vec<Value>> {
    if list.is_empty() || !super::has(root) {
        return Ok(vec![]);
    }
    let db = index(root, false, false)?;
    let tx = db.unchecked_transaction().map_err(err)?;
    let mut out = vec![];
    for id in list {
        if let Some(mut record) = active(&tx, id)? {
            record["pinId"] = json!(id);
            out.push(record)
        }
    }
    tx.commit().map_err(err)?;
    Ok(out)
}
pub fn current(root: &Path) -> Vec<Value> {
    let Ok(Some(path)) = activity::file(root, "pins", false) else {
        return vec![];
    };
    ids(&path)
        .and_then(|v| resolve(root, &v))
        .unwrap_or_default()
}
pub fn prepend(root: &Path, items: &mut Vec<Value>) {
    let mut pinned = current(root);
    if !pinned.is_empty() {
        items.retain(|r| !pinned.iter().any(|p| p["id"] == r["id"]));
        pinned.append(items);
        *items = pinned;
    }
}
pub fn run(verb: &str, args: &[String]) -> Result<Value> {
    let (root, id) = activity::options(args)?;
    let add = verb == "pin" && id != "status";
    if verb == "unpin" && id == "status" {
        return Err("Expected unpin ID".into());
    }
    let empty = json!({"pinned":[],"unresolved":[],"limit":MAX});
    let Some(path) = activity::file(&root, "pins", add)? else {
        return if add {
            Err("Pins require a writable local cache".into())
        } else {
            Ok(empty)
        };
    };
    let _guard = if id != "status" {
        Some(activity::lock(&path)?)
    } else {
        None
    };
    let mut list = ids(&path)?;
    let mut rows = resolve(&root, &list)?;
    if id != "status" {
        let link = rows
            .iter()
            .find(|v| v["id"] == id)
            .and_then(|v| v["pinId"].as_str())
            .unwrap_or(id);
        if add {
            if !list.iter().any(|s| s == link) {
                if list.len() >= MAX {
                    return Err("Unpin a decision first (limit 3)".into());
                }
                if id.is_empty()
                    || id.len() > 120
                    || id.chars().any(char::is_control)
                    || !resolve(&root, &[id.into()])?.iter().any(|r| r["id"] == id)
                {
                    return Err("Pin an active decision ID from this project".into());
                }
                list.push(id.into());
            }
        } else {
            list.retain(|s| s != link)
        }
        rows = resolve(&root, &list)?;
        graph::save(&path, json!(list).to_string().as_bytes()).map_err(err)?;
    }
    let missing: Vec<_> = list
        .iter()
        .filter(|id| !rows.iter().any(|v| v["pinId"] == **id))
        .collect();
    Ok(json!({"pinned":rows,"unresolved":missing,"limit":MAX}))
}
