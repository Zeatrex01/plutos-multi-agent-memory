use crate::graph::{self, Result};
use crate::mask;
use serde_json::{Value, json};
use std::path::Path;

/// How much of a source line is shown.
const LINE: usize = 240;
/// How many source lines a snippet shows.
const LINES: usize = 42;
/// How many definitions are kept for one file.
const MAX_METHODS: usize = 2000;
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
// From here on `source` and `line` are code from `mask::code`: no comments, no words in quotes.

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
            _ => {}
        }
        i += 1;
    }
    None
}
/// JavaScript and its kin, where only a return type can stand between parameters and body.
fn web(file: &str) -> bool {
    let ext = file.rsplit('.').next().unwrap_or("");
    bare_methods(file) && !matches!(ext, "cs" | "java" | "c" | "h" | "cpp" | "hpp" | "dart")
}
/// Whether a body follows a parameter list, possibly after a return type or a modifier.
fn has_body(rest: &str, web: bool) -> bool {
    // `open(door): Door {` has a type, `ready ? open(door) : {` a second answer.
    let typed = rest.starts_with(':');
    let rest = rest.trim_start();
    if rest.starts_with('{') || rest.starts_with("=>") {
        return true;
    }
    let word = rest.split(|c| !ident(c)).next().unwrap_or("");
    let more = typed
        || !web && rest.starts_with([':', '-'])
        || !web
            && matches!(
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
    if let Some(rest) = text
        .strip_prefix("function")
        .or_else(|| text.strip_prefix("class"))
    {
        return !rest.starts_with(ident);
    }
    let rest = match after_parameters(text) {
        Some(rest) => rest,
        None if text.starts_with(ident) => text.trim_start_matches(ident),
        None => return false,
    };
    let rest = rest.trim_start();
    rest.starts_with("=>") || rest.starts_with(':') && has_body(rest, true)
}
/// Whether `symbol` is defined where it stands, from the text before it on its line and all after it.
fn defines(file: &str, before: &str, after: &str) -> bool {
    let head = before.rsplit([';', '{', '}']).next().unwrap_or("");
    let head = head.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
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
    // `ready ? open : () => {}` picks a value, it does not name one.
    let choice = rest.starts_with(':') && head.contains('?');
    if !choice && value.is_some_and(function_value) {
        return true;
    }
    let head = head.trim_end();
    let place = head.is_empty()
        || head.starts_with('@')
        || head.ends_with("::")
        // `String? open(`, not `door ? open(door) : {`
        || head.strip_suffix('?').is_some_and(|h| h.ends_with(ident))
        || head.ends_with(|c| ident(c) || matches!(c, ',' | '>' | ']' | '*' | '&' | '#'));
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
    !head.contains(" = ") && after_parameters(rest).is_some_and(|r| has_body(r, web(file)))
}
/// How sure it is that a place defines a name, best first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    /// A function, a method or a type.
    Code,
    /// A variable or constant.
    Value,
    /// A declaration without a body: a prototype, an interface member.
    Declared,
    /// A name taken out of an object: `const { open } = door`.
    Taken,
}
/// The word right before a name, when nothing but spaces stands between them.
fn word_before(before: &str) -> &str {
    let text = before.trim_end();
    // `function* open`
    let text = text.strip_suffix('*').unwrap_or(text).trim_end();
    if text.len() == before.len() {
        return "";
    }
    &text[text.trim_end_matches(ident).len()..]
}
/// What stands where `symbol` was found: `before` it on its line, and all `after` it.
fn place(file: &str, before: &str, after: &str) -> Option<Place> {
    let ext = file.rsplit('.').next().unwrap_or("");
    let web = web(file);
    let rest = after.trim_start();
    match word_before(before) {
        "fn" | "function" | "def" | "func" | "class" | "interface" | "enum" => {
            return Some(Place::Code);
        }
        "fun" if ext == "kt" => return Some(Place::Code),
        "struct" | "trait" | "union" | "record" | "protocol" | "object" | "mixin"
        | "class_name"
            if !web =>
        {
            return Some(Place::Code);
        }
        "type" if !web || rest.starts_with(['=', '<']) => return Some(Place::Code),
        "const" | "var" | "let" | "val" | "mut" | "static" | "local" | "final" => {
            // `let open: Handler = () => {`
            let typed = rest
                .strip_prefix(':')
                .map(|t| t.split([';', '\n']).next().unwrap_or(""))
                .and_then(|t| Some(&t[t.find(" = ")? + 3..]))
                .map(|v| &after[v.as_ptr() as usize - after.as_ptr() as usize..]);
            let value = rest.strip_prefix('=').or(typed);
            if value.is_some_and(function_value) || defines(file, before, after) {
                return Some(Place::Code);
            }
            return Some(Place::Value);
        }
        _ => {}
    }
    if defines(file, before, after) {
        // `function walk(list, skip = () => false)`: a default, not the function itself.
        let open = before.matches('(').count() > before.matches(')').count();
        return Some(if open && rest.starts_with('=') {
            Place::Value
        } else {
            Place::Code
        });
    }
    let head = before.rsplit([';', '{', '}']).next().unwrap_or("").trim();
    // `int open(int door);`, `open(door: Door): void;`
    if bare_methods(file) && rest.starts_with('(') {
        let end = after_parameters(rest)?
            .split('\n')
            .next()
            .unwrap_or("")
            .trim();
        let typed = head.chars().all(|c| {
            ident(c) || c.is_whitespace() || (if web { "<>[]@" } else { "<>[],*&?.:@" }).contains(c)
        });
        let spoken = head.split(|c| !ident(c)).any(|w| {
            matches!(
                w,
                "return"
                    | "await"
                    | "new"
                    | "throw"
                    | "else"
                    | "yield"
                    | "case"
                    | "do"
                    | "typeof"
                    | "void"
            ) && (web || w != "void")
        });
        let ends =
            end.ends_with([';', ',']) || end.ends_with(|c: char| ident(c) || c == '>' || c == ']');
        let declared = if web {
            end.starts_with(':') && ends
        } else {
            !head.is_empty()
                && !head.ends_with(['.', ',', ':'])
                && (end.starts_with(';') || end.starts_with("const") || end.starts_with('='))
        };
        if typed && !spoken && declared {
            return Some(Place::Declared);
        }
    }
    let opener = before.trim_start();
    let opener = opener.strip_prefix("export ").unwrap_or(opener);
    let taken = ["const", "let", "var"].iter().any(|w| {
        opener
            .strip_prefix(w)
            .is_some_and(|t| t.trim_start().starts_with(['{', '[']) && !t.contains(['=', '}', ']']))
    });
    (taken && !rest.starts_with(':')).then_some(Place::Taken)
}
/// A syntactic call site, not a claim about the receiver or runtime dispatch.
/// The caller passes masked source, so quotes and comments cannot supply a name.
pub fn call_line(file: &str, line: &str, source: &str, offset: usize, name: &str) -> bool {
    line.match_indices(name).any(|(i, _)| {
        let before = &line[..i];
        let after = &source[offset + i + name.len()..];
        // Reserved words can also be property names (deprecate.function()).
        if web(file)
            && matches!(
                name,
                "function"
                    | "if"
                    | "while"
                    | "for"
                    | "switch"
                    | "catch"
                    | "with"
                    | "return"
                    | "throw"
                    | "typeof"
                    | "void"
                    | "new"
            )
            && !source[..offset + i].trim_end().ends_with('.')
        {
            return false;
        }
        if before.trim().is_empty()
            && matches!(
                word_before(&source[..offset + i]),
                "fn" | "function" | "func" | "def" | "fun" | "class"
            )
        {
            return false;
        }
        let after = if web(file) {
            after.strip_prefix("?.").unwrap_or(after)
        } else {
            after
        };
        let rest = after.trim_start();
        if before.ends_with(ident) || !rest.starts_with('(') {
            return false;
        }
        // Inline typed signatures can end with a closing interface brace.
        if web(file)
            && !before.contains('?')
            && after_parameters(rest).is_some_and(|s| s.trim_start().starts_with(':'))
        {
            return false;
        }
        place(file, before, after).is_none()
    })
}

/// Every line that defines a name, with how sure that is. `text` is the source as written,
/// `source` its code.
fn places(file: &str, text: &str, source: &str, symbol: &str) -> Vec<(Place, usize)> {
    let mut found = vec![];
    let mut starts = vec![0];
    starts.extend(memchr::memchr_iter(b'\n', source.as_bytes()).map(|n| n + 1));
    for (at, _) in source.match_indices(symbol) {
        let line = starts.partition_point(|s| *s <= at) - 1;
        let (before, after) = (&source[starts[line]..at], &source[at + symbol.len()..]);
        if before.ends_with(ident) || after.starts_with(ident) {
            continue;
        }
        if let Some(place) = place(file, before, after) {
            found.push((place, line))
        }
    }
    // `'open': function (`, `Door['open'] = (x) =>`: the name is a text there.
    for quote in ['\'', '"'] {
        for (at, name) in text.match_indices(&format!("{quote}{symbol}{quote}")) {
            let rest = source.get(at + name.len()..).unwrap_or("").trim_start();
            let rest = rest.strip_prefix(']').unwrap_or(rest).trim_start();
            if source[at..].starts_with(quote)
                && rest.strip_prefix([':', '=']).is_some_and(function_value)
            {
                found.push((Place::Code, starts.partition_point(|s| *s <= at) - 1))
            }
        }
    }
    found.sort_by_key(|(place, line)| (*line, *place));
    found.dedup_by_key(|(_, line)| *line);
    found
}
/// Words that can stand before the keyword of a definition.
pub fn modifier(word: &str) -> bool {
    matches!(
        word,
        "local"
            | "private"
            | "protected"
            | "internal"
            | "export"
            | "default"
            | "async"
            | "pub"
            | "public"
            | "static"
            | "abstract"
            | "final"
            | "sealed"
            | "partial"
            | "open"
            | "override"
            | "data"
            | "const"
            | "unsafe"
            | "declare"
            | "pub(crate)"
            | "suspend"
    )
}
/// The functions, methods and types a file defines, each with its line, counted from 0.
/// `source` is code from `mask::code`.
pub fn definitions(file: &str, source: &str) -> Vec<(String, usize)> {
    let mut found: Vec<(String, usize)> = vec![];
    let owners = ["lua", "luau", "go", "kt", "rb"];
    let ext = file.rsplit('.').next().unwrap_or("");
    let marks = bare_methods(file) || owners.contains(&ext);
    for (row, line) in source.lines().enumerate() {
        if found.len() >= MAX_METHODS {
            break;
        }
        let known = found.len();
        // `function open`, `class Door`, `pub fn open`: a keyword at the start of the line.
        let mut words = line.split_whitespace().take(6);
        let keyword = words.find(|w| !modifier(w)).unwrap_or("");
        if matches!(
            keyword,
            "function"
                | "function*"
                | "class"
                | "fn"
                | "func"
                | "fun"
                | "def"
                | "interface"
                | "enum"
                | "struct"
                | "trait"
                | "type"
                | "record"
                | "protocol"
                | "object"
        ) {
            let at = keyword.as_ptr() as usize - line.as_ptr() as usize + keyword.len();
            let name = line[at..].trim_start();
            let name = &name[..name.len() - name.trim_start_matches(ident).len()];
            let after = &line[name.as_ptr() as usize - line.as_ptr() as usize + name.len()..];
            let plain = keyword != "type" && keyword != "record" && keyword != "object"
                || after.trim_start().starts_with(['=', '<', '{', '(', ':'])
                || after.starts_with(' ');
            // `function Door:open(`, `func (d *Door) Open(` are found by their parenthesis below.
            if !name.is_empty() && name.len() <= 96 && plain && !after.starts_with(['.', ':']) {
                found.push((name.to_string(), row))
            }
        }
        if !marks {
            continue;
        }
        let start = line.as_ptr() as usize - source.as_ptr() as usize;
        let b = line.as_bytes();
        for mark in memchr::memchr3_iter(b'(', b'=', b':', b) {
            // Most marks are calls and comparisons: drop them before the closer look.
            if b[mark] == b'(' {
                if after_parameters(&source[start + mark..]).is_none_or(|r| !has_body(r, web(file)))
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
                || found[known..].iter().any(|n| n.0 == name)
                || !defines(file, head, after)
            {
                continue;
            }
            found.push((name.to_string(), row));
        }
    }
    found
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
/// Says that no definition was found, and where the name is used.
fn missing(code: &str, symbol: &str) -> String {
    let used: Vec<_> = code
        .lines()
        .enumerate()
        .filter(|(_, line)| line.split(|c| !ident(c)).any(|w| w == symbol))
        .map(|(i, _)| (i + 1).to_string())
        .take(8)
        .collect();
    if used.is_empty() {
        "Definition not found, and the code of this file does not use the name.".into()
    } else {
        format!(
            "Definition not found. The name is used on line {}. Try a line number.",
            used.join(", ")
        )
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
        let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
        if graph::link(&meta) {
            return Err("Linked path".into());
        }
        if meta.is_dir() && crate::memory::boundary_at(&path) {
            return Err("Outside the connected project".into());
        }
    }
    let s = graph::read_small(&path, 4_000_000).ok_or("Cannot read source")?;
    let lines: Vec<_> = s.lines().collect();
    if key.is_empty() {
        return Err("Expected a line number or symbol".into());
    }
    let code = mask::code(file, &s);
    let number = key.parse::<usize>().ok();
    let mut others = vec![];
    // `Door.open()`, `Door::open`, `Door#open`: the last part is the name.
    let whole = key.trim().trim_end_matches("()");
    let split = whole.rfind(['.', ':', '#']).filter(|at| *at > 0);
    let (owner, symbol) = split.map_or(("", whole), |at| {
        (whole[..at].trim_end_matches(':'), &whole[at + 1..])
    });
    let start = if let Some(n) = number {
        n.checked_sub(1)
            .filter(|i| *i < lines.len())
            .ok_or("Invalid line")?
    } else {
        if symbol.is_empty() {
            return Err("Expected a line number or symbol".into());
        }
        let mut found = places(file, &s, &code, symbol);
        let best = found.iter().map(|f| f.0).min();
        found.retain(|f| Some(f.0) == best);
        let owner = owner.rsplit(['.', ':', '#']).next().unwrap_or("");
        let within = |line: usize| {
            lines[line].contains(&format!("{owner}."))
                || lines[line].contains(&format!("{owner}::"))
        };
        let from = if owner.is_empty() {
            None
        } else {
            places(file, &s, &code, owner).first().map(|f| f.1)
        };
        let first = found
            .iter()
            .position(|f| !owner.is_empty() && within(f.1))
            .or_else(|| found.iter().position(|f| from.is_some_and(|o| f.1 >= o)))
            .unwrap_or(0);
        if found.is_empty() {
            return Err(missing(&code, symbol));
        }
        let start = found.remove(first).1;
        others = found.iter().take(8).map(|f| f.1 + 1).collect();
        start
    };
    let coded: Vec<_> = code.lines().collect();
    // Braces in a parameter list, as in `open(size = {}) {`, are not the body.
    let body = coded[start]
        .match_indices(symbol)
        .map(|(at, _)| at)
        .find(|at| {
            let line = coded[start];
            !line[..*at].ends_with(ident) && !line[at + symbol.len()..].starts_with(ident)
        })
        .filter(|_| number.is_none())
        .map(|at| coded[start].as_ptr() as usize - code.as_ptr() as usize + at + symbol.len())
        .and_then(|at| after_parameters(code[at..].trim_start_matches([' ', '=', ':'])))
        .map_or(0, |rest| code.len() - rest.len());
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
            && (file.ends_with(".py") || file.ends_with(".gd"))
            && !line.trim().is_empty()
            && line.len() - line.trim_start().len() <= indentation
        {
            break;
        }
        excerpt.push(format!("{}: {}", i + 1, shown(line)));
        let line = coded[i];
        let at = line.as_ptr() as usize - code.as_ptr() as usize;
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
        if (block && depth <= 0)
            || (i > start
                && (file.ends_with(".lua") || file.ends_with(".luau") || file.ends_with(".rb"))
                && line.trim_end() == format!("{}end", &line[..indentation.min(line.len())]))
        {
            break;
        }
    }
    let mut result = json!({"file":file,"start":start+1,"lines":excerpt,"heuristic":true});
    // Other lines that define the same name just as well.
    if !others.is_empty() {
        result["also"] = json!(others)
    }
    // The line to go on from when the limit, not the end of the code, stopped the excerpt.
    if let Some(next) = next {
        result["next"] = json!(next)
    }
    Ok(result)
}
