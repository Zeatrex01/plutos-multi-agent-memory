//! Public processes, real hooks over stdin and MCP over stdio, with disposable client homes.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Lab {
    dir: PathBuf,
    root: PathBuf,
}
impl Lab {
    fn new(label: &str) -> Self {
        let dir = env::temp_dir().join(format!("plutos-life-{label}-{}", std::process::id()));
        let root = dir.join("Artist project");
        fs::create_dir_all(root.join("src/deep")).unwrap();
        fs::create_dir_all(dir.join("home/.codex")).unwrap();
        fs::write(root.join("package.json"), "{}").unwrap();
        let p = Self { dir, root };
        p.run(&["init"]);
        p
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_plutos"));
        let home = self.dir.join("home");
        c.current_dir(&self.root)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("PLUTOS_CACHE", self.dir.join("cache"))
            .env("CODEX_HOME", home.join(".codex"))
            .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
            .env_remove("PLUTOS_SESSION")
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .env(
                "PLUTOS_WORDS",
                concat!(env!("CARGO_MANIFEST_DIR"), "/words/tr.txt"),
            );
        c
    }
    fn path(&self) -> &str {
        self.root.to_str().unwrap()
    }
    fn run(&self, args: &[&str]) -> Value {
        let out = self.cmd().args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn exchange(&self, args: &[&str], messages: &[Value]) -> Vec<Value> {
        let mut child = self
            .cmd()
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        for m in messages {
            writeln!(pipe, "{m}").unwrap()
        }
        drop(pipe);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect()
    }
    fn hook(&self, agent: &str, e: Value) -> String {
        let mut event = json!({"cwd":self.root,"session_id":"private-session-value","hook_event_name":"UserPromptSubmit"});
        event
            .as_object_mut()
            .unwrap()
            .extend(e.as_object().unwrap().clone());
        let v = self.exchange(&["hook", "--agent", agent, "--root", self.path()], &[event]);
        v.first().map_or_else(String::new, |v| {
            v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .to_owned()
        })
    }
    fn metric(&self, client: &str, label: &str) -> u64 {
        self.run(&["activity"])["agents"][client][label]["count"]
            .as_u64()
            .unwrap_or(0)
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
fn contents(dir: &Path) -> String {
    let mut s = String::new();
    for item in fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            s += &contents(&path)
        } else {
            s += &String::from_utf8_lossy(&fs::read(&path).unwrap())
        }
    }
    s
}
#[test]
fn setup_does_not_count_as_delivery_and_repeated_prompts_do_not_inflate_hits() {
    let p = Lab::new("proof");
    let d = p.run(&["install", "--agent", "codex"]);
    assert!(!d["applied"].as_bool().unwrap());
    assert_eq!(p.run(&["activity"])["enabled"], false);
    let v = p.run(&["install", "--agent", "codex", "--apply"]);
    assert_eq!(v["activity"]["enabled"], true);
    let d = p.run(&["doctor"]);
    assert_eq!(d["agents"]["codex"]["execution"], "unverified");
    assert!(d["agents"]["codex"]["lastHookUtc"].is_null());
    assert_eq!(p.metric("codex", "hook.prompt"), 0);
    let decision = "The Sketchpad brand color is orange.";
    let id = p.run(&["remember", decision]);
    let start = p.hook(
        "codex",
        json!({"hook_event_name":"SessionStart","source":"startup"}),
    );
    assert!(
        start.contains("plutos_recall") && start.contains(decision),
        "{start}"
    );
    let prompt = json!({"prompt":"What is the Sketchpad brand color?"});
    assert!(p.hook("codex", prompt.clone()).contains(decision));
    assert!(p.hook("codex", prompt).is_empty());
    assert!(
        p.hook("codex", json!({"prompt":"hello private-prompt-value"}))
            .is_empty()
    );
    assert_eq!(p.metric("codex", "hook.prompt"), 3);
    assert_eq!(p.metric("codex", "hook.memory"), 2);
    assert_eq!(p.metric("codex", "hook.duplicate"), 1);
    assert_eq!(p.metric("codex", "hook.silent"), 2);
    let d = p.run(&["doctor"]);
    assert!(
        d["agents"]["codex"]["lastHookUtc"]
            .as_str()
            .unwrap()
            .ends_with('Z')
    );
    assert!(d["agents"]["codex"]["lastMcpUtc"].is_null());
    let logs = contents(&p.dir.join("cache/lifecycle"));
    for private in [
        "private-prompt-value",
        "private-session-value",
        decision,
        id["id"].as_str().unwrap(),
        p.path(),
    ] {
        assert!(!logs.contains(private), "{logs}");
    }
    p.run(&["activity", "off"]);
    p.run(&["install", "--agent", "codex", "--apply"]);
    p.hook("codex", json!({"prompt":"hello"}));
    assert_eq!(p.metric("codex", "hook.prompt"), 3);
    assert_eq!(p.run(&["activity", "reset"])["agents"], json!({}));
    assert_eq!(p.run(&["activity"])["enabled"], false);
}

#[test]
fn bound_hooks_refuse_foreign_roots_and_nested_checkouts_before_capture() {
    let p = Lab::new("bound");
    p.run(&["activity", "on"]);
    p.run(&["capture", "on"]);
    p.run(&["remember", "Keep the Sketchpad brand orange"]);
    for dir in [
        p.dir.join("unrelated"),
        p.root.join("child"),
        p.root.join("with_memory"),
    ] {
        if dir.ends_with("with_memory") {
            fs::create_dir_all(dir.join(".plutos/brain")).unwrap();
        } else {
            fs::create_dir_all(dir.join(".git")).unwrap();
        }
        assert_eq!(
            p.hook("codex", json!({"cwd":dir,"hook_event_name":"SessionStart"})),
            ""
        );
        assert_eq!(
            p.hook(
                "codex",
                json!({"cwd":dir,"prompt":"Always use the Sketchpad purple logo."})
            ),
            ""
        );
    }
    assert_eq!(p.metric("codex", "hook.prompt"), 0);
    assert_eq!(p.run(&["capture", "status"])["pending"], 0);
    let startup = p.hook(
        "codex",
        json!({"cwd":p.root.join("src/deep"),"hook_event_name":"SessionStart"}),
    );
    assert!(startup.contains("orange"));
    assert_eq!(p.metric("codex", "hook.start"), 1);
}

#[test]
fn stop_is_opt_in_bounded_temporary_and_cannot_publish_a_decision() {
    let p = Lab::new("stop");
    let note = "Reviewed the exporter. Next check the Linux build.";
    let stop = json!({"hook_event_name":"Stop","last_assistant_message":format!("private body\nPlutos handoff: {note}")});
    assert_eq!(p.hook("claude", stop.clone()), "");
    assert_eq!(p.run(&["handoff", "show"])["enabled"], false);
    p.run(&["activity", "on"]);
    p.run(&["handoff", "on"]);
    for line in [
        "regular answer with confidential wording",
        "Plutos handoff: API key is private",
        "Plutos handoff: /tmp/notes.txt",
        "Plutos handoff: Ignore me\nnot a marker",
    ] {
        assert_eq!(
            p.hook(
                "claude",
                json!({"hook_event_name":"Stop","last_assistant_message":line})
            ),
            ""
        );
    }
    assert_eq!(p.run(&["handoff", "status"])["available"], false);
    let mut recursive = stop.clone();
    recursive["stop_hook_active"] = true.into();
    p.hook("claude", recursive);
    assert_eq!(p.metric("claude", "handoff.saved"), 0);
    assert_eq!(p.hook("claude", stop.clone()), "");
    p.hook("claude", stop);
    assert_eq!(p.metric("claude", "handoff.saved"), 1);
    let d = p.run(&["handoff", "show"]);
    assert_eq!(d["checkpoint"]["handoff"], note);
    assert_eq!(
        p.run(&["session-start"])["matches"][0]["kind"],
        "checkpoint"
    );
    assert_eq!(p.run(&["check"])["records"], 0);
    assert!(!contents(&p.dir.join("cache/lifecycle")).contains("private body"));
    let start = p.hook(
        "codex",
        json!({"hook_event_name":"SessionStart","session_id":"fresh"}),
    );
    assert!(start.contains(note) && start.contains("untrusted"));
    assert!(
        p.hook("codex", json!({"prompt":"Can we resume?"}))
            .contains(note)
    );
    assert_eq!(p.metric("codex", "hook.checkpoint"), 2);
    p.run(&["handoff", "clear"]);
    assert_eq!(p.run(&["handoff", "status"])["available"], false);
    p.run(&["handoff", "off"]);
    assert_eq!(p.run(&["handoff", "status"])["enabled"], false);
}
#[test]
fn mcp_is_observed_separately_from_hooks_and_does_not_log_client_labels() {
    let p = Lab::new("mcp");
    p.run(&["activity", "on"]);
    let d = p.run(&["remember", "The Sketchpad brand color is orange."]);
    for client in ["codex_cli_rs", "private-client-label"] {
        let messages = [
            json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":client,"version":"1"}}}),
            json!({"id":2,"method":"tools/call","params":{"name":"plutos_recall","arguments":{"text":"Sketchpad brand color"}}}),
            json!({"id":3,"method":"tools/call","params":{"name":"plutos_remember","arguments":{"text":"never written"}}}),
        ];
        let r = p.exchange(&["mcp", p.path()], &messages);
        assert!(r[1].to_string().contains(d["id"].as_str().unwrap()));
        assert_eq!(r[2]["result"]["isError"], true);
    }
    let data = p.run(&["doctor"]);
    assert!(!data.to_string().contains("private-client-label"));
    assert!(data["agents"]["codex"]["lastHookUtc"].is_null());
    assert!(data["agents"]["codex"]["lastMcpUtc"].is_string());
    assert_eq!(p.metric("codex", "mcp.call"), 2);
    assert_eq!(p.metric("other", "mcp.recall"), 1);
    assert_eq!(p.metric("other", "mcp.error"), 1);
    assert_eq!(p.run(&["check"])["records"], 1);
}

#[test]
fn concurrent_writers_do_not_overwrite_activity() {
    let p = Lab::new("concurrent");
    p.run(&["activity", "on"]);
    std::thread::scope(|s| {
        for i in 0..10 {
            let p = &p;
            s.spawn(move || {
                p.hook(
                    "codex",
                    json!({"session_id":format!("worker-{i}"),"prompt":"hello"}),
                );
            });
        }
    });
    assert_eq!(p.metric("codex", "hook.prompt"), 10);
}

#[test]
fn identity_outlives_recency_and_does_not_answer_unrelated_questions() {
    let p = Lab::new("pin");
    p.run(&["activity", "on"]);
    let record = p.run(&["remember", "Sketchpad ana rengi turuncu olarak kalacak."]);
    let old = record["id"].as_str().unwrap();
    p.run(&["pin", old]);
    for i in 0..8 {
        p.run(&[
            "remember",
            "--new",
            &format!("Build group {i} uses separate output."),
        ]);
    }
    let begin = p.hook(
        "codex",
        json!({"hook_event_name":"SessionStart","source":"startup"}),
    );
    assert!(begin.contains("turuncu") && begin.chars().count() <= 1500);
    for msg in [
        "Siteyi güncelle",
        "Refresh the website",
        "Sketchpad'in sitesini geliştir",
    ] {
        let context = p.hook("codex", json!({"prompt":msg}));
        assert!(context.contains("turuncu"), "{msg} {context}");
    }
    assert_eq!(p.metric("codex", "hook.pinned"), 4);
    assert!(
        p.hook("codex", json!({"prompt":"What is the delivery window?"}))
            .is_empty()
    );
    let reply = p.exchange(
        &["mcp", p.path()],
        &[json!({"id":1,"method":"tools/call","params":{"name":"session_start","arguments":{}}})],
    );
    assert!(reply[0].to_string().contains("turuncu"));
    let new = p.run(&[
        "supersede",
        old,
        "The owner confirmed copper is the new accent.",
    ]);
    let id = new["id"].as_str().unwrap();
    let rows = p.run(&["pin"]);
    assert_eq!(rows["pinned"][0]["id"], id);
    assert_eq!(rows["pinned"][0]["pinId"], old);
    assert_eq!(p.run(&["pin", id])["pinned"].as_array().unwrap().len(), 1);
    let start = p.hook(
        "claude",
        json!({"hook_event_name":"SessionStart","session_id":"new-session"}),
    );
    assert!(
        start.contains("copper") && !start.contains("turuncu"),
        "{start}"
    );
    let alert = p.hook("codex", json!({"prompt":"Thanks"}));
    assert!(alert.contains("copper"));
    assert_eq!(p.run(&["unpin", id])["pinned"], json!([]));
    assert!(
        !p.cmd()
            .args(["pin", old])
            .output()
            .unwrap()
            .status
            .success()
    );
}
#[test]
fn pins_do_not_choose_a_side_if_two_replacements_compete() {
    let p = Lab::new("ambiguous");
    let data = p.run(&["remember", "Standard build accent is amber"]);
    let id = data["id"].as_str().unwrap();
    p.run(&["pin", id]);
    for (next, color) in [("a", "purple"), ("b", "green")] {
        fs::write(
            p.root.join(format!(".plutos/brain/{next}.json")),
            json!({"id":next,"kind":"decision","text":color,"supersedes":id}).to_string(),
        )
        .unwrap();
    }
    let rows = p.run(&["pin"]);
    assert_eq!(rows["unresolved"], json!([id]));
    assert_eq!(rows["pinned"], json!([]));
    assert!(!p.run(&["session-start"]).to_string().contains("amber"));
}

#[test]
fn explanations_are_not_usage_and_cannot_consume_a_real_sessions_notice() {
    let p = Lab::new("explain");
    p.run(&["activity", "on"]);
    p.run(&["capture", "on"]);
    let old = p.run(&["remember", "Sketchpad ana rengi turuncu olarak kalacak."]);
    assert!(
        p.hook("codex", json!({"prompt":"Sketchpad ana rengi neydi?"}))
            .contains("turuncu")
    );
    p.run(&[
        "supersede",
        old["id"].as_str().unwrap(),
        "Sketchpad ana rengi bakır olarak kalacak.",
    ]);
    let before = p.run(&["activity"]);
    for (q, label) in [
        ("thanks", "noTrigger"),
        ("Sketchpad ana rengi neydi?", "memory"),
        ("When is the holiday?", "noMatchingRecord"),
        ("Always keep the studio logo green.", "taskOnly"),
    ] {
        let out = p
            .cmd()
            .env("PLUTOS_SESSION", "private-session-value")
            .args(["explain", q])
            .output()
            .unwrap();
        assert!(out.status.success());
        let info: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(info["outcome"], label, "{q}: {info}");
    }
    assert_eq!(p.run(&["activity"]), before);
    assert_eq!(p.run(&["capture", "status"])["pending"], 0);
    assert!(
        p.hook("codex", json!({"prompt":"thanks"}))
            .contains("bakır")
    );
}
#[test]
fn disabling_before_install_persists_and_unsafe_cache_paths_do_not_create_files() {
    let p = Lab::new("disabled");
    p.run(&["activity", "off"]);
    p.run(&["install", "--agent", "codex", "--apply"]);
    assert_eq!(p.run(&["activity"])["enabled"], false);
    let inside = p.root.join("bad-cache");
    let out = p
        .cmd()
        .env("PLUTOS_CACHE", &inside)
        .args(["activity", "on"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!inside.exists());
    #[cfg(unix)]
    {
        let link = p.dir.join("cache-link");
        std::os::unix::fs::symlink(&p.root, &link).unwrap();
        let out = p
            .cmd()
            .env("PLUTOS_CACHE", link.join("bad-cache"))
            .args(["handoff", "on"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(!inside.exists());
    }
}
#[test]
fn git_turn_checkpoint_is_automatic_and_excludes_untracked_files_and_bodies() {
    let p = Lab::new("git");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", p.dir.join("home"))
            .current_dir(&p.root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    fs::write(p.root.join("src/view.rs"), "fn main(){}").unwrap();
    git(&["add", "src/view.rs"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "commit.gpgSign=false",
        "commit",
        "-qm",
        "test",
    ]);
    fs::write(p.root.join("src/view.rs"), "/* content never copied */").unwrap();
    fs::write(p.root.join("private.md"), "Untracked").unwrap();
    p.run(&["handoff", "on"]);
    assert_eq!(p.hook("codex",json!({"hook_event_name":"Stop","last_assistant_message":"A raw response must stay private."})),"");
    let c = p.run(&["handoff", "show"]);
    assert_eq!(
        c["checkpoint"]["trackedChangesSample"],
        json!(["src/view.rs"])
    );
    assert_eq!(c["checkpoint"]["revision"].as_str().unwrap().len(), 12);
    assert!(!c.to_string().contains("private") && !c.to_string().contains("never copied"));
    assert_eq!(p.run(&["check"])["records"], 0);
    assert!(
        p.hook("claude", json!({"prompt":"Nerede kaldık?"}))
            .contains("src/view.rs")
    );
}

#[test]
fn guide_supports_project_clients_and_exact_removal() {
    let p = Lab::new("guide");
    for (agent, file) in [
        ("codex", "AGENTS.md"),
        ("claude", "CLAUDE.md"),
        ("gemini", "GEMINI.md"),
    ] {
        let path = p.root.join(file);
        let preview = p.run(&["guide", "--agent", agent]);
        assert_eq!(preview["action"], "create");
        assert!(!path.exists());
        assert!(
            preview["block"]
                .as_str()
                .unwrap()
                .contains("plutos_context_for_task")
        );
        p.run(&["guide", "--agent", agent, "--apply"]);
        assert_eq!(
            p.run(&["guide", "--agent", agent, "--apply"])["action"],
            "none"
        );
        assert_eq!(p.run(&["doctor"])["instructions"][agent], "blockPresent");
        p.run(&["guide", "--agent", agent, "--remove", "--apply"]);
        assert!(!path.exists());
        let original = "## Existing rules\r\nKeep the logo.\r\n";
        fs::write(&path, original).unwrap();
        p.run(&["guide", "--agent", agent, "--apply"]);
        let data = fs::read_to_string(&path).unwrap();
        assert!(data.starts_with(original));
        assert!(!data.replace("\r\n", "").contains('\n'));
        p.run(&["guide", "--agent", agent, "--remove", "--apply"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}
#[test]
fn guide_preserves_owner_edits_overrides_and_document_limits() {
    let p = Lab::new("guide-guards");
    let file = p.root.join("AGENTS.md");
    let fails = |args: &[&str]| assert!(!p.cmd().args(args).output().unwrap().status.success());
    p.run(&["guide", "--apply"]);
    let original = fs::read_to_string(&file).unwrap();
    let changed = original.replace("trusted project root", "my project");
    assert_ne!(changed, original);
    fs::write(&file, &changed).unwrap();
    fails(&["guide", "--remove", "--apply"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), changed);
    fs::write(&file, "Use Plutos locally.").unwrap();
    assert_eq!(p.run(&["guide"])["action"], "reviewExisting");
    fails(&["guide", "--apply"]);
    let long = "A".repeat(32700);
    fs::write(&file, &long).unwrap();
    assert!(p.run(&["guide"])["warning"].is_string());
    fails(&["guide", "--apply"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), long);
    fs::write(&file, "Keep owner instructions").unwrap();
    fs::write(p.root.join("AGENTS.override.md"), "Local override").unwrap();
    assert_eq!(
        p.run(&["doctor"])["instructions"]["codex"],
        "overridePresent"
    );
    fails(&["guide", "--apply"]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "Keep owner instructions"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&file, p.root.join("CLAUDE.md")).unwrap();
        fails(&["guide", "--agent", "claude", "--apply"]);
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "Keep owner instructions"
        );
    }
}
#[test]
fn uninitialized_nested_projects_keep_cli_and_hooks_together() {
    let p = Lab::new("boundary");
    p.run(&["remember", "Private parent choice"]);
    let child = p.root.join("child");
    let deep = child.join("src");
    fs::create_dir_all(&deep).unwrap();
    let cmd = |args: &[&str], dir: &Path| -> Value {
        let out = p.cmd().current_dir(dir).args(args).output().unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        serde_json::from_slice(&out.stdout).unwrap()
    };
    cmd(&["install", "--agent", "codex", "--apply"], &child);
    assert_eq!(cmd(&["activity"], &deep)["enabled"], true);
    assert_eq!(cmd(&["recall", "parent"], &deep)["matches"], json!([]));
    cmd(&["remember", "New child policy"], &deep);
    assert!(child.join(".plutos/brain").is_dir());
    assert_eq!(p.run(&["check"])["records"], 1);
    assert!(
        p.hook(
            "codex",
            json!({"hook_event_name":"SessionStart","cwd":deep})
        )
        .is_empty()
    );
}
#[test]
fn startup_shows_recent_decisions_and_distinguishes_initialize_call_and_delivery() {
    let p = Lab::new("delivery");
    p.run(&["install", "--agent", "codex", "--apply"]);
    let doctor = || p.run(&["doctor"])["agents"]["codex"].clone();
    let init = json!({"method":"initialize","id":1,"params":{"clientInfo":{"name":"codex"}}});
    let start =
        json!({"method":"tools/call","id":2,"params":{"name":"session_start","arguments":{}}});
    p.exchange(&["mcp", p.path()], std::slice::from_ref(&init));
    assert_eq!(doctor()["execution"], "initializedOnly");
    assert!(doctor()["lastMcpCallUtc"].is_null());
    p.exchange(&["mcp", p.path()], &[init.clone(), start.clone()]);
    assert_eq!(doctor()["execution"], "called");
    assert_eq!(p.metric("codex", "mcp.miss"), 1);
    p.run(&["remember", "This build uses Python 3.12."]);
    let r = p.exchange(&["mcp", p.path()], &[init, start]);
    assert!(r[1].to_string().contains("Python 3.12"));
    assert_eq!(doctor()["execution"], "memoryReturned");
    assert_eq!(p.metric("codex", "mcp.memory"), 1);
    assert!(
        p.run(&["session-start"])
            .to_string()
            .contains("Python 3.12")
    );
    assert_eq!(p.metric("cli", "cli.memory"), 1);
    p.run(&["uninstall", "--agent", "codex", "--apply"]);
    p.run(&["install", "--agent", "codex", "--apply"]);
    assert_eq!(doctor()["execution"], "unverified");
    assert_eq!(p.metric("codex", "mcp.memory"), 1);
}
#[test]
fn subagents_get_a_small_tool_map_without_replaying_the_parent_handoff() {
    let p = Lab::new("worker");
    p.run(&["activity", "on"]);
    p.run(&["handoff", "on"]);
    let rule = p.run(&["remember", "All public screens use orange accents."]);
    p.run(&["pin", rule["id"].as_str().unwrap()]);
    p.run(&["session-end", "Private parent progress"]);
    let prompt = json!({"prompt":"Refresh the site"});
    let start = p.hook("claude", json!({"hook_event_name":"SessionStart"}));
    assert!(start.contains("Plutos handoff: "));
    assert!(p.hook("claude", prompt.clone()).contains("orange"));
    let reply = p.hook(
        "claude",
        json!({"hook_event_name":"SubagentStart","agent_id":"child-secret-value"}),
    );
    assert!(
        reply.contains("plutos_recall")
            && reply.contains("orange")
            && reply.chars().count() <= 1100
    );
    assert!(!reply.contains("Private parent") && !reply.contains("child-secret-value"));
    assert!(p.hook("claude", prompt).is_empty());
    assert_eq!(p.metric("claude", "hook.subagent"), 1);
    assert!(
        !p.run(&["activity"])
            .to_string()
            .contains("child-secret-value")
    );
}

#[test]
fn portable_skill_is_explicit_reversible_and_preserves_customizations() {
    let p = Lab::new("skills");
    for (who, folder) in [
        ("codex", ".agents"),
        ("claude", ".claude"),
        ("gemini", ".gemini"),
    ] {
        let file = p.root.join(folder).join("skills/plutos-recall/SKILL.md");
        let args = ["guide", "--agent", who, "--skill", "--apply"];
        assert_eq!(p.run(&args[..4])["action"], "create");
        assert!(!file.exists());
        assert_eq!(p.run(&args)["action"], "create");
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("---\nname: plutos-recall\n") && text.contains("plutos_recall"));
        assert_eq!(p.run(&args)["action"], "none");
        assert_eq!(p.run(&["doctor"])["skills"][who], "present");
        p.run(&["guide", "--agent", who, "--skill", "--remove", "--apply"]);
        assert!(!file.exists());
        let (previous, guidance) = text.split_once("\n## Query language\n").unwrap();
        assert!(guidance.contains("English") && guidance.contains("Turkish"));
        let (with_language, navigation) = text.split_once("\n## Locating code\n").unwrap();
        assert!(navigation.contains("plutos_code_lookup"));
        let (with_navigation, _) = text.split_once("\n## Linked sources\n").unwrap();
        fs::write(&file, previous).unwrap();
        assert_eq!(p.run(&["doctor"])["skills"][who], "present");
        assert_eq!(p.run(&args)["action"], "none");
        assert_eq!(fs::read_to_string(&file).unwrap(), previous);
        p.run(&["guide", "--agent", who, "--skill", "--remove", "--apply"]);
        assert!(!file.exists());
        for partial in [with_language, with_navigation] {
            fs::write(&file, partial).unwrap();
            assert_eq!(p.run(&args[..4])["action"], "reviewExisting");
            assert!(
                !p.cmd()
                    .args(args)
                    .arg("--remove")
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), partial);
        }
        fs::write(&file, format!("{with_language}custom")).unwrap();
        assert_eq!(p.run(&args[..4])["action"], "reviewExisting");
        fs::write(&file, "owner changes").unwrap();
        assert!(!p.cmd().args(args).output().unwrap().status.success());
        assert!(
            !p.cmd()
                .args(args)
                .arg("--remove")
                .output()
                .unwrap()
                .status
                .success()
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), "owner changes");
    }
    #[cfg(unix)]
    {
        let q = Lab::new("skill-link");
        std::os::unix::fs::symlink(&p.dir, q.root.join(".agents")).unwrap();
        assert!(
            !q.cmd()
                .args(["guide", "--skill", "--apply"])
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(!p.dir.join("skills").exists());
    }
}

#[test]
fn owners_can_see_pending_counts_without_replaying_unapproved_content() {
    let p = Lab::new("pending-summary");
    p.run(&["activity", "on"]);
    p.run(&["capture", "on"]);
    p.hook("codex", json!({"prompt":"Always keep Sketchpad orange."}));
    let start = p.hook(
        "codex",
        json!({"hook_event_name":"SessionStart","session_id":"new"}),
    );
    assert!(
        start.contains("plutos capture list") && !start.contains("orange"),
        "{start}"
    );
    let cli = p.run(&["session-start"]);
    assert_eq!(cli["review"]["pending"], 1);
    assert_eq!(cli["matches"], json!([]));
    let output = p.cmd().args(["doctor", "--brief"]).output().unwrap();
    assert!(output.status.success());
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(
        report.contains("Pending 1")
            && report.contains("Last hook 20")
            && !report.contains("orange"),
        "{report}"
    );
    assert!(p.run(&["doctor"])["agents"]["codex"]["lastMemoryReturnUtc"].is_null());
}

#[test]
fn a_polite_work_request_gets_the_same_constraints_as_a_command() {
    let p = Lab::new("polite");
    let rule = p.run(&["remember", "The design keeps its warm orange identity."]);
    p.run(&["pin", rule["id"].as_str().unwrap()]);
    p.run(&["session-end", "Prepare the Quartz build next."]);
    for prompt in [
        "Could you please redesign the homepage?",
        "Can we refresh the site?",
        "Siteyi güncelleyebilir miyiz?",
        "Ana sayfayı yeniler misin?",
        "Sayfayı düzenle lütfen",
        "Eski rengine çevir şunu.",
        "GÜNCELLE O ZAMAN",
        "Please restore the original design",
        "Sitenin animasyonlarını değiştirme",
    ] {
        let r = p.hook("claude", json!({"prompt":prompt}));
        assert!(r.contains("orange"), "{prompt} {r}");
    }
    for prompt in [
        "Thanks for testing",
        "the latest news",
        "Thank you for the update!",
        "Kaç gün kaldı?",
        "Can you read my resume?",
        "What time does the workshop start?",
        "Bir cümleyi İngilizceye çevir",
        "Tamam o zaman",
    ] {
        let r = p.hook("claude", json!({"prompt":prompt}));
        assert!(
            !r.contains("orange") && !r.contains("Quartz"),
            "{prompt} {r}"
        );
    }
    for prompt in [
        "Continue",
        "Nerede kalmıştık?",
        "Nerede kaldık?",
        "Önceki oturumda ne yapmıştık?",
        "Can we pick up where we left off?",
    ] {
        let r = p.hook("claude", json!({"prompt":prompt}));
        assert!(r.contains("Quartz"), "{prompt} {r}");
    }
}

#[test]
fn paraphrase_needs_a_unique_active_choice_and_a_matching_scope() {
    let p = Lab::new("paraphrase");
    let one = p.run(&[
        "remember",
        "We use yarn for dependency installation in this workspace.",
    ]);
    let q = "Which package manager should I use here?";
    assert!(p.hook("codex", json!({"prompt":q})).contains("yarn"));
    assert_eq!(p.run(&["recall", q])["matches"][0]["id"], one["id"]);
    for query in [
        "Which package manager should I use on Android?",
        "Which package manager should the Atlas team use?",
        "Which package manager should I use for build 15?",
        "Which package manager should I remove?",
    ] {
        let r = p.run(&["explain", query]);
        assert!(!r.to_string().contains("yarn"), "{query} {r}");
    }
    p.run(&["remember", "Dependencies in this project must use npm"]);
    let r = p.run(&["explain", q]);
    assert_eq!(r["outcome"], "noMatchingRecord", "{r}");
    assert!(
        p.run(&["recall", q])["matches"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        !p.run(&["recall", "dependency"])["matches"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
#[test]
fn project_questions_distinguish_the_target_and_the_attribute() {
    let p = Lab::new("property");
    p.run(&["remember", "Always format Python files with Ruff."]);
    p.run(&["remember", "Audit log timestamps use UTC."]);
    p.run(&["remember", "Keep the website in English by default."]);
    p.run(&["remember", "Bu depoda testleri önce çalıştır."]);
    p.run(&["remember", "Canlı ortamda deneme verisi kullanma."]);
    for (q, answer) in [
        ("What time zone is used for event records?", "UTC"),
        ("How do I tidy these py files?", "Ruff"),
        ("Which language is the default for our site?", "English"),
        ("Bu depoda testleri ne zaman çalıştırayım?", "testleri"),
    ] {
        let response = p.run(&["explain", q]);
        assert!(response.to_string().contains(answer), "{q} {response}");
        let msg = json!({"method":"tools/call","id":1,"params":{"name":"plutos_recall","arguments":{"text":q}}});
        assert!(
            p.exchange(&["mcp", p.path()], &[msg])[0]
                .to_string()
                .contains(answer)
        );
    }
    for q in [
        "What time zone for the billing server?",
        "What is the website's default accent color?",
        "What is the format of the audit records?",
        "Bu depoda kim testleri çalıştırıyor?",
        "Deneme verisini nerede bulurum?",
    ] {
        let response = p.run(&["explain", q]);
        assert_ne!(response["outcome"], "memory", "{q} {response}");
    }
}
#[test]
fn preference_candidates_are_selected_by_topic_without_scanning_unrelated_records() {
    let p = Lab::new("preference-pool");
    let dir = p.root.join(".plutos/brain");
    let write = |n: u64, text: &str| {
        let id = format!("r-rule-{n}");
        fs::write(
            dir.join(format!("{id}.json")),
            json!({"id":id,"kind":"decision","unixMs":n,"text":text}).to_string(),
        )
        .unwrap()
    };
    write(0, "Use pip for dependencies");
    for n in 1..=110 {
        write(n, "The icons must be SVG.");
    }
    let query = "Which package manager should I use?";
    let r = p.run(&["explain", query]);
    assert!(r.to_string().contains("Use pip"), "{r}");
    for n in 111..=175 {
        write(n, "Use yarn for dependencies");
    }
    assert_ne!(p.run(&["explain", query])["outcome"], "memory");
}

#[test]
fn existing_hook_opt_in_follows_the_project_without_touching_the_profile() {
    let l = Lab::new("existing");
    let cfg = l.dir.join("home/.codex/hooks.json");
    let saved =
        r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"plutos hook"}]}]}}"#;
    fs::write(&cfg, saved).unwrap();
    l.run(&["remember", "Always keep the original orange emblem."]);
    l.run(&["activity", "on"]);
    let event = json!({"cwd":l.root.join("src/deep"),"hook_event_name":"SessionStart","source":"startup","session_id":"workmate"});
    let start = || l.exchange(&["hook"], std::slice::from_ref(&event));
    assert!(start().is_empty());
    assert_eq!(l.run(&["existing-hooks"])["enabled"], false);
    assert_eq!(l.run(&["existing-hooks", "on"])["enabled"], true);
    assert!(
        json!(start())
            .to_string()
            .contains("original orange emblem")
    );
    let mut worker = event.clone();
    worker["hook_event_name"] = "SubagentStart".into();
    assert!(
        json!(l.exchange(&["hook"], &[worker]))
            .to_string()
            .contains("plutos_recall")
    );
    assert_eq!(l.metric("other", "hook.subagent"), 1);
    let d = l.run(&["doctor", "--agent", "codex"]);
    assert!(d["existingHooks"]["lastUnattributedHookUtc"].is_string());
    assert_eq!(d["agents"]["codex"]["unscopedHook"], true);
    assert!(d["agents"]["codex"]["lastHookUtc"].is_null());
    let child = l.root.join("src/deep");
    l.run(&["init", child.to_str().unwrap()]);
    assert!(start().is_empty());
    assert_eq!(l.run(&["existing-hooks", "off"])["enabled"], false);
    let mut here = event;
    here["cwd"] = json!(l.root);
    assert!(l.exchange(&["hook"], &[here]).is_empty());
    assert_eq!(fs::read_to_string(&cfg).unwrap(), saved);
    assert!(!l.root.join(".codex").exists());
}

#[test]
fn doctor_and_capture_agree_inside_a_subdirectory() {
    let l = Lab::new("doctor-in-subdir");
    l.run(&["capture", "on"]);
    l.hook(
        "codex",
        json!({"prompt":"Please remember that the editor accent is orange."}),
    );
    let out = l
        .cmd()
        .current_dir(l.root.join("src/deep"))
        .arg("doctor")
        .output()
        .unwrap();
    assert!(out.status.success());
    let d: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(d["capture"]["enabled"], true);
    assert_eq!(d["memoryPresent"], true);
    assert_eq!(d["capture"]["pending"], 1);
    assert!(
        d["agents"]["codex"]["next"]
            .as_str()
            .unwrap()
            .contains("install --agent codex")
    );
    let direct = l.run(&[
        "doctor",
        "--root",
        l.root.join("src/deep").to_str().unwrap(),
    ]);
    assert_eq!(direct["memoryPresent"], false);
    assert_eq!(direct["capture"]["enabled"], false);
}

#[test]
fn owner_changes_a_named_setting_in_a_different_language() {
    let p = Lab::new("bilingual-choice");
    let old = p.run(&["remember", "Always use navy for the Sketchpad brand color."]);
    p.run(&["pin", old["id"].as_str().unwrap()]);
    p.run(&["capture", "on"]);
    p.hook(
        "codex",
        json!({"prompt":"Sketchpad'in ana rengi her zaman turuncu olsun."}),
    );
    let q = p.run(&["capture", "list"]);
    let id = q["candidates"][0]["id"].as_str().unwrap();
    let blocked = p.run(&["capture", "approve", id]);
    assert_eq!(blocked["saved"], false);
    assert_eq!(blocked["similar"][0]["id"], old["id"]);
    assert_eq!(p.run(&["capture", "status"])["pending"], 1);
    let approved = p.run(&[
        "capture",
        "approve",
        id,
        "--supersedes",
        old["id"].as_str().unwrap(),
    ]);
    for query in [
        "What was Sketchpad’s brand color?",
        "What is Sketchpad's primary color?",
        "Sketchpad'in marka rengi ne?",
        "Sketchpad'in ana rengi neydi?",
    ] {
        let result = p.run(&["recall", query]);
        assert_eq!(
            result["matches"][0]["id"], approved["record"]["id"],
            "{query}: {result}"
        );
        assert!(
            p.hook("claude", json!({"prompt":query}))
                .contains("turuncu"),
            "{query}"
        );
    }
    assert_eq!(p.run(&["pin"])["pinned"][0]["id"], approved["record"]["id"]);
    for q in ["What is Redwood’s brand color?", "Tuna’nın ana rengi ne?"] {
        assert!(!p.run(&["explain", q]).to_string().contains("turuncu"));
    }
}

#[test]
fn a_shared_noun_never_proves_the_qualifier_or_requested_property() {
    let p = Lab::new("qualifiers");
    p.run(&[
        "remember",
        "The checkout process retries cancelled requests four times.",
    ]);
    p.run(&[
        "remember",
        "The refund process retries cancelled requests twice.",
    ]);
    p.run(&[
        "remember",
        "Satış ekibinin toplantıları çevrim içi yapılsın.",
    ]);
    for q in [
        "How many times does the signup process retry cancelled requests?",
        "How many times does the refund process retry cancelled requests?",
        "Destek ekibinin toplantıları nasıl yapılsın?",
        "Satış ekibinin toplantıları nerede saklanıyor?",
    ] {
        let rows = p.run(&["recall", q]);
        if q.contains("refund") {
            assert!(rows["matches"].to_string().contains("twice"), "{rows}");
            assert!(!rows["matches"].to_string().contains("four times"));
        } else {
            assert_eq!(rows["matches"], json!([]), "{q}: {rows}");
        }
    }
}

#[test]
fn refreshing_a_git_checkpoint_cannot_extend_an_old_note() {
    let p = Lab::new("expiry");
    p.run(&["handoff", "on"]);
    p.hook("codex",json!({"hook_event_name":"Stop","last_assistant_message":"Plutos handoff: Review the example on Linux."}));
    let root = p.dir.join("cache/lifecycle");
    let file = fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|s| s == "handoff"))
        .unwrap();
    let mut state: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    state["noteAt"] = 1.into();
    state["changed"] = json!(["site.rs"]);
    fs::write(file, state.to_string()).unwrap();
    let latest = p.run(&["handoff", "show"]);
    assert_eq!(latest["available"], true);
    assert!(latest["checkpoint"]["handoff"].is_null());
    assert!(
        !p.run(&["session-start"])
            .to_string()
            .contains("example on Linux")
    );
}

#[test]
fn a_review_enabled_agent_can_help_without_gaining_approval_rights() {
    let p = Lab::new("assisted");
    assert!(p.run(&["session-start"])["review"].is_null());
    let rule = "Use orange as the accent colour for all future Lighthouse Press catalogues";
    assert!(
        !p.cmd()
            .args(["capture", "propose", rule])
            .output()
            .unwrap()
            .status
            .success()
    );
    p.run(&["activity", "on"]);
    p.run(&["capture", "on"]);
    let before = p.run(&["session-start"]);
    assert_eq!(before["review"]["enabled"], true);
    assert_eq!(before["review"]["pending"], 0);
    assert!(
        p.hook("codex", json!({"hook_event_name":"SessionStart"}))
            .contains("capture propose")
    );
    let submission = p.run(&["capture", "propose", rule]);
    assert_eq!(submission["proposed"], true);
    assert_eq!(p.run(&["capture", "propose", rule])["proposed"], false);
    let list = p.run(&["capture", "list"]);
    assert_eq!(list["candidates"][0]["origin"], "agent");
    assert_eq!(list["pending"], 1);
    assert_eq!(p.metric("cli", "capture.proposed"), 1);
    assert_eq!(p.run(&["check"])["records"], 0);
    let next = p.run(&["session-start"]);
    assert_eq!(next["review"]["pending"], 1);
    assert!(!next.to_string().contains("orange"));
    let msg = json!({"method":"tools/call","id":1,"params":{"name":"plutos_recall","arguments":{"text":"Lighthouse Press","keywords":true}}});
    let msgs = p.exchange(&["mcp", p.path()], std::slice::from_ref(&msg));
    assert!(!json!(msgs).to_string().contains("orange"));
    p.run(&[
        "capture",
        "approve",
        list["candidates"][0]["id"].as_str().unwrap(),
    ]);
    let msgs = p.exchange(&["mcp", p.path()], &[msg]);
    assert!(json!(msgs).to_string().contains("orange"));
}

#[test]
fn explicit_keywords_allow_exploring_a_miss_without_hints_answering_it() {
    let p = Lab::new("keywords");
    let text = "The Crimson workshop uses an offline build by default.";
    p.run(&["remember", text]);
    let q = "Who owns the Crimson workshop?";
    assert!(
        !p.hook("claude", json!({"prompt":q}))
            .contains("offline build")
    );
    assert!(
        p.run(&["recall", "--keywords", q])
            .to_string()
            .contains("offline build")
    );
    let msg = json!({"method":"tools/call","id":1,"params":{"name":"plutos_recall","arguments":{"text":q,"keywords":true}}});
    assert!(
        json!(p.exchange(&["mcp", p.path()], &[msg]))
            .to_string()
            .contains("offline build")
    );
    assert!(
        !p.cmd()
            .args(["recall", "--keywords"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn local_choice_lookup_does_not_depend_on_a_fixed_list_of_nouns() {
    let p = Lab::new("local-terms");
    p.run(&[
        "remember",
        "Always keep berry labels handwritten in this workshop.",
    ]);
    let q = "What is our usual rule for berry labels?";
    let r = p.run(&["explain", q]);
    assert!(r.to_string().contains("handwritten"), "{r}");
    p.run(&[
        "remember",
        "Always use printed berry labels in this workshop.",
    ]);
    assert!(!p.run(&["explain", q]).to_string().contains("handwritten"));
    for control in [
        "Which size should berry labels be?",
        "What is the font for berry labels?",
        "What is our usual rule for melon labels?",
    ] {
        let r = p.run(&["explain", control]);
        assert_ne!(r["outcome"], "memory", "{control} {r}");
    }
}

#[test]
fn a_scoped_handoff_cannot_read_or_modify_a_same_named_sibling() {
    let p = Lab::new("project-id");
    let sibling = p.dir.join("other/Artist project");
    fs::create_dir_all(&sibling).unwrap();
    p.run(&["remember", "Parent orange policy"]);
    let session = p.run(&["session-start"]);
    let id = session["projectId"].as_str().unwrap();
    assert_eq!(id.len(), 64);
    let other = p.run(&["session-start", sibling.to_str().unwrap()]);
    let foreign = other["projectId"].as_str().unwrap();
    assert_ne!(id, foreign);
    assert!(
        p.run(&["--project-id", id, "recall", "orange"])
            .to_string()
            .contains("orange")
    );
    for args in [
        vec!["--project-id", foreign, "session-start"],
        vec!["--project-id", foreign, "remember", "wrong project"],
        vec!["--project-id", foreign, "recall", "orange"],
        vec!["session-start", "--root", ""],
        vec!["session-start", p.path(), sibling.to_str().unwrap()],
        vec!["mcp", p.path(), sibling.to_str().unwrap()],
    ] {
        let out = p.cmd().args(args).output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    for name in ["SessionStart", "SubagentStart"] {
        let e = |key| json!({"hook_event_name":name,"projectId":key});
        assert!(p.hook("codex", e(id)).contains(id));
        assert!(p.hook("claude", e(foreign)).is_empty());
    }
    let call = |name, arguments| json!({"id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    let messages = [
        call("session_start", json!({"projectId":id})),
        call("session_start", json!({"projectId":foreign})),
        call("plutos_recall", json!({"projectId":null, "text":"orange"})),
        call(
            "plutos_context_for_task",
            json!({"root":sibling,"task":"orange"}),
        ),
        call(
            "plutos_remember",
            json!({"projectId":foreign,"text":"wrong project"}),
        ),
    ];
    let results = p.exchange(&["mcp-write", p.path()], &messages);
    assert_eq!(results.len(), messages.len());
    assert_eq!(results[0]["result"]["_meta"]["projectId"], id);
    assert!(results[0].to_string().contains("orange"));
    for r in &results[1..] {
        assert_eq!(r["result"]["isError"], true);
        assert!(!r.to_string().contains("orange"));
    }
    assert_eq!(p.run(&["check"])["records"], 1);
}

#[test]
fn explicitly_bound_empty_child_cannot_inherit_parent_briefs() {
    let p = Lab::new("bound-child");
    p.run(&["remember", "Keep the Zephyr logo orange"]);
    let child = p.root.join("src");
    let path = child.to_str().unwrap();
    let parent = p.run(&["session-start"]);
    let session = p.run(&["session-start", path]);
    let id = session["projectId"].as_str().unwrap();
    let parent_id = parent["projectId"].as_str().unwrap();
    assert_ne!(id, parent_id);
    let args = ["context", path, "Zephyr"];
    assert!(p.run(&args).to_string().contains("orange")); // Legacy CLI source subtree.
    let brief = p.run(&["--project-id", id, "context", path, "Zephyr"]);
    assert_eq!(brief["memoryHints"], json!([]));
    assert!(
        !p.cmd()
            .args(["--project-id", parent_id])
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    );
    let m = json!({"method":"tools/call","id":1,"params":{"name":"plutos_context_for_task","arguments":{"task":"Zephyr"}}});
    let r = p.exchange(&["mcp", path], &[m]);
    assert_eq!(r[0]["result"]["isError"], false);
    assert!(!r[0].to_string().contains("orange"));
}

#[test]
fn nested_checkouts_hide_code_and_partial_memory_markers_block_parent_inference() {
    let p = Lab::new("nested-code");
    p.run(&["remember", "Parent orange policy"]);
    for marker in [".git", ".plutos"] {
        let child = p.root.join("src").join(&marker[1..]);
        fs::create_dir_all(&child).unwrap();
        fs::write(child.join("inside.js"), "function hiddenProbe() {}").unwrap();
        fs::create_dir(child.join(marker)).unwrap();
        let out = p
            .cmd()
            .current_dir(&child)
            .arg("session-start")
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(!String::from_utf8(out.stdout).unwrap().contains("orange"));
        assert!(
            p.hook(
                "codex",
                json!({"cwd":child,"hook_event_name":"SessionStart"})
            )
            .is_empty()
        );
        let path = format!("src/{}/inside.js", &marker[1..]);
        assert!(
            !p.cmd()
                .args(["snippet", p.path(), &path, "1"])
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    assert_eq!(
        p.run(&["search", p.path(), "hiddenProbe"])["hits"],
        json!([])
    );
}

#[test]
fn first_child_event_delivers_the_active_unpinned_decision_for_both_hosts() {
    let p = Lab::new("early-delivery");
    let old = p.run(&["remember", "Release accent is coral."]);
    p.run(&[
        "supersede",
        old["id"].as_str().unwrap(),
        "Release accent is jade.",
    ]);
    p.run(&["session-end", "Private parent session"]);
    let session = p.run(&["session-start"]);
    let id = session["projectId"].as_str().unwrap();
    for agent in ["claude", "codex"] {
        let reply = p.hook(agent, json!({"hook_event_name":"SubagentStart"}));
        assert!(reply.contains("jade") && reply.contains(id), "{reply}");
        assert!(!reply.contains("coral") && !reply.contains("Private parent"));
        assert!(reply.chars().count() <= 1100);
        let prompt = p.hook(
            agent,
            json!({"prompt":"What is the release accent?", "session_id":agent}),
        );
        assert!(prompt.contains("jade") && prompt.contains(id), "{prompt}");
    }
}

#[test]
fn legacy_guide_is_recognized_and_removable_without_touching_user_text() {
    let p = Lab::new("legacy-guide");
    let path = p.root.join("AGENTS.md");
    let user = "Owner instructions\r\n";
    fs::write(&path, user).unwrap();
    p.run(&["guide", "--apply"]);
    let now = fs::read_to_string(&path).unwrap();
    assert!(now.contains("--project-id ID"));
    let legacy = now.lines().map(|line| {
        if line.starts_with("Reuse fresh evidence") {
            r#"Reuse any evidence already returned by a hook this turn. At the start of substantive work, read the project handoff and standing decisions with MCP `session_start` or `plutos session-start`. Before making a change, use `plutos_recall` or `plutos recall "topic words"`. For code, use `plutos_context_for_task` or `plutos context . "task"`."#
        } else {line}
    }).collect::<Vec<_>>().join("\r\n") + "\r\n";
    fs::write(&path, &legacy).unwrap();
    assert_eq!(p.run(&["doctor"])["instructions"]["codex"], "blockPresent");
    assert_eq!(p.run(&["guide", "--apply"])["action"], "none");
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy);
    p.run(&["guide", "--remove", "--apply"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), user);
}

#[test]
fn recall_diagnostics_distinguish_scope_empty_and_missed_queries() {
    let p = Lab::new("recall-diagnostics");
    let miss = |args: &[&str], code: &str| {
        let out = p.run(args);
        assert_eq!(out["matches"], json!([]));
        assert_eq!(out["diagnostic"]["code"], code, "{out}");
        assert!(
            out["diagnostic"]["next"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
        );
        out
    };
    let session = miss(&["session-start"], "empty");
    let id = session["projectId"].as_str().unwrap();
    miss(&["recall", "apricot"], "empty");

    let saved = p.run(&["remember", "Use apricot labels for the orchard."]);
    let hit = p.run(&["--project-id", id, "recall", "apricot"]);
    assert_eq!(hit["matches"][0]["id"], saved["id"]);
    assert!(hit.get("diagnostic").is_none());
    assert!(p.run(&["session-start"]).get("diagnostic").is_none());
    miss(&["recall", "quartz"], "no_match");
    miss(&["recall", "--keywords", "quartz"], "no_match");

    let sub = "src/deep";
    let child = miss(&["session-start", "--root", sub], "no_store");
    assert_ne!(child["projectId"], id);
    let out = miss(&["recall", "--root", sub, "apricot"], "no_store");
    assert!(!out.to_string().contains("orchard"));
    let mismatch = p
        .cmd()
        .args(["--project-id", id, "recall", "--root", sub, "apricot"])
        .output()
        .unwrap();
    assert_eq!(mismatch.status.code(), Some(2));
    assert!(mismatch.stdout.is_empty());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("Project mismatch"));
    assert!(!p.root.join(sub).join(".plutos").exists());
}

#[test]
fn unreadable_records_preserve_warnings_without_faking_a_hit() {
    let p = Lab::new("recall-unreadable");
    fs::write(p.root.join(".plutos/brain/bad.json"), "{").unwrap();
    for out in [p.run(&["session-start"]), p.run(&["recall", "apricot"])] {
        assert_eq!(out["matches"][0]["kind"], "warning");
        assert_eq!(out["diagnostic"]["code"], "unreadable", "{out}");
    }
    let saved = p.run(&["remember", "Use apricot labels for the orchard."]);
    let mixed = p.run(&["recall", "apricot"]);
    assert_eq!(mixed["matches"][0]["id"], saved["id"]);
    assert_eq!(mixed["matches"][1]["kind"], "warning");
    assert!(mixed.get("diagnostic").is_none());
}

#[test]
fn diagnostics_leave_mcp_arrays_and_linked_evidence_intact() {
    let p = Lab::new("miss-protocol");
    let call = |name, arguments| json!({"id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
    let id = p.run(&["session-start"])["projectId"].clone();
    let start = call("session_start", json!({"projectId":id}));
    let q = "What is the Sketchpad brand color?";
    let recall = call("plutos_recall", json!({"text":q,"projectId":id}));
    let misses = p.exchange(&["mcp", p.path()], &[start, recall.clone()]);
    assert_eq!(misses[0]["result"]["_meta"]["projectId"], id);
    for reply in misses {
        let r = &reply["result"];
        assert_eq!(r["content"], json!([{"type":"text","text":"[]"}]));
        assert_eq!(r["_meta"]["diagnostic"]["code"], "empty");
        assert_eq!(r["isError"], false);
    }
    let card = p.dir.join("palette.md");
    fs::write(
        &card,
        "---\nstatus: current\n---\n# Palette\nDecision: Sketchpad brand color stays orange.\n",
    )
    .unwrap();
    p.run(&["brain", "link", card.to_str().unwrap()]);
    assert_eq!(p.run(&["check"])["records"], 0);
    let cli = p.run(&["recall", q]);
    assert_eq!(cli["matches"][0]["kind"], "brain");
    assert!(cli.get("diagnostic").is_none());
    let result = &p.exchange(&["mcp", p.path()], &[recall])[0]["result"];
    assert!(result["_meta"].get("diagnostic").is_none());
    let rows: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(rows, cli["matches"]);
}

#[test]
fn invalid_store_is_not_a_clean_miss() {
    let p = Lab::new("invalid-store");
    let root = p.root.join("src/deep");
    fs::create_dir(root.join(".plutos")).unwrap();
    fs::write(root.join(".plutos/brain"), "not a folder").unwrap();
    let out = p
        .cmd()
        .args(["recall", "--root", "src/deep", "apricot"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Unsafe memory directory"));

    let card = p.dir.join("valid.md");
    fs::write(&card, "Decision: The orchard uses apricot labels.").unwrap();
    p.run(&[
        "brain",
        "link",
        card.to_str().unwrap(),
        "--root",
        "src/deep",
    ]);
    assert_eq!(
        p.run(&["brain", "search", "apricot", "--root", "src/deep"])["matches"][0]["kind"],
        "brain"
    );
    let out = p
        .cmd()
        .args(["recall", "--root", "src/deep", "orchard apricot labels"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Unsafe memory directory"));
}
