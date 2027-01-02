use serde_json::Value;
use std::{env, fs, process::Command};

#[test]
fn direct_importers_survive_restarts_and_edits() {
    let root = env::temp_dir().join(format!("plutos-lite-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("lib")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    let put = |file: &str, body: &str| fs::write(root.join(file), body).unwrap();
    put("lib/a.js", "export const value=1");
    put(
        "one.js",
        "// import './lib/a.js'\nimport {\n value\n} from './lib/a';\nimport './lib/a.js';",
    );
    put("two.js", "export {value} from './one.js'");
    put("node_modules/fake.js", "import '../lib/a.js'");
    put(".hidden.js", "import './lib/a.js'");
    put(
        "other.js",
        "/* import './lib/a.js' */\nimport('./lib/' + id)",
    );
    let run = |verb: &str| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .args([verb, root.to_str().unwrap(), "lib/a.js"])
            .env("PLUTOS_LITE_CACHE", root.join(".cache"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let first = run("callers");
    assert_eq!(
        first["results"][0]["usedBy"],
        serde_json::json!(["one.js:4"])
    );
    assert_eq!(
        run("impact")["affected"],
        serde_json::json!(["one.js", "two.js"])
    );
    assert_eq!(run("callers")["read"], 0);
    put("one.js", "export const x=2");
    assert_eq!(
        run("callers")["results"][0]["usedBy"],
        serde_json::json!([])
    );
    put("new.js", "require('./lib/a.js')");
    assert_eq!(run("callers")["results"][0]["usedBy"][0], "new.js:1");
    fs::remove_file(root.join("new.js")).unwrap();
    assert_eq!(
        run("callers")["results"][0]["usedBy"],
        serde_json::json!([])
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn hook_binds_the_project_suppresses_repeats_and_resets() {
    use serde_json::json;
    use std::{io::Write, process::Stdio};
    let root = env::temp_dir().join(format!("plutos-lite-hook-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("src/lib")).unwrap();
    fs::write(root.join("package.json"), "{}").unwrap();
    fs::write(root.join("src/lib/runs.js"), "export function listRuns(){}").unwrap();
    fs::write(
        root.join("src/lib/admin-analytics.js"),
        "import './runs.js'; export function metrics(){}",
    )
    .unwrap();
    fs::write(
        root.join("src/admin.js"),
        "import './lib/runs.js'; import './lib/admin-analytics.js';",
    )
    .unwrap();
    let invoke = |event: &str, prompt: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .arg("hook")
            .env("PLUTOS_LITE_CACHE", root.join(".cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin
            .take()
            .unwrap()
            .write_all(
                json!({"cwd":root,"session_id":"sample","hook_event_name":event,"prompt":prompt})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap();
        String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap()
    };
    let submit = "UserPromptSubmit";
    fs::write(root.join("src/locale.js"), "export const EN = {}").unwrap();
    let q = "Find gameplay records sent to the admin panel";
    assert_eq!(invoke(submit, "hello"), "");
    assert!(!root.join(".cache").exists());
    assert!(invoke(submit, q).contains("admin.js:1 -> lib/runs.js"));
    assert_eq!(invoke(submit, q), "");
    invoke("SessionStart", "");
    assert!(invoke(submit, q).contains("admin.js"));
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn mcp_is_bound_to_one_root_and_recovers_from_bad_input() {
    use std::{io::Write, process::Stdio};
    let root = env::temp_dir().join(format!("plutos-lite-mcp-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("file.ts"), "export const example=1").unwrap();
    let mut proc = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .arg("mcp")
        .arg(&root)
        .env("PLUTOS_LITE_CACHE", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = proc.stdin.take().unwrap();
    writeln!(pipe, "bad").unwrap();
    for (id, method, params) in [
        (
            1,
            "initialize",
            serde_json::json!({"protocolVersion":"2025-06-18"}),
        ),
        (2, "tools/list", serde_json::json!({})),
        (
            3,
            "tools/call",
            serde_json::json!({"name":"plutos_code_lookup","arguments":{"importersOnly":true,"query":["../outside.js"]}}),
        ),
        (
            4,
            "tools/call",
            serde_json::json!({"name":"plutos_search","arguments":{"query":"example"}}),
        ),
    ] {
        writeln!(
            pipe,
            "{}",
            serde_json::json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
    }
    drop(pipe);
    let output = proc.wait_with_output().unwrap();
    let results: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(results[0]["error"]["code"], -32700);
    assert_eq!(results[1]["result"]["protocolVersion"], "2025-06-18");
    let rules = results[1]["result"]["instructions"].as_str().unwrap();
    assert!(rules.chars().count() <= 512 && rules.contains("plutos_code_lookup"));
    let tools = results[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    for tool in tools {
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        assert_eq!(
            tool["annotations"]["readOnlyHint"],
            tool["name"] != "plutos_memory_check"
        );
    }
    assert!(
        !results[1]["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("plutos_remember")
    );
    assert_eq!(results[3]["result"]["isError"], true);
    assert!(results[4].to_string().contains("file.ts"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cyclic_impact_assets_and_missing_paths() {
    let root = env::temp_dir().join(format!("plutos-lite-cycle-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let put = |file: &str, body: &str| fs::write(root.join(file), body).unwrap();
    put("a.js", "import './b.js'; const icon = './icon.png';");
    put("b.js", "export { value } from './a.js';");
    put("icon.png", "asset");
    put("unused.js", "import './unknown.js';");
    let check = |file: &str| {
        Command::new(env!("CARGO_BIN_EXE_plutos"))
            .args(["impact", root.to_str().unwrap(), file])
            .env("PLUTOS_LITE_CACHE", "off")
            .output()
            .unwrap()
    };
    let graph: Value = serde_json::from_slice(&check("icon.png").stdout).unwrap();
    assert_eq!(graph["affected"], serde_json::json!(["a.js", "b.js"]));
    assert_eq!(graph["cycleToFocus"], false);
    assert_eq!(graph["unresolved"], 1);
    let graph: Value = serde_json::from_slice(&check("a.js").stdout).unwrap();
    assert_eq!(graph["cycleToFocus"], true);
    assert!(!check("missing.js").status.success());
    assert!(!check("../outside").status.success());
    fs::remove_dir_all(root).unwrap();
}
