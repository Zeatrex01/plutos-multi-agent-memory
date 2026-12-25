mod context;
mod find;
mod graph;
mod mask;
mod memory;
mod notes;
mod protocol;
mod rank;
mod script;
mod usage;
use graph::{Graph, Result};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
const CODE: [&str; 9] = [
    "index",
    "callers",
    "impact",
    "lookup",
    "search",
    "context",
    "snippet",
    "mcp",
    "mcp-write",
];
const HELP: &str = concat!(
    "plutos ",
    env!("CARGO_PKG_VERSION"),
    "\n",
    include_str!("help.txt")
);
fn project(p: &Path) -> Result<PathBuf> {
    let path = fs::canonicalize(p).map_err(|e| e.to_string())?;
    if !path.is_dir()
        || path.parent().is_none()
        || ["HOME", "USERPROFILE"]
            .iter()
            .filter_map(env::var_os)
            .filter_map(|x| fs::canonicalize(x).ok())
            .any(|p| p == path)
    {
        return Err("Select a project directory".into());
    }
    Ok(path)
}
fn execute(g: &mut Graph, root: &Path, verb: &str, args: &[String]) -> Result<Value> {
    if args.iter().any(|q| q.len() > 4096) {
        return Err("Query too long".into());
    }
    if verb != "index" && args.is_empty() {
        return Err("Provide a query or exact project-relative paths".into());
    }
    if verb == "snippet" {
        return script::snippet(root, args);
    }
    // A task brief still carries the memory when the folder is too large for the code graph.
    if let Err(e) = g.refresh(root) {
        if verb != "context" {
            return Err(e);
        }
        g.partial = true;
    }
    match verb {
        "index" | "callers" | "impact" => g.query(args, verb == "impact"),
        "lookup" => context::lookup(g, root, &args.join(" ")),
        "search" => context::search(g, root, &args.join(" ")),
        "context" => Ok(context::brief(g, root, &args.join(" "))),
        _ => Err("Unknown command".into()),
    }
}
fn run() -> Result<()> {
    // The Windows installer sets a running program aside as plutos.old; the next start removes it.
    #[cfg(windows)]
    if let Ok(exe) = env::current_exe() {
        let _ = fs::remove_file(exe.with_file_name("plutos.old"));
    }
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "hook") {
        let mut s = String::new();
        io::stdin()
            .take(1_048_576)
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        if let Ok(event) = serde_json::from_str::<Value>(&s)
            && let Ok(Some(reply)) = context::hook(&event)
        {
            println!("{reply}")
        }
        return Ok(());
    }
    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("plutos {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print!("{HELP}");
        return Ok(());
    }
    let verb = args[0].as_str();
    if matches!(
        verb,
        "remember"
            | "claim"
            | "session-end"
            | "recall"
            | "history"
            | "supersede"
            | "show"
            | "session-start"
            | "init"
            | "check"
    ) {
        let mut rest = &args[1..];
        let dir = if rest.first().is_some_and(|s| s == "--root") {
            let f = rest.get(1).ok_or("Missing root")?;
            rest = &rest[2..];
            f.as_str()
        } else if matches!(verb, "init" | "check" | "session-start") {
            rest.first().map_or("", String::as_str)
        } else {
            ""
        };
        let root = match (dir, verb) {
            ("", "init") => project(Path::new("."))?,
            ("", _) => memory::home(&project(Path::new("."))?),
            _ => project(Path::new(dir))?,
        };
        let reader = memory::session("");
        let fresh =
            matches!(verb, "remember" | "claim") && rest.first().is_some_and(|s| s == "--new");
        if fresh {
            rest = &rest[1..]
        }
        let data = match verb {
            "show" => {
                let found = memory::show(&root, rest.first().ok_or("Expected id")?)?
                    .ok_or("No record with that ID")?;
                if let Some(reader) = &reader {
                    memory::mark(&root, reader, std::slice::from_ref(&found))?;
                }
                found
            }
            "check" | "init" => {
                let mut data = memory::check(&root, verb == "init")?;
                if verb == "init" {
                    let cmd = env::current_exe().map_err(|e| e.to_string())?;
                    data["mcpServers"] = serde_json::json!({"plutos":{"command":graph::plain(&cmd),"args":["mcp",graph::plain(&root)]}});
                    data["guide"] = memory::guide(&root)?;
                }
                data
            }
            "recall" | "history" | "session-start" => {
                let query = if verb == "session-start" {
                    String::new()
                } else {
                    rest.join(" ")
                };
                let found = memory::recall(&root, &query, verb == "history", 8)?;
                let mut data = serde_json::json!({"matches":found});
                if let Some(reader) = &reader {
                    memory::mark(&root, reader, data["matches"].as_array().unwrap())?;
                    if let Some(note) = memory::notice(&root, reader) {
                        data["changed"] = note.into()
                    }
                }
                data
            }
            "supersede" => memory::write(
                &root,
                "decision",
                &rest.get(1..).unwrap_or_default().join(" "),
                Some(rest.first().ok_or("Expected id")?),
                true,
                reader.as_deref(),
            )?,
            _ => memory::write(
                &root,
                match verb {
                    "session-end" => "session",
                    "claim" => "claim",
                    _ => "decision",
                },
                &rest.join(" "),
                None,
                fresh,
                reader.as_deref(),
            )?,
        };
        println!("{data}");
        return Ok(());
    }
    if verb == "usage" {
        println!("{}", usage::run(&args[1..])?);
        return Ok(());
    }
    if verb == "notes" {
        let path = Path::new(args.get(1).ok_or("Missing Markdown file or folder")?);
        let path = if path.is_file() {
            path.to_path_buf()
        } else {
            project(path)?
        };
        println!("{}", notes::search(&path, &args[2..].join(" "))?);
        return Ok(());
    }
    if !CODE.contains(&verb) {
        return Err(format!("Unknown command: {verb}. Run plutos --help."));
    }
    let root = project(Path::new(args.get(1).ok_or("Missing root")?))?;
    if matches!(verb, "mcp" | "mcp-write") {
        return protocol::serve(&root, verb == "mcp-write");
    }
    let mut g = Graph::default();
    let value = execute(&mut g, &root, &args[0], &args[2..])?;
    if let (true, Some(reader)) = (verb == "context", memory::session("")) {
        context::read(&root, &reader, &value)
    }
    println!("{value}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2)
    }
}
