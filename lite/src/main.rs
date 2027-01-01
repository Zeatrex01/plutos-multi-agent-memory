mod activity;
mod bridge;
mod capture;
mod chains;
mod context;
mod find;
mod graph;
mod guide;
mod handoff;
mod lifecycle;
mod mask;
mod memory;
mod notes;
mod protocol;
mod rank;
mod scope;
mod script;
mod usage;
mod wiring;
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
fn execute(g: &mut Graph, root: &Path, home: &Path, verb: &str, args: &[String]) -> Result<Value> {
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
        "context" => Ok(context::brief(g, root, home, &args.join(" "))),
        _ => Err("Unknown command".into()),
    }
}
fn memory_verb(verb: &str) -> bool {
    matches!(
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
    )
}
fn run() -> Result<()> {
    // The Windows installer sets a running program aside as plutos.old; the next start removes it.
    #[cfg(windows)]
    if let Ok(exe) = env::current_exe() {
        let _ = fs::remove_file(exe.with_file_name("plutos.old"));
    }
    let mut args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "hook") {
        let mut s = String::new();
        io::stdin()
            .take(1_048_576)
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        if let Ok(event) = serde_json::from_str::<Value>(&s)
            && let Ok(Some(reply)) = lifecycle::hook(&args[1..], &event)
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
    let expected = match args.as_slice() {
        [flag, id, verb, ..] if flag == "--project-id" => {
            if verb != "brain" && !CODE.contains(&verb.as_str()) && !memory_verb(verb) {
                return Err("Unsupported scoped command".into());
            }
            let id = id.clone();
            args.drain(..2);
            Some(id)
        }
        _ => None,
    };
    let verb = args[0].as_str();
    if verb == "doctor" && args.iter().any(|a| a == "--brief") {
        if args.iter().filter(|a| a.as_str() == "--brief").count() != 1 {
            return Err("Use --brief once".into());
        }
        let args: Vec<_> = args
            .into_iter()
            .skip(1)
            .filter(|a| a != "--brief")
            .collect();
        let report = lifecycle::settings("doctor", &args)?;
        println!("{}", lifecycle::brief(&report));
        return Ok(());
    }
    if matches!(
        verb,
        "install"
            | "uninstall"
            | "doctor"
            | "activity"
            | "capture"
            | "handoff"
            | "brain"
            | "existing-hooks"
    ) {
        let data = match verb {
            "capture" => capture::run(&args[1..])?,
            "brain" => bridge::run(&args[1..], expected.as_deref())?,
            "activity" | "handoff" | "existing-hooks" => {
                let (root, action) = activity::options(&args[1..])?;
                if verb == "existing-hooks" {
                    lifecycle::existing(&root, action)?
                } else if verb == "activity" {
                    activity::state(&root, action)?
                } else {
                    handoff::state(&root, action)?
                }
            }
            _ => lifecycle::settings(verb, &args[1..])?,
        };
        println!("{data}");
        return Ok(());
    }
    if verb == "guide" {
        println!("{}", guide::run(&args[1..])?);
        return Ok(());
    }
    if verb == "explain" {
        println!("{}", lifecycle::explain(&args[1..])?);
        return Ok(());
    }
    if matches!(verb, "pin" | "unpin") {
        println!("{}", memory::pins::run(verb, &args[1..])?);
        return Ok(());
    }
    if memory_verb(verb) {
        let mut rest = &args[1..];
        let explicit = rest.first().is_some_and(|s| s == "--root");
        let positional = matches!(verb, "init" | "check" | "session-start");
        let dir = if explicit || positional && !rest.is_empty() {
            let i = usize::from(explicit);
            let path = rest
                .get(i)
                .filter(|s| !s.is_empty())
                .ok_or("Missing root")?;
            rest = &rest[i + 1..];
            Some(path)
        } else {
            None
        };
        if positional && !rest.is_empty() || rest.first().is_some_and(|arg| arg == "--root") {
            return Err("Provide one project root".into());
        }
        let root = match dir {
            Some(path) => project(Path::new(path))?,
            None if verb == "init" => project(Path::new("."))?,
            None => memory::home(&project(Path::new("."))?),
        };
        activity::verify(&root, expected.as_deref())?;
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
                    data["mcpServers"] = serde_json::json!({"plutos":wiring::server(&root)?});
                    data["guide"] = memory::guide(&root)?;
                    data["next"] = serde_json::json!([
                        "Preview client wiring with plutos install --auto",
                        "Preview instructions with plutos guide or an optional project skill with plutos guide --skill",
                        "After setup, check plutos doctor and plutos activity"
                    ]);
                }
                data
            }
            "recall" | "history" | "session-start" => {
                let keywords = verb == "recall" && rest.first().is_some_and(|s| s == "--keywords");
                if keywords {
                    rest = &rest[1..];
                    if rest.is_empty() {
                        return Err("Supply topic words after --keywords".into());
                    }
                }
                let query = if verb == "session-start" {
                    String::new()
                } else {
                    rest.join(" ")
                };
                let mut found = if verb == "session-start" {
                    lifecycle::session(&root, 8)?
                } else if keywords {
                    memory::recall(&root, &query, false, 8)?
                } else if verb == "recall" {
                    context::recall(&root, &query, 8)?
                } else {
                    memory::recall(&root, &query, true, 8)?
                };
                if verb == "recall" {
                    lifecycle::supplement(&root, &query, &mut found);
                }
                let mut data = serde_json::json!({"matches":found});
                if verb == "session-start" {
                    data["projectId"] = activity::project_id(&root).into();
                }
                if verb == "session-start"
                    && let Some(pending) = capture::review(&root)
                {
                    data["review"] = serde_json::json!({"enabled":true,"pending":pending,
                    "next":"If the owner states a lasting project rule that was missed, use plutos capture propose with one non-sensitive sentence. Leave plutos capture list and approval to the owner."});
                }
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
        let metric = match verb {
            "recall" | "history" => "cli.recall",
            "session-start" => "cli.start",
            "remember" | "claim" | "session-end" | "supersede" if data["saved"] != false => {
                "cli.write"
            }
            "show" => "cli.show",
            _ => "cli.other",
        };
        let mut events = vec![metric];
        if matches!(verb, "session-start" | "recall" | "history" | "show") {
            events.push(if lifecycle::delivered(&data) {
                "cli.memory"
            } else {
                "cli.miss"
            });
        }
        activity::record(&root, "cli", &events);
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
    activity::verify(&root, expected.as_deref())?;
    if matches!(verb, "mcp" | "mcp-write") {
        if args.len() != 2 {
            return Err("Provide one project root".into());
        }
        return protocol::serve(&root, verb == "mcp-write");
    }
    // An explicit handoff can target a fresh child of an existing checkout.
    // Only unscoped CLI calls infer memory from an ancestor.
    let home = if expected.is_some() {
        root.clone()
    } else {
        memory::home(&root)
    };
    let mut g = Graph::default();
    let value = execute(&mut g, &root, &home, &args[0], &args[2..])?;
    if let (true, Some(reader)) = (verb == "context", memory::session("")) {
        context::read(&home, &reader, &value)
    }
    let events: &[&str] = if verb == "context" {
        if lifecycle::delivered(&value) {
            &["cli.context", "cli.memory"]
        } else {
            &["cli.context", "cli.miss"]
        }
    } else {
        &["cli.code"]
    };
    activity::record(&home, "cli", events);
    println!("{value}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2)
    }
}
