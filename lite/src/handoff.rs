//! Stop is a turn boundary in both hosts, not proof that work has finished.
//! Keep a single short, temporary, untrusted checkpoint outside project memory.
use crate::{
    Result,
    activity::{file, lock, now, utc},
    capture, graph,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub const GUIDE: &str = "Optional handoff enabled. For a non-sensitive next step, end the reply with a short line starting 'Plutos handoff: '. The Stop hook can keep this locally for 7 days.";
pub fn enabled(root: &Path) -> bool {
    file(root, "handoff", false).is_ok_and(|v| v.is_some())
}
const TTL: u64 = 7 * 86_400_000;
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct State {
    at: u64,
    revision: Option<String>,
    changed: Vec<String>,
    note: Option<String>,
    #[serde(default, rename = "noteAt", skip_serializing_if = "Option::is_none")]
    note_at: Option<u64>,
}
fn safe_name(s: &str) -> bool {
    graph::valid(s)
        && s.len() <= 90
        && !capture::sensitive(s)
        && s.chars()
            .all(|c| c.is_alphanumeric() || "._-/ ".contains(c))
}
fn short_note(s: &str) -> bool {
    (8..=240).contains(&s.chars().count())
        && !capture::sensitive(s)
        && s.chars()
            .all(|c| c.is_alphanumeric() || " .,:;!?'-_()/".contains(c))
        && !s.starts_with('/')
        && !s.contains(" /")
        && !s.contains("../")
}
fn read(path: &Path) -> Result<State> {
    let text = graph::read_small(path, 8192).ok_or("No local checkpoint")?;
    let mut s: State = serde_json::from_str(&text).map_err(|_| "Invalid local checkpoint")?;
    if s.changed.len() > 3
        || s.changed.iter().any(|s| !safe_name(s))
        || s.note.as_deref().is_some_and(|s| !short_note(s))
        || s.revision
            .as_ref()
            .is_some_and(|s| s.len() != 12 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("Invalid local checkpoint".into());
    }
    if s.note.is_some() {
        let at = s.note_at.unwrap_or(s.at);
        if at > s.at || now().saturating_sub(at) >= TTL {
            s.note = None;
            s.note_at = None;
        } else {
            s.note_at = Some(at);
        }
    }
    Ok(s)
}
fn save(path: &Path, state: &State) -> Result<()> {
    graph::save(path, json!(state).to_string().as_bytes()).map_err(|e| e.to_string())
}
impl State {
    fn current(&self) -> bool {
        let at = now();
        self.at != 0
            && self.at <= at
            && at - self.at < TTL
            && (self.note.is_some() || !self.changed.is_empty() || self.revision.is_some())
    }
    fn checkpoint(&self) -> Value {
        json!({"kind":"checkpoint","verify":true,"atUtc":utc(self.at),
            "revision":self.revision,"trackedChangesSample":self.changed,"handoff":self.note})
    }
}
pub fn state(root: &Path, action: &str) -> Result<Value> {
    if !matches!(action, "on" | "off" | "clear" | "status" | "show") {
        return Err("Expected handoff [on|off|clear|status|show] [--root PATH]".into());
    }
    let disabled = json!({"enabled":false,"available":false});
    let Some(path) = file(root, "handoff", action == "on")? else {
        return if action == "on" {
            Err("Handoff requires a writable local cache".into())
        } else {
            Ok(disabled)
        };
    };
    let _guard = if matches!(action, "status" | "show") {
        None
    } else {
        Some(lock(&path)?)
    };
    if action == "off" {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
        return Ok(disabled);
    }
    if action == "clear" || action == "on" && !path.exists() {
        save(&path, &State::default())?
    }
    let s = read(&path)?;
    let mut info = json!({"enabled":true,"available":s.current(),"retentionDays":7});
    info["guide"] = json!(GUIDE);
    if s.current() && action == "show" {
        info["checkpoint"] = s.checkpoint()
    }
    Ok(info)
}
pub fn latest(root: &Path) -> Option<Value> {
    let path = file(root, "handoff", false).ok()??;
    let s = read(&path).ok()?;
    s.current().then(|| s.checkpoint())
}
/// Never read transcript_path. Only the explicit last-line marker may supply prose.
pub fn stop(root: &Path, event: &Value) -> bool {
    if event["stop_hook_active"] == true {
        return false;
    }
    let Ok(Some(path)) = file(root, "handoff", false) else {
        return false;
    };
    let mut s = State {
        at: now(),
        ..State::default()
    };
    let line = event["last_assistant_message"]
        .as_str()
        .and_then(|s| s.trim_end().lines().next_back());
    if let Some(note) = line.and_then(|s| s.strip_prefix("Plutos handoff: "))
        && short_note(note.trim())
    {
        s.note = Some(note.trim().into());
        s.note_at = Some(s.at);
    }
    let git = crate::context::git(root, true);
    s.revision = git["revision"]
        .as_str()
        .filter(|rev| rev.len() >= 12 && rev.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|v| v[..12].into());
    s.changed = git["changed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|v| safe_name(v))
        .take(3)
        .map(str::to_owned)
        .collect();
    let Ok(_guard) = lock(&path) else {
        return false;
    };
    let Ok(before) = read(&path) else {
        return false;
    };
    if before.at > s.at {
        return false;
    }
    if s.note.is_none() && before.current() && s.revision == before.revision {
        s.note = before.note.clone();
        s.note_at = before.note_at;
    }
    if (s.note.is_none() && s.changed.is_empty() && s.revision.is_none())
        || (before.current()
            && s.note == before.note
            && s.revision == before.revision
            && s.changed == before.changed)
    {
        return false;
    }
    save(&path, &s).is_ok()
}
