mod context;
mod graph;
mod protocol;
use graph::{Graph, Result};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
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
    g.refresh(root)?;
    match verb {
        "index" | "callers" | "impact" => g.query(args, verb == "impact"),
        "lookup" => context::lookup(g, &args.join(" ")),
        "search" => context::search(g, root, &args.join(" ")),
        "context" => Ok(context::brief(g, root, &args.join(" "))),
        _ => Err("Unknown command".into()),
    }
}
fn run() -> Result<()> {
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
    if args.len() < 2 {
        println!(
            "plutos-lite {}\nUsage: plutos-lite index|callers|impact|lookup|search|context|mcp ROOT [PATHS or QUERY]\n       plutos-lite hook < event.json",
            env!("CARGO_PKG_VERSION")
        );
        return if args.is_empty() || args[0].starts_with('-') {
            Ok(())
        } else {
            Err("Missing root".into())
        };
    }
    let root = project(Path::new(&args[1]))?;
    if args[0] == "mcp" {
        return protocol::serve(&root);
    }
    let mut g = Graph::default();
    let value = execute(&mut g, &root, &args[0], &args[2..])?;
    println!("{value}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2)
    }
}
