use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn folder(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("plutos-usage-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plutos"))
        .arg("usage")
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env("PLUTOS_CACHE", home.join("cache"))
        .output()
        .unwrap()
}
fn usage(home: &Path, args: &[&str]) -> Value {
    let out = run(home, args);
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}
fn log(home: &Path, file: &str, lines: &[Value]) {
    let path = home.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(path, text).unwrap();
}
fn call(name: &str, input: Value) -> Value {
    json!({"type":"assistant","timestamp":"2026-12-20T10:00:00Z","message":{
        "usage":{"input_tokens":10,"cache_creation_input_tokens":900,"cache_read_input_tokens":90},
        "content":[{"type":"text","text":"private words"},{"type":"tool_use","name":name,"input":input}]}})
}
fn offers() -> [Value; 3] {
    [
        json!({"type":"attachment","attachment":{"type":"skill_listing","content":
            "- shop:ship: Sends a parcel\n- shop:pack: Packs a parcel\n- idle:one: Never\n- idle:two: Never\n- tidy (tidy-skill): Cleans up\n- alone: Never\n\nThis list is shortened: see above."}}),
        json!({"type":"attachment","attachment":{"type":"deferred_tools_delta","addedNames":
            ["WebSearch","mcp__Mail__send","mcp__Mail__read","mcp__Big_Shop__buy","mcp__Big_Shop__sell","mcp__Big_Shop__list"]}}),
        json!({"type":"attachment","attachment":{"type":"mcp_instructions_delta","addedNames":["Big Shop","No tools"],
            "addedBlocks":["x".repeat(400),"y".repeat(400)]}}),
    ]
}
fn claude(home: &Path) {
    let mut lines = offers().to_vec();
    lines.push(call("mcp__Mail__send", json!({"to":"private words"})));
    lines.push(call("Skill", json!({"skill":"shop:ship"})));
    lines.push(call(
        "Read",
        json!({"file_path":"C:\\skills\\tidy\\SKILL.md"}),
    ));
    log(home, ".claude/projects/secret-place/a.jsonl", &lines);
    log(
        home,
        ".claude/projects/secret-place/a/subagents/agent-1.jsonl",
        &[call("mcp__Mail__read", json!({}))],
    );
}

#[test]
fn what_is_offered_but_never_used_is_listed() {
    let home = folder("claude");
    claude(&home);
    let all = usage(&home, &[]);
    let agent = &all["agents"][0];
    assert_eq!(agent["sessions"], 1, "{all}");
    assert_eq!(
        agent["startTokens"],
        json!({"median":1000,"latest":1000}),
        "{all}"
    );
    let never = &agent["neverUsed"];
    assert_eq!(never["servers"].as_array().unwrap().len(), 1, "{all}");
    assert_eq!(never["servers"][0]["server"], "Big_Shop");
    assert_eq!(never["servers"][0]["tools"], 3);
    assert!(never["servers"][0]["tokens"].as_u64().unwrap() > 100);
    assert_eq!(never["plugins"].as_array().unwrap().len(), 1, "{all}");
    assert_eq!(never["plugins"][0]["plugin"], "idle");
    assert_eq!(never["plugins"][0]["skills"], 2);
    assert_eq!(never["skills"], json!(["shop:pack", "alone"]));
    // The helper's call counts too.
    assert_eq!(
        agent["used"]["servers"],
        json!([{"name":"Mail","uses":2,"last":"2026-12-20"}])
    );
    let used = agent["used"]["skills"].to_string();
    assert!(
        used.contains("shop:ship") && used.contains("tidy"),
        "{used}"
    );
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_log_is_read_again_only_when_it_changed() {
    let home = folder("again");
    claude(&home);
    assert_eq!(usage(&home, &[])["logs"]["newlyRead"], 2);
    let second = usage(&home, &[]);
    assert_eq!(
        second["logs"],
        json!({"here":2,"newlyRead":0,"fromOthers":0,"compressedSkipped":0})
    );
    let mut lines = offers().to_vec();
    lines.push(call("mcp__Big_Shop__buy", json!({})));
    log(&home, ".claude/projects/secret-place/a.jsonl", &lines);
    let third = usage(&home, &[]);
    assert_eq!(third["logs"]["newlyRead"], 1);
    assert_eq!(third["agents"][0]["neverUsed"]["servers"], json!([]));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn computers_share_names_and_counts_and_nothing_else() {
    let (one, two) = (folder("one"), folder("two"));
    let shared = folder("shared");
    let at = shared.to_str().unwrap();
    claude(&one);
    let mut lines = offers().to_vec();
    lines.push(call("mcp__Big_Shop__buy", json!({})));
    log(&two, ".claude/projects/other/b.jsonl", &lines);
    usage(&one, &["--shared", at]);
    let both = usage(&two, &["--shared", at]);
    assert_eq!(both["logs"]["fromOthers"], 2, "{both}");
    assert_eq!(both["agents"][0]["sessions"], 2);
    assert_eq!(both["agents"][0]["neverUsed"]["servers"], json!([]));
    // The same computer writes the same file again.
    usage(&two, &["--shared", at]);
    let files: Vec<_> = fs::read_dir(&shared).unwrap().flatten().collect();
    assert_eq!(files.len(), 2);
    for file in files {
        let text = fs::read_to_string(file.path()).unwrap();
        for private in ["private", "secret", "parcel", "a.jsonl"] {
            assert!(!text.contains(private), "{private}: {text}");
        }
    }
    for dir in [one, two, shared] {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn damaged_logs_and_wrong_options_do_no_harm() {
    let home = folder("damaged");
    assert_eq!(usage(&home, &[])["agents"], json!([]));
    claude(&home);
    let path = home.join(".claude/projects/secret-place/broken.jsonl");
    fs::write(&path, "{\"tool_use\"\n\"usage\"\n[]\n\u{0}").unwrap();
    assert_eq!(
        usage(&home, &["--days", "7"])["agents"][0]["neverUsed"]["servers"][0]["server"],
        "Big_Shop"
    );
    for wrong in [
        &["--days", "0"][..],
        &["--days"],
        &["--shared", "/no/such/folder"],
        &["everything"],
    ] {
        assert!(!run(&home, wrong).status.success(), "{wrong:?}");
    }
    fs::remove_dir_all(home).unwrap();
}

fn event(kind: &str, payload: Value) -> Value {
    json!({"timestamp":"2026-12-21T10:00:00Z","type":kind,"payload":payload})
}
fn codex(home: &Path, file: &str, source: &str, rest: &[Value]) {
    let mut lines = vec![
        event(
            "session_meta",
            json!({"thread_source":source,"cwd":"/secret"}),
        ),
        event(
            "response_item",
            json!({"type":"message","role":"developer","content":[{"type":"input_text","text":
            "<skills_instructions>\n- `r2` = `C:/Users/me/.codex/skills`\n- pdf:pdf: (file: r9/pdf/SKILL.md)\n- imagegen: (file: r2/imagegen/SKILL.md)\n- old: (file: r2/old/SKILL.md)\n</skills_instructions>"}]}),
        ),
        event(
            "world_state",
            json!({"state":{"tools":{"mcp__deja":"Past chats","mcp__codex_apps__google_drive":"Files","shell":"Runs"}}}),
        ),
        event("event_msg", json!({"type":"token_count","info":null})),
        event(
            "event_msg",
            json!({"type":"token_count","info":{"last_token_usage":{"input_tokens":21900}}}),
        ),
    ];
    lines.extend_from_slice(rest);
    log(
        home,
        &format!(".codex/sessions/2026/12/21/{file}.jsonl"),
        &lines,
    );
}

#[test]
fn codex_calls_count_once_and_helpers_are_no_sessions() {
    let home = folder("codex");
    let read = "Get-Content -Raw 'C:/Users/me/.codex/skills/imagegen/SKILL.md'";
    codex(
        &home,
        "main",
        "user",
        &[
            event(
                "response_item",
                json!({"type":"custom_tool_call","name":"exec","input":format!("tools.exec_command({{cmd:\"{read}\"}})")}),
            ),
            event(
                "event_msg",
                json!({"type":"item_completed","item":{"type":"CommandExecution","command":["powershell.exe","-Command",read]}}),
            ),
            event(
                "event_msg",
                json!({"type":"item_completed","item":{"type":"McpToolCall","server":"codex_apps","tool":"google_drive.search"}}),
            ),
        ],
    );
    // An older version writes the call only once, in the raw form.
    codex(
        &home,
        "older",
        "user",
        &[
            event(
                "response_item",
                json!({"type":"function_call","name":"shell_command","arguments":"{\"command\":\"cat C:\\\\skills\\\\pdf\\\\SKILL.md\"}"}),
            ),
            event(
                "response_item",
                json!({"type":"custom_tool_call","name":"apply_patch","input":"*** Update File: skills/old/SKILL.md"}),
            ),
        ],
    );
    codex(&home, "reviewer", "guardian_review", &[]);
    fs::write(home.join(".codex/sessions/2026/12/21/x.jsonl.zst"), "x").unwrap();
    let all = usage(&home, &[]);
    let agent = &all["agents"][0];
    assert_eq!(agent["agent"], "codex", "{all}");
    assert_eq!(agent["sessions"], 2, "{all}");
    assert_eq!(agent["startTokens"]["median"], 21900);
    assert_eq!(all["logs"]["compressedSkipped"], 1);
    assert_eq!(agent["neverUsed"]["skills"], json!(["old"]), "{all}");
    assert_eq!(agent["neverUsed"]["servers"][0]["server"], "deja");
    assert_eq!(agent["neverUsed"]["servers"].as_array().unwrap().len(), 1);
    for (kind, name) in [
        ("skills", "imagegen"),
        ("skills", "pdf:pdf"),
        ("servers", "codex_apps__google_drive"),
    ] {
        let list = agent["used"][kind].as_array().unwrap();
        let one = list.iter().find(|u| u["name"] == name);
        assert_eq!(one.unwrap()["uses"], 1, "{all}");
    }
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn antigravity_is_compared_with_its_skill_folder() {
    let home = folder("gravity");
    for skill in ["used-one", "idle-one"] {
        let dir = home.join(".gemini/config/skills").join(skill);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "---\ndescription: Does it\n---\n").unwrap();
    }
    let step = |calls: Value| json!({"created_at":"2026-12-21T10:00:00Z","type":"MODEL","input_tokens":30000,"tool_calls":calls});
    let lines = [
        step(
            json!([{"name":"view_file","args":{"AbsolutePath":"C:\\Users\\me\\skills\\used-one\\SKILL.md"}}]),
        ),
        step(json!([{"name":"write_file","args":{"Path":"/skills/idle-one/SKILL.md"}}])),
        step(json!([{"name":"call_mcp_tool","args":{"server_name":"plutos","tool_name":"x"}}])),
    ];
    for file in ["transcript_full.jsonl", "chunks/transcript_full.jsonl"] {
        let at = ".gemini/antigravity-cli/brain/u-1/.system_generated/logs";
        log(&home, &format!("{at}/{file}"), &lines);
    }
    let all = usage(&home, &[]);
    let agent = &all["agents"][0];
    assert_eq!(all["logs"]["here"], 1, "{all}");
    assert_eq!(agent["startTokens"]["latest"], 30000);
    assert_eq!(agent["neverUsed"]["skills"], json!(["idle-one"]), "{all}");
    assert_eq!(agent["used"]["skills"][0]["name"], "used-one");
    assert_eq!(agent["used"]["servers"][0]["name"], "plutos");
    fs::remove_dir_all(home).unwrap();
}
