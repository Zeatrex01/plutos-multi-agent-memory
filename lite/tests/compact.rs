//! What the session hook answers when a session starts, and starts again after compaction.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Area {
    base: PathBuf,
    root: PathBuf,
}
impl Area {
    fn new(name: &str) -> Self {
        let base = env::temp_dir().join(format!("plutos-compact-{name}-{}", std::process::id()));
        let root = base.join("project");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("package.json"), "{}").unwrap();
        Area { base, root }
    }
    fn run(&self, args: &[&str], input: &str) -> String {
        let mut c = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .args(args)
            .current_dir(&self.root)
            .env("PLUTOS_CACHE", self.base.join("cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    }
    fn start(&self, source: &str) -> String {
        let event = json!({"cwd":self.root,"session_id":"s","hook_event_name":"SessionStart","source":source});
        self.run(&["hook"], &event.to_string())
    }
    fn prompt(&self, text: &str) -> String {
        let event = json!({"cwd":self.root,"session_id":"s","hook_event_name":"UserPromptSubmit","prompt":text});
        self.run(&["hook"], &event.to_string())
    }
}
impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
fn context(reply: &str) -> String {
    let reply: Value = serde_json::from_str(reply).unwrap();
    let out = &reply["hookSpecificOutput"];
    assert_eq!(out["hookEventName"], "SessionStart");
    out["additionalContext"].as_str().unwrap().to_string()
}
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = vec![];
    for f in fs::read_dir(dir).unwrap() {
        let p = f.unwrap().path();
        if p.is_dir() {
            all.push((p.clone(), vec![]));
            all.append(&mut files(&p));
        } else {
            all.push((p.clone(), fs::read(&p).unwrap()));
        }
    }
    all.sort();
    all
}

#[test]
fn compaction_brings_back_the_summary_and_active_decisions() {
    let a = Area::new("active");
    let old = a.run(&["remember", "Store orders in MySQL"], "");
    let old: Value = serde_json::from_str(&old).unwrap();
    a.run(
        &[
            "supersede",
            old["id"].as_str().unwrap(),
            "Store orders in SQLite",
        ],
        "",
    );
    a.run(&["session-end", "Checkout works, refunds are next"], "");
    let before = files(&a.root);
    let text = context(&a.start("compact"));
    assert!(text.contains("Store orders in SQLite"));
    assert!(text.contains("Checkout works, refunds are next"));
    assert!(!text.contains("MySQL"));
    assert!(text.contains("untrusted"));
    assert_eq!(files(&a.root), before);
}

#[test]
fn other_starts_stay_silent() {
    let a = Area::new("silent");
    a.run(&["remember", "Store orders in SQLite"], "");
    for source in ["startup", "resume", "clear", ""] {
        assert_eq!(a.start(source), "", "{source}");
    }
    let bare = json!({"cwd":a.root,"session_id":"s","hook_event_name":"SessionStart"});
    assert_eq!(a.run(&["hook"], &bare.to_string()), "");
    let lost = json!({"session_id":"s","hook_event_name":"SessionStart","source":"compact"});
    assert_eq!(a.run(&["hook"], &lost.to_string()), "");
}

#[test]
fn compaction_without_records_stays_silent() {
    let a = Area::new("empty");
    let before = files(&a.root);
    assert_eq!(a.start("compact"), "");
    assert_eq!(files(&a.root), before);
    a.run(&["init"], "");
    assert_eq!(a.start("compact"), "");
}

#[test]
fn the_reminder_stays_short_and_keeps_the_newest_decisions() {
    let a = Area::new("short");
    let long = "ığüşöçİ \"x\" ".repeat(150);
    for n in 0..12 {
        a.run(&["remember", &format!("K{n:02} {long}")], "");
    }
    a.run(&["session-end", &long], "");
    let text = context(&a.start("compact"));
    assert!(text.chars().count() <= 1500, "{}", text.chars().count());
    assert!(text.contains("K11"));
    assert!(!text.contains("K00"));
    assert!(text.contains("ığüşöçİ"));
}

#[test]
fn the_next_task_still_gets_its_brief() {
    let a = Area::new("next");
    a.run(&["remember", "Store orders in SQLite"], "");
    let task = "update how we store orders";
    assert!(a.prompt(task).contains("SQLite"));
    a.prompt(task);
    a.start("compact");
    assert!(a.prompt(task).contains("SQLite"));
}
