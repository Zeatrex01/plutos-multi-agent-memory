//! Code without its comments and texts, so that a name inside them is not taken for code.

/// How a language writes comments and texts.
struct Style {
    /// `//` and `/* */`.
    slash: bool,
    hash: bool,
    /// `--`, in Lua also `--[[ ]]`.
    dash: bool,
    /// Texts between three quotes.
    triple: bool,
    backtick: bool,
    /// `/regex/` and `${code}` inside a backtick text.
    script: bool,
    lua: bool,
    rust: bool,
    /// `@"C:\"`, where a backslash is a plain character.
    verbatim: bool,
}
fn style(ext: &str) -> Style {
    let script = matches!(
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
    );
    let hash = matches!(ext, "py" | "gd" | "rb" | "sh" | "php" | "tscn" | "tres");
    let lua = matches!(ext, "lua" | "luau");
    Style {
        slash: !lua && !matches!(ext, "py" | "gd" | "rb" | "sh" | "tscn" | "tres"),
        hash,
        dash: lua || ext == "sql",
        triple: matches!(
            ext,
            "py" | "gd" | "kt" | "java" | "swift" | "scala" | "dart" | "cs"
        ),
        backtick: script || ext == "go" || ext == "luau",
        script,
        lua,
        rust: ext == "rs",
        verbatim: ext == "cs",
    }
}
/// Whether a slash after this code starts a regular expression and not a division.
fn regex_place(code: &[u8]) -> bool {
    let code = code.trim_ascii_end();
    match code.last() {
        None => true,
        Some(c) if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$') || *c > 127 => {
            let start = code
                .iter()
                .rposition(|c| !c.is_ascii_alphanumeric() && !matches!(c, b'_' | b'$'))
                .map_or(0, |i| i + 1);
            matches!(
                &code[start..],
                b"return"
                    | b"typeof"
                    | b"case"
                    | b"in"
                    | b"of"
                    | b"do"
                    | b"else"
                    | b"void"
                    | b"throw"
                    | b"await"
                    | b"yield"
            )
        }
        Some(c) => !matches!(c, b')' | b']' | b'}' | b'<' | b'"' | b'\'' | b'`'),
    }
}
/// The end of a regular expression that starts at `at`, if it closes on its line.
fn regex_end(b: &[u8], at: usize) -> Option<usize> {
    let mut class = false;
    let mut i = at + 1;
    while i < b.len() && b[i] != b'\n' {
        match b[i] {
            b'\\' => i += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(i + 1),
            _ => {}
        }
        i += 1;
    }
    None
}
/// The end of a text in quotes that starts at `at`, if it closes on its line.
fn quote_end(b: &[u8], at: usize) -> Option<usize> {
    let mut i = at + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1 + usize::from(b[i + 1..].starts_with(b"\r\n")),
            b'\n' => return None,
            c if c == b[at] => return Some(i + 1),
            _ => {}
        }
        i += 1;
    }
    None
}
fn find(b: &[u8], from: usize, end: &[u8]) -> usize {
    b.get(from..)
        .and_then(|rest| memchr::memmem::find(rest, end))
        .map_or(b.len(), |n| from + n + end.len())
}
/// The source with comments and texts blanked. Every byte keeps its place and lines keep their
/// ends, so a position in one is a position in the other. Quotes stay. Of a page, only its scripts
/// are code.
pub fn code(file: &str, source: &str) -> String {
    let ext = file.rsplit('.').next().unwrap_or("");
    let b = source.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    if matches!(ext, "html" | "htm" | "vue" | "svelte") {
        let lower = source.to_ascii_lowercase();
        let l = lower.as_bytes();
        while out.len() < b.len() {
            let from = out.len();
            let tag = find(l, from, b"<script");
            let open = find(l, tag, b">");
            blank(b, open, &mut out);
            let close = memchr::memmem::find(&l[open..], b"</script").map_or(b.len(), |n| open + n);
            scan(&b[..close], &style(ext), &mut out);
        }
    } else {
        scan(b, &style(ext), &mut out)
    }
    // Only whole characters are kept or blanked, so this cannot fail.
    String::from_utf8(out).unwrap_or_else(|_| source.to_string())
}
fn blank(b: &[u8], to: usize, out: &mut Vec<u8>) {
    for &c in &b[out.len()..to.max(out.len())] {
        out.push(if c == b'\n' || c == b'\r' { c } else { b' ' })
    }
}
/// Blanks what stands between the first and the last `edge` bytes of a text.
fn text(b: &[u8], to: usize, edge: usize, out: &mut Vec<u8>) {
    let from = out.len();
    let edge = edge.min((to - from) / 2);
    out.extend_from_slice(&b[from..from + edge]);
    blank(b, to - edge, out);
    if b[to - edge..to].is_ascii() {
        out.extend_from_slice(&b[to - edge..to])
    } else {
        blank(b, to, out)
    }
}
fn scan(b: &[u8], s: &Style, out: &mut Vec<u8>) {
    // Open braces inside each `${` of a backtick text that is still open.
    let mut nested: Vec<usize> = vec![];
    // Where the code of this part starts: what came before a script is not its left side.
    let part = out.len();
    while out.len() < b.len() {
        let i = out.len();
        let rest = &b[i..];
        let mut template = false;
        match rest[0] {
            b'/' if s.slash && rest.starts_with(b"//") => {
                blank(
                    b,
                    memchr::memchr(b'\n', rest).map_or(b.len(), |n| i + n),
                    out,
                );
                continue;
            }
            b'/' if s.slash && rest.starts_with(b"/*") => {
                blank(b, find(b, i + 2, b"*/"), out);
                continue;
            }
            b'/' if s.script && regex_place(&out[part..]) => {
                if let Some(end) = regex_end(b, i) {
                    text(b, end, 1, out);
                    continue;
                }
            }
            b'#' if s.hash && !(i > 0 && b[i - 1] == b'$') && !rest.starts_with(b"#[") => {
                blank(
                    b,
                    memchr::memchr(b'\n', rest).map_or(b.len(), |n| i + n),
                    out,
                );
                continue;
            }
            b'-' if s.dash && rest.starts_with(b"--") => {
                let end = if s.lua && rest.starts_with(b"--[[") {
                    find(b, i, b"]]")
                } else {
                    memchr::memchr(b'\n', rest).map_or(b.len(), |n| i + n)
                };
                blank(b, end, out);
                continue;
            }
            b'[' if s.lua && rest.starts_with(b"[[") => {
                text(b, find(b, i, b"]]"), 2, out);
                continue;
            }
            b'"' | b'\'' if s.triple && rest.starts_with(&[rest[0]; 3]) => {
                text(b, find(b, i + 3, &[rest[0]; 3]), 3, out);
                continue;
            }
            b'"' if s.verbatim && i > 0 && (b[i - 1] == b'@' || i > 1 && &b[i - 2..i] == b"@$") => {
                let mut end = find(b, i + 1, b"\"");
                while b.get(end) == Some(&b'"') {
                    end = find(b, end + 1, b"\"")
                }
                text(b, end, 1, out);
                continue;
            }
            b'"' if s.rust => {
                let hashes = out[part..].iter().rev().take_while(|c| **c == b'#').count();
                let raw = out[part..].len() > hashes && out[i - hashes - 1] == b'r';
                let end = if raw {
                    let mut mark = vec![b'"'];
                    mark.resize(hashes + 1, b'#');
                    find(b, i + 1, &mark)
                } else {
                    let mut end = i + 1;
                    while end < b.len() && b[end] != b'"' {
                        end += 1 + usize::from(b[end] == b'\\')
                    }
                    (end + 1).min(b.len())
                };
                text(b, end, 1, out);
                continue;
            }
            // `'a` is a lifetime, `'a'` a character.
            b'\'' if s.rust => {
                let end = quote_end(b, i).filter(|end| {
                    rest[1..].starts_with(b"\\")
                        || std::str::from_utf8(&b[i + 1..end - 1])
                            .is_ok_and(|t| t.chars().count() == 1)
                });
                if let Some(end) = end {
                    text(b, end, 1, out);
                    continue;
                }
            }
            b'"' | b'\'' => {
                if let Some(end) = quote_end(b, i) {
                    text(b, end, 1, out);
                    continue;
                }
            }
            b'`' if s.script => {
                out.push(b'`');
                template = true
            }
            b'`' if s.backtick => {
                text(b, find(b, i + 1, b"`"), 1, out);
                continue;
            }
            b'{' => {
                if let Some(depth) = nested.last_mut() {
                    *depth += 1
                }
            }
            b'}' => match nested.last_mut() {
                Some(0) => {
                    nested.pop();
                    out.push(b' ');
                    template = true
                }
                Some(depth) => *depth -= 1,
                None => {}
            },
            _ => {}
        }
        if !template {
            out.push(rest[0]);
            continue;
        }
        // Inside a backtick text up to its end or the next `${`.
        let mut end = out.len();
        while end < b.len() && b[end] != b'`' && !b[end..].starts_with(b"${") {
            end += 1 + usize::from(b[end] == b'\\')
        }
        let end = end.min(b.len());
        blank(b, end, out);
        if b.get(end) == Some(&b'`') {
            out.push(b'`')
        } else if end < b.len() {
            blank(b, end + 2, out);
            nested.push(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::code;
    fn check(file: &str, source: &str, expected: &str) {
        assert_eq!(code(file, source), expected, "{source}");
    }
    #[test]
    fn comments_and_texts_are_blanked_in_place() {
        check("a.js", "a('b') // c\nd", "a(' ')     \nd");
        check("a.js", "/* é\n*/x", "     \n  x");
        check(
            "a.js",
            "x = `a ${ b({c: '}'}) } d` + e",
            "x = `     b({c: ' '})    ` + e",
        );
        check("a.js", "`a\n${`b${c}`}`;d", "` \n  `   c ` `;d");
        check(
            "a.js",
            "a = /[/'\"]/g; b = c / d / e",
            "a = /     /g; b = c / d / e",
        );
        check("a.js", "it's open(", "it's open(");
        check("a.py", "x = '''a\nb''' # c", "x = ''' \n '''    ");
        check(
            "a.lua",
            "a = [[b]] --[[ c\n]] d -- e",
            "a = [[ ]]       \n   d     ",
        );
        check(
            "a.rs",
            "fn a<'b>(c: &'b str) { 'd'; r#\"\"e\"# }",
            "fn a<'b>(c: &'b str) { ' '; r#\"   # }",
        );
        check("a.cs", "@\"C:\\\"; x", "@\"   \"; x");
        check(
            "a.html",
            "<p>it's</p><script>a('b')</script>c'",
            &format!("{}a(' '){}", " ".repeat(19), " ".repeat(11)),
        );
        check("a.js", "'open", "'open");
        check("a.js", "`open ${", "`       ");
    }
}
