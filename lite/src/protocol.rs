use crate::{Graph, Result, execute};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
};

fn tools(write: bool) -> Value {
    let mut result = json!({"tools":[
    {"name":"plutos_code_lookup","description":"Find a file or declared symbol. For direct file importers, set importersOnly and pass up to 12 exact relative paths.","inputSchema":{"type":"object","properties":{"query":{"anyOf":[{"type":"string"},{"type":"array","items":{"type":"string"},"maxItems":12}]},"importersOnly":{"type":"boolean"}},"required":["query"]}},
    {"name":"plutos_context_for_task","description":"Get a short local project brief and static candidates.","inputSchema":{"type":"object","properties":{"task":{"type":"string"}},"required":["task"]}},
    {"name":"plutos_impact","description":"List direct and transitive dependents of exact project paths.","inputSchema":{"type":"object","properties":{"paths":{"type":"array","items":{"type":"string"},"maxItems":12}},"required":["paths"]}},
    {"name":"plutos_search","description":"Search a short literal in source files. Returns file paths and line numbers.","inputSchema":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}}
    ]});
    let list = result["tools"].as_array_mut().unwrap();
    for (name, desc) in [
        ("plutos_recall", "Search untrusted project records by query"),
        ("session_start", "Recent session handoffs"),
        (
            "plutos_memory_check",
            "Check memory sources and rebuild cache",
        ),
        (
            "plutos_remember",
            "Save a durable decision with owner approval",
        ),
        (
            "session_end",
            "Save a concise session summary with owner approval",
        ),
    ] {
        if !write && matches!(name, "plutos_remember" | "session_end") {
            continue;
        }
        let required = if matches!(name, "session_start" | "plutos_memory_check") {
            vec![]
        } else {
            vec!["text"]
        };
        let mut properties = json!({"text":{"type":"string","maxLength":4096}});
        if name == "plutos_remember" {
            properties["supersedes"] = json!({"type":"string","description":"ID of the active decision this one replaces"});
        }
        list.push(json!({"name":name,"description":desc,"inputSchema":{"type":"object","properties":properties,"required":required}}))
    }
    list.push(json!({"name":"plutos_snippet","description":"Read up to 42 numbered lines by symbol or line, without execution","inputSchema":{"type":"object","properties":{"file":{"type":"string"},"symbol":{"type":"string"}},"required":["file","symbol"]}}));
    result
}
fn call(g: &mut Graph, root: &Path, write: bool, p: &Value) -> Result<String> {
    let a = &p["arguments"];
    let text = a["text"].as_str().unwrap_or("");
    if text.len() > 4096 {
        return Err("Text too long".into());
    }
    match p["name"].as_str() {
        Some("plutos_recall" | "session_start") => {
            return Ok(
                serde_json::to_string(&crate::memory::recall(root, text, false, 6)?).unwrap(),
            );
        }
        Some("plutos_memory_check") => return Ok(crate::memory::check(root, false)?.to_string()),
        Some(name @ ("plutos_remember" | "session_end")) if write => {
            return Ok(crate::memory::write(
                root,
                if name == "session_end" {
                    "session"
                } else {
                    "decision"
                },
                text,
                a["supersedes"]
                    .as_str()
                    .filter(|_| name == "plutos_remember"),
            )?
            .to_string());
        }
        Some("plutos_snippet") => {
            return Ok(crate::script::snippet(
                root,
                &[
                    a["file"].as_str().unwrap_or("").into(),
                    a["symbol"].as_str().unwrap_or("").into(),
                ],
            )?
            .to_string());
        }
        _ => {}
    }
    let (verb, q) = match p["name"].as_str() {
        Some("plutos_code_lookup") => (
            if a["importersOnly"] == true {
                "callers"
            } else {
                "lookup"
            },
            &a["query"],
        ),
        Some("plutos_context_for_task") => ("context", &a["task"]),
        Some("plutos_impact") => ("impact", &a["paths"]),
        Some("plutos_search") => ("search", &a["query"]),
        _ => return Err("Unknown tool".into()),
    };
    let args = if let Some(q) = q.as_str() {
        vec![q.to_owned()]
    } else if matches!(verb, "callers" | "impact") {
        serde_json::from_value::<Vec<String>>(q.clone()).map_err(|_| "Provide exact paths")?
    } else {
        return Err("Expected a string".into());
    };
    let r = execute(g, root, verb, &args)?;
    if verb == "callers" {
        let mut lines = vec![format!(
            "Static file importers (Rust, partial={})",
            r["partial"]
        )];
        for item in r["results"].as_array().unwrap() {
            let users = item["usedBy"].as_array().unwrap();
            let mut names: Vec<_> = users
                .iter()
                .take(32)
                .filter_map(|v| v.as_str()?.rsplit_once(':').map(|t| t.0.to_owned()))
                .collect();
            if users.is_empty() {
                names.push("no resolved importers".into())
            }
            if users.len() > 32 {
                names.push(format!("+{} more", users.len() - 32))
            }
            lines.push(format!(
                "{}: {}",
                item["file"].as_str().unwrap(),
                names.join(", ")
            ));
        }
        return Ok(lines.join("\n"));
    }
    let s = r.to_string();
    if s.len() > 32000 {
        return Err("Result too large. Narrow the query.".into());
    }
    Ok(s)
}
fn reply(g: &mut Graph, root: &Path, write: bool, m: &Value) -> Option<Value> {
    let id = m.get("id")?;
    let result = match m["method"].as_str() {
        Some("initialize") => {
            let v = m["params"]["protocolVersion"]
                .as_str()
                .filter(|v| {
                    matches!(
                        *v,
                        "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                    )
                })
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":v,"capabilities":{"tools":{}},"serverInfo":{"name":"plutos","version":env!("CARGO_PKG_VERSION")}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => tools(write),
        Some("tools/call") => {
            let r = call(g, root, write, &m["params"]);
            json!({"isError":r.is_err(),"content":[{"type":"text","text":r.unwrap_or_else(|e|e)}]})
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
            );
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(root: &Path, write: bool) -> Result<()> {
    let mut graph = Graph::default();
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    loop {
        let mut raw = Vec::new();
        let n = (&mut input)
            .take(1_048_577)
            .read_until(b'\n', &mut raw)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if n > 1_048_576 {
            return Err("RPC message too large".into());
        }
        let response = match serde_json::from_slice(&raw) {
            Ok(m) => reply(&mut graph, root, write, &m),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(v) = response {
            writeln!(out, "{v}")
                .and_then(|_| out.flush())
                .map_err(|e| e.to_string())?
        }
    }
    Ok(())
}
