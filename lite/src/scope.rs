//! Function ranges in masked source. Offsets always refer to the original UTF-8 file.
use std::ops::Range;

/// Skip nested arguments, defaults and object literals. Stop on an outer delimiter.
fn boundary(s: &str, marks: &[u8]) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.bytes().enumerate() {
        if depth == 0 && marks.contains(&c) {
            return Some(i);
        }
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return None,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
    }
    // EOF also terminates a balanced line expression.
    (depth == 0 && marks.contains(&b'\n')).then_some(s.len())
}

/// Given the definition line from the graph, isolate its body, excluding the signature.
pub fn body(file: &str, code: &str, start: usize, name: &str) -> Option<Range<usize>> {
    let source = code.get(start..)?;
    let line = source.lines().next()?;
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let (pos, _) = line.match_indices(name).find(|(i, _)| {
        !line[..*i].ends_with(ident) && !line[*i + name.len()..].starts_with(ident)
    })?;
    let keyword = line[..pos].split_whitespace().next_back().unwrap_or("");
    if matches!(
        keyword,
        "class"
            | "struct"
            | "enum"
            | "record"
            | "interface"
            | "trait"
            | "type"
            | "protocol"
            | "object"
    ) {
        return None;
    }
    let ext = file.rsplit('.').next()?;
    let mut tail = source[pos + name.len()..].trim_start();
    let assigned = tail.starts_with(['=', ':']);
    if assigned {
        tail = tail[1..].trim_start();
        if let Some(rest) = tail.strip_prefix("async").filter(|r| !r.starts_with(ident)) {
            tail = rest.trim_start();
        }
    }
    let function = assigned && tail.starts_with("function");
    if function || tail.starts_with('<') {
        let i = tail.find(['(', ';', '{', '\n'])?;
        tail = &tail[i..];
    }
    if tail.starts_with('(') {
        let close = boundary(&tail[1..], b")")?;
        tail = &tail[close + 2..];
    } else if assigned && tail.starts_with(ident) {
        tail = tail.trim_start_matches(ident);
    } else {
        return None;
    }

    if matches!(ext, "py" | "gd") {
        let colon = boundary(tail, b":\n;")?;
        let rest = tail[colon..].strip_prefix(':')?;
        let lo = code.len() - rest.len();
        let indent = line.len() - line.trim_start().len();
        let mut end = lo;
        for (i, l) in rest.split_inclusive('\n').enumerate() {
            if i > 0 && !l.trim().is_empty() && l.len() - l.trim_start().len() <= indent {
                break;
            }
            end += l.len();
            if i == 0 && !l.trim().is_empty() {
                break;
            }
        }
        return Some(lo..end);
    }

    tail = tail.trim_start();
    if tail.starts_with(':') {
        tail = tail[boundary(tail, b"{=;\n}")?..].trim_start();
    }
    if let Some(expr) = tail.strip_prefix("=>") {
        tail = expr.trim_start();
        if !tail.starts_with('{') {
            let lo = code.len() - tail.len();
            return Some(lo..lo + boundary(tail, b";,\n})]")?);
        }
    } else if assigned && !function {
        return None;
    }
    if !tail.starts_with('{') {
        let i = boundary(tail, b"{;=\n}")?;
        tail = tail[i..].trim_start();
    }
    let rest = tail.strip_prefix('{')?;
    let lo = code.len() - rest.len();
    Some(lo..lo + boundary(rest, b"}")?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_stops_before_siblings() {
        for (file, code) in [
            (
                "m.js",
                "function run(x = init({})) { if (x) { hit() } } other()",
            ),
            ("m.ts", "const run = (x: T): void => hit(x); other()"),
            ("m.ts", "const run = x => { hit(x) }; other()"),
            ("m.js", "const run = x => hit(x)"),
            ("m.rs", "fn run() -> bool\n{ hit() } fn other() {}"),
            (
                "m.rs",
                "pub fn run<T>(\n x:T\n) -> Option<T> { hit(x) } fn other(){}",
            ),
            (
                "m.py",
                "    def run(\n        x=init(),\n    ) -> None:\n        hit(x)\n\n    other()",
            ),
            (
                "m.gd",
                "func run() -> void:\n\thit()\nfunc other():\n\tpass",
            ),
        ] {
            let s = &code[body(file, code, 0, "run").unwrap()];
            assert!(
                s.contains("hit(") && !s.contains("other") && !s.contains("init"),
                "{file} {s}"
            );
        }
        for code in [
            "class run { f(){ hit() }}",
            "run(): void; other() {}",
            "function run(){",
            "const run = x => hit(\nother()",
        ] {
            assert_eq!(body("m.ts", code, 0, "run"), None);
        }
    }
}
