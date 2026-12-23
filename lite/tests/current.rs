//! A decision that changes reaches the sessions that read it, and the memory does not fill with copies.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Project {
    base: PathBuf,
    root: PathBuf,
}
impl Project {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!("plutos-{name}-{}", std::process::id()));
        let root = base.join("project");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("package.json"), "{}").unwrap();
        let p = Project { base, root };
        p.run("", &["init"]);
        p
    }
    fn command(&self, session: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_plutos"));
        c.current_dir(&self.root)
            .env("PLUTOS_CACHE", self.base.join("cache"))
            .env_remove("PLUTOS_WORDS")
            .env_remove("PLUTOS_SESSION")
            .env_remove("CLAUDE_CODE_SESSION_ID");
        if !session.is_empty() {
            c.env("CLAUDE_CODE_SESSION_ID", session);
        }
        c
    }
    /// A command typed in a shell; `session` is the agent session the shell belongs to, if any.
    fn run(&self, session: &str, args: &[&str]) -> Value {
        let out = self.command(session).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
    /// What the hook adds to the session's context for this event, or nothing.
    fn hook(&self, session: &str, event: &str, prompt: &str) -> String {
        let mut c = self
            .command("")
            .arg("hook")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input =
            json!({"cwd":self.root,"session_id":session,"hook_event_name":event,"prompt":prompt});
        c.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        let out = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
        if out.is_empty() {
            return out;
        }
        let reply: Value = serde_json::from_str(&out).unwrap();
        reply["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    fn id(&self, record: &Value) -> String {
        record["id"].as_str().expect("a saved record").to_owned()
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}
const SUBMIT: &str = "UserPromptSubmit";
const TASK: &str = "fix the deploy script, the smoke test fails";
const OLD: &str = "Deploy only on Fridays after the smoke test passes";
const NEW: &str =
    "Deploy on any weekday after the smoke test passes, because Friday releases broke two weekends";

#[test]
fn a_session_that_read_a_decision_hears_once_that_it_changed() {
    let p = Project::new("changed");
    let old = p.id(&p.run("", &["remember", OLD]));
    for session in ["reader", "other", "writer"] {
        p.hook(session, "SessionStart", "");
    }
    // The reader gets the decision in a task brief. The other session never sees it.
    assert!(p.hook("reader", SUBMIT, TASK).contains(OLD));
    assert_eq!(p.hook("other", SUBMIT, "thanks"), "");
    assert_eq!(p.hook("reader", SUBMIT, "thanks"), "");

    let new = p.id(&p.run("writer", &["supersede", &old, NEW]));

    // The next message of the reader carries the old and the new text, whatever it is about.
    let note = p.hook("reader", SUBMIT, "thanks");
    assert!(note.contains("was replaced"), "{note}");
    assert!(note.contains(&format!("Old \"{old}\": {OLD}")), "{note}");
    assert!(note.contains(&format!("Now \"{new}\": {NEW}")), "{note}");
    assert!(note.chars().count() < 700, "{note}");
    // Once is enough, and nobody else is told.
    assert_eq!(p.hook("reader", SUBMIT, "thanks"), "");
    assert_eq!(p.hook("other", SUBMIT, "thanks"), "");
    assert_eq!(p.hook("writer", SUBMIT, "thanks"), "");
    // A session that starts afterwards reads the new text and has nothing to catch up on.
    p.hook("late", "SessionStart", "");
    let brief = p.hook("late", SUBMIT, TASK);
    assert!(
        brief.contains(NEW) && !brief.contains("was replaced"),
        "{brief}"
    );
}

#[test]
fn the_note_arrives_with_a_task_brief_and_through_the_shell() {
    let p = Project::new("paths");
    let old = p.id(&p.run("", &["remember", OLD]));
    // One session read it through the hook, another through a shell command.
    p.hook("hooked", "SessionStart", "");
    assert!(p.hook("hooked", SUBMIT, TASK).contains(OLD));
    let found = p.run("shell", &["recall", "deploy"]);
    assert_eq!(found["matches"][0]["text"], OLD);
    assert!(found.get("changed").is_none());
    // A shell of any other agent names its session itself.
    let named = |query: &str| -> Value {
        let out = p
            .command("")
            .env("PLUTOS_SESSION", "another-agent")
            .args(["recall", query])
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert_eq!(named("deploy")["matches"][0]["text"], OLD);

    p.run("", &["supersede", &old, NEW]);

    let brief = p.hook("hooked", SUBMIT, "find the smoke test file");
    assert!(
        brief.starts_with("Plutos: a decision this session read was replaced"),
        "{brief}"
    );
    assert!(brief.contains("Plutos local scope"), "{brief}");
    let found = p.run("shell", &["recall", "weekend"]);
    assert!(found["changed"].as_str().unwrap().contains(NEW), "{found}");
    assert!(
        p.run("shell", &["recall", "weekend"])
            .get("changed")
            .is_none()
    );
    assert!(named("weekend")["changed"].as_str().unwrap().contains(NEW));
}

#[test]
fn a_chain_of_replacements_reports_what_stands_now() {
    let p = Project::new("chain");
    let first = p.id(&p.run("", &["remember", OLD]));
    p.hook("reader", "SessionStart", "");
    assert!(p.hook("reader", SUBMIT, TASK).contains(OLD));
    let second = p.id(&p.run("", &["supersede", &first, "Deploy on Mondays only"]));
    let third = p.id(&p.run("", &["supersede", &second, NEW]));
    let note = p.hook("reader", SUBMIT, "thanks");
    assert!(note.contains(&format!("Now \"{third}\": {NEW}")), "{note}");
    assert!(!note.contains("Mondays"), "{note}");
}

#[test]
fn two_agents_replacing_the_same_decision_is_shown_as_a_conflict() {
    let p = Project::new("conflict");
    let old = p.id(&p.run("", &["remember", OLD]));
    p.hook("reader", "SessionStart", "");
    assert!(p.hook("reader", SUBMIT, TASK).contains(OLD));
    p.run("", &["supersede", &old, NEW]);
    // The second replacement comes from another computer: its file arrives by sync.
    fs::write(
        p.root.join(".plutos/brain/r-other-machine.json"),
        json!({"id":"r-other-machine","kind":"decision","text":"Deploy never on Fridays, ask the owner first","supersedes":old,"unixMs":1}).to_string(),
    )
    .unwrap();
    let note = p.hook("reader", SUBMIT, "thanks");
    assert!(note.contains("two records replace it"), "{note}");
    assert!(
        note.contains(NEW) && note.contains("ask the owner first"),
        "{note}"
    );
    let check = p.run("", &["check"]);
    assert_eq!(check["conflicts"][0]["replaced"], old.as_str());
    assert_eq!(check["conflicts"][0]["by"].as_array().unwrap().len(), 2);
}

#[test]
fn a_near_copy_is_not_saved_until_the_agent_says_what_it_is() {
    let p = Project::new("copies");
    let first = p.run("", &["remember", OLD]);
    let again = p.run(
        "",
        &[
            "remember",
            "Deploy only on Fridays, after the smoke test has passed",
        ],
    );
    assert_eq!(again["saved"], false, "{again}");
    assert_eq!(again["similar"][0]["id"], first["id"]);
    assert!(again["next"].as_str().unwrap().contains("supersede"));
    assert_eq!(p.run("", &["check"])["records"], 1);
    // A different matter is saved as before, and so is a copy the agent insists on.
    assert!(p.run("", &["remember", "Invoices are numbered per year"])["id"].is_string());
    assert!(
        p.run(
            "",
            &[
                "remember",
                "--new",
                "Deploy only on Fridays, after the smoke test has passed"
            ]
        )["id"]
            .is_string()
    );
    // A fact is not held back by a decision that looks like it, and summaries are never held back.
    assert!(p.run("", &["claim", OLD])["id"].is_string());
    assert!(p.run("", &["session-end", OLD])["id"].is_string());
    assert!(p.run("", &["session-end", OLD])["id"].is_string());
    assert_eq!(p.run("", &["check"])["records"], 6);
}

struct Server {
    child: std::process::Child,
    input: std::process::ChildStdin,
    output: BufReader<std::process::ChildStdout>,
    next: u64,
}
impl Server {
    fn start(p: &Project, verb: &str) -> Self {
        let mut child = p
            .command("")
            .arg(verb)
            .arg(&p.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Server {
            child,
            input,
            output,
            next: 0,
        }
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params})
        )
        .unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()["result"].take()
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.ask("tools/call", json!({"name":name,"arguments":arguments}))
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn first(result: &Value) -> Value {
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn every_reader_is_told_on_its_own_and_the_writer_is_not() {
    let p = Project::new("readers");
    let old = p.id(&p.run("", &["remember", OLD]));
    // Two MCP clients without a session name, and a hook session that never saw the decision.
    let mut reader = Server::start(&p, "mcp-write");
    let mut writer = Server::start(&p, "mcp-write");
    for server in [&mut reader, &mut writer] {
        let found = first(&server.call("plutos_recall", json!({"text":"deploy fridays"})));
        assert_eq!(found[0]["id"], old.as_str());
    }
    p.hook("bystander", "SessionStart", "");
    let saved = first(&writer.call("plutos_remember", json!({"text":NEW,"supersedes":old})));
    assert!(saved["id"].is_string(), "{saved}");

    let parts = |reply: Value| reply["content"].as_array().unwrap().len();
    assert_eq!(
        parts(reader.call("plutos_search", json!({"query":"package"}))),
        2
    );
    assert_eq!(
        parts(reader.call("plutos_search", json!({"query":"package"}))),
        1
    );
    assert_eq!(
        parts(writer.call("plutos_search", json!({"query":"package"}))),
        1
    );
    assert_eq!(p.hook("bystander", SUBMIT, "thanks"), "");
}

#[test]
fn many_changes_come_three_at_a_time_and_a_long_chain_ends_at_what_stands() {
    let p = Project::new("many");
    let topics = [
        "invoices",
        "passwords",
        "backups",
        "translations",
        "uploads",
    ];
    let old: Vec<String> = topics
        .iter()
        .map(|t| {
            p.id(&p.run(
                "",
                &["remember", &format!("The {t} rule is checked on Mondays")],
            ))
        })
        .collect();
    let mut chain = p.id(&p.run("", &["remember", OLD]));
    for topic in topics {
        p.run("reader", &["recall", topic]);
    }
    p.run("reader", &["recall", "deploy"]);
    for (id, topic) in old.iter().zip(topics) {
        p.run(
            "",
            &[
                "supersede",
                id,
                &format!("The {topic} rule is checked on Thursdays"),
            ],
        );
    }
    for step in 0..18 {
        let text = format!("Deploy plan revision {step} after the smoke test");
        chain = p.id(&p.run("", &["supersede", &chain, &text]));
    }

    let note = |found: Value| found["changed"].as_str().unwrap_or_default().to_owned();
    let first = note(p.run("reader", &["recall", "anything"]));
    assert_eq!(first.matches("Old \"").count(), 3, "{first}");
    assert!(
        first.contains("3 more changed; they follow with your next message."),
        "{first}"
    );
    let second = note(p.run("reader", &["recall", "anything"]));
    assert_eq!(second.matches("Old \"").count(), 3, "{second}");
    assert!(!second.contains("more changed"), "{second}");
    let both = first + &second;
    for topic in topics {
        assert!(
            both.contains(&format!("The {topic} rule is checked on Thursdays")),
            "{both}"
        );
    }
    // The chain of eighteen is told as one change, with the text that stands now.
    assert!(
        both.contains(&format!("Now \"{chain}\": Deploy plan revision 17")),
        "{both}"
    );
    assert!(!both.contains("revision 16"), "{both}");
    assert_eq!(note(p.run("reader", &["recall", "anything"])), "");
}

#[test]
fn show_and_context_count_as_reading_and_show_gives_the_whole_text() {
    let p = Project::new("reads");
    let long = format!(
        "{OLD}. {}",
        "The release checklist has many steps. ".repeat(90)
    );
    let old = p.id(&p.run("", &["remember", &long]));
    let fact = p.run("", &["claim", "The smoke test lives in scripts/smoke.sh"]);
    let shown = p.run("by-show", &["show", &old]);
    assert_eq!(shown["text"], long.trim());
    p.run("by-context", &["context", ".", TASK]);

    p.run("", &["supersede", &old, NEW]);
    // Replacing a fact keeps it a fact.
    let again = p.run(
        "",
        &[
            "supersede",
            &p.id(&fact),
            "The smoke test lives in tools/smoke.sh",
        ],
    );
    assert_eq!(again["kind"], "claim", "{again}");

    for session in ["by-show", "by-context"] {
        let found = p.run(session, &["recall", "package"]);
        assert!(
            found["changed"].as_str().unwrap_or_default().contains(NEW),
            "{session}: {found}"
        );
    }
}

#[test]
fn records_that_arrive_together_or_late_are_indexed_once_and_in_time_order() {
    let p = Project::new("sync");
    p.run(
        "",
        &[
            "session-end",
            "Local summary written today about the parser",
        ],
    );
    p.run("", &["session-start"]);
    // Files written on another computer arrive by sync: an old summary and five decisions.
    let brain = p.root.join(".plutos/brain");
    fs::write(
        brain.join("r-1000-1-old.json"),
        json!({"id":"r-1000-1-old","kind":"session","text":"Old summary from another computer about the lexer","unixMs":1000}).to_string(),
    )
    .unwrap();
    for n in 0..5 {
        let id = format!("r-sync-{n}");
        fs::write(
            brain.join(format!("{id}.json")),
            json!({"id":id,"kind":"decision","text":format!("Synced rule number {n} about zebra crossing"),"unixMs":2000 + n}).to_string(),
        )
        .unwrap();
    }
    // Eight searches start at the same moment; each sees every record once.
    let searches: Vec<_> = (0..8)
        .map(|_| {
            p.command("")
                .args(["recall", "zebra crossing"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for search in searches {
        let out = search.wait_with_output().unwrap();
        let found: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(found["matches"].as_array().unwrap().len(), 5, "{found}");
    }
    assert_eq!(p.run("", &["check"])["records"], 7);
    // The newest summary is still the one written today.
    let latest = p.run("", &["session-start"]);
    assert!(
        latest["matches"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Local summary"),
        "{latest}"
    );
}

#[test]
fn texts_that_differ_in_one_word_are_both_saved_and_a_replacement_is_never_held_back() {
    let p = Project::new("gate");
    for (one, other) in [
        (
            "Team A owns the billing module",
            "Team B owns the billing module",
        ),
        (
            "The staging database lives in Frankfurt",
            "The production database lives in Frankfurt",
        ),
    ] {
        assert!(p.run("", &["remember", one])["id"].is_string());
        let saved = p.run("", &["remember", other]);
        assert!(saved["id"].is_string(), "{saved}");
    }
    // The same words in another order, with a word added, are a copy.
    let copy = p.run("", &["remember", "The billing module: team A owns it."]);
    assert_eq!(copy["saved"], false, "{copy}");

    // A replacement that looks like a third record is saved: the agent already said what it is.
    let old = p.id(&p.run("", &["remember", OLD]));
    p.run(
        "",
        &[
            "remember",
            "--new",
            "Deploy only on Fridays after the smoke tests passed",
        ],
    );
    let mut server = Server::start(&p, "mcp-write");
    let text = "Deploy only on Fridays after the smoke test passes twice";
    let saved = first(&server.call("plutos_remember", json!({"text":text,"supersedes":old})));
    assert!(saved["id"].is_string(), "{saved}");
}

#[test]
fn an_mcp_client_gets_the_rules_short_results_and_the_change() {
    let p = Project::new("mcp");
    let long = format!(
        "{OLD}. {}",
        "The release checklist has many steps. ".repeat(20)
    );
    let old = p.id(&p.run("", &["remember", &long]));
    let mut server = Server::start(&p, "mcp-write");

    // The rules for saving travel with the connection, short enough for clients that cut them.
    let hello = server.ask("initialize", json!({"protocolVersion":"2025-06-18"}));
    let rules = hello["instructions"].as_str().unwrap();
    assert!(rules.chars().count() <= 512, "{}", rules.chars().count());
    assert!(rules.contains("plutos_recall") && rules.contains("supersedes"));

    // A search shows the opening of a long record; plutos_show reads all of it.
    let found = first(&server.call("plutos_recall", json!({"text":"deploy fridays"})));
    assert_eq!(found[0]["id"], old.as_str());
    assert_eq!(found[0]["text"].as_str().unwrap().chars().count(), 240);
    assert_eq!(found[0]["more"], true);
    let full = first(&server.call("plutos_show", json!({"id":old})));
    assert_eq!(full["text"], long.trim());

    // A copy is refused over MCP too, with the record to replace.
    let copy = first(&server.call("plutos_remember", json!({"text":long})));
    assert_eq!(copy["saved"], false);
    assert_eq!(copy["similar"][0]["id"], old.as_str());

    // Another agent replaces the decision. The client's next call, about anything, carries the note.
    p.run("", &["supersede", &old, NEW]);
    let reply = server.call("plutos_search", json!({"query":"package"}));
    assert_eq!(reply["content"].as_array().unwrap().len(), 2, "{reply}");
    let note = reply["content"][1]["text"].as_str().unwrap();
    assert!(
        note.contains("was replaced") && note.contains(NEW),
        "{note}"
    );
    assert!(
        note.contains(&OLD[..40]) && note.chars().count() < 700,
        "{note}"
    );
    let reply = server.call("plutos_search", json!({"query":"package"}));
    assert_eq!(reply["content"].as_array().unwrap().len(), 1, "{reply}");
}

#[test]
fn a_question_in_a_full_sentence_finds_its_decision_in_a_small_memory() {
    let p = Project::new("sentence");
    p.run("", &["remember", "The API listens on port 8080"]);
    p.run(
        "",
        &["remember", "Log files are written to the folder logs/app"],
    );
    let found = |question: &str| p.run("", &["recall", question])["matches"].clone();
    // The words around the question are in no record; they do not hide the ones that are.
    let asked = "I am writing the API client. Which port does the API listen on? Reply with only the number.";
    assert_eq!(found(asked)[0]["text"], "The API listens on port 8080");
    let asked = "I am adding logging to the importer. Which folder do log files go to? Reply with only the folder.";
    assert_eq!(
        found(asked)[0]["text"],
        "Log files are written to the folder logs/app"
    );
    // One shared word is still not enough.
    let other = "Which port does the cruise ship leave from? Reply with only the city.";
    assert_eq!(found(other).as_array().unwrap().len(), 0);
}

#[test]
fn english_works_alone_and_another_language_is_one_file() {
    let base = std::env::temp_dir().join(format!("plutos-words-{}", std::process::id()));
    fs::create_dir_all(&base).unwrap();
    let file = base.join("notes.md");
    fs::write(
        &file,
        "# Billing\nThe price is nine dollars a month.\n\n# [ESKİDİ] Eski fiyat\nÜcret on dolardı.\n\n# Fiyat\nÜcret dokuz dolar.\n",
    )
    .unwrap();
    let notes = |words: Option<&Path>, query: &str| -> Vec<String> {
        let mut c = Command::new(env!("CARGO_BIN_EXE_plutos"));
        c.env("PLUTOS_CACHE", "off").env_remove("PLUTOS_WORDS");
        if let Some(w) = words {
            c.env("PLUTOS_WORDS", w);
        }
        let out = c
            .args(["notes", file.to_str().unwrap(), query])
            .output()
            .unwrap();
        let found: Value = serde_json::from_slice(&out.stdout).unwrap();
        found["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["title"].as_str().unwrap().to_owned())
            .collect()
    };
    let turkish = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/words/tr.txt"));
    // Related English words are built in.
    assert_eq!(notes(None, "cost"), ["Billing"]);
    // Turkish related words and the Turkish tag for a retired note come with the word file.
    assert!(notes(None, "maliyet").is_empty());
    let found = notes(Some(turkish), "maliyet");
    assert!(found.contains(&"Fiyat".to_string()), "{found:?}");
    assert!(!found.iter().any(|t| t.contains("Eski")), "{found:?}");
    fs::remove_dir_all(base).unwrap();
}
