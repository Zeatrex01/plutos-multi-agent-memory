use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn plutos(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plutos"))
        .env("PLUTOS_LITE_CACHE", "off")
        // These notes are Turkish: their related words come from the Turkish word file.
        .env(
            "PLUTOS_WORDS",
            concat!(env!("CARGO_MANIFEST_DIR"), "/words/tr.txt"),
        )
        .args(args)
        .output()
        .unwrap()
}
fn notes(path: &Path, query: &str) -> Value {
    let out = plutos(&["notes", path.to_str().unwrap(), query]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn titles(found: &Value) -> Vec<&str> {
    let matches = found["matches"].as_array().unwrap();
    matches
        .iter()
        .map(|m| m["title"].as_str().unwrap())
        .collect()
}

const DECISIONS: &str = "---\ntitle: hidden frontmatter\n---\n# Room\n\n\
## Shop · Basket size\nDecision: a basket holds twelve items.\n\n\
## [ESKİDİ] Shop · Old basket size\nDecision: a basket holds five items.\n\
### Reason\nThe basket was small.\n\n\
## Mağaza · Ödeme yöntemi\nKarar: Ödemeler yalnızca kartla alınacak.\n\n\
## Build notes\n```sh\n## not a heading\nmake lantern\n```\n### Cache\nKeep the lantern cache local.\n\n\
## Menü · Açılış sırası\nKarar: Önce logo, sonra ana menü gösterilecek.\n";

#[test]
fn notes_are_split_by_heading_and_retired_ones_stay_hidden() {
    let dir = folder("plutos-notes-split");
    let file = dir.join("decisions.md");
    fs::write(&file, DECISIONS).unwrap();

    let found = notes(&file, "basket size");
    assert_eq!(titles(&found), ["Shop · Basket size"]);
    assert_eq!(found["hidden"], 1);
    assert_eq!(found["matches"][0]["line"], 6);
    assert_eq!(found["matches"][0]["file"], "decisions.md");
    assert!(titles(&notes(&file, "frontmatter")).is_empty());

    let found = notes(&file, "lantern");
    let mut names = titles(&found);
    names.sort();
    assert_eq!(names, ["Build notes", "Build notes > Cache"]);
    assert!(found.to_string().contains("## not a heading"));
    assert_eq!(fs::read_to_string(&file).unwrap(), DECISIONS);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_accepts_endings_plain_letters_and_related_words() {
    let dir = folder("plutos-notes-words");
    let file = dir.join("decisions.md");
    fs::write(&file, DECISIONS).unwrap();
    for query in [
        "ödemeyi",
        "ODEME",
        "payment",
        "fiyat nasıl",
        "mağazada ödeme",
    ] {
        let found = notes(&file, query);
        assert_eq!(
            titles(&found).first(),
            Some(&"Mağaza · Ödeme yöntemi"),
            "{query}"
        );
    }
    assert_eq!(
        titles(&notes(&file, "acilis sirasi")),
        ["Menü · Açılış sırası"]
    );
    // One shared word out of several is not an answer.
    assert!(titles(&notes(&file, "submarine periscope voltage local")).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn folders_skip_archives_and_hidden_files() {
    let dir = folder("plutos-notes-folder");
    for name in ["rooms/one", "archive", ".private"] {
        fs::create_dir_all(dir.join(name)).unwrap();
        fs::write(dir.join(name).join("a.md"), "## Harbor\nUse the harbor.\n").unwrap();
    }
    fs::write(dir.join("rooms/b.txt"), "## Harbor\nNot Markdown.\n").unwrap();
    let found = notes(&dir, "harbor");
    assert_eq!(found["files"], 1);
    assert_eq!(found["matches"][0]["file"], "rooms/one/a.md");
    assert_eq!(found["partial"], false);

    let long = format!("## Long\nharbor {}\n", "ş".repeat(3000));
    fs::write(dir.join("long.md"), long).unwrap();
    let found = notes(&dir.join("long.md"), "harbor");
    assert_eq!(found["matches"][0]["truncated"], true);

    let path = dir.to_str().unwrap();
    assert!(!plutos(&["notes", path, "the"]).status.success());
    assert!(!plutos(&["notes", path]).status.success());
    assert!(!plutos(&["notes", "/", "harbor"]).status.success());
    fs::write(dir.join("bad.md"), [0xff, 0xfe, 0x00]).unwrap();
    let bad = dir.join("bad.md");
    assert!(
        !plutos(&["notes", bad.to_str().unwrap(), "harbor"])
            .status
            .success()
    );
    assert_eq!(notes(&dir, "harbor")["partial"], true);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn recall_uses_the_same_matching() {
    let dir = folder("plutos-recall-words");
    let root = dir.to_str().unwrap();
    for text in [
        "Ödemeler kartla alınacak",
        "Keep the texture atlas small",
        "Logo önce gösterilecek",
    ] {
        assert!(plutos(&["remember", "--root", root, text]).status.success());
    }
    let recall = |query: &str| -> Vec<String> {
        let out = plutos(&["recall", "--root", root, query]);
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        let matches = data["matches"].as_array().unwrap();
        matches
            .iter()
            .map(|m| m["text"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(recall("payment"), ["Ödemeler kartla alınacak"]);
    assert_eq!(recall("atlases"), ["Keep the texture atlas small"]);
    assert!(recall("submarine periscope voltage small").is_empty());
    assert!(recall("ne nasıl").is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn copies_of_a_note_are_shown_once_from_the_nearest_file() {
    let dir = folder("plutos-notes-copies");
    fs::create_dir_all(dir.join("room/backup")).unwrap();
    let old = "## Harbor\nUse the harbor.\n";
    // More files than one read batch, so the order across batches is covered too.
    for i in 0..40 {
        fs::write(dir.join(format!("room/backup/{i:02}.md")), old).unwrap();
    }
    let new = format!("{old}\n## Harbor lights\nThe harbor lights stay on.\n");
    fs::write(dir.join("room/today.md"), new).unwrap();
    let found = notes(&dir, "harbor");
    assert_eq!(found["files"], 41);
    assert_eq!(found["copies"], 40);
    let mut names = titles(&found);
    names.sort();
    assert_eq!(names, ["Harbor", "Harbor lights"]);
    for hit in found["matches"].as_array().unwrap() {
        assert_eq!(hit["file"], "room/today.md");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unique_transposition_only_on_a_manual_miss() {
    let dir = folder("plutos-typo");
    let file = dir.join("work.md");
    fs::write(
        &file,
        "# Plan\nGörseller hazırlanacak.\n# [ESKİDİ] Past\nkilitler\n# Other\nabdcefg abcedfg\n",
    )
    .unwrap();
    let hit = notes(&file, "gösreller");
    assert_eq!(hit["suggestion"], "gorseller");
    assert!(titles(&hit).is_empty());
    assert_eq!(titles(&notes(&file, "görseller")), ["Plan"]);
    for word in [
        "görseller",
        "kilt iler",
        "kilt iler2",
        "kiltiler",
        "abcdefg",
        "gösreller plan",
        "gösreller1",
    ] {
        assert!(notes(&file, word).get("suggestion").is_none());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_ambiguous_correction_beyond_the_display_limit_is_rejected() {
    let dir = folder("plutos-swap-limit");
    let file = dir.join("work.md");
    let mut text: String = (0..8)
        .map(|i| format!("# Row {i}\nabdcefg duplicate {i} abdcefg\n"))
        .collect();
    fs::write(&file, &text).unwrap();
    assert_eq!(notes(&file, "abcdefg")["suggestion"], "abdcefg");
    text.push_str("# Conflict\nabcedfg\n");
    fs::write(&file, text).unwrap();
    assert!(notes(&file, "abcdefg").get("suggestion").is_none());
    fs::remove_dir_all(dir).unwrap();
}
