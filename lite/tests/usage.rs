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
/// A date a number of days ago; fixed dates would leave the counted days with time.
fn day(ago: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let mut left = now.as_secs() / 86_400 - ago;
    let mut year = 1970;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let long = [
            31,
            28 + u64::from(leap),
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        for (month, days) in long.iter().enumerate() {
            if left < *days {
                return format!("{year:04}-{:02}-{:02}", month + 1, left + 1);
            }
            left -= days;
        }
        year += 1;
    }
}
fn time(ago: u64) -> String {
    format!("{}T10:00:00Z", day(ago))
}
fn call(name: &str, input: Value) -> Value {
    json!({"type":"assistant","timestamp":time(3),"message":{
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
        json!([{"name":"Mail","uses":2,"last":day(3)}])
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
        json!({"here":2,"newlyRead":0,"fromOthers":0,"unreadable":0})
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
    json!({"timestamp":time(2),"type":kind,"payload":payload})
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
    assert_eq!(all["logs"]["unreadable"], 1);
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
    let step = |calls: Value| json!({"created_at":time(2),"type":"MODEL","input_tokens":30000,"tool_calls":calls});
    let lines = [
        step(
            json!([{"name":"view_file","args":{"AbsolutePath":"C:\\Users\\me\\skills\\used-one\\SKILL.md"}}]),
        ),
        step(json!([{"name":"write_file","args":{"Path":"/skills/idle-one/SKILL.md"}}])),
        step(json!([{"name":"call_mcp_tool","args":{"ServerName":"plutos","ToolName":"x"}}])),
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

/// The same call on another day and with its own ID.
fn made(name: &str, input: Value, ago: u64, id: &str) -> Value {
    let mut line = call(name, input);
    line["timestamp"] = json!(time(ago));
    line["message"]["content"][1]["id"] = json!(id);
    line
}
fn uses(all: &Value, kind: &str, name: &str) -> u64 {
    let list = all["agents"][0]["used"][kind].as_array().unwrap();
    let one = list.iter().find(|u| u["name"] == name);
    one.map_or(0, |u| u["uses"].as_u64().unwrap())
}
fn never(all: &Value, kind: &str, part: &str) -> Vec<String> {
    let list = all["agents"][0]["neverUsed"][kind].as_array().unwrap();
    list.iter()
        .map(|one| one[part].as_str().or(one.as_str()).unwrap().to_owned())
        .collect()
}

#[test]
fn the_day_of_a_call_counts_and_not_the_date_of_the_file() {
    let home = folder("days");
    let mut old = offers().to_vec();
    old.push(made("mcp__Mail__send", json!({}), 90, "a"));
    log(&home, ".claude/projects/p/old.jsonl", &old);
    let mut long = offers().to_vec();
    long.push(made("mcp__Mail__send", json!({}), 90, "b"));
    long.push(made("mcp__Big_Shop__buy", json!({}), 1, "c"));
    log(&home, ".claude/projects/p/long.jsonl", &long);
    let all = usage(&home, &[]);
    assert_eq!(all["agents"][0]["sessions"], 1, "{all}");
    assert_eq!(uses(&all, "servers", "Mail"), 0, "{all}");
    assert_eq!(never(&all, "servers", "server"), ["Mail"]);
    // The start of the long session lies before the counted days.
    assert_eq!(all["agents"][0]["startTokens"]["median"], Value::Null);
    let more = usage(&home, &["--days", "100"]);
    assert_eq!(more["agents"][0]["sessions"], 2, "{more}");
    assert_eq!(uses(&more, "servers", "Mail"), 2);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_copied_session_does_not_count_its_calls_twice() {
    let home = folder("copied");
    let mut lines = offers().to_vec();
    lines.push(made("mcp__Mail__send", json!({}), 2, "a"));
    lines.push(made("mcp__Mail__send", json!({}), 2, "b"));
    log(&home, ".claude/projects/p/first.jsonl", &lines);
    lines.push(made("mcp__Mail__send", json!({}), 1, "c"));
    log(&home, ".claude/projects/p/resumed.jsonl", &lines);
    let all = usage(&home, &[]);
    assert_eq!(uses(&all, "servers", "Mail"), 3, "{all}");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn one_connector_with_two_names_is_one_server() {
    let home = folder("names");
    let id = "0a1b2c3d-1111-4222-8333-444455556666";
    let offer = |servers: &[(&str, &[&str])]| {
        let names: Vec<_> = servers
            .iter()
            .flat_map(|(s, tools)| tools.iter().map(move |t| format!("mcp__{s}__{t}")))
            .collect();
        json!({"type":"attachment","attachment":{"type":"deferred_tools_delta","addedNames":names}})
    };
    let voice = &["speak", "listen", "clone"][..];
    let lines = [
        offer(&[("claude_ai_Voice", voice), ("Post", &["get", "put"])]),
        call("Read", json!({})),
    ];
    log(&home, ".claude/projects/p/a.jsonl", &lines);
    let lines = [
        offer(&[(id, voice)]),
        made(&format!("mcp__{id}__speak"), json!({}), 1, "a"),
    ];
    log(&home, ".claude/projects/p/b.jsonl", &lines);
    let all = usage(&home, &[]);
    assert_eq!(uses(&all, "servers", "Voice"), 1, "{all}");
    assert_eq!(never(&all, "servers", "server"), ["Post"], "{all}");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_skill_is_used_when_it_is_read_and_under_any_spelling() {
    let home = folder("spelling");
    let mut lines = vec![
        json!({"type":"attachment","attachment":{"type":"skill_listing","content":
        "- kit:plan: Plans\n- maker-v2-2: Makes\n- moved: Is copied\n- found: Is searched\n- written: Is written\n- shown: Is read"}}),
    ];
    for (n, command) in [
        "cp skills/moved/SKILL.md backup/",
        "grep -l x skills/found/SKILL.md; git add skills/found/SKILL.md",
        "cat text > skills/written/SKILL.md",
        "cat a/found/SKILL.md; cat b/moved/SKILL.md",
        "python skills/moved/make.py",
        "cat skills/found/SKILL.md > other",
        "cd skills && sed -n 1,80p shown/SKILL.md 2>/dev/null",
        "Get-Content \"C:\\old\\plan\\SKILL.md\"",
    ]
    .iter()
    .enumerate()
    {
        let input = json!({"command":command});
        lines.push(made("Bash", input, 1, &n.to_string()))
    }
    lines.push(made("Skill", json!({"skill":"maker-v2.2"}), 1, "s"));
    log(&home, ".claude/projects/p/a.jsonl", &lines);
    let all = usage(&home, &[]);
    let mut idle = never(&all, "skills", "skill");
    idle.sort();
    assert_eq!(idle, ["found", "moved", "written"], "{all}");
    for name in ["kit:plan", "maker-v2-2", "shown"] {
        assert_eq!(uses(&all, "skills", name), 1, "{name}: {all}");
    }
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_session_without_a_request_is_no_session() {
    let home = folder("empty");
    claude(&home);
    let mut line = call("Read", json!({}));
    line["message"]["usage"] = json!({"input_tokens":0});
    log(&home, ".claude/projects/p/synthetic.jsonl", &[line]);
    assert_eq!(usage(&home, &[])["agents"][0]["sessions"], 1);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_compressed_log_counts_like_the_plain_one() {
    let home = folder("packed");
    let run = event(
        "event_msg",
        json!({"type":"item_completed","item":{"type":"CommandExecution","id":"i","command":
            ["powershell.exe","-Command","python C:\\x\\skills\\imagegen\\scripts\\make.py; ls C:\\x\\skills\\old\\a"]}}),
    );
    codex(&home, "main", "user", &[run]);
    let plain = home.join(".codex/sessions/2026/12/21/main.jsonl");
    let before = usage(&home, &[]);
    let text = fs::read(&plain).unwrap();
    let small = ruzstd::encoding::compress_to_vec(
        text.as_slice(),
        ruzstd::encoding::CompressionLevel::Fastest,
    );
    fs::write(plain.with_extension("jsonl.zst"), small).unwrap();
    fs::remove_file(plain).unwrap();
    let after = usage(&home, &[]);
    assert_eq!(after["logs"]["here"], 1, "{after}");
    assert_eq!(after["agents"], before["agents"]);
    assert_eq!(uses(&after, "skills", "imagegen"), 1, "{after}");
    assert_eq!(uses(&after, "skills", "old"), 0, "{after}");
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_helper_that_repeats_its_parent_stays_a_helper() {
    let home = folder("fork");
    let parent = event("session_meta", json!({"thread_source":"user"}));
    codex(&home, "main", "user", &[]);
    codex(&home, "sub", "subagent", &[parent]);
    assert_eq!(usage(&home, &[])["agents"][0]["sessions"], 1);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_plugin_that_works_in_the_background_is_marked() {
    let home = folder("hooks");
    claude(&home);
    let plugin = home.join(".claude/plugins/cache/market/idle/1.0");
    assert_eq!(
        usage(&home, &[])["agents"][0]["neverUsed"]["plugins"][0]["hooks"],
        Value::Null
    );
    for (file, text) in [
        (".claude-plugin/plugin.json", "{\"name\":\"idle\"}"),
        ("hooks/hooks.json", "{}"),
    ] {
        let path = plugin.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let all = usage(&home, &[]);
    assert_eq!(
        all["agents"][0]["neverUsed"]["plugins"][0]["hooks"], true,
        "{all}"
    );
    fs::remove_dir_all(home).unwrap();
}
