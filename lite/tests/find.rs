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

#[test]
fn recover_a_single_identifier_without_replacing_exact_names() {
    let root = project("alternate");
    for q in ["parseLine", "pasre_line", "parse_line"] {
        assert_eq!(lookup(&root, q)[0].0, "src/config.rs");
    }
    fs::write(root.join("other.rs"), "fn parseLine() {}\n").unwrap();
    assert_eq!(lookup(&root, "parseLine")[0].0, "other.rs");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn call_sites_skip_definitions_comments_and_imports() {
    let root = project("sites");
    for (f, text) in [
        (
            "app.js",
            "import { heal } from './hp';\n// heal()\nconst example = 'heal()';\nfunction heal() { heal(1); }\nplayer.heal (2);\nreheal();\n",
        ),
        ("hp.py", "def heal(x):\n    return x\n# heal()\nheal(3)\n"),
        (
            "hp.rs",
            "fn heal() {}\n/* heal() */\nfn run() { heal(); }\npub fn\nheal(x: u64) {}\n",
        ),
        (
            "test.ts",
            "interface Unit { heal(): void; }\nclass Mage { heal() {} }\nunit.heal\n(5);\n",
        ),
    ] {
        fs::write(root.join(f), text).unwrap()
    }
    let get = |q: &str| {
        let run = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .args(["lookup", root.to_str().unwrap(), q])
            .env("PLUTOS_CACHE", "off")
            .output()
            .unwrap();
        assert!(run.status.success());
        serde_json::from_slice::<Value>(&run.stdout).unwrap()
    };
    fs::write(
        root.join("keywords.js"),
        "const cb = function () {};\ndeprecate.function(cb);\n",
    )
    .unwrap();
    let sites = get("calls:function");
    assert_eq!(
        sites["matches"],
        serde_json::json!([{"file":"keywords.js","line":2}])
    );
    let v = get("calls:heal");
    assert_eq!(v["partial"], false);
    let lines: Vec<_> = v["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["file"].as_str().unwrap(), m["line"].as_u64().unwrap()))
        .collect();
    assert_eq!(
        lines,
        [
            ("app.js", 4),
            ("app.js", 5),
            ("hp.py", 4),
            ("hp.rs", 3),
            ("test.ts", 3)
        ]
    );
    assert!(get("calls:Heal")["matches"].as_array().unwrap().is_empty());
    fs::write(root.join("many.py"), "heal()\n".repeat(40)).unwrap();
    assert_eq!(get("calls:heal")["partial"], true);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn digits_alone_cannot_identify_a_symbol() {
    let root = project("digits");
    fs::write(
        root.join("level.rs"),
        "fn respawn2() { let count = 2; }\nfn parse_base64() { let x = http2(); }\n",
    )
    .unwrap();
    for name in ["base64", "http2"] {
        assert_eq!(lookup(&root, name)[0].0, "level.rs");
    }
    assert!(lookup(&root, "ghost2").is_empty());
    assert!(lookup(&root, "respawn3").is_empty());
    assert_eq!(lookup(&root, "respawn2")[0].0, "level.rs");
    fs::remove_dir_all(root).unwrap();
}
