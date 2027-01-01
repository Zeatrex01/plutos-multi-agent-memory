//! Linked cards stay read-only, scoped and revocable, including stale or replaced files.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Area {
    base: PathBuf,
    root: PathBuf,
    card: PathBuf,
}
impl Area {
    fn new(label: &str) -> Self {
        let base = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("plutos-card-{label}-{}", std::process::id()));
        let root = base.join("project");
        let card = base.join("İkinci Beyin").join("sketchpad.md");
        fs::create_dir_all(card.parent().unwrap()).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(&card, BRIEF).unwrap();
        Self { base, root, card }
    }
    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_plutos"));
        cmd.current_dir(&self.root)
            .env("PLUTOS_CACHE", self.base.join("cache"))
            .env(
                "PLUTOS_WORDS",
                concat!(env!("CARGO_MANIFEST_DIR"), "/words/tr.txt"),
            );
        cmd
    }
    fn brain(&self, args: &[&str]) -> Value {
        let out = self.command().arg("brain").args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8_lossy(&out.stdout).contains("İkinci Beyin"));
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn link(&self) -> Value {
        self.brain(&["link", self.card.to_str().unwrap()])
    }
    fn config(&self) -> PathBuf {
        fs::read_dir(self.base.join("cache/lifecycle"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|ext| ext == "brain"))
            .unwrap()
    }
    fn reject(&self, p: &Path) {
        let out = self
            .command()
            .args(["brain", "link"])
            .arg(p)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{p:?}");
    }
    fn hook(&self, dir: &Path, query: &str) -> String {
        let mut child = self
            .command()
            .arg("hook")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let event = json!({"hook_event_name":"UserPromptSubmit","cwd":dir,"prompt":query,"session_id":query});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(event.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    }
}
impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
const BRIEF: &str = "---\nstatus: current\ntitle: hidden\n---\n# Palette\nDecision: Sketchpad brand color stays orange.\n## Stüdyo\nKarar: Sketchpad ana rengi turuncu olarak kalacak.\n";
const QUESTION: &str = "What is the Sketchpad brand color?";
#[test]
fn manual_links_are_scoped_revocable_and_never_store_card_content() {
    let a = Area::new("scope");
    assert_eq!(a.brain(&["status"])["linked"], 0);
    assert!(!a.base.join("cache").exists());
    assert_eq!(a.link()["linked"], 1);
    assert_eq!(a.link()["linked"], 1);
    let result = a.brain(&["search", "orange"]);
    let hit = &result["matches"][0];
    assert_eq!(hit["file"], "sketchpad.md");
    assert_eq!(hit["line"], 6);
    assert_eq!(hit["kind"], "brain");
    assert_eq!(hit["verify"], true);
    assert!(hit["text"].as_str().unwrap().contains("orange"));
    let link = a.config();
    let data = fs::read_to_string(&link).unwrap();
    assert!(!data.contains("orange"));
    assert!(!a.root.join(".plutos").exists());
    let sibling = a.base.join("other");
    fs::create_dir_all(sibling.join(".git")).unwrap();
    assert_eq!(
        a.brain(&["--root", sibling.to_str().unwrap(), "search", "orange"])["matches"],
        json!([])
    );
    fs::write(&a.card, "Changed brand color to amber.").unwrap();
    assert_eq!(a.brain(&["search", "orange"])["matches"], json!([]));
    assert_eq!(a.brain(&["search", "amber"])["matches"][0]["line"], 1);
    assert_eq!(
        fs::read_to_string(&a.card).unwrap(),
        "Changed brand color to amber."
    );
    assert_eq!(a.brain(&["clear"])["linked"], 0);
    assert!(!link.exists());
    assert!(a.card.is_file());
}
#[test]
fn automatic_matches_are_strict_english_and_turkish_and_never_cross_repositories() {
    let a = Area::new("automatic");
    assert!(!a.hook(&a.root, QUESTION).contains("orange"));
    a.link();
    let en = a.hook(&a.root, QUESTION);
    assert!(
        en.contains("orange") && en.contains("sketchpad.md") && !en.contains("İkinci Beyin"),
        "{en}"
    );
    let tr = a.hook(&a.root, "Sketchpad ana rengi neydi?");
    assert!(tr.contains("turuncu"), "{tr}");
    for (task, cue) in [
        ("Fix the Sketchpad brand color on the website", "orange"),
        ("Sketchpad ana rengini güncelle", "turuncu"),
    ] {
        let reply = a.hook(&a.root, task);
        assert!(reply.contains(cue), "{task}: {reply}");
    }
    for prompt in [
        "What is the Sketchpad sound format?",
        "Fix the Alpine brand color on the website",
        "Update the Sketchpad build pipeline",
        "What is the Alpine brand color?",
        "Sketchpad ses kalitesini güncelle",
        "Sketchpad",
        "Which submarine paints do we use?",
    ] {
        let reply = a.hook(&a.root, prompt);
        assert!(!reply.contains("sketchpad.md"), "{prompt}: {reply}");
    }
    let nested = a.root.join("external");
    fs::create_dir_all(nested.join(".git")).unwrap();
    assert!(!a.hook(&nested, QUESTION).contains("sketchpad.md"));
    assert_eq!(a.brain(&["unlink", "sketchpad.md"])["linked"], 0);
    assert!(!a.hook(&a.root, QUESTION).contains("sketchpad.md"));
}
#[test]
fn hide_retired_notes_quotes_proposals_paths_and_credentials() {
    let a = Area::new("redact");
    fs::write(
        &a.card,
        concat!(
            "---\nstatus: current\nhidden: dragon\n---\n",
            "# Test\n",
            "Decision: Sketchpad brand color stays orange.\n",
            "Words: dragon repeated for reference\nProposal: dragon hint\n",
            "Replaces: dragon note\nSystem: dragon message\n",
            "Password: dragon\nEmail: dragon@example.test\nŞifre: dragon\n",
            "Sketchpad avatar: /home/dragon/picture.png\nWindows: C:\\dragon\\work.md\n",
            "<!--\ndragon metadata\n-->\n",
            "    dragon indented code\n",
            "````\n## Nested heading\n```\ndragon literal\n````\n",
            "## [ESKİDİ] Sketchpad\nDragon logo\n### Detail\ndragon guide\n",
            "## [Archived] Old brand\nDragon icon\n"
        ),
    )
    .unwrap();
    a.link();
    assert_eq!(a.brain(&["search", "dragon"])["matches"], json!([]));
    assert_eq!(a.brain(&["search", "orange"])["matches"][0]["line"], 6);
    for text in [
        "---\nstatus: draft\n---\nDragon note",
        "---\nprivate: true\n---\nDragon note",
        "---\nDragon malformed",
    ] {
        fs::write(&a.card, text).unwrap();
        assert_eq!(a.brain(&["search", "dragon"])["matches"], json!([]));
    }
}
#[test]
fn no_implicit_scans_corrupt_configuration_or_unbounded_files() {
    let a = Area::new("access");
    a.reject(a.card.parent().unwrap());
    for (name, data) in [
        ("misc.txt", b"Dragon".to_vec()),
        ("bad.md", vec![0xff]),
        (".private.md", b"Dragon".to_vec()),
        ("big.md", vec![b'x'; 65_537]),
    ] {
        let p = a.card.with_file_name(name);
        fs::write(&p, data).unwrap();
        a.reject(&p);
    }
    for cache in [a.root.join("cache"), PathBuf::from("off")] {
        let out = a
            .command()
            .env("PLUTOS_CACHE", cache)
            .args(["brain", "link"])
            .arg(&a.card)
            .output()
            .unwrap();
        assert!(!out.status.success());
    }
    assert!(!a.root.join("cache").exists());
    a.link();
    let config = a.config();
    fs::write(&config, "{").unwrap();
    assert!(!a.hook(&a.root, QUESTION).contains("orange"));
    assert_eq!(a.brain(&["clear"])["linked"], 0);
    a.link();
    fs::remove_file(&a.card).unwrap();
    assert_eq!(a.brain(&["status"])["cards"][0]["available"], false);
    assert_eq!(a.brain(&["search", "orange"])["unavailable"], 1);
    assert_eq!(a.brain(&["unlink", a.card.to_str().unwrap()])["linked"], 0);
}
#[cfg(unix)]
#[test]
fn replaced_files_and_parent_links_do_not_grant_access() {
    use std::os::unix::fs::symlink;
    let a = Area::new("links");
    let parent = a.card.parent().unwrap();
    let hidden = a.base.join("elsewhere");
    let other = hidden.join("sketchpad.md");
    fs::create_dir(&hidden).unwrap();
    fs::write(&other, "Sketchpad brand color stays purple.").unwrap();
    a.link();
    fs::remove_file(&a.card).unwrap();
    symlink(&other, &a.card).unwrap();
    a.reject(&a.card);
    assert_eq!(a.brain(&["search", "purple"])["matches"], json!([]));
    fs::remove_file(&a.card).unwrap();
    fs::hard_link(&other, &a.card).unwrap();
    a.reject(&a.card);
    assert_eq!(a.brain(&["search", "purple"])["matches"], json!([]));
    fs::remove_file(&a.card).unwrap();
    fs::remove_dir(parent).unwrap();
    symlink(&hidden, parent).unwrap();
    a.reject(&a.card);
    assert_eq!(a.brain(&["search", "purple"])["matches"], json!([]));
    assert_eq!(a.brain(&["unlink", "sketchpad.md"])["linked"], 0);
}

#[test]
fn cli_and_read_only_mcp_prefer_an_active_project_decision() {
    let a = Area::new("clients");
    a.link();
    let read = || {
        let out = a.command().args(["recall", QUESTION]).output().unwrap();
        assert!(out.status.success());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["matches"].clone()
    };
    let mcp = || {
        let mut child = a
            .command()
            .arg("mcp")
            .arg(&a.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let q = json!({"id":1,"jsonrpc":"2.0","method":"tools/call","params":{"name":"plutos_recall","arguments":{"text":QUESTION}}});
        writeln!(child.stdin.take().unwrap(), "{q}").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let response: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(response["result"]["isError"], false);
        serde_json::from_str::<Value>(response["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    };
    for rows in [read(), mcp()] {
        assert_eq!(rows[0]["kind"], "brain");
        assert!(rows.to_string().contains("orange"));
    }
    let out = a
        .command()
        .args(["remember", "Sketchpad brand color stays amber."])
        .output()
        .unwrap();
    assert!(out.status.success());
    for rows in [read(), mcp()] {
        assert_eq!(rows[0]["kind"], "decision");
        assert!(rows.to_string().contains("amber") && !rows.to_string().contains("orange"));
    }
    assert_eq!(fs::read_to_string(&a.card).unwrap(), BRIEF);
}

#[test]
fn card_budget_is_bounded_and_reports_partial_search() {
    let a = Area::new("budget");
    fs::write(
        &a.card,
        "Available markdown note.\n".repeat(128) + "Invisible dragon note.",
    )
    .unwrap();
    a.link();
    let result = a.brain(&["search", "dragon"]);
    assert_eq!(result["partial"], true);
    assert_eq!(result["matches"], json!([]));
    for i in 1..=8 {
        let p = a.card.with_file_name(format!("card{i}.md"));
        fs::write(&p, "Approved project policy.").unwrap();
        if i == 8 {
            a.reject(&p);
        } else {
            let linked = a.brain(&[
                "link",
                p.to_str().unwrap(),
                "--root",
                a.root.to_str().unwrap(),
            ]);
            assert_eq!(linked["linked"], i + 1);
        }
    }
    assert_eq!(a.brain(&["status"])["linked"], 8);
    assert_eq!(
        a.brain(&["search", "project policy"])["matches"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
}

#[test]
fn a_named_title_is_visible_and_declarations_outrank_discussion() {
    let a = Area::new("layout");
    fs::write(
        &a.card,
        concat!(
            "# Sketchpad\n## Brand color\n",
            "- Designers discussed blue.\n",
            "- Marketing considered mauve.\n",
            "- **Decision:** Keep orange.\n",
            "## Archive\nDecision: Sketchpad brand color used to be green.\n",
            "## Özel\nDecision: Sketchpad brand color was gray.\n"
        ),
    )
    .unwrap();
    a.link();
    let answer = a.hook(&a.root, QUESTION);
    assert!(answer.contains("orange"), "{answer}");
    for color in ["blue", "mauve", "green", "gray"] {
        assert!(!answer.contains(color), "{color} in {answer}");
    }
    for color in ["green", "gray"] {
        assert_eq!(a.brain(&["search", color])["matches"], json!([]));
    }
    fs::write(
        &a.card,
        "---\nstatus: archived\n---\nDecision: Sketchpad brand color stays orange.",
    )
    .unwrap();
    let status = a.brain(&["status"]);
    assert_eq!(status["cards"][0]["available"], true);
    assert_eq!(status["cards"][0]["active"], false);
    assert_eq!(a.brain(&["search", "orange"])["matches"], json!([]));
}

#[test]
fn guarded_brain_lookup_and_compound_task_index() {
    let a = Area::new("guard");
    fs::write(&a.card, "# Team\nTask: documentation, readme, açıklaması — notes.md:3 Show measured results first.\n").unwrap();
    a.link();
    let session = a.command().arg("session-start").output().unwrap();
    let data: Value = serde_json::from_slice(&session.stdout).unwrap();
    let scoped = |id: &str, args: &[&str]| {
        a.command()
            .args(["--project-id", id])
            .args(args)
            .output()
            .unwrap()
    };
    let id = data["projectId"].as_str().unwrap();
    for args in [
        &["brain", "status"][..],
        &["brain", "search", "readme"],
        &["brain", "clear"],
    ] {
        let out = scoped("foreign", args);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    for args in [
        &["brain", "search", "readme"][..],
        &["recall", "README açıklaması hangi dilde olmalı?"],
    ] {
        let out = scoped(id, args);
        assert!(
            out.status.success()
                && String::from_utf8_lossy(&out.stdout).contains("Show measured results first"),
            "{out:?}"
        );
    }
}
