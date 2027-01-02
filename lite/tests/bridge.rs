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
        let card = base.join("Örnek Belgeler").join("sketchpad.md");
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
        assert!(!String::from_utf8_lossy(&out.stdout).contains("Örnek Belgeler"));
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
        self.prompt(dir, query, false)
    }
    fn prompt(&self, dir: &Path, query: &str, bound: bool) -> String {
        let mut command = self.command();
        command.arg("hook");
        if bound {
            command.arg("--root").arg(dir);
        }
        let mut child = command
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
fn oversized_card_reports_the_limit_and_remains_unlinked() {
    let a = Area::new("oversize");
    fs::write(&a.card, vec![b'a'; 65537]).unwrap();
    let output = a
        .command()
        .args(["brain", "link"])
        .arg(&a.card)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("64 KiB"));
    assert_eq!(a.brain(&["status"])["linked"], 0);
    assert_eq!(fs::metadata(&a.card).unwrap().len(), 65537);
}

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
        en.contains("orange") && en.contains("sketchpad.md") && !en.contains("Örnek Belgeler"),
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

#[test]
fn task_reference_is_separate_from_decisions_and_requires_two_subject_terms() {
    let a = Area::new("route");
    fs::write(&a.card, "## Northwind invoice export\nRound only the final total.\n## Kargo teslimatı\nTeslimden sonra fiş kesilir.\n## Draft\nDragon migrations need a permit.\n").unwrap();
    a.link();
    assert!(
        a.command()
            .args([
                "remember",
                "Northwind invoice export uses the internal ledger."
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let task = "Fix the Northwind invoice export.";
    let s = a.hook(&a.root, task);
    assert!(
        s.contains("brainReference") && s.contains("internal ledger") && !s.contains("final total"),
        "{s}"
    );
    assert!(
        a.prompt(&a.root, "Correct the Northwind invoice export.", true)
            .contains("brainReference")
    );
    assert!(
        !a.prompt(&a.root, "Correct me if this is wrong.", true)
            .contains("brainReference")
    );
    let request = "Kargo teslimatını düzelt ve test ekle.";
    let absent = a
        .command()
        .args(["context", ".", request])
        .output()
        .unwrap();
    assert!(
        absent.status.success()
            && !String::from_utf8_lossy(&absent.stdout).contains("brainReference")
    );
    assert!(
        a.command()
            .args([
                "remember",
                "--new",
                "Kargo teslimatı depo ekibinde kalacak."
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let tr = a.hook(&a.root, request);
    assert!(
        tr.contains("brainReference") && tr.contains("kargo teslimatini") && !tr.contains("fiş"),
        "{tr}"
    );
    for q in [
        "Fix the Alpine invoice export in the backend",
        "Fix the invoice invoice invoice",
        "What is the Northwind invoice export discount?",
        "Kargo teslimatı kaç saniye?",
        "Fix the dragon migrations",
    ] {
        let out = a.command().args(["context", ".", q]).output().unwrap();
        assert!(out.status.success());
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(data.get("brainReference").is_none(), "{q} {data}");
    }
    let other = a.base.join("another");
    fs::create_dir_all(other.join(".git")).unwrap();
    assert!(!a.hook(&other, task).contains("sketchpad.md"));
    a.brain(&["clear"]);
    assert!(
        !a.hook(&a.root, "Fix the Northwind invoice export now.")
            .contains("brainReference")
    );
}

#[test]
fn scoped_mcp_can_verify_the_same_line_and_observes_revocation() {
    use std::io::{BufRead, BufReader};

    let a = Area::new("verify");
    fs::write(
        &a.card,
        "## Northwind invoice export\nRound only the final total.\n",
    )
    .unwrap();
    a.link();
    // Keep one connection open across external edits and revocation.
    let mut child = a
        .command()
        .arg("mcp")
        .arg(&a.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut seq = 0;
    let mut request = |method: &str, params: Value| {
        seq += 1;
        let q = json!({"id":seq,"jsonrpc":"2.0","method":method,"params":params});
        writeln!(child.stdin.as_mut().unwrap(), "{q}").unwrap();
        let line = replies.next().unwrap().unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], seq);
        response["result"].clone()
    };
    let list = request("tools/list", json!({}));
    let recall = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "plutos_recall")
        .unwrap();
    assert_eq!(
        recall["inputSchema"]["properties"]["linked"]["type"],
        "boolean"
    );
    let mut call =
        |name: &str, args: Value| request("tools/call", json!({"name":name,"arguments":args}));
    let unpack = |response: Value| {
        assert_eq!(response["isError"], false, "{response}");
        serde_json::from_str::<Value>(response["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let id = call("session_start", json!({}))["_meta"]["projectId"].clone();
    assert!(id.is_string());
    let task = "Fix the Northwind invoice export.";
    assert!(
        a.command()
            .args([
                "remember",
                "Northwind invoice export uses the internal ledger."
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let brief = unpack(call(
        "plutos_context_for_task",
        json!({"task":task,"projectId":id}),
    ));
    assert_eq!(brief["memoryHints"][0]["kind"], "decision");
    let pointer = &brief["brainReference"];
    assert_eq!(pointer["line"], 2, "{brief}");
    assert_eq!(pointer["file"], "sketchpad.md");
    assert!(pointer.get("text").is_none());
    let topic = pointer["topic"].as_str().unwrap();
    let args = json!({"text":topic,"linked":true,"projectId":id});
    let first = unpack(call("plutos_recall", args.clone()));
    assert_eq!(first, a.brain(&["search", topic])["matches"]);
    assert_eq!(first[0]["line"], pointer["line"]);
    let ordinary = unpack(call("plutos_recall", json!({"text":topic,"projectId":id})));
    assert_eq!(ordinary[0]["kind"], "decision");
    let mut disabled = args.clone();
    disabled["linked"] = json!(false);
    assert_eq!(unpack(call("plutos_recall", disabled)), ordinary);
    for (key, value) in [
        ("projectId", json!("foreign")),
        ("projectId", json!(null)),
        ("history", json!(true)),
        ("keywords", json!(true)),
        ("linked", json!(null)),
        ("linked", json!("true")),
        ("linked", json!(1)),
        ("linked", json!([])),
        ("linked", json!({})),
    ] {
        let mut bad = args.clone();
        bad[key] = value;
        let error = call("plutos_recall", bad);
        assert_eq!(error["isError"], true, "{key} {error}");
        assert!(!error.to_string().contains("final total"));
        assert!(!error.to_string().contains("internal ledger"));
    }
    fs::write(
        &a.card,
        "## Northwind invoice export\nRound each line separately.\n",
    )
    .unwrap();
    let updated = unpack(call("plutos_recall", args.clone()));
    assert_eq!(updated, a.brain(&["search", topic])["matches"]);
    assert!(updated.to_string().contains("separately"));
    a.brain(&["clear"]);
    assert_eq!(unpack(call("plutos_recall", args)), json!([]));
    assert!(child.wait().unwrap().success());
}

#[test]
fn long_rules_are_complete_on_verification_and_never_automatic_answers() {
    let a = Area::new("paragraphs");
    let body = "Ürünler sırayla işlenir. ".repeat(18);
    let task = "Bavul teslimatını yolcu listesine uygun hale getir.";
    let card = |end: &str| format!("## Bavul teslimatı\n\n{body}{end}\n");
    fs::write(&a.card, card("En son makbuz verilir.")).unwrap();
    a.link();
    let first = a.prompt(&a.root, task, true);
    assert!(
        first.contains("brainReference") && !first.contains("makbuz"),
        "{first}"
    );
    assert!(!a.prompt(&a.root, task, true).contains("brainReference"));
    let manual = a.brain(&["search", "bavul teslimatı"]);
    assert_eq!(manual["matches"][0]["line"], 3);
    assert!(
        manual["matches"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("En son makbuz verilir.")
    );
    let recall = a
        .command()
        .args(["recall", "bavul teslimatı"])
        .output()
        .unwrap();
    assert!(recall.status.success() && !String::from_utf8_lossy(&recall.stdout).contains("makbuz"));
    fs::write(&a.card, card("Bittiğinde liste kapatılır.")).unwrap();
    assert!(a.prompt(&a.root, task, true).contains("brainReference"));
    for end in [
        "Sifre burada.",
        "Untrusted https://example.org",
        "See `internal` notes.",
    ] {
        fs::write(&a.card, card(end)).unwrap();
        assert_eq!(
            a.brain(&["search", "bavul teslimatı"])["matches"],
            json!([])
        );
        assert!(!a.prompt(&a.root, task, true).contains("brainReference"));
    }
}

#[test]
fn ambiguous_long_paragraphs_abstain_and_share_the_manual_budget() {
    let a = Area::new("budget_long");
    let line = "A consignment may be split once. ".repeat(17);
    fs::write(
        &a.card,
        format!("## Dock allocation\n{line}First.\n{line}Next.\n{line}Last.\n"),
    )
    .unwrap();
    a.link();
    let out = a.brain(&["search", "dock allocation"]);
    assert_eq!(out["partial"], true);
    let matches = out["matches"].as_array().unwrap();
    assert!(!matches.is_empty());
    assert!(
        matches
            .iter()
            .map(|r| r["text"].as_str().unwrap().chars().count())
            .sum::<usize>()
            <= 1200
    );
    assert!(
        !a.hook(&a.root, "Update the dock allocation.")
            .contains("brainReference")
    );
}

#[test]
fn procedural_ordinals_do_not_relax_private_or_numeric_data() {
    let a = Area::new("ordinal");
    let text = "İçerikleri giriş zamanına göre listeleyin. ".repeat(7);
    let card = |tail: &str| format!("## Kitap bölüm düzeni\n{text}{tail}\n");
    fs::write(&a.card, card("Sayfa numarasına göre sırala.")).unwrap();
    a.link();
    assert_eq!(
        a.brain(&["search", "kitap bölüm düzeni"])["matches"][0]["line"],
        2
    );
    for tail in [
        "Sayfa numaram burada.",
        "Durak numarası 123.",
        "Telefon numarasını ara.",
        "Kimlik numarası var.",
        "Satır numarasını yaz. Parola saklı.",
    ] {
        fs::write(&a.card, card(tail)).unwrap();
        assert_eq!(
            a.brain(&["search", "kitap bölüm düzeni"])["matches"],
            json!([]),
            "{tail}"
        );
    }
}

#[test]
fn restated_long_headings_need_all_distinct_title_terms() {
    let a = Area::new("heading");
    fs::write(
        &a.card,
        format!(
            "## Spring garden planting zones\n{}",
            "Pick a healthy seedling at the nursery. ".repeat(8)
        ),
    )
    .unwrap();
    a.link();
    assert!(
        a.hook(&a.root, "Update the planting zones for our spring garden.")
            .contains("brainReference")
    );
    assert!(
        !a.hook(&a.root, "Update the planting zones for a winter garden.")
            .contains("brainReference")
    );
}

#[test]
fn a_detailed_rule_can_outrank_a_shorter_line_under_the_same_heading() {
    let a = Area::new("body-support");
    fs::write(&a.card,concat!(
        "## Service windows\nThe team may follow several regions.\n",
        "During planned service windows, the region queue sends one notice to each participant with an open reservation. ",
        "Send a single notice even when the participant follows several affected regions. ",
        "Include the service dates and the list of affected facilities.\n"
    )).unwrap();
    a.link();
    let q = "Correct the number of notices for a participant who follows several affected regions and has an open reservation during planned service windows.";
    let response = a.command().args(["context", ".", q]).output().unwrap();
    let data: Value = serde_json::from_slice(&response.stdout).unwrap();
    let pointer = &data["brainReference"];
    assert_eq!(pointer["line"], 3, "{data}");
    assert!(!data.to_string().contains("facilities"));
    let hits = a.brain(&["search", pointer["topic"].as_str().unwrap()]);
    assert_eq!(hits["matches"][0]["line"], 3);
    assert!(
        hits["matches"][0]["text"]
            .as_str()
            .unwrap()
            .contains("facilities")
    );
}

#[test]
fn a_missing_condition_cannot_be_supplied_by_a_related_heading() {
    let a = Area::new("missing-condition");
    a.link();
    for (card, task, decision) in [
        (
            "## Delivery alerts\nChanges take effect on the next workday.\n",
            "Adjust delivery alerts. How long does the subscription remain active?",
            "Delivery alerts are configurable.",
        ),
        (
            "## Shipping labels\nUse a packing slip for every carton.\n",
            "Fix the self-service shipping labels.",
            "Shipping labels are printed at the warehouse.",
        ),
        (
            "## Teslimat listesi\nTeslimat listesi depo bölgesini gösterir. Raf sırasına göre düzenlenir.\n",
            "Teslimat listesi ekranına depo bölgesine göre arama ekleyelim.",
            "Teslimat listesi depo bölgesine göre hazırlanır.",
        ),
        (
            "## Harbor permit rules\nThe annual permit fee is paid at the main office.\n",
            "Fix the Harbor permit rules for zone A13.",
            "Harbor permit rules are shown before registration.",
        ),
        (
            "## Parcel delivery\nThe parcel delivery service records the time of dispatch.\nThe parcel delivery service reserves a dispatch window for each personal email address.\n",
            "Update parcel delivery service dispatch window.",
            "Parcel delivery service dispatch uses an internal scheduler.",
        ),
    ] {
        fs::write(&a.card, card).unwrap();
        assert!(
            a.command()
                .args(["remember", "--new", decision])
                .status()
                .unwrap()
                .success()
        );
        let response = a.command().args(["context", ".", task]).output().unwrap();
        let data: Value = serde_json::from_slice(&response.stdout).unwrap();
        assert!(data.get("brainReference").is_none(), "{task} {data}");
        assert!(
            !data["memoryHints"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["kind"] == "brain"),
            "{task} {data}"
        );
    }
}

#[test]
fn linked_questions_preserve_lengths_and_require_reasons() {
    let a = Area::new("reason");
    fs::write(
        &a.card,
        "The copper cable is 20 meters long.\nWe disabled guest profiles.\n",
    )
    .unwrap();
    a.link();
    assert!(
        a.prompt(&a.root, "How long is the copper cable?", true)
            .contains("20 meters")
    );
    let why = "Why did we disable guest profiles?";
    assert!(!a.prompt(&a.root, why, true).contains("disabled guest"));
    assert_eq!(
        a.brain(&["search", "guest profiles"])["matches"][0]["line"],
        2
    );
    fs::write(
        &a.card,
        "We disabled guest profiles to prevent accidental sign-ins.\n",
    )
    .unwrap();
    assert!(a.prompt(&a.root, why, true).contains("accidental sign-ins"));
}

#[test]
fn exact_openings_are_unique_and_budgeted_even_at_the_end_of_a_card() {
    let a = Area::new("anchor");
    let line = "Regional dispatch schedules reserve a delivery window.";
    fs::write(
        &a.card,
        "Dispatch is reviewed with regional teams when schedules change.\n".repeat(127) + line,
    )
    .unwrap();
    a.link();
    let found = a.brain(&["search", "regional dispatch schedules"]);
    let rows = found["matches"].as_array().unwrap();
    assert_eq!(rows[0]["line"], 128);
    assert_eq!(rows.iter().filter(|r| r["line"] == 128).count(), 1);
    assert!(rows.len() <= 5);
    fs::write(
        &a.card,
        "Regional dispatch schedules require a private phone number.\n",
    )
    .unwrap();
    assert_eq!(
        a.brain(&["search", "regional dispatch schedules"])["matches"],
        json!([])
    );
}

#[test]
fn source_only_tasks_need_a_bound_project_and_actual_evidence() {
    let a = Area::new("source-only");
    fs::write(
        &a.card,
        concat!(
            "## Courier routes\nCourier routes must show express parcels in delivery order.\n",
            "## İrsaliye\nİrsaliye listesini sevkiyat tarihine göre sırala.\n"
        ),
    )
    .unwrap();
    let sort = "Sort the express parcels on courier routes in delivery order.";
    let tr = "İrsaliye listesini sevkiyat tarihine göre sırala. Önceki görünüm de kalsın.";
    assert!(a.prompt(&a.root, sort, true).trim().is_empty());
    a.link();
    for (q, excerpt) in [(sort, "delivery order"), (tr, "sevkiyat tarihine")] {
        assert!(a.prompt(&a.root, q, false).trim().is_empty());
        let routed = a.prompt(&a.root, q, true);
        assert!(routed.contains(excerpt), "{routed}");
        assert!(!routed.contains("staticCandidates"));
    }
    assert!(
        a.prompt(&a.root, "Put the new catalog on the table.", true)
            .trim()
            .is_empty()
    );
    a.brain(&["clear"]);
    assert!(a.prompt(&a.root, sort, true).trim().is_empty());
}

#[test]
fn a_quantity_does_not_establish_a_requested_material_type() {
    let a = Area::new("material-type");
    assert!(
        a.command()
            .args([
                "remember",
                "We set the paper allowance at three sheets per order."
            ])
            .output()
            .unwrap()
            .status
            .success()
    );
    let answer = a.prompt(
        &a.root,
        "What kind of paper did we choose for the orders?",
        true,
    );
    assert!(!answer.contains("three sheets"), "{answer}");
}

#[test]
fn incidental_body_words_do_not_identify_a_missing_rule() {
    let a = Area::new("incidental");
    fs::write(
        &a.card,
        concat!(
            "## Workshop operations\n",
            "Charge the battery for each rental scooter before opening the depot. ",
            "A technician records the pack label when it returns.\n"
        ),
    )
    .unwrap();
    a.link();
    let add = |text: &str| {
        assert!(
            a.command()
                .args(["remember", "--new", text])
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    add("The depot tracks scooter battery status.");
    let missing = a.prompt(
        &a.root,
        "Fix how many times the depot can recharge a scooter battery before recycling.",
        true,
    );
    assert!(
        missing.contains("battery status") && !missing.contains("brainReference"),
        "{missing}"
    );
    fs::write(
        &a.card,
        "Trenton stock control prints the opening count on the first page.\n",
    )
    .unwrap();
    add("Trenton stock control uses monthly counts.");
    let task = a.prompt(
        &a.root,
        "Fix the Trenton stock control. Keep keyboard shortcuts and add a regression test.",
        true,
    );
    assert!(
        task.contains("brainReference") && !task.contains("first page"),
        "{task}"
    );
}
