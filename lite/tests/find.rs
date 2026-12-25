use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn project(name: &str) -> PathBuf {
    let folder = env::temp_dir().join(format!("plutos-find-{name}-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    for (file, text) in [
        (
            "src/session.js",
            "// Everything about a signed-in person.\n\
             export function open(user) {\n  return { user, since: Date.now() };\n}\n\n\
             /**\n * Throws away sessions nobody has used for a while.\n */\n\
             export function sweep(all, limit) {\n  for (const [key, one] of all) {\n    \
             if (Date.now() - one.since > limit) all.delete(key);\n  }\n}\n",
        ),
        (
            "src/mail.py",
            "class Outbox:\n    # Try again later when the server does not answer.\n    \
             def flush(self):\n        for letter in self.waiting:\n            \
             self.connection.deliver(letter)\n\n    def empty(self):\n        return not self.waiting\n",
        ),
        (
            "src/config.rs",
            "/// Reads the settings file, or the defaults when it is missing.\n\
             pub fn load(path: &Path) -> Config {\n    fs::read(path).map(parse).unwrap_or_default()\n}\n\
             fn parse_line(line: &str) -> Entry {\n    line.split_once('=').into()\n}\n",
        ),
        (
            "test/session.test.js",
            "// Throws away sessions nobody has used for a while.\n\
             function sweepsOldSessions() {\n  sweep(sessions, 10); // sessions used for a while\n}\n",
        ),
    ] {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    folder
}
fn lookup(root: &Path, question: &str) -> Vec<(String, Vec<String>)> {
    let run = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .args(["lookup", root.to_str().unwrap(), question])
        .env("PLUTOS_CACHE", "off")
        .env(
            "PLUTOS_WORDS",
            concat!(env!("CARGO_MANIFEST_DIR"), "/words/tr.txt"),
        )
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let answer: Value = serde_json::from_slice(&run.stdout).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    answer["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let at = m["at"].as_array().map(|a| a.iter().map(text).collect());
            (text(&m["file"]), at.unwrap_or_default())
        })
        .collect()
}
#[test]
fn a_description_finds_the_place_in_the_code() {
    let project = project("text");
    for (question, file, place) in [
        // In the comment, in the body, by a related word, and in another language.
        (
            "throw away sessions nobody used",
            "src/session.js",
            "sweep:9",
        ),
        ("deliver every waiting letter", "src/mail.py", "flush:3"),
        (
            "retrieve preferences from disk file",
            "src/config.rs",
            "load:2",
        ),
        ("ayar dosyasını oku", "src/config.rs", "load:2"),
        ("satırı ayrıştır", "src/config.rs", "parse_line:5"),
    ] {
        let found = lookup(&project, question);
        assert_eq!(found[0].0, file, "{question}: {found:?}");
        assert_eq!(found[0].1[0], place, "{question}: {found:?}");
    }
    fs::remove_dir_all(project).unwrap();
}
#[test]
fn a_name_or_a_path_in_a_question_comes_first() {
    let project = project("name");
    for (question, file) in [
        (
            "where is parse_line called for old sessions",
            "src/config.rs",
        ),
        ("sessions in mail.py", "src/mail.py"),
        ("Outbox", "src/mail.py"),
        ("sweepsOldSessions", "test/session.test.js"),
    ] {
        let found = lookup(&project, question);
        assert_eq!(found[0].0, file, "{question}: {found:?}");
    }
    fs::remove_dir_all(project).unwrap();
}
#[test]
fn what_is_not_there_is_not_guessed() {
    let project = project("none");
    for question in ["kubernetes pod autoscaling", "noSuchThing", "the of and"] {
        assert!(lookup(&project, question).is_empty(), "{question}");
    }
    fs::remove_dir_all(project).unwrap();
}
