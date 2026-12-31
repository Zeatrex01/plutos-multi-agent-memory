use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("plutos-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn plutos(cwd: &Path, cache: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plutos"))
        .current_dir(cwd)
        .env("PLUTOS_CACHE", cache)
        .args(args)
        .output()
        .unwrap()
}
fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn one_damaged_record_does_not_hide_the_others() {
    let base = folder("damaged");
    let root = base.join("project");
    fs::create_dir_all(&root).unwrap();
    let run = |args: &[&str]| ok(plutos(&root, &base.join("cache"), args));
    run(&["init"]);
    run(&["remember", "Payments use one provider"]);
    fs::write(root.join(".plutos/brain/conflict.json"), "<<<<<<< HEAD").unwrap();
    fs::write(root.join(".plutos/brain/empty.json"), "{}").unwrap();
    let found = run(&["recall", "payments"]);
    assert_eq!(found["matches"][0]["text"], "Payments use one provider");
    assert_eq!(found["matches"][1]["kind"], "warning");
    assert!(found["matches"][1].to_string().contains("conflict.json"));
    let check = run(&["check"]);
    assert_eq!(check["records"], 1);
    assert_eq!(check["unreadable"].as_array().unwrap().len(), 2);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_record_changed_or_removed_by_hand_is_seen_at_the_next_search() {
    let base = folder("by-hand");
    let root = base.join("project");
    fs::create_dir_all(&root).unwrap();
    let run = |args: &[&str]| ok(plutos(&root, &base.join("cache"), args));
    run(&["init"]);
    let id = run(&["remember", "Invoices are numbered per year"])["id"]
        .as_str()
        .unwrap()
        .to_string();
    run(&["remember", "Refunds need a second approval"]);
    assert_eq!(
        run(&["recall", "invoices numbered"])["matches"][0]["id"],
        id
    );
    // A sync tool or a person rewrites one record file and deletes another.
    let file = root.join(format!(".plutos/brain/{id}.json"));
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("per year", "per customer and per year")).unwrap();
    let found = run(&["recall", "invoices numbered"]);
    assert_eq!(
        found["matches"][0]["text"],
        "Invoices are numbered per customer and per year"
    );
    fs::remove_file(&file).unwrap();
    assert_eq!(run(&["recall", "invoices numbered"])["matches"], json!([]));
    assert_eq!(
        run(&["recall", "refunds approval"])["matches"][0]["text"],
        "Refunds need a second approval"
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn memory_works_without_a_usable_cache() {
    let base = folder("nocache");
    let root = base.join("project");
    fs::create_dir_all(&root).unwrap();
    // A file stands where the cache folder should be, so it can never be created.
    let blocked = base.join("blocked");
    fs::write(&blocked, "").unwrap();
    let run = |args: &[&str]| ok(plutos(&root, &blocked.join("cache"), args));
    run(&["init"]);
    run(&["remember", "Saves stay local"]);
    assert_eq!(
        run(&["recall", "saves"])["matches"][0]["text"],
        "Saves stay local"
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_subfolder_shares_the_project_memory() {
    let base = folder("sub");
    let root = base.join("project");
    let sub = root.join("src/deep");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    let cache = base.join("cache");
    // Before init the repository root is the project, afterwards the folder that holds memory.
    ok(plutos(&sub, &cache, &["remember", "Levels load lazily"]));
    assert!(root.join(".plutos/brain").is_dir());
    assert!(!sub.join(".plutos").exists());
    let found = ok(plutos(&sub, &cache, &["recall", "levels"]));
    assert_eq!(found["matches"][0]["text"], "Levels load lazily");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn printed_settings_hold_plain_paths_and_wrong_commands_say_so() {
    let base = folder("plain");
    let root = base.join("project");
    fs::create_dir_all(&root).unwrap();
    let cache = base.join("cache");
    let server = ok(plutos(&root, &cache, &["init"]))["mcpServers"]["plutos"].clone();
    let path = server["args"][1].as_str().unwrap();
    assert!(!path.starts_with(r"\\?\"), "{path}");
    assert!(Path::new(path).is_dir());
    let out = plutos(&root, &cache, &["remmeber", "x"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Unknown command: remmeber"));
    let version = plutos(&root, &cache, &["--version"]);
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        concat!("plutos ", env!("CARGO_PKG_VERSION"))
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn an_agent_can_replace_a_decision_over_mcp() {
    let base = folder("replace");
    let root = base.join("project");
    fs::create_dir_all(&root).unwrap();
    let cache = base.join("cache");
    let old = ok(plutos(&root, &cache, &["remember", "Ship on Mondays"]));
    let mut child = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .arg("mcp-write")
        .arg(&root)
        .env("PLUTOS_CACHE", &cache)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"plutos_remember","arguments":{"text":"Ship on Tuesdays","supersedes":old["id"]}}});
    writeln!(child.stdin.take().unwrap(), "{call}").unwrap();
    let reply: Value = serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let found = ok(plutos(&root, &cache, &["recall", "ship"]));
    assert_eq!(found["matches"].as_array().unwrap().len(), 1);
    assert_eq!(found["matches"][0]["text"], "Ship on Tuesdays");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn every_place_that_names_the_version_agrees() {
    let version = env!("CARGO_PKG_VERSION");
    let sh = include_str!("../install.sh");
    let ps = include_str!("../install.ps1");
    assert!(sh.contains(&format!("version={version}")));
    assert!(ps.contains(&format!("$version = '{version}'")));
    let plugin = include_str!("../../plugins/plutos-setup/.claude-plugin/plugin.json");
    assert!(plugin.contains(&format!("\"version\": \"{version}\"")));
}

#[test]
fn the_brain_plugin_carries_the_recipe_word_for_word() {
    let recipe = include_str!("../../RECIPE.md");
    let copy = include_str!("../../plugins/plutos-brain/skills/plutos-brain/references/RECIPE.md");
    assert_eq!(copy.replace("\r\n", "\n"), recipe.replace("\r\n", "\n"));
}

#[test]
fn bulk_index_preserves_order_errors_and_external_changes() {
    let base = folder("bulk");
    let root = base.join("project");
    let dir = root.join(".plutos/brain");
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| ok(plutos(&root, &base.join("cache"), args));
    for i in 0..320 {
        let item = json!({"kind":"decision","id":format!("id{i}"),"text":format!("calibration token{i:04}")});
        fs::write(dir.join(format!("{i:04}.json")), item.to_string()).unwrap();
    }
    fs::write(dir.join("bad.json"), "{").unwrap();
    fs::write(
        dir.join("replacement.json"),
        json!({"id":"new","kind":"decision","text":"revised rule","supersedes":"id2"}).to_string(),
    )
    .unwrap();
    let state = run(&["check"]);
    assert_eq!(state["unreadable"].as_array().unwrap().len(), 1);
    assert_eq!(state["records"], 320);
    assert_eq!(run(&["recall", "token0319"])["matches"][0]["id"], "id319");
    fs::remove_file(dir.join("0319.json")).unwrap();
    assert!(
        !run(&["recall", "token0319"])["matches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "decision"),
        "A removed identifier must not resolve to a neighboring number"
    );
    fs::write(
        dir.join("0001.json"),
        json!({"kind":"decision","id":"id1","text":"changedthreshold"}).to_string(),
    )
    .unwrap();
    assert_eq!(
        run(&["recall", "changedthreshold"])["matches"][0]["id"],
        "id1"
    );
    assert_eq!(run(&["check"])["records"], 319);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_nested_checkout_cannot_read_or_write_its_parents_memory() {
    let base = folder("nested-checkout");
    let root = base.join("outer");
    let nested = root.join("vendor/tool");
    let sub = nested.join("src/deep");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir(nested.join(".git")).unwrap();
    let cache = base.join("cache");
    let in_dir = |dir: &Path, args: &[&str]| ok(plutos(dir, &cache, args));
    in_dir(&root, &["init"]);
    in_dir(&root, &["remember", "The outside color is blue"]);
    assert_eq!(in_dir(&sub, &["recall", "color"])["matches"], json!([]));
    in_dir(&sub, &["remember", "The inside color is orange"]);
    let local = in_dir(&nested, &["recall", "color"]);
    assert!(local.to_string().contains("orange"));
    assert!(!local.to_string().contains("blue"));
    assert!(
        !in_dir(&root, &["recall", "color"])
            .to_string()
            .contains("orange")
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_shared_temp_root_is_never_the_implicit_project() {
    let base = folder("temp-boundary");
    let sub = base.join("sample");
    #[cfg(unix)]
    let temp = {
        let alias = base.join("temp-alias");
        std::os::unix::fs::symlink(&base, &alias).unwrap();
        alias
    };
    #[cfg(not(unix))]
    let temp = base.clone();
    fs::create_dir_all(base.join(".plutos/brain")).unwrap();
    fs::create_dir(&sub).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .current_dir(&sub)
        .env("TMPDIR", &temp)
        .env("TMP", &temp)
        .env("TEMP", &temp)
        .env("PLUTOS_CACHE", base.join("cache"))
        .args(["remember", "The local preference stays here"])
        .output()
        .unwrap();
    ok(out);
    assert_eq!(fs::read_dir(base.join(".plutos/brain")).unwrap().count(), 0);
    assert!(sub.join(".plutos/brain").is_dir());
    fs::remove_dir_all(base).unwrap();
}

#[cfg(unix)]
#[test]
fn an_empty_read_only_git_mount_is_not_a_shared_memory_store() {
    use std::os::unix::fs::PermissionsExt;
    let base = folder("mount");
    let parent = base.join("projects");
    let marker = parent.join(".git");
    let child = parent.join("private");
    let cache = base.join("cache");
    fs::create_dir_all(&marker).unwrap();
    fs::create_dir_all(&child).unwrap();
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o555)).unwrap();
    ok(plutos(
        &child,
        &cache,
        &["remember", "The local rule stays inside this workspace"],
    ));
    assert!(!parent.join(".plutos").exists());
    assert!(child.join(".plutos/brain").is_dir());
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o700)).unwrap();
    fs::remove_dir_all(base).unwrap();
}
