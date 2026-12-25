use serde_json::{Value, json};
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

/// A file, a name and a source where `>>` marks the line that defines it, if one does.
const PLACES: &[(&str, &str, &str)] = &[
    (
        "a.mjs",
        "hero",
        r#"const el = `<div class="hero">`;
const o = { type: "hero" };
foo.hero(1);
hero(2);
if (hero(3)) x();
export class Page {
>>  hero(x = 1) {
    return x;
  }
}"#,
    ),
    (
        "a.mjs",
        "wear",
        r#"import { wear } from "./x.mjs";
wear(1);
await wear(2);
const a = b ? wear(3) : { c: 1 };
x = y
  ? z
  : wear(1)
const q = { r: 1 };"#,
    ),
    (
        "a.mjs",
        "honour",
        r#"const { honour, wear } = kit;
honour(1);
const api = {
>>  honour: async (who) => {
  },
};"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"const s = {
  hero,
  wear,
};
function (hero) {}
list.map(hero => hero.x);
new Map([[hero, 1]]);"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"let hero = null;
hero = make();
function hero2() {}
>>export function hero() {}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"// function hero() {}
/* class hero {
 hero() {
*/
>>const hero = 4;"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"const h = {
>>  'hero': function () {},
};"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"const h = {
>>  get hero() { return 1 },
};"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"class A {
  static #x = 1;
>>  static async *hero(a) {
  }
}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"class A {
>>  hero = (a) => a;
}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"class A {
>>  hero(
    a,
    b,
  ) {
  }
}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"const r = /hero() {/;
const t = `
hero() {
}
function hero() {}
`;
hero()
const z = {}"#,
    ),
    (
        "a.ts",
        "hero",
        r#"interface A {
>>  hero(a: string): void;
}
"#,
    ),
    (
        "a.ts",
        "hero",
        r#"class A {
  hero(a: string): void;
>>  hero(a: any): { b: number } {
  }
}
"#,
    ),
    (
        "a.ts",
        "hero",
        r#"import type { hero } from 'x';
let a: hero = 1;
>>export type hero<T> = T[];"#,
    ),
    (
        "a.ts",
        "hero",
        r#">>export const hero: Handler<A> = async (a) => {
};"#,
    ),
    (
        "a.tsx",
        "Hero",
        r#"<Hero a={1} />;
const p = <p>Don't</p>;
>>export default function Hero({ a, b }: Props) {
}"#,
    ),
    (
        "a.tsx",
        "Hero",
        r#">>const Hero = React.memo(function Hero() {
});"#,
    ),
    (
        "a.cs",
        "Hero",
        r#"var x = new Hero(1);
x.Hero(2);
>>public override string? Hero(int a) => a.ToString();"#,
    ),
    (
        "a.cs",
        "Hero",
        r#"var s = @"C:\";
>>public async Task<List<int>> Hero(int a)
{
}"#,
    ),
    (
        "a.cs",
        "Hero",
        r#"Hero(1);
return Hero(2);
await Hero(3);"#,
    ),
    (
        "a.java",
        "hero",
        r#"hero(1);
>>private static <T> Map<String, T> hero(T a) throws X {
}"#,
    ),
    (
        "a.cpp",
        "hero",
        r#"int x = hero(1);
hero(2);
int hero(int a);
>>int Foo::hero(int a) const {
}"#,
    ),
    (
        "a.h",
        "hero",
        r#">>int hero(int a);
"#,
    ),
    (
        "a.c",
        "hero",
        r#"hero(a);
foo(hero);
x = hero(b);"#,
    ),
    (
        "a.go",
        "Hero",
        r#"x.Hero()
>>func (d *Door) Hero(a int) error {
}"#,
    ),
    (
        "a.go",
        "Hero",
        r#"x := Hero{}
>>type Hero struct {
}"#,
    ),
    (
        "a.rs",
        "hero",
        r#"hero(1);
>>pub const fn hero<'a>(x: &'a str) -> u8 {
}"#,
    ),
    (
        "a.rs",
        "hero",
        r#"use a::hero;
let x = hero(1);"#,
    ),
    (
        "a.py",
        "hero",
        r#"hero(1)
"""
def hero(): pass
"""
# def hero()
>>async def hero(self):
  pass"#,
    ),
    (
        "a.lua",
        "hero",
        r#"hero(1)
-- function hero()
>>function Door:hero(a)
end"#,
    ),
    (
        "a.lua",
        "hero",
        r#"--[[
function hero()
]]
>>local function hero(a)
end"#,
    ),
    (
        "a.gd",
        "hero",
        r#"hero(1)
signal x
>>func hero(a: int) -> void:
	pass"#,
    ),
    (
        "a.kt",
        "hero",
        r#"hero(1)
>>private fun String.hero(a: Int): Int = 1"#,
    ),
    (
        "a.swift",
        "hero",
        r#"hero(1)
>>public func hero(_ a: Int) {
}"#,
    ),
    (
        "a.rb",
        "hero",
        r#"hero 1
>>def self.hero(a)
end"#,
    ),
    (
        "a.php",
        "hero",
        r#"$this->hero(1);
>>public static function hero($a) {
}"#,
    ),
    (
        "a.dart",
        "hero",
        r#"hero(1);
>>Future<void> hero({int a = 1}) async {
}"#,
    ),
    (
        "a.html",
        "hero",
        r#"<style>.hero { }</style>
<div class="hero" onclick="hero()">it's</div>
<script>
hero();
>>function hero() {}
</script>"#,
    ),
    (
        "a.vue",
        "hero",
        r#"<template><p class="hero">Don't</p></template>
<script>
export default { methods: {
>>  hero(a) {
  }
}}
</script>"#,
    ),
    (
        "a.mjs",
        "Kit.hero",
        r#"class Door {
  hero() {}
}
class Kit {
>>  hero() {}
}"#,
    ),
    (
        "a.mjs",
        "hero()",
        r#"hero();
>>function hero() {}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"x = a / b; y = "c/d"; hero(1)
>>window.hero = function () {}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"switch (a) { case hero: b(); }
label: hero(1);
return { hero: hero(2), a: { b: 1 } };"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"const x = cond ? hero : function () {};
foo(hero, () => {});"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"if (a) hero(x)
{ let b }
else hero(2)
for (const y of hero(1)) {
}"#,
    ),
    (
        "a.mjs",
        "hero",
        r#"const a = 1,
>>  hero = () => 2;"#,
    ),
    ("a.mjs", "$hero", r#">>const $hero = (x) => x;"#),
    (
        "a.mjs",
        "öde",
        r#"öde(1);
>>function öde() {}"#,
    ),
];

#[test]
fn a_name_in_a_call_a_text_or_a_comment_is_not_shown_as_its_definition() {
    let root = folder("places");
    let mut wrong = vec![];
    for (i, (file, symbol, source)) in PLACES.iter().enumerate() {
        let file = format!("f{i}{file}");
        fs::write(root.join(&file), source.replace(">>", "")).unwrap();
        let expected = source.lines().position(|l| l.starts_with(">>"));
        let found = snippet(&root, &file, symbol).map(|v| v["start"].as_u64().unwrap() as usize);
        if found != expected.map(|n| n + 1) {
            wrong.push(format!(
                "{file} {symbol}: {found:?}, not {expected:?}\n{source}"
            ))
        }
    }
    let _ = fs::remove_dir_all(&root);
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn a_missing_definition_says_where_the_name_is_used_and_twins_are_named() {
    let root = folder("missing");
    fs::write(root.join("a.js"), "wear(1);\n// wear\nlet b = wear;\n").unwrap();
    fs::write(
        root.join("b.js"),
        "a = {\n  open() {},\n};\nb = {\n  open() {},\n};\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .args(["snippet", root.to_str().unwrap(), "a.js", "wear"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.contains("not found") && error.contains("line 1, 3."),
        "{error}"
    );
    let found = snippet(&root, "b.js", "open").unwrap();
    assert_eq!((&found["start"], &found["also"]), (&json!(2), &json!([5])));
    let _ = fs::remove_dir_all(&root);
}
