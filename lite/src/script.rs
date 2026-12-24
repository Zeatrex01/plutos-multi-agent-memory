use crate::graph::{self, Result};
use serde_json::{Value, json};
use std::path::Path;

/// How much of a source line is shown.
const LINE: usize = 240;
/// How many source lines a snippet shows.
const LINES: usize = 42;
/// How many method names are kept for one file.
const MAX_METHODS: usize = 400;
/// How far a parameter list is followed to its closing parenthesis, in bytes.
const PARAMETERS: usize = 4000;

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
/// Languages where a method needs no keyword: `draw(x) {` or `void Draw(int x) {`.
fn bare_methods(file: &str) -> bool {
    let ext = file.rsplit('.').next().unwrap_or("");
    matches!(
        ext,
        "js" | "jsx"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "mts"
            | "cts"
            | "vue"
            | "svelte"
            | "html"
            | "htm"
            | "cs"
            | "java"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "dart"
    )
}
/// The text after the parenthesis that closes the one `text` starts with.
fn after_parameters(text: &str) -> Option<&str> {
    let b = text.as_bytes();
    if b.first() != Some(&b'(') {
        return None;
    }
    let end = b.len().min(PARAMETERS);
    let (mut i, mut depth) = (0, 0);
    while i < end {
        match b[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[i + 1..]);
                }
            }
            quote @ (b'\'' | b'"' | b'`') => {
                i += 1;
                while i < end && b[i] != quote {
                    if b[i] == b'\n' && quote != b'`' {
                        return None;
                    }
                    i += 1 + usize::from(b[i] == b'\\');
                }
            }
            b'/' if b[i + 1..].starts_with(b"/") => {
                i += memchr::memchr(b'\n', &b[i..])?;
            }
            b'/' if b[i + 1..].starts_with(b"*") => {
                i += memchr::memmem::find(&b[i..], b"*/")? + 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}
/// Whether a body follows a parameter list, possibly after a return type or a modifier.
fn has_body(rest: &str) -> bool {
    let rest = rest.trim_start();
    if rest.starts_with('{') || rest.starts_with("=>") {
        return true;
    }
    let word = rest.split(|c| !ident(c)).next().unwrap_or("");
    let more = rest.starts_with(':')
        || rest.starts_with("->")
        || matches!(
            word,
            "const" | "override" | "noexcept" | "final" | "throws" | "where" | "async" | "sync"
        );
    let head = rest.split(';').next().unwrap_or("");
    more && (head.contains('{') || head.contains("=>"))
}
/// Whether a value is a function: `function (`, `(x) =>`, `x =>`, with or without `async`.
fn function_value(text: &str) -> bool {
    let text = text.trim_start();
    let text = text
        .strip_prefix("async")
        .filter(|t| !t.starts_with(ident))
        .unwrap_or(text)
        .trim_start();
    if let Some(rest) = text.strip_prefix("function") {
        return !rest.starts_with(ident);
    }
    let rest = match after_parameters(text) {
        Some(rest) => rest,
        None if text.starts_with(ident) => text.trim_start_matches(ident),
        None => return false,
    };
    let rest = rest.trim_start();
    rest.starts_with("=>") || rest.starts_with(':') && has_body(rest)
}
/// Whether `symbol` is defined where it stands, from the text before it on its line and all after it.
fn defines(file: &str, before: &str, after: &str) -> bool {
    let head = before.rsplit([';', '{', '}']).next().unwrap_or("");
    let head = head.rsplit("*/").next().unwrap_or("");
    let head = head.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
    if head.contains("//") || head.starts_with("/*") || head.starts_with("* ") {
        return false;
    }
    // Inside a string: `"Now open (x): {`. A very long line is judged by its last statement.
    let quoted = if before.len() > PARAMETERS {
        head
    } else {
        before
    };
    if ['"', '\'', '`']
        .iter()
        .any(|q| quoted.matches(*q).count() % 2 == 1)
    {
        return false;
    }
    let words = || head.split(|c| !ident(c)).filter(|w| !w.is_empty());
    let keyword = |w: &str| matches!(w, "function" | "func" | "fun" | "fn" | "def");
    let rest = after.trim_start();
    // `function Door:open(`, `func (d *Door) Open(`, `def self.open(`, `fun Door.open(`
    if rest.starts_with('(') && words().any(keyword) {
        let name = head.rsplit(char::is_whitespace).next().unwrap_or("");
        let owner = name.is_empty() || name.ends_with(['.', ':']);
        let start = head[..head.len() - name.len()].trim_end();
        let last = start.rsplit(|c| !ident(c)).next().unwrap_or("");
        let receiver = start.ends_with(')') && head.starts_with("func (");
        if owner && (keyword(last) || receiver) {
            return true;
        }
    }
    // `open = (x) => ...`, `open: function (`, `Door.open = function(`
    let value = rest
        .strip_prefix('=')
        .or_else(|| rest.strip_prefix(':'))
        .filter(|v| !v.starts_with(['=', '>', ':']));
    if value.is_some_and(function_value) {
        return true;
    }
    let head = head.trim_end();
    let place = head.is_empty()
        || head.starts_with('@')
        || head.ends_with("::")
        || head.ends_with(|c| ident(c) || matches!(c, ',' | '>' | ']' | '*' | '&' | '?' | '#'));
    if !place
        || !bare_methods(file)
        || words().any(|w| {
            matches!(
                w,
                "if" | "else" | "while" | "for" | "switch" | "case" | "return" | "await" | "throw"
            )
        })
        || words().next_back() == Some("new")
    {
        return false;
    }
    !head.contains(" = ") && after_parameters(rest).is_some_and(has_body)
}
fn definition(file: &str, source: &str, line: &str, symbol: &str) -> bool {
    let start = line.as_ptr() as usize - source.as_ptr() as usize;
    line.match_indices(symbol).any(|(at, _)| {
        let (before, after) = (&line[..at], &source[start + at + symbol.len()..]);
        if before.ends_with(ident) || after.starts_with(ident) {
            return false;
        }
        let previous = before
            .trim_end_matches(|c| !ident(c))
            .rsplit(|c| !ident(c))
            .next()
            .unwrap_or("");
        matches!(
            previous,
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
        ) || defines(file, before, after)
    })
}
/// Names of the methods in a file that `graph::parse` does not see, because no keyword stands
/// right before them.
pub fn methods(file: &str, source: &str, known: &[String]) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    let owners = ["lua", "luau", "go", "kt", "rb"];
    let ext = file.rsplit('.').next().unwrap_or("");
    if !bare_methods(file) && !owners.contains(&ext) {
        return found;
    }
    for line in source.lines() {
        let start = line.as_ptr() as usize - source.as_ptr() as usize;
        let b = line.as_bytes();
        for mark in memchr::memchr3_iter(b'(', b'=', b':', b) {
            // Most marks are calls and comparisons: drop them before the closer look.
            if b[mark] == b'(' {
                if after_parameters(&source[start + mark..]).is_none_or(|r| !has_body(r))
                    && !owners.contains(&ext)
                {
                    continue;
                }
            } else if !function_value(&source[start + mark + 1..]) {
                continue;
            }
            let before = line[..mark].trim_end();
            let head = before.trim_end_matches(ident);
            let name = &before[head.len()..];
            let after = &source[start + before.len()..];
            if name.is_empty()
                || name.len() > 96
                || name.starts_with(|c: char| c.is_numeric())
                || matches!(
                    name,
                    "if" | "for"
                        | "foreach"
                        | "while"
                        | "switch"
                        | "catch"
                        | "function"
                        | "func"
                        | "fun"
                        | "using"
                        | "lock"
                        | "fixed"
                        | "synchronized"
                        | "try"
                        | "with"
                        | "async"
                        | "return"
                )
                || found.iter().chain(known).any(|n| n == name)
                || !defines(file, head, after)
            {
                continue;
            }
            found.push(name.to_string());
            if found.len() == MAX_METHODS {
                return found;
            }
        }
    }
    found
}
/// A looser match for when no definition is certain, such as a declaration without a body.
fn candidate(line: &str, symbol: &str) -> bool {
    line.contains(&format!("{symbol}("))
        && !line.contains(['.', '='])
        && line.split(|c| !ident(c)).any(|token| token == symbol)
}
/// A line as shown. A cut line says so, because the rest can hold code that matters.
fn shown(line: &str) -> String {
    match line.char_indices().nth(LINE) {
        None => line.to_string(),
        Some((at, _)) => format!(
            "{} [cut: {} more characters]",
            &line[..at],
            line[at..].chars().count()
        ),
    }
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
    if key.is_empty() {
        return Err("Expected a line number or symbol".into());
    }
    let start = if let Ok(n) = key.parse::<usize>() {
        n.checked_sub(1)
            .filter(|i| *i < lines.len())
            .ok_or("Invalid line")?
    } else {
        lines
            .iter()
            .position(|line| definition(file, &s, line, key))
            .or_else(|| lines.iter().position(|line| candidate(line, key)))
            .ok_or("Definition not found. Try a line number.")?
    };
    // Braces in a parameter list, as in `open(size = {}) {`, are not the body.
    let body = lines[start]
        .find(key.as_str())
        .map(|at| lines[start].as_ptr() as usize - s.as_ptr() as usize + at + key.len())
        .and_then(|at| after_parameters(s[at..].trim_start_matches([' ', '=', ':'])))
        .map_or(0, |rest| s.len() - rest.len());
    let mut depth = 0;
    let mut block = false;
    let mut next = None;
    let mut excerpt = vec![];
    let indentation = lines[start].len() - lines[start].trim_start().len();
    for (i, line) in lines.iter().enumerate().skip(start) {
        if i == start + LINES {
            next = Some(i + 1);
            break;
        }
        if i > start
            && file.ends_with(".py")
            && !line.trim().is_empty()
            && line.len() - line.trim_start().len() <= indentation
        {
            break;
        }
        excerpt.push(format!("{}: {}", i + 1, shown(line)));
        let at = line.as_ptr() as usize - s.as_ptr() as usize;
        for (n, c) in line.char_indices() {
            if at + n < body {
                continue;
            }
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
    let mut result = json!({"file":file,"start":start+1,"lines":excerpt,"heuristic":true});
    // The line to go on from when the limit, not the end of the code, stopped the excerpt.
    if let Some(next) = next {
        result["next"] = json!(next)
    }
    Ok(result)
}
