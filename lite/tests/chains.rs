//! Check CLI answers at the level of individual source lines, in both directions.
use serde::Deserialize;
use std::{env, fs, path::PathBuf, process::Command};

struct Project(PathBuf);

impl Project {
    fn new(id: &str, files: &[(&str, &str)]) -> Self {
        let root = env::temp_dir().join(format!("plutos-chain-{id}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (file, text) in files {
            fs::write(root.join(file), text).unwrap();
        }
        Self(root)
    }

    fn expect(&self, query: &str, expected: &[(usize, &str, &str, usize, &str, &str)]) {
        #[derive(Deserialize)]
        struct Edge {
            caller: String,
            callee: String,
            file: String,
            line: usize,
            target: String,
            depth: usize,
        }
        #[derive(Deserialize)]
        struct Response {
            matches: Vec<Edge>,
        }
        let output = Command::new(env!("CARGO_BIN_EXE_plutos"))
            .arg("lookup")
            .arg(&self.0)
            .arg(query)
            .env("PLUTOS_CACHE", "off")
            .output()
            .unwrap();
        assert!(output.status.success(), "{query}: {output:?}");
        let response: Response = serde_json::from_slice(&output.stdout).unwrap();
        let mut actual: Vec<_> = response
            .matches
            .iter()
            .map(|e| {
                (
                    e.depth,
                    e.file.as_str(),
                    e.caller.as_str(),
                    e.line,
                    e.target.as_str(),
                    e.callee.as_str(),
                )
            })
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected, "{query}");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn imported_calls_and_reverse_impact_keep_the_call_site() {
    let project = Project::new(
        "imports",
        &[
            (
                "hit.js",
                "import { updateHealth } from './life.js';\nexport function applyDamage() {\n  updateHealth();\n}\n",
            ),
            (
                "life.js",
                "export function updateHealth() {\n  checkDeath();\n}\nfunction checkDeath() {\n  gameOver();\n}\nfunction gameOver() {}\n",
            ),
            (
                "idle.js",
                "import { updateHealth } from './life.js';\nfunction idle() {\n  // updateHealth();\n  return 'updateHealth()';\n}\n",
            ),
        ],
    );
    project.expect(
        "chain:applyDamage",
        &[
            (1, "hit.js", "applyDamage", 3, "life.js", "updateHealth"),
            (2, "life.js", "updateHealth", 2, "life.js", "checkDeath"),
            (3, "life.js", "checkDeath", 5, "life.js", "gameOver"),
        ],
    );
    project.expect(
        "impact:gameOver",
        &[
            (1, "life.js", "checkDeath", 5, "life.js", "gameOver"),
            (2, "life.js", "updateHealth", 2, "life.js", "checkDeath"),
            (3, "hit.js", "applyDamage", 3, "life.js", "updateHealth"),
        ],
    );
    project.expect("chain:gameOver", &[]);
    project.expect("impact:applyDamage", &[]);
}

#[test]
fn cycle_closes_once() {
    let project = Project::new(
        "loop",
        &[(
            "turn.js",
            "function tick() { step(); }\nfunction step() { tick(); }\n",
        )],
    );
    project.expect(
        "chain:tick",
        &[
            (1, "turn.js", "tick", 1, "turn.js", "step"),
            (2, "turn.js", "step", 2, "turn.js", "tick"),
        ],
    );
}

#[test]
fn python_dedent_ends_the_caller() {
    let project = Project::new(
        "indent",
        &[(
            "run.py",
            "def start():\n    if ready:\n        finish()\n\nfinish()\n\ndef finish():\n    pass\n",
        )],
    );
    project.expect(
        "impact:finish",
        &[(1, "run.py", "start", 3, "run.py", "finish")],
    );
}

#[test]
fn rust_blocks_do_not_absorb_the_next_function() {
    let project = Project::new(
        "rust",
        &[(
            "src.rs",
            "fn draw() {\n    if visible { paint(); }\n}\nfn skip() { /* paint(); */ }\nfn paint() {}\n",
        )],
    );
    project.expect(
        "impact:paint",
        &[(1, "src.rs", "draw", 2, "src.rs", "paint")],
    );
    project.expect("chain:skip", &[]);
}

#[test]
fn missing_or_ambiguous_roots_do_not_guess() {
    let project = Project::new(
        "ambiguous",
        &[
            (
                "a.js",
                "function localA() { refresh(); }\nfunction refresh() { localA(); }\n",
            ),
            (
                "b.js",
                "function localB() { refresh(); }\nfunction refresh() { localB(); }\n",
            ),
        ],
    );
    for query in [
        "chain:missing",
        "impact:missing",
        "chain:refresh",
        "impact:refresh",
    ] {
        project.expect(query, &[]);
    }
}

#[test]
fn qualified_root_and_four_hop_limit() {
    let project = Project::new(
        "limit",
        &[
            ("other.js", "function run() {}\n"),
            (
                "game.js",
                "function run() { a(); }\nfunction a() { b(); }\nfunction b() { c(); }\nfunction c() { d(); }\nfunction d() { e(); }\nfunction e() {}\n",
            ),
        ],
    );
    project.expect("chain:run", &[]);
    let out = Command::new(env!("CARGO_BIN_EXE_plutos"))
        .arg("lookup")
        .arg(&project.0)
        .arg("chain:game.js#run")
        .env("PLUTOS_CACHE", "off")
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["partial"], true);
    assert_eq!(v["matches"].as_array().unwrap().len(), 4);
    assert_eq!(v["matches"][3]["callee"], "d");
}

#[test]
fn nested_body_and_decorator_do_not_leak() {
    let project = Project::new(
        "nested",
        &[(
            "main.py",
            "def wrapper():\n    @decorate()\n    def inner():\n        update()\n    inner()\n    other.update()\ndef update():\n    pass\ndef decorate():\n    pass\n",
        )],
    );
    project.expect(
        "impact:update",
        &[
            (1, "main.py", "inner", 4, "main.py", "update"),
            (2, "main.py", "wrapper", 5, "main.py", "inner"),
        ],
    );
    project.expect("impact:decorate", &[]);
}
