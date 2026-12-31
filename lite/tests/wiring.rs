//! Only fake projects, user profiles and backups. The real clients are never launched.
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let dir = env::temp_dir().join(format!(
            "plutos-setup-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("home")).unwrap();
        fs::create_dir(dir.join("my project")).unwrap();
        Self(dir)
    }
    fn root(&self) -> PathBuf {
        self.0.join("my project")
    }
    fn write(&self, rel: &str, text: &str) {
        let file = self.0.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_plutos"));
        cmd.current_dir(self.root())
            .env("PATH", "")
            .env("HOME", self.0.join("home"))
            .env("USERPROFILE", self.0.join("home"))
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env("PLUTOS_CACHE", self.0.join("cache"));
        cmd
    }
    fn run(&self, args: &[&str]) -> Value {
        let out = self.cmd().args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{:?}: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8_lossy(&out.stdout).contains("PRIVATE_DATA"));
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn fails(&self, args: &[&str]) {
        let out = self.cmd().args(args).output().unwrap();
        assert!(
            !out.status.success(),
            "{:?}: {}",
            args,
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_DATA"));
    }
    fn read(&self, f: &str) -> String {
        fs::read_to_string(self.root().join(f)).unwrap()
    }
    fn json(&self, f: &str) -> Value {
        serde_json::from_str(self.read(f).trim_start_matches('\u{feff}')).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn doctor_and_preview_are_read_only_even_when_no_agent_is_detected() {
    let f = Fixture::new();
    assert_eq!(f.run(&["doctor"])["agents"]["codex"]["detected"], false);
    assert_eq!(f.run(&["install", "--auto"])["changed"], json!([]));
    f.fails(&["install", "--apply"]);
    f.fails(&["doctor", "--apply"]);
    f.fails(&["install", "--agent", "other"]);
    f.fails(&["install", "--agent", "codex", "--auto"]);
    f.fails(&["uninstall", "--agent"]);
    let r = f.run(&["install", "--agent", "codex"]);
    assert_eq!(
        r["changed"],
        json!([".codex/hooks.json", ".codex/config.toml"])
    );
    assert_eq!(r["applied"], false);
    assert_eq!(r["agents"]["codex"]["target"]["server"]["args"][0], "mcp");
    assert_eq!(fs::read_dir(f.root()).unwrap().count(), 0);
    assert!(!f.0.join("cache").exists());
}

#[test]
fn stable_merge_preserves_existing_settings_and_uninstalls_exactly() {
    let f = Fixture::new();
    f.write("home/.codex/config.toml", "# PRIVATE_DATA\n");
    f.write("home/.claude/settings.json", "{}");
    let inputs = [
        (
            ".codex/hooks.json",
            "\u{feff}{ \"hooks\": {\"Stop\": [ ], \"UserPromptSubmit\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"PRIVATE_DATA\"}]}]}}\r\n",
        ),
        (
            ".codex/config.toml",
            "# PRIVATE_DATA\r\n[mcp_servers.paint]\r\ncommand='other'",
        ),
        (
            ".claude/settings.local.json",
            r#"{"permissions":{"deny": ["PRIVATE_DATA"]},"huge":1844674407370955161512345}"#,
        ),
        (
            ".mcp.json",
            r#"{"mcpServers":{"desk":{"command":"PRIVATE_DATA"}}}"#,
        ),
    ];
    for (path, s) in inputs {
        f.write(&format!("my project/{path}"), s);
    }
    let plan = f.run(&["install", "--auto"]);
    assert_eq!(plan["changed"].as_array().unwrap().len(), 4);
    for (path, s) in inputs {
        assert_eq!(f.read(path), s);
    }
    let report = f.run(&["install", "--auto", "--apply"]);
    assert_eq!(report["applied"], true);
    for agent in ["codex", "claude"] {
        let a = &report["agents"][agent];
        assert_eq!(a["hooks"], "configured", "{report}");
        assert_eq!(a["mcp"], "configured");
        assert_eq!(a["managed"], true);
        assert_eq!(a["execution"], "unverified");
        let backup = Path::new(a["backup"].as_str().unwrap());
        assert!(backup.is_file() && !backup.starts_with(f.root()));
        let recovery = fs::read_to_string(backup).unwrap();
        assert!(
            !recovery.contains("PRIVATE_DATA") && !recovery.contains("1844674407370955161512345")
        );
        assert!(recovery.len() < 1000);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(backup).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let config = f.json(if agent == "codex" {
            inputs[0].0
        } else {
            inputs[2].0
        });
        for event in ["SessionStart", "UserPromptSubmit", "Stop", "SubagentStart"] {
            let groups = config["hooks"][event].as_array().unwrap();
            assert_eq!(a["hookSources"][event].as_array().unwrap().len(), 1);
            assert_eq!(
                groups.last().unwrap()["hooks"][0],
                plan["agents"][agent]["target"]["hook"]
            );
        }
    }
    assert!(f.read(inputs[1].0).starts_with(inputs[1].1));
    assert!(f.read(inputs[2].0).contains("1844674407370955161512345"));
    assert_eq!(
        f.json(inputs[3].0)["mcpServers"]["plutos"]["args"][0],
        "mcp"
    );
    assert_eq!(f.run(&["install", "--apply"])["changed"], json!([]));
    assert_eq!(f.run(&["uninstall"])["changed"], plan["changed"]);
    let removed = f.run(&["uninstall", "--apply"]);
    assert_eq!(removed["agents"]["claude"]["managed"], false);
    for (path, s) in inputs {
        assert_eq!(f.read(path), s);
    }
    assert_eq!(f.run(&["uninstall", "--apply"])["changed"], json!([]));
    assert_eq!(
        fs::read_to_string(f.0.join("home/.codex/config.toml")).unwrap(),
        "# PRIVATE_DATA\n"
    );
}

#[test]
fn user_hooks_and_overrides_are_never_silently_duplicated_or_enabled() {
    let cases = [
        (
            "home/.codex/hooks.json",
            r#"{"hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"plutos hook"}]}]}}"#,
            "codex",
            "hooks",
            "conflict",
        ),
        (
            "home/.codex/config.toml",
            "[[hooks.SessionStart]]\n[[hooks.SessionStart.hooks]]\ntype='command'\ncommand='/usr/bin/plutos hook'",
            "codex",
            "hooks",
            "conflict",
        ),
        (
            "home/.codex/config.toml",
            "[features]\nhooks=false",
            "codex",
            "hooks",
            "disabled",
        ),
        (
            "home/.codex/config.toml",
            "[mcp_servers.plutos]\ncommand='PRIVATE_DATA'\nenabled=false",
            "codex",
            "mcp",
            "disabled",
        ),
        (
            "home/.claude/settings.json",
            r#"{"disableAllHooks":true}"#,
            "claude",
            "hooks",
            "disabled",
        ),
        (
            "home/.claude.json",
            r#"{"mcpServers":{"plutos":{"args":["mcp-write","/private"]}}}"#,
            "claude",
            "mcp",
            "conflict",
        ),
        (
            "my project/.claude/settings.json",
            r#"{"disabledMcpjsonServers":["plutos"]}"#,
            "claude",
            "mcp",
            "disabled",
        ),
        (
            "my project/.mcp.json",
            r#"{"mcpServers":{"plutos":{},"plutos":{}}}"#,
            "claude",
            "mcp",
            "invalid",
        ),
        (
            "my project/.codex/hooks.json",
            r#"{"hooks":{"Stop":5}}"#,
            "codex",
            "hooks",
            "invalid",
        ),
        (
            "my project/.codex/config.toml",
            "[features",
            "codex",
            "mcp",
            "invalid",
        ),
    ];
    for (path, data, agent, component, status) in cases {
        let f = Fixture::new();
        f.write(path, data);
        let d = f.run(&["doctor", "--agent", agent]);
        assert_eq!(d["agents"][agent][component], status, "{path} {d}");
        f.fails(&["install", "--agent", agent, "--apply"]);
        assert_eq!(fs::read_to_string(f.0.join(path)).unwrap(), data);
        assert!(!f.0.join("cache").exists());
    }
}

#[test]
fn custom_profiles_and_manual_edits_are_respected() {
    let f = Fixture::new();
    f.write("custom/config.toml", "[features]\ncodex_hooks=false");
    let out = f
        .cmd()
        .env("CODEX_HOME", f.0.join("custom"))
        .args(["install", "--auto", "--apply"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    f.run(&["install", "--agent", "codex", "--apply"]);
    let old = f.read(".codex/config.toml");
    let new = format!("{old}\n# new user settings");
    f.write("my project/.codex/config.toml", &new);
    assert_eq!(f.run(&["doctor"])["blocked"], true);
    f.fails(&["uninstall", "--apply"]);
    f.fails(&["install", "--apply"]);
    assert_eq!(f.read(".codex/config.toml"), new);
    assert!(f.root().join(".codex/hooks.json").exists());
    f.write("my project/.codex/config.toml", &old);
    f.run(&["uninstall", "--apply"]);
    assert!(!f.root().join(".codex/hooks.json").exists());
    assert!(!f.root().join(".codex/config.toml").exists());
}

#[test]
fn stale_journal_explains_recovery_without_removing_user_edits() {
    let f = Fixture::new();
    f.run(&["install", "--agent", "codex", "--apply"]);
    f.write("my project/.codex/config.toml", "# new PRIVATE_DATA");
    f.write("my project/.codex/hooks.json", "{}");
    let report = f.run(&["doctor"]);
    let codex = &report["agents"]["codex"];
    assert_eq!(report["blocked"], true);
    let backup = Path::new(codex["backup"].as_str().unwrap());
    let issue = codex["issues"][0].as_str().unwrap();
    assert!(issue.contains("Review all settings") && issue.contains("move the backup"));
    assert!(issue.contains(backup.to_str().unwrap()));
    f.fails(&["install", "--apply"]);
    f.fails(&["uninstall", "--apply"]);
    assert_eq!(f.read(".codex/config.toml"), "# new PRIVATE_DATA");
    assert_eq!(f.read(".codex/hooks.json"), "{}");
    fs::rename(backup, backup.with_added_extension("reviewed")).unwrap();
    f.run(&["install", "--apply"]);
    f.run(&["uninstall", "--apply"]);
    assert_eq!(f.read(".codex/config.toml"), "# new PRIVATE_DATA");
    assert_eq!(f.read(".codex/hooks.json"), "{}");
}

#[test]
fn codex_tool_filters_are_reported_and_never_overridden() {
    let f = Fixture::new();
    f.run(&["install", "--agent", "codex", "--apply"]);
    let original = f.read(".codex/config.toml");
    f.run(&["uninstall", "--agent", "codex", "--apply"]);
    let tools = ["plutos_recall", "session_start", "plutos_context_for_task"];
    for tool in tools {
        let others: Vec<_> = tools.into_iter().filter(|s| *s != tool).collect();
        for filter in [
            format!("disabled_tools = ['{tool}']"),
            format!("enabled_tools = {}", json!(others)),
        ] {
            let settings = format!("{original}{filter}\n");
            f.write("my project/.codex/config.toml", &settings);
            let report = f.run(&["doctor"]);
            let codex = &report["agents"]["codex"];
            assert_eq!(codex["mcp"], "partial", "{report}");
            assert!(codex["issues"][0].as_str().unwrap().contains(tool));
            f.fails(&["install", "--apply"]);
            assert_eq!(f.read(".codex/config.toml"), settings);
            assert!(!f.root().join(".codex/hooks.json").exists());
        }
    }
    let allowed = format!(
        "{original}enabled_tools = {}\ndisabled_tools = ['another']\n",
        json!(tools)
    );
    f.write("my project/.codex/config.toml", &allowed);
    let report = f.run(&["install", "--apply"]);
    assert_eq!(report["agents"]["codex"]["mcp"], "configured");
    assert_eq!(f.read(".codex/config.toml"), allowed);
}

#[test]
fn one_invalid_profile_keeps_both_project_profiles_unchanged() {
    let f = Fixture::new();
    f.write("home/.codex/config.toml", "# fine");
    f.write("home/.claude/settings.json", r#"{"hooks":[]}"#);
    f.fails(&["install", "--auto", "--apply"]);
    assert_eq!(fs::read_dir(f.root()).unwrap().count(), 0);
    assert!(!f.0.join("cache").exists());
}

#[test]
fn backups_require_a_cache_outside_the_project_and_host_settings_stay_untouched() {
    let f = Fixture::new();
    let failed = |key: &str, p: &Path| {
        !f.cmd()
            .env(key, p)
            .args(["install", "--agent", "codex", "--apply"])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(failed("PLUTOS_CACHE", &f.root().join("secret")));
    assert!(failed("PLUTOS_CACHE", Path::new("off")));
    assert!(failed("PLUTOS_CACHE", Path::new("relative")));
    assert!(failed("PLUTOS_CACHE", &f.0.join("${EXPANDED_BY_CLIENT}")));
    assert!(failed("CODEX_HOME", &f.root().join(".codex")));
    assert_eq!(fs::read_dir(f.root()).unwrap().count(), 0);
}

#[test]
fn only_an_explicit_private_cache_is_passed_to_mcp_and_hooks() {
    let f = Fixture::new();
    let init = f.run(&["init"]);
    for agent in ["codex", "claude"] {
        let plan = f.run(&["install", "--agent", agent]);
        assert_eq!(
            plan["agents"][agent]["target"]["server"],
            init["mcpServers"]["plutos"]
        );
    }
    let result = f
        .cmd()
        .env("UNRELATED", "PRIVATE_DATA")
        .args(["install", "--agent", "codex", "--apply"])
        .output()
        .unwrap();
    assert!(result.status.success());
    let s = f.read(".codex/config.toml");
    assert!(!s.contains("PRIVATE_DATA") && !s.contains("UNRELATED"));
    let hooks = f.read(".codex/hooks.json");
    assert!(!hooks.contains("PRIVATE_DATA") && !hooks.contains("UNRELATED"));
    assert!(hooks.contains(" --cache "));
    let doc = s.parse::<toml_edit::DocumentMut>().unwrap();
    assert_eq!(
        doc["mcp_servers"]["plutos"]["env"]["PLUTOS_CACHE"]
            .as_str()
            .unwrap(),
        f.0.join("cache").to_str().unwrap()
    );
    let custom = f.0.join("different-cache");
    let wrong = f
        .cmd()
        .env("PLUTOS_CACHE", &custom)
        .args(["uninstall", "--agent", "codex", "--apply"])
        .output()
        .unwrap();
    assert!(!wrong.status.success());
    assert_eq!(f.read(".codex/config.toml"), s);
    f.run(&["uninstall", "--agent", "codex", "--apply"]);
    let install = |legacy: bool| {
        let mut cmd = f.cmd();
        cmd.env_remove("PLUTOS_CACHE")
            .env_remove("PLUTOS_LITE_CACHE")
            .env("LOCALAPPDATA", &custom)
            .env("XDG_CACHE_HOME", &custom);
        if legacy {
            cmd.env("PLUTOS_LITE_CACHE", f.0.join("cache"));
        }
        let out = cmd
            .args(["install", "--agent", "claude", "--apply"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        f.json(".mcp.json")["mcpServers"]["plutos"]["env"].clone()
    };
    assert_eq!(install(true), json!({"PLUTOS_CACHE":f.0.join("cache")}));
    let hooks = f.json(".claude/settings.local.json");
    let args = &hooks["hooks"]["SessionStart"][0]["hooks"][0]["args"];
    assert_eq!(args[5], "--cache");
    assert_eq!(args[6], json!(f.0.join("cache")));
    f.run(&["uninstall", "--agent", "claude", "--apply"]);
    assert_eq!(install(false), Value::Null);
    assert!(!f.read(".claude/settings.local.json").contains("--cache"));
    let plan = f
        .cmd()
        .env_remove("PLUTOS_CACHE")
        .env_remove("PLUTOS_LITE_CACHE")
        .env("LOCALAPPDATA", &custom)
        .env("XDG_CACHE_HOME", &custom)
        .args(["install", "--agent", "codex"])
        .output()
        .unwrap();
    assert!(plan.status.success());
    let report: Value = serde_json::from_slice(&plan.stdout).unwrap();
    let target = &report["agents"]["codex"]["target"];
    assert!(target["server"]["env"].is_null());
    assert!(
        !target["hook"]["command"]
            .as_str()
            .unwrap()
            .contains("--cache")
    );
}

#[test]
fn partial_matching_global_hook_is_not_copied_or_trusted() {
    let f = Fixture::new();
    let plan = f.run(&["install", "--agent", "codex"]);
    let clause = &plan["agents"]["codex"]["target"]["hook"];
    let user = json!({"hooks":{"SessionStart":[{"hooks":[clause]}]}});
    let trust = format!(
        "[projects.{}]\ntrust_level = 'untrusted'",
        toml_edit::Value::from(plan["project"].as_str().unwrap())
    );
    f.write("home/.codex/config.toml", &trust);
    f.write("home/.codex/hooks.json", &user.to_string());
    let first = f.run(&["install", "--auto", "--apply"]);
    let client = &first["agents"]["codex"];
    assert_eq!(client["recordedProjectTrust"], "untrusted");
    assert_eq!(
        client["hookSources"]["SessionStart"],
        json!(["user hooks.json"])
    );
    assert!(
        f.json(".codex/hooks.json")["hooks"]
            .get("SessionStart")
            .is_none()
    );
    f.write("home/.codex/hooks.json", "{}");
    assert_eq!(f.run(&["doctor"])["agents"]["codex"]["hooks"], "partial");
    f.run(&["install", "--apply"]);
    assert!(f.json(".codex/hooks.json")["hooks"]["SessionStart"].is_array());
    f.run(&["uninstall", "--apply"]);
    assert!(!f.root().join(".codex/hooks.json").exists());
    assert_eq!(
        fs::read_to_string(f.0.join("home/.codex/config.toml")).unwrap(),
        trust
    );
}

#[test]
fn failed_second_write_rolls_back_the_first_and_the_backup() {
    let f = Fixture::new();
    f.write("my project/.codex/config.toml", "# read only");
    let file = f.root().join(".codex/config.toml");
    let previous = fs::metadata(&file).unwrap().permissions();
    let mut read_only = previous.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&file, read_only).unwrap();
    f.fails(&["install", "--agent", "codex", "--apply"]);
    fs::set_permissions(&file, previous).unwrap();
    assert!(!f.root().join(".codex/hooks.json").exists());
    assert_eq!(f.read(".codex/config.toml"), "# read only");
    assert_eq!(f.run(&["doctor"])["agents"]["codex"]["managed"], false);
}

#[cfg(unix)]
#[test]
fn install_uninstall_and_rollback_preserve_modes_even_for_deleted_files() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let mode = |name: &str| {
        fs::metadata(f.root().join(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    let set = |name: &str, mode| {
        fs::set_permissions(f.root().join(name), fs::Permissions::from_mode(mode)).unwrap()
    };
    let hooks = ".codex/hooks.json";
    let codex = ".codex/config.toml";
    let claude = ".claude/settings.local.json";
    let mcp = ".mcp.json";
    f.write("my project/.codex/config.toml", "# keep");
    f.write("my project/.claude/settings.local.json", "{}");
    set(codex, 0o644);
    set(claude, 0o640);
    f.run(&["install", "--auto", "--apply"]);
    assert_eq!(mode(codex), 0o644);
    assert_eq!(mode(claude), 0o640);
    assert_eq!(mode(hooks), 0o600);
    assert_eq!(mode(mcp), 0o600);

    // A late read-only file aborts uninstall after both removals and replacements.
    let original = f.read(hooks);
    set(hooks, 0o660);
    set(mcp, 0o400);
    f.fails(&["uninstall", "--auto", "--apply"]);
    assert_eq!(mode(hooks), 0o660);
    assert_eq!(f.read(hooks), original);
    assert_eq!(mode(codex), 0o644);
    assert_eq!(mode(claude), 0o640);
    assert_eq!(mode(mcp), 0o400);
    set(mcp, 0o600);
    f.run(&["uninstall", "--auto", "--apply"]);
    assert_eq!(mode(codex), 0o644);
    assert_eq!(mode(claude), 0o640);
    assert_eq!(f.read(codex), "# keep");
    assert_eq!(f.read(claude), "{}");
    assert!(!f.root().join(hooks).exists());
    assert!(!f.root().join(mcp).exists());
}

#[cfg(unix)]
#[test]
fn linked_targets_and_directories_are_left_alone() {
    use std::os::unix::fs::symlink;
    for kind in ["folder", "symlink", "hardlink"] {
        let f = Fixture::new();
        f.write("home/.codex/hooks.json", "{}");
        let dst = f.root().join(".codex");
        let source = f.0.join("home/.codex");
        if kind == "folder" {
            symlink(&source, &dst).unwrap();
        } else {
            fs::create_dir(&dst).unwrap();
            let dst = dst.join("hooks.json");
            let src = source.join("hooks.json");
            if kind == "symlink" {
                symlink(src, dst).unwrap();
            } else {
                fs::hard_link(src, dst).unwrap();
            }
        }
        f.fails(&["install", "--agent", "codex", "--apply"]);
        assert_eq!(fs::read_to_string(source.join("hooks.json")).unwrap(), "{}");
        assert!(!f.root().join(".codex/config.toml").exists());
    }
}

#[cfg(unix)]
#[test]
fn installed_commands_keep_the_quoted_project_and_cache_after_a_restart() {
    use std::{io::Write, process::Stdio};
    let f = Fixture::new();
    let project = f.0.join("O'Brien — $HOME & Spring");
    let cache = f.0.join("O'Brien's cache $HOME & Spring");
    let changed = f.0.join("restarted-cache");
    f.write("home/.codex/config.toml", "");
    f.write("home/.claude/settings.json", "{}");
    fs::create_dir(&project).unwrap();
    let path = project.to_str().unwrap();
    f.run(&[
        "remember",
        "--root",
        path,
        "Sketchpad brand color stays orange.",
    ]);
    let original = |args: &[&str]| -> Value {
        let output = f
            .cmd()
            .env("PLUTOS_CACHE", &cache)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    original(&["install", "--auto", "--root", path, "--apply"]);
    for (agent, name) in [
        ("codex", ".codex/hooks.json"),
        ("claude", ".claude/settings.local.json"),
    ] {
        let config: Value =
            serde_json::from_str(&fs::read_to_string(project.join(name)).unwrap()).unwrap();
        let invoke = |event_name: &str| -> Value {
            let handler = &config["hooks"][event_name][0]["hooks"][0];
            let command = handler["command"].as_str().unwrap();
            let mut cmd = if agent == "codex" {
                let mut cmd = Command::new("/bin/sh");
                cmd.args(["-c", command]);
                cmd
            } else {
                let mut cmd = Command::new(command);
                cmd.args(
                    handler["args"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_str().unwrap()),
                );
                cmd
            };
            let mut child = cmd
                .current_dir(&project)
                .env("HOME", f.0.join("home"))
                .env("USERPROFILE", f.0.join("home"))
                .env("PLUTOS_CACHE", &changed)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let event = json!({"cwd":project,"session_id":format!("wiring-{agent}"),"hook_event_name":event_name,"prompt":"What is the Sketchpad brand color?"});
            writeln!(child.stdin.take().unwrap(), "{event}").unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success(), "{agent}: {output:?}");
            let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(reply["hookSpecificOutput"]["hookEventName"], event_name);
            reply["hookSpecificOutput"]["additionalContext"].clone()
        };
        assert!(
            invoke("SubagentStart")
                .as_str()
                .unwrap()
                .contains("plutos_recall")
        );
        assert!(
            invoke("UserPromptSubmit")
                .as_str()
                .unwrap()
                .contains("orange")
        );
    }
    let activity = original(&["activity", "status", "--root", path]);
    for agent in ["codex", "claude"] {
        assert_eq!(activity["agents"][agent]["hook.subagent"]["count"], 1);
        assert_eq!(activity["agents"][agent]["hook.prompt"]["count"], 1);
    }
    assert!(!changed.exists());
}

#[test]
fn codex_handler_disabled_in_profile_is_reported_without_editing_trust() {
    let f = Fixture::new();
    let report = f.run(&["install", "--agent", "codex", "--apply"]);
    let key = Path::new(report["project"].as_str().unwrap())
        .join(".codex")
        .join("hooks.json");
    for (state, event) in [
        ("user_prompt_submit", "UserPromptSubmit"),
        ("subagent_start", "SubagentStart"),
    ] {
        let token = format!("{}:{state}:0:0", key.display());
        let config = format!(
            "[hooks.state.{}]\nenabled = false",
            toml_edit::Value::from(token.as_str())
        );
        f.write("home/.codex/config.toml", &config);
        let d = f.run(&["doctor"]);
        assert_eq!(d["agents"]["codex"]["hooks"], "disabled", "{d}");
        assert!(
            d["agents"]["codex"]["issues"][0]
                .as_str()
                .unwrap()
                .contains(event)
        );
        f.fails(&["install", "--auto", "--apply"]);
        assert_eq!(
            fs::read_to_string(f.0.join("home/.codex/config.toml")).unwrap(),
            config
        );
    }
    let before = fs::read_to_string(f.0.join("home/.codex/config.toml")).unwrap();
    f.run(&["uninstall", "--agent", "codex", "--apply"]);
    assert_eq!(
        fs::read_to_string(f.0.join("home/.codex/config.toml")).unwrap(),
        before
    );
}

#[test]
fn parallel_installers_cannot_remove_each_others_changes_or_backups() {
    let f = Fixture::new();
    f.write("home/.codex/config.toml", "# existing");
    f.write("home/.claude/settings.json", "{}");
    let children: Vec<_> = (0..5)
        .map(|_| {
            f.cmd()
                .args(["install", "--auto", "--apply"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let results: Vec<_> = children
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    assert!(results.iter().any(|o| o.status.success()), "{results:?}");
    let state = f.run(&["doctor"]);
    for agent in ["codex", "claude"] {
        assert_eq!(state["agents"][agent]["managed"], true, "{state}");
        assert_eq!(state["agents"][agent]["hooks"], "configured");
        assert_eq!(state["agents"][agent]["mcp"], "configured");
    }
    f.run(&["uninstall", "--auto", "--apply"]);
    for file in [
        ".codex/config.toml",
        ".codex/hooks.json",
        ".claude/settings.local.json",
        ".mcp.json",
    ] {
        assert!(!f.root().join(file).exists());
    }
}

#[test]
fn unscoped_legacy_hook_suggests_a_safe_migration_instead_of_registering_twice() {
    let f = Fixture::new();
    for command in [
        format!("\"{}\" hook", env!("CARGO_BIN_EXE_plutos")),
        r#""C:\Users\Artist Name\plutos.exe" hook"#.into(),
    ] {
        let hook = json!({"type":"command","command":command});
        let config=json!({"hooks":{"SessionStart":[{"hooks":[hook]}],"UserPromptSubmit":[{"hooks":[hook]}]}}).to_string();
        f.write("home/.codex/hooks.json", &config);
        let plan = f.run(&["install", "--auto"]);
        assert_eq!(plan["blocked"], true);
        assert_eq!(plan["agents"]["codex"]["unscopedHook"], true);
        let issues = plan["agents"]["codex"]["issues"].to_string();
        assert!(issues.contains("plutos activity on") && issues.contains("/hooks"));
        f.fails(&["install", "--agent", "codex", "--apply"]);
        assert!(!f.root().join(".codex/hooks.json").exists());
        assert_eq!(
            fs::read_to_string(f.0.join("home/.codex/hooks.json")).unwrap(),
            config
        );
    }
}

#[test]
fn malformed_recovery_ranges_cannot_remove_settings_and_large_unicode_is_exact() {
    let f = Fixture::new();
    let original = json!({"permissions":{"deny":["PRIVATE_DATA"]},"hint":"şöyle 🍊 ".repeat(4000)})
        .to_string();
    f.write("my project/.claude/settings.local.json", &original);
    let report = f.run(&["install", "--agent", "claude", "--apply"]);
    let path = Path::new(report["agents"]["claude"]["backup"].as_str().unwrap());
    let backup = fs::read_to_string(path).unwrap();
    assert!(backup.len() < 1000 && !backup.contains("PRIVATE_DATA"));
    let mut corrupt: Value = serde_json::from_str(&backup).unwrap();
    let installed = f.read(".claude/settings.local.json");
    for index in [0, 1] {
        corrupt[index]["insertions"][0] = json!([usize::MAX, 1]);
        fs::write(path, corrupt.to_string()).unwrap();
        f.fails(&["uninstall", "--agent", "claude", "--apply"]);
        assert_eq!(f.read(".claude/settings.local.json"), installed);
        assert!(f.root().join(".mcp.json").is_file());
        corrupt = serde_json::from_str(&backup).unwrap();
    }
    fs::write(path, backup).unwrap();
    f.run(&["uninstall", "--agent", "claude", "--apply"]);
    assert_eq!(f.read(".claude/settings.local.json"), original);
    assert!(!f.root().join(".mcp.json").exists());
}

#[test]
fn review_and_undo_metadata_reflect_actual_management() {
    let f = Fixture::new();
    for client in ["codex", "claude"] {
        let before = f.run(&["doctor", "--agent", client]);
        assert!(before["agents"][client]["backup"].is_null());
        let applied = f.run(&["install", "--agent", client, "--apply"]);
        assert!(applied["agents"][client]["backup"].is_string());
        let plan = f.run(&["uninstall", "--agent", client]);
        let removed = f.run(&["uninstall", "--agent", client, "--apply"]);
        for v in [plan, removed.clone()] {
            let hint = v["agents"][client]["review"].as_str().unwrap();
            assert!(hint.contains("remaining registrations") && !hint.contains("approve"));
        }
        assert!(removed["agents"][client]["backup"].is_null());
        assert_eq!(removed["agents"][client]["managed"], false);
    }
}

#[test]
fn failed_inspection_cannot_be_reported_as_a_clean_unmanaged_uninstall() {
    let f = Fixture::new();
    f.write("my project/.codex/hooks.json", "{broken");
    let plan = f.run(&["uninstall", "--agent", "codex"]);
    assert_eq!(plan["blocked"], true);
    assert_eq!(plan["agents"]["codex"]["hooks"], "invalid");
    f.fails(&["uninstall", "--agent", "codex", "--apply"]);
    assert_eq!(f.read(".codex/hooks.json"), "{broken");
}

#[cfg(unix)]
#[test]
fn missing_user_profile_under_an_alias_is_rejected_before_writing() {
    let f = Fixture::new();
    let alias = f.0.join("alias");
    std::os::unix::fs::symlink(f.root(), &alias).unwrap();
    let out = f
        .cmd()
        .env("CODEX_HOME", alias.join(".codex"))
        .args(["install", "--agent", "codex", "--apply"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!f.root().join(".codex").exists());
}
