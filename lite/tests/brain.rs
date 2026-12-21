use serde_json::{Value, json};
use std::{fs, process::Command};
#[test]
fn portable_brain() {
    let base = std::env::temp_dir().join(format!("brain-{}", std::process::id()));
    let root = base.join("project");
    let h = root.join("docs/handoff");
    fs::create_dir_all(&h).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .current_dir(&root)
            .env("PLUTOS_LITE_CACHE", base.join("cache"))
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let old=json!({"decisions":[{"id":"a","text":"deletedpolicy"},{"id":"b","supersedes":"a","text":"Ödeme kuralı","capturedHead":"old"}],"claims":[{"id":"c","claim":"Texture atlas"}]}).to_string();
    fs::write(h.join("CONTEXT.json"), &old).unwrap();
    fs::write(
        h.join("CONTINUITY.md"),
        "### Scene assembly\n- Did: adjusted cameras",
    )
    .unwrap();
    assert_eq!(run(&["init"])["records"], 3);
    assert_eq!(run(&["init"])["records"], 3);
    assert!(
        run(&["recall", "deletedpolicy"])["matches"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(run(&["recall", "ÖDEME"])["matches"][0]["id"], "b");
    assert_eq!(run(&["recall", "atlas"])["matches"][0]["id"], "c");
    assert_eq!(run(&["recall", "cameras"])["matches"][0]["kind"], "session");
    let added = run(&["remember", "mobile shaders"]);
    assert_eq!(run(&["recall", "shaders"])["matches"][0]["id"], added["id"]);
    run(&["session-end", "Lighting complete"]);
    assert!(
        run(&["session-start"])
            .to_string()
            .contains("Lighting complete")
    );
    assert!(
        run(&["session-start"])
            .to_string()
            .contains("Lighting complete")
    );
    assert_eq!(fs::read_to_string(h.join("CONTEXT.json")).unwrap(), old);
    let db = fs::read_dir(base.join("cache"))
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.path().extension().is_some_and(|x| x == "sqlite"))
        .unwrap()
        .path();
    fs::write(db, "corrupt").unwrap();
    assert_eq!(run(&["recall", "shaders"])["matches"][0]["id"], added["id"]);
    assert_eq!(
        run(&["session-start"])["matches"][0]["text"],
        "Lighting complete"
    );
    fs::write(h.join("CONTEXT.json"), "{}").unwrap();
    assert_eq!(run(&["check"])["records"], 3);
    assert!(
        run(&["recall", "atlas"])["matches"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    fs::remove_dir_all(base).unwrap();
}
#[test]
fn bounded_scripts_and_protocol_permissions() {
    use std::{io::Write, process::Stdio};
    let base = std::env::temp_dir().join(format!("script-test-{}", std::process::id()));
    let root = base.join("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("x.js"),
        "// one\nfunction draw() {\n  return 42;\n}\nconst hidden = true;",
    )
    .unwrap();
    for mode in ["mcp", "mcp-write"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .arg(mode)
            .arg(&root)
            .env("PLUTOS_LITE_CACHE", base.join("cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.as_mut().unwrap();
        for (name, args) in [
            ("plutos_snippet", json!({"file":"x.js","symbol":"draw"})),
            ("plutos_snippet", json!({"file":"../x.js","symbol":"1"})),
            ("session_end", json!({"text":"done"})),
            ("session_start", json!({})),
        ] {
            writeln!(stdin,"{}",json!({"jsonrpc":"2.0","id":name,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap()
        }
        let out = child.wait_with_output().unwrap();
        let lines: Vec<Value> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert!(lines[0].to_string().contains("2: function draw"));
        assert!(!lines[0].to_string().contains("hidden"));
        assert_eq!(lines[1]["result"]["isError"], true);
        assert_eq!(lines[2]["result"]["isError"], mode == "mcp");
        assert_eq!(lines[3].to_string().contains("done"), mode == "mcp-write");
    }
    fs::remove_dir_all(base).unwrap()
}
