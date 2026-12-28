fn main() {
    println!("cargo:rerun-if-changed=src/rank/forms.rs");
    println!("cargo:rerun-if-changed=src/words.txt");
    println!("cargo:rerun-if-changed=words/tr.txt");
    let builtin = include_str!("src/words.txt");
    let tr = include_str!("words/tr.txt");
    let combined = format!("{builtin}\n{tr}");
    let mut out = String::new();
    index(&mut out, "BUILTIN", builtin, "relate ");
    index(&mut out, "COMBINED", &combined, "relate ");
    index(&mut out, "TURKISH", tr, "tr ");
    let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(dir.join("relations.rs"), out).unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}

#[path = "src/rank/forms.rs"]
mod forms;

// The hook starts a fresh process for each question. Build the read-only
// relation tables once, and keep the original rules for exact comparison.
fn index(out: &mut String, name: &str, text: &str, prefix: &str) {
    use std::fmt::Write;
    let lines: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix(prefix))
        .collect();
    let mut names = std::collections::BTreeSet::new();
    let mut buckets: Vec<Vec<_>> = (0..256).map(|_| Vec::new()).collect();
    for (i, &line) in lines.iter().enumerate() {
        for (raw, form) in forms::parse(line) {
            names.insert(form.name);
            // Use ranges into the original lines. The tables need no pointer
            // relocations for individual spellings when the process starts.
            let start = raw.as_ptr().addr() - line.as_ptr().addr();
            let end = start + raw.len();
            let first_end = end - form.second.map_or(0, |s| s.len() + 1);
            buckets[forms::bucket(form.first)].push([i, form.name.len(), start, first_end, end]);
        }
    }
    let names = names.into_iter().collect::<Vec<_>>();
    writeln!(
        out,
        "static {name}: Index = Index {{ lines: &{lines:?}, names: &{names:?}, buckets: ["
    )
    .unwrap();
    for bucket in buckets {
        writeln!(out, "&{bucket:?},").unwrap();
    }
    writeln!(out, "] }};").unwrap();
}
