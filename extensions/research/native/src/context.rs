//! Optional host binding. Only the host environment can select the executable.
//! This module has no transport, snapshot writer or approval API.
use serde_json::{Value, json};
use std::{
    env,
    path::Path,
    process::{Command, Stdio},
};

fn lookup(bin: &Path, root: &Path, command: &[&str], query: &str) -> Option<Value> {
    let output = Command::new(bin)
        .args(command)
        .arg("--root")
        .arg(root)
        .arg(query)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.len() > 512 * 1024 {
        return None;
    }
    let v: Value = serde_json::from_slice(&output.stdout).ok()?;
    v["matches"].as_array()?;
    Some(v)
}

pub fn check(root: &Path, query: &str) -> Value {
    let Some(bin) = env::var_os("PLUTOS_CONTEXT_BIN") else {
        return json!({"status":"unbound"});
    };
    let bin = Path::new(&bin);
    if !bin.is_absolute() || !bin.is_file() || query.trim_start().starts_with('-') {
        return json!({"status":"unavailable"});
    }
    let memory = lookup(bin, root, &["recall"], query);
    let brain = lookup(bin, root, &["brain", "search"], query);
    let mut rows = Vec::new();
    for result in [&memory, &brain].into_iter().flatten() {
        for row in result["matches"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| matches!(r["kind"].as_str(), Some("decision" | "brain" | "claim")))
            .take(3)
        {
            let Some(body) = row["text"].as_str() else {
                continue;
            };
            rows.push(
                json!({"id":row["id"],"kind":row["kind"],"file":row["file"],"line":row["line"],
                "text":body.chars().take(600).collect::<String>()}),
            );
        }
    }
    json!({"status":if memory.is_some() && brain.is_some(){"checked"}else{"incomplete"},
        "linked":brain.as_ref().map(|b|&b["linked"]),"matches":rows,
        "notice":"Private candidates. Verify current scope and original sources. Never forward them to a provider."})
}

// A project decision can pause general discovery for review. It cannot prove a public fact.
pub fn decision(context: &Value, query: &str) -> bool {
    let phrase = query.trim().to_lowercase();
    context["status"] == "checked"
        && phrase.split_whitespace().count() >= 2
        && context["matches"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| {
                v["kind"] == "decision"
                    && v["text"].as_str().is_some_and(|s| {
                        s.to_lowercase().match_indices(&phrase).any(|(i, _)| {
                            let s = s.to_lowercase();
                            let word = |c: char| c.is_alphanumeric() || c == '_';
                            !s[..i].ends_with(word) && !s[i + phrase.len()..].starts_with(word)
                        })
                    })
            })
}

#[test]
fn only_complete_project_phrases_pause_discovery() {
    let mut c =
        json!({"status":"checked","matches":[{"kind":"decision","text":"Use orange buttons."}]});
    assert!(decision(&c, "Orange buttons"));
    assert!(!decision(&c, "orange button"));
    assert!(!decision(&c, "buttons"));
    c["status"] = json!("incomplete");
    assert!(!decision(&c, "orange buttons"));
}
