use crate::graph::{self, Result};
use serde_json::{Value, json};
use std::path::Path;

fn definition(line: &str, symbol: &str) -> bool {
    let mut declaration = false;
    for token in line
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
        .filter(|s| !s.is_empty())
    {
        if token == symbol {
            return declaration
                || line.contains(&format!("{symbol}(")) && !line.contains(['.', '=']);
        }
        declaration = matches!(
            token,
            "fn" | "function"
                | "def"
                | "func"
                | "class"
                | "struct"
                | "interface"
                | "const"
                | "var"
                | "let"
                | "enum"
                | "type"
        );
    }
    false
}
pub fn snippet(root: &Path, args: &[String]) -> Result<Value> {
    let [file, key] = args else {
        return Err("Expected a path and a line number or symbol".into());
    };
    if !graph::valid(file) || !graph::source(file) || file.ends_with(".json") {
        return Err("Expected a relative script path".into());
    }
    let mut path = root.to_path_buf();
    for part in file.split('/') {
        path.push(part);
        if graph::link(&path.symlink_metadata().map_err(|e| e.to_string())?) {
            return Err("Linked path".into());
        }
    }
    let s = graph::read_small(&path, 4_000_000).ok_or("Cannot read source")?;
    let lines: Vec<_> = s.lines().collect();
    let start = if let Ok(n) = key.parse::<usize>() {
        n.checked_sub(1)
            .filter(|i| *i < lines.len())
            .ok_or("Invalid line")?
    } else {
        lines
            .iter()
            .position(|line| definition(line, key))
            .ok_or("Definition not found. Try a line number.")?
    };
    let mut depth = 0;
    let mut block = false;
    let mut excerpt = vec![];
    let indentation = lines[start].len() - lines[start].trim_start().len();
    for (i, line) in lines.iter().enumerate().skip(start).take(42) {
        if i > start
            && file.ends_with(".py")
            && !line.trim().is_empty()
            && line.len() - line.trim_start().len() <= indentation
        {
            break;
        }
        excerpt.push(format!(
            "{}: {}",
            i + 1,
            line.chars().take(240).collect::<String>()
        ));
        for c in line.chars() {
            if c == '{' {
                depth += 1;
                block = true
            } else if c == '}' {
                depth -= 1
            }
        }
        if (block && depth <= 0) || (i > start && file.ends_with(".lua") && line.trim() == "end") {
            break;
        }
    }
    Ok(json!({"file":file,"start":start+1,"lines":excerpt,"heuristic":true}))
}
