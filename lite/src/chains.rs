//! On-demand call candidates. The file graph remains unchanged.
use crate::{
    graph::{self, Graph, Result},
    mask, scope,
};
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path};

fn language(file: &str) -> &str {
    if graph::script(file) {
        "js"
    } else {
        file.rsplit('.').next().unwrap_or("")
    }
}

pub fn trace(g: &Graph, root: &Path, query: &str, reverse: bool) -> Result<Value> {
    let (path, name) = query
        .rsplit_once('#')
        .map_or((None, query), |(f, n)| (Some(f), n));
    let ident = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    if name.is_empty() || !name.chars().all(ident) || name.len() > 96 {
        return Err("Supply a function name or relative/file#name".into());
    }
    let mut partial = g.partial;
    let mut nodes = Vec::new();
    let mut names: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut edges = Vec::new();
    let mut bytes = 0;
    // Keep borrowed names and locations only. Discard each masked file before reading the next.
    for f in g.names() {
        let defs = g.definitions(f);
        if defs.is_empty() {
            continue;
        }
        if defs.len() >= 2000 {
            partial = true
        }
        let Some(text) = graph::read_small(&root.join(f), 4_000_000) else {
            partial = true;
            continue;
        };
        bytes += text.len();
        if bytes > 64_000_000 || nodes.len() + defs.len() > 50000 {
            partial = true;
            break;
        }
        let code = mask::code(f, &text);
        let mut next = defs.iter().peekable();
        let mut stack = Vec::new();
        let mut offset = 0;
        for (row, line) in code.split_inclusive('\n').enumerate() {
            while let Some((symbol, _, r)) = next.peek()
                && *r as usize == row
            {
                next.next();
                if let Some(body) = scope::body(f, &code, offset, symbol) {
                    let id = nodes.len();
                    nodes.push((f, symbol, row + 1));
                    names.entry(symbol).or_default().push(id);
                    stack.push((id, body));
                }
            }
            // A decorator on a nested definition belongs to its declaration.
            if f.ends_with(".py") && line.trim_start().starts_with('@') {
                offset += line.len();
                continue;
            }
            for (mark, _) in line.match_indices('(') {
                let pos = offset + mark;
                while stack.last().is_some_and(|(_, span)| span.end <= pos) {
                    stack.pop();
                }
                let Some((caller, span)) = stack.last() else {
                    break;
                };
                if pos < span.start {
                    continue;
                }
                let before = code[span.start..pos].trim_end();
                let head = before.trim_end_matches(ident);
                let word = &before[head.len()..];
                if word.is_empty()
                    || word.len() > 96
                    || head.trim_end().ends_with('.')
                    || head.trim_end().ends_with("::")
                {
                    continue;
                }
                if edges.len() >= 100000 {
                    partial = true;
                    break;
                }
                let gap = &code[span.start + before.len()..pos];
                let call_row = row + 1 - memchr::memchr_iter(b'\n', gap.as_bytes()).count();
                edges.push((*caller, word.to_string(), call_row));
            }
            offset += line.len();
        }
    }
    let roots: Vec<_> = names
        .get(name)
        .into_iter()
        .flatten()
        .copied()
        .filter(|&id| path.is_none_or(|p| nodes[id].0 == p))
        .collect();
    if roots.len() != 1 {
        return Ok(
            json!({"matches":[],"partial":partial,"status":if roots.is_empty(){"missing"}else{"ambiguous"},
        "candidates":roots.iter().take(12).map(|&i|nodes[i].0).collect::<Vec<_>>()}),
        );
    }
    let start = roots[0];
    let mut graph = vec![Vec::new(); nodes.len()];
    for (caller, word, line) in edges {
        let Some(ids) = names.get(word.as_str()) else {
            continue;
        };
        if ids.len() > 64 {
            partial = true;
            continue;
        }
        let file = nodes[caller].0;
        let mut candidates = ids.iter().copied().filter(|&i| nodes[i].0 == file);
        let callee = if let Some(local) = candidates.next() {
            if candidates.next().is_some() {
                continue;
            }
            local
        } else {
            let [id] = ids[..] else { continue };
            let target = nodes[id].0;
            if language(file) != language(target)
                || graph::script(file) && !g.out.get(file).is_some_and(|v| v.contains(target))
            {
                continue;
            }
            id
        };
        let (from, to) = if reverse {
            (callee, caller)
        } else {
            (caller, callee)
        };
        graph[from].push((to, line));
    }
    let mut matches = vec![];
    let mut seen = vec![false; nodes.len()];
    seen[start] = true;
    let mut queue = vec![(start, 0)];
    let mut i = 0;
    'walk: while let Some(&(id, d)) = queue.get(i) {
        i += 1;
        let links = &mut graph[id];
        links.sort_unstable();
        links.dedup_by_key(|e| e.0);
        for &(other, line) in links.iter() {
            if d == 4 || matches.len() == 64 {
                partial = true;
                break 'walk;
            }
            let (src, dst) = if reverse { (other, id) } else { (id, other) };
            let (file, caller, _) = nodes[src];
            let (target, callee, row) = nodes[dst];
            let basis = if file == target {
                "local"
            } else if g.out.get(file).is_some_and(|v| v.contains(target)) {
                "import"
            } else {
                "nameOnly"
            };
            matches.push(json!({
                "caller":caller,"callee":callee,"file":file,"target":target,
                "line":line,"targetLine":row,"depth":d+1,"basis":basis
            }));
            if !seen[other] {
                seen[other] = true;
                queue.push((other, d + 1))
            }
        }
    }
    Ok(
        json!({"matches":matches,"partial":partial,"file":nodes[start].0,"line":nodes[start].2,"status":"candidates"}),
    )
}
