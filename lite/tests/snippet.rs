use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn folder(name: &str) -> PathBuf {
    let root = env::temp_dir().join(format!("plutos-snippet-{name}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    root
}
/// The snippet, or nothing when no definition is found.
fn snippet(root: &Path, file: &str, symbol: &str) -> Option<Value> {
    let out = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .args(["snippet", root.to_str().unwrap(), file, symbol])
        .env("PLUTOS_CACHE", "off")
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| serde_json::from_slice(&out.stdout).unwrap())
}
/// Every listed symbol is found on its line, or not found when the line is 0.
fn check(name: &str, file: &str, source: &str, expected: &[(&str, u64)]) {
    let root = folder(name);
    fs::write(root.join(file), source).unwrap();
    for (symbol, line) in expected {
        let found = snippet(&root, file, symbol).map_or(0, |v| v["start"].as_u64().unwrap());
        assert_eq!(found, *line, "{symbol} in {file}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn script_methods_with_a_dot_or_equals_sign_are_found() {
    check(
        "js",
        "game.js",
        r#"class Door {
  tick(dt) { this.open(dt); this.shut(1); if (this.lock(2)) { return; } }
  open(speed = 1.5) { this.y += speed; }
  shut() { this.y = 0; } lock(n) { return n === this.key; }
  static async load(url = "a) {", { size = 2 } = {}) { return fetch(url); }
  get height() { return this.h; }
  #hide(a = 1) { this.a = a; }
  slide = (x) => { this.x = x; };
  wide(
    a = 1,
    b = Math.max(1, 2)
  ) {
  }
}
const kit = { swing: function (a) { return a.b; }, turn: async x => x.y, knock(a) { return a.b; } };
Door.prototype.ring = function (n) { this.n = n; };
kit.missing(1.5);
const n = kit.other(2) + 1;
"#,
        &[
            ("tick", 2),
            ("open", 3),
            ("shut", 4),
            ("lock", 4),
            ("load", 5),
            ("height", 6),
            ("hide", 7),
            ("slide", 8),
            ("wide", 9),
            ("swing", 15),
            ("turn", 15),
            ("knock", 15),
            ("ring", 16),
            ("missing", 0),
            ("other", 0),
        ],
    );
}

#[test]
fn typed_methods_with_a_dot_or_equals_sign_are_found() {
    check(
        "ts",
        "game.ts",
        "class Door {\n  go() { this.open(1); }\n  open(speed: number = 1.5): Promise<Kit.Bar> { return this.x; }\n}\n",
        &[("open", 3)],
    );
    check(
        "cs",
        "Door.cs",
        "class Door {\n    void Update() { Open(1.5f); var k = new Kit(2) { A = 1 }; }\n    public float Speed(float x = 1f) => x * this.rate;\n    void Open(Unity.Vector3 at)\n    {\n        this.at = at;\n    }\n    public Kit(int a) : base(a.b) { this.a = a; }\n}\n",
        &[("Open", 4), ("Speed", 3), ("Kit", 8)],
    );
    check(
        "cpp",
        "door.cpp",
        "void Door::open(float s = 1.5f) const { this->s = s; }\n",
        &[("open", 1)],
    );
}

#[test]
fn functions_with_an_owner_before_the_name_are_found() {
    check(
        "lua",
        "door.luau",
        "door.open(1)\nfunction Door.open(s) return s.x end\nfunction Door:shut() self.y = 0 end\nDoor.lock = function(n) return n end\n",
        &[("open", 2), ("shut", 3), ("lock", 4)],
    );
    check(
        "go",
        "door.go",
        "func (d *Door) Open(w http.Writer) error {\n}\n",
        &[("Open", 1)],
    );
    check(
        "kt",
        "door.kt",
        "Column(a) {\n}\nfun Door.open(s: Float = 1.5f) = s.x\n",
        &[("open", 3)],
    );
}

#[test]
fn a_definition_wins_over_an_earlier_call_and_a_plain_declaration_still_counts() {
    check(
        "calls",
        "game.js",
        "draw(1);\n// draw(a) { old }\nif (ready) draw(2);\nfunction draw(a) {\n}\n",
        &[("draw", 4)],
    );
    check(
        "header",
        "door.h",
        "void open(int speed);\n",
        &[("open", 1)],
    );
}

#[test]
fn a_cut_line_says_so() {
    let root = folder("cut");
    let exact = format!("//{}", "é".repeat(238));
    let long = format!("//{}", "é".repeat(251));
    fs::write(root.join("a.js"), format!("{exact}\n{long}\n")).unwrap();
    let lines = snippet(&root, "a.js", "1").unwrap()["lines"].clone();
    assert_eq!(lines[0], format!("1: {exact}"));
    assert_eq!(
        lines[1],
        format!("2: //{} [cut: 13 more characters]", "é".repeat(238))
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lookup_lists_methods() {
    let root = folder("lookup");
    fs::write(
        root.join("door.js"),
        "class Door {\n  openWide(a = 1) { if (a) { this.x = a; } }\n  shutFast = (x) => x.y;\n}\nkit.callOnly(1.5);\nlog(`Now callOnly (x): ${a}`);\n",
    )
    .unwrap();
    fs::write(
        root.join("kit.lua"),
        "function Kit:swingHard(a) self.a = a end\n",
    )
    .unwrap();
    let lookup = |name: &str| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .args(["lookup", root.to_str().unwrap(), name])
            .env("PLUTOS_CACHE", "off")
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["matches"].clone()
    };
    for (name, file, symbol) in [
        ("openWide", "door.js", "openWide"),
        ("shut", "door.js", "shutFast"),
        ("swingHard", "kit.lua", "swingHard"),
    ] {
        assert_eq!(lookup(name)[0]["file"], file, "{name}");
        assert_eq!(lookup(name)[0]["symbols"], serde_json::json!([symbol]));
    }
    assert_eq!(lookup("callOnly"), serde_json::json!([]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_snippet_ends_with_the_body_or_says_where_to_go_on() {
    let root = folder("next");
    let long = "  step();\n".repeat(60);
    fs::write(
        root.join("a.js"),
        format!("class A {{\n  open(\n    a = {{}},\n    b = 1.5\n  ) {{\n    this.a = a;\n  }}\n  run() {{\n{long}  }}\n}}\n"),
    )
    .unwrap();
    let open = snippet(&root, "a.js", "open").unwrap();
    assert_eq!(open["lines"].as_array().unwrap().len(), 6);
    assert!(open.get("next").is_none());
    let run = snippet(&root, "a.js", "run").unwrap();
    assert_eq!(run["lines"].as_array().unwrap().len(), 42);
    assert_eq!(run["next"], 50);
    fs::remove_dir_all(root).unwrap();
}
