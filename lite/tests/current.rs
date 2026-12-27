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
        self.hook_command(self.command(""), session, event, prompt)
    }
    fn hook_command(&self, mut cmd: Command, session: &str, event: &str, prompt: &str) -> String {
        let mut c = cmd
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

/// Puts a record file in the memory the way another tool or a sync would.
fn drop_in(p: &Project, id: &str, text: &str, supersedes: &str, source: &str) {
    let mut r = json!({"id":id,"kind":"decision","text":text,"unixMs":1});
    if !supersedes.is_empty() {
        r["supersedes"] = json!(supersedes)
    }
    if !source.is_empty() {
        r["studio"] = json!({"source":source})
    }
    fs::write(
        p.root.join(format!(".plutos/brain/{id}.json")),
        r.to_string(),
    )
    .unwrap();
}
/// The kind and ID of every record a search for the camera finds, in ID order.
fn camera(p: &Project) -> Vec<(String, String)> {
    let found = p.run("", &["recall", "camera distance"]);
    let mut rows: Vec<_> = found["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (p.id(r), r["kind"].as_str().unwrap().to_owned()))
        .collect();
    rows.sort();
    rows
}
fn rows(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn an_agents_proposal_waits_beside_the_owners_decision() {
    let p = Project::new("proposal");
    drop_in(&p, "a10", "Camera distance is 10", "", "agent");
    drop_in(&p, "b14", "Camera distance is 14", "a10", "owner");
    // The owner replaces what an agent chose.
    assert_eq!(camera(&p), rows(&[("b14", "decision")]));
    p.run("reader", &["recall", "camera distance"]);

    // One file at a time, so each lands in an index that already holds the decision.
    drop_in(&p, "c16", "Camera distance could be 16", "b14", "agent");
    let one = rows(&[("b14", "decision"), ("c16", "proposal")]);
    assert_eq!(camera(&p), one);
    // Nothing was replaced, so nobody is told so.
    let found = p.run("reader", &["recall", "camera distance"]);
    assert!(found["changed"].is_null(), "{found}");
    // A second proposal, and a better version of the first one.
    drop_in(&p, "d18", "Camera distance could be 18", "b14", "agent");
    drop_in(&p, "e17", "Camera distance could be 17", "c16", "agent");
    let two = rows(&[
        ("b14", "decision"),
        ("d18", "proposal"),
        ("e17", "proposal"),
    ]);
    assert_eq!(camera(&p), two);
    let check = p.run("", &["check"]);
    assert_eq!(check["conflicts"], json!([]));
    assert_eq!(camera(&p), two);

    // The owner approves one: the record that says so replaces the proposal and the decision.
    let copy = p.run("", &["remember", "Camera distance could be 17"]);
    assert_eq!(copy["saved"], false, "{copy}");
    let new = p.id(&p.run("writer", &["supersede", "e17", "Camera distance is 17"]));
    let after = camera(&p);
    assert!(
        after.contains(&(new.clone(), "decision".into())),
        "{after:?}"
    );
    assert!(
        !after.iter().any(|r| r.0 == "b14" || r.0 == "e17"),
        "{after:?}"
    );
    let note = p.run("reader", &["recall", "camera distance"]);
    let note = note["changed"].as_str().unwrap();
    assert!(note.contains("is 14") && note.contains(&new), "{note}");
}

#[test]
fn a_proposal_that_arrives_before_the_decision_or_names_an_unmarked_one_hides_nothing() {
    let p = Project::new("proposal-order");
    drop_in(&p, "c16", "Camera distance could be 16", "b14", "agent");
    camera(&p);
    drop_in(&p, "b14", "Camera distance is 14", "", "owner");
    let both = rows(&[("b14", "decision"), ("c16", "proposal")]);
    assert_eq!(camera(&p), both);
    // A decision saved with Plutos itself has no mark and is the owner's.
    let own = p.id(&p.run("", &["remember", "--new", "Camera distance on phones is 9"]));
    drop_in(
        &p,
        "z8",
        "Camera distance on phones could be 8",
        &own,
        "agent",
    );
    let all = camera(&p);
    assert!(all.contains(&(own.clone(), "decision".into())), "{all:?}");
    assert!(all.contains(&("z8".into(), "proposal".into())), "{all:?}");
    // An empty `supersedes` replaces nothing, so the record is no proposal.
    let mut plain = json!({"id":"h1","kind":"decision","text":"Camera distance in replays is 5"});
    plain["supersedes"] = json!("");
    plain["source"] = json!("agent");
    fs::write(p.root.join(".plutos/brain/h1.json"), plain.to_string()).unwrap();
    assert!(camera(&p).contains(&("h1".into(), "decision".into())));
    // An agent may still replace what an agent chose.
    drop_in(&p, "g1", "Camera distance in menus is 1", "", "agent");
    drop_in(&p, "g2", "Camera distance in menus is 2", "g1", "agent");
    let all = camera(&p);
    assert!(all.contains(&("g2".into(), "decision".into())), "{all:?}");
    assert!(!all.iter().any(|r| r.0 == "g1"), "{all:?}");
}

#[test]
fn questions_without_code_keywords_can_read_a_decision_once() {
    let p = Project::new("implicit");
    let old = "Set the upload limit to 10 MB.";
    let id = p.id(&p.run("", &["remember", old]));
    for (i, q) in [
        "What is the upload limit?",
        "Show me the upload limit",
        "Check the upload limit",
        "Can we raise the upload limit?",
        "Look up the upload limit",
        "Which upload limit applies?",
        "Tell me the upload limit",
    ]
    .iter()
    .enumerate()
    {
        let session = format!("reader-{i}");
        let brief = p.hook(&session, SUBMIT, q);
        assert!(brief.contains(old), "{q}: {brief}");
        assert!(!brief.contains("staticCandidates"));
        assert_eq!(p.hook(&session, SUBMIT, q), "");
    }
    p.run("", &["remember", "Günlük bildirim sayısı üç ile sınırlı"]);
    assert!(
        p.hook("turkish", SUBMIT, "Günlük bildirim sayısı kaç?")
            .contains("sınırlı")
    );
    for q in [
        "thanks",
        "hello",
        "what is the weather?",
        "Do you like music?",
        "Can you upload a photo?",
        "What is the speed limit?",
        "Tell me a joke",
        "Thanks for the upload limit",
    ] {
        assert_eq!(p.hook("other", SUBMIT, q), "", "{q}");
    }
    p.run("", &["supersede", &id, "Raise the upload limit to 25 MB."]);
    assert!(p.hook("reader-0", SUBMIT, "thanks").contains("25 MB"));
    assert_eq!(p.hook("other", SUBMIT, "thanks"), "");
}

#[test]
fn related_questions_do_not_confuse_actions_or_numeric_identifiers() {
    let p = Project::new("topic");
    let upload = "Dosya yükleme sınırı 27 MB.";
    let reports = "Haftalık rapor gönderimi cuma günü.";
    let fee = "Ücretsiz kargo eşiği 615 lira.";
    let ticket = "Ticket AB1251 requires urgent review.";
    for fact in [upload, reports, fee, ticket] {
        p.run("", &["remember", fact]);
    }
    for (prompt, want) in [
        ("dosya yukleme sinirimiz neydi", upload),
        ("Yükleme sınırını hatırlatır mısın?", upload),
        ("Haftalık raporları ne zaman gönderiyoruz?", reports),
        ("Ücretsiz kargonun eşiğini söyle", fee),
        ("Which ticket AB1251?", ticket),
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(reply.contains(want), "{prompt}: {reply}");
    }
    for prompt in [
        "Dosya silme sınırı var mı?",
        "Dosya yükleme sınırı için teşekkürler",
        "Haftalık toplantı hangi gün?",
        "What is the status of ticket AB1252?",
        "What is the upload upload?",
    ] {
        assert_eq!(p.hook(prompt, SUBMIT, prompt), "", "{prompt}");
    }
    let guest = "Guest access code is 4396.";
    let staff = "Staff access code is 6752.";
    for record in [guest, staff, "Kamera kayıt süresi 18 dakika."] {
        p.run("", &["remember", record]);
    }
    let reply = p.hook("access", SUBMIT, "What is the guest access code?");
    assert!(reply.contains(guest) && !reply.contains(staff), "{reply}");
    assert_eq!(p.hook("format", SUBMIT, "Kamera kayıt biçimi nedir?"), "");
    for q in ["AB125", "AB1252"] {
        assert!(
            p.run("", &["recall", q])["matches"]
                .as_array()
                .unwrap()
                .is_empty(),
            "{q}"
        );
    }
}

#[test]
fn questions_keep_qualifiers_when_the_requested_variant_is_absent() {
    let p = Project::new("qualified");
    let frame = "Android hedef kare hızı 60 FPS.";
    let menu = "Mobil menü arka plan rengi lacivert.";
    let notes = "Sürüm notları her cuma yayımlanıyor.";
    let dev = "Test ortamı veri tabanı PostgreSQL.";
    let upload = "Staging upload limit is 27 MB.";
    let guest = "Guest access code is 7841.";
    for fact in [frame, menu, notes, dev, upload, guest] {
        p.run("", &["remember", fact]);
    }
    for prompt in [
        "iOS hedef kare hızı kaçtı?",
        "Mobil menü başlık rengi neydi?",
        "Tablet menü arka plan rengi neydi?",
        "Canlı ortamın veri tabanı neydi?",
        "Sürüm notları hangi dilde yazılıyor?",
        "What is the production upload limit?",
        "What is the staff access code?",
        "What is the access code for staff?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        for fact in [frame, menu, notes, dev, upload, guest] {
            assert!(!reply.contains(fact), "{prompt}: {reply}");
        }
    }
    for (prompt, fact) in [
        ("Android'de hedef kare hızı kaç?", frame),
        ("mobil menünün arka planı ne renk?", menu),
        ("sürüm notları hangi gün yayımlanıyor", notes),
        ("Test ortamı veri tabanı hangisi?", dev),
        ("What is the staging upload limit?", upload),
        ("What is the guest access code?", guest),
        ("What is the access code for guests?", guest),
    ] {
        assert!(p.hook(prompt, SUBMIT, prompt).contains(fact), "{prompt}");
    }
}

#[test]
fn automatic_hints_respect_project_vocabulary_and_ignore_unit_only_matches() {
    let p = Project::new("topic-words");
    let words = p.base.join("words-custom.txt");
    fs::write(&words, "specific retail wholesale\nretail wholesale\n").unwrap();
    let fact = "Retail order threshold is 970.";
    p.run("", &["remember", fact]);
    p.run("", &["remember", "Karakter hareket hızı saniyede 7 metre."]);
    for (q, found) in [
        ("What is the retail order threshold?", true),
        ("What is the wholesale order threshold?", false),
        ("Is the wholesale order threshold confirmed?", false),
    ] {
        let mut cmd = p.command("");
        cmd.env("PLUTOS_WORDS", &words);
        assert_eq!(
            p.hook_command(cmd, q, SUBMIT, q).contains(fact),
            found,
            "{q}"
        );
    }
    assert_eq!(
        p.hook("units", SUBMIT, "Asansör saniyede kaç metre çıkıyor?"),
        ""
    );
}

#[test]
fn unpunctuated_how_much_questions_trigger_a_lookup() {
    let p = Project::new("howmuch");
    let fact = "Kaplama çözünürlüğü üst sınırı 1024 piksel.";
    p.run("", &["remember", fact]);
    let prompt = "kaplamalarin cozunurlugunu kaca kadar cikariyoduk";
    assert!(p.hook(prompt, SUBMIT, prompt).contains(fact));
}

#[test]
fn questions_keep_explicit_session_handoffs() {
    let p = Project::new("handoff-question");
    p.run(
        "",
        &[
            "session-end",
            "Next step is checking the staging deployment",
        ],
    );
    let reply = p.hook("new", SUBMIT, "Can we resume?");
    assert!(reply.contains("staging deployment"), "{reply}");
}

#[test]
fn mcp_writer_describes_mutations_and_read_server_refuses_them() {
    let p = Project::new("capabilities");
    let mut server = Server::start(&p, "mcp-write");
    let tools = server.ask("tools/list", json!({}));
    let writers: Vec<_> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["annotations"]["readOnlyHint"] == false)
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        writers,
        vec!["plutos_memory_check", "plutos_remember", "session_end"]
    );
    let mut reader = Server::start(&p, "mcp");
    let denied = reader.call("plutos_remember", json!({"text":"Do not write this"}));
    assert_eq!(denied["isError"], true);
    assert_eq!(p.run("", &["check"])["records"], 0);
}

#[test]
fn conversational_questions_keep_the_subject_and_the_requested_property() {
    let p = Project::new("conversational");
    let fact = "The Cedar launch day is Wednesday.";
    let other = "The Amber launch day is Friday.";
    let review = "The Cedar review day is Tuesday.";
    let size = "Amber upload limit is 25 MB.";
    for text in [fact, other, review, size] {
        p.run("", &["remember", text]);
    }
    for (prompt, want) in [
        ("Which day will Cedar launch?", fact),
        ("Please tell me the launch day for Amber.", other),
        ("What's the release date for Cedar?", fact),
        ("Could you remind me when Cedar goes live?", fact),
        ("when will Amber go live", other),
        ("When is the Cedar review?", review),
        ("Remind me of the Amber upload limit", size),
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(reply.contains(want), "{prompt}: {reply}");
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            1,
            "{prompt}: {reply}"
        );
    }
    for prompt in [
        "What is the Birch launch day?",
        "What's the release date for Cedar 2?",
        "What is the Cedar launch budget?",
        "Which day is the Amber review?",
        "Which day will Cedar retire?",
        "What is the Cedar announcement date?",
        "What is the launch time for Cedar?",
        "When is the Cedar beta launch?",
        "What is the Cedar upload limit?",
        "Can you remind me of the Amber download limit?",
        "Do we have a live recording of Cedar?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(!reply.contains("\"verify\":true"), "{prompt}: {reply}");
    }
}

#[test]
fn question_words_do_not_outweigh_names_in_frequent_terms() {
    let p = Project::new("common-terms");
    let fact = "The Cedar launch day is Wednesday.";
    let mut rows: Vec<_> = (0..400)
        .map(|i| {
            let text = if i % 2 == 0 {
                format!("The Cedar review day for milestone {i} is Thursday.")
            } else {
                format!("The launch day for project {i} is Tuesday.")
            };
            json!({"id":format!("row{i}"),"kind":"decision","text":text})
        })
        .collect();
    rows[31] = json!({"id":"chosen","kind":"decision","text":fact});
    let docs = p.root.join("docs/handoff");
    fs::create_dir_all(&docs).unwrap();
    fs::write(
        docs.join("CONTEXT.json"),
        json!({"decisions":rows}).to_string(),
    )
    .unwrap();
    for prompt in [
        "Which day will Cedar launch?",
        "Tell me the launch day for Cedar.",
        "What's the release date for Cedar?",
        "When does Cedar go live?",
        "Which day should we announce for Cedar?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(reply.contains(fact), "{prompt}: {reply}");
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            1,
            "{prompt}: {reply}"
        );
    }
    for prompt in [
        "What is the Flint launch day?",
        "When should we announce Cedar?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(!reply.contains("\"verify\":true"), "{prompt}: {reply}");
    }
}

#[test]
fn location_or_owner_questions_do_not_get_a_schedule() {
    let p = Project::new("property");
    let closing = "The help counter closes at 18:45.";
    let date = "Yazı inceleme günü salı.";
    let place = "The ticket booth location is floor 3. It opens at 09:00.";
    let owner = "The dispatch owner is Jules. Dispatch day is Thursday.";
    for fact in [closing, date, place, owner] {
        p.run("", &["remember", fact]);
    }
    for (prompt, expected) in [
        ("What time does the help counter close?", closing),
        ("Where is the ticket booth?", place),
        ("Who is the dispatch owner?", owner),
    ] {
        assert!(
            p.hook(prompt, SUBMIT, prompt).contains(expected),
            "{prompt}"
        );
    }
    for prompt in [
        "Where is the help counter?",
        "Who runs the help counter?",
        "Yazı inceleme saatini söyler misin?",
        "Yazı inceleme nerede?",
    ] {
        assert!(
            !p.hook(prompt, SUBMIT, prompt).contains("\"verify\":true"),
            "{prompt}"
        );
    }
}

#[test]
fn a_reminder_or_a_review_date_does_not_request_a_code_scan() {
    let p = Project::new("question-scope");
    let vocab = p.base.join("words-tr.txt");
    fs::write(&vocab, "task incele hatirla dosya\n").unwrap();
    let date = "Kuzey inceleme günü cuma.";
    let review = "The Beacon review day is Friday.";
    for fact in [date, review] {
        p.run("", &["remember", fact]);
    }
    for (prompt, fact) in [
        ("Kuzey inceleme günü neydi?", date),
        ("Kuzey inceleme gününü hatırlatır mısın?", date),
        ("Which day is the Beacon review?", review),
    ] {
        let mut cmd = p.command("");
        cmd.env("PLUTOS_WORDS", &vocab);
        let reply = p.hook_command(cmd, prompt, SUBMIT, prompt);
        assert!(
            reply.contains(fact) && !reply.contains("\"paths\":"),
            "{prompt}: {reply}"
        );
    }
    for prompt in [
        "Review this file please?",
        "Dosyayı incele, hata ne?",
        "Can you review the Beacon module?",
    ] {
        let mut cmd = p.command("");
        cmd.env("PLUTOS_WORDS", &vocab);
        assert!(
            p.hook_command(cmd, prompt, SUBMIT, prompt)
                .contains("\"paths\":"),
            "{prompt}"
        );
    }
}

#[test]
fn polite_requests_keep_the_qualifier_after_the_preamble() {
    let p = Project::new("polite-request");
    let fact = "The campaign retry count is 3.";
    p.run("", &["remember", fact]);
    for prompt in [
        "Could you give me the current campaign retry count?",
        "How many retries did we choose for the campaign?",
        "Refresh my memory, what's the campaign retry count now?",
        "Would you mind reminding me of the campaign retry count?",
    ] {
        assert!(p.hook(prompt, SUBMIT, prompt).contains(fact), "{prompt}");
    }
    for prompt in [
        "Could you give me the campaign retry delay?",
        "For billing, what is the retry count?",
        "Do you remember the internal campaign retry count?",
    ] {
        assert!(!p.hook(prompt, SUBMIT, prompt).contains(fact), "{prompt}");
    }
}

#[test]
fn a_softened_fourth_letter_survives_the_candidate_filter() {
    let p = Project::new("softened");
    let color = "Menü rengi mor.";
    p.run("", &["remember", color]);
    assert!(p.hook("color", SUBMIT, "Menü hangi renk?").contains(color));
    assert!(
        !p.hook("other", SUBMIT, "Menü render süresi neydi?")
            .contains(color)
    );
}

#[test]
fn automatic_numbers_keep_their_identity() {
    let p = Project::new("numeric-role");
    let fact = "The Pine station 12 closing time is 19:45.";
    let fact_tr = "Yonca 31 numaralı mağazanın kapanış saati 17.30.";
    let limit = "Pine device 21 export limit is 240 rows.";
    let version = "Pine build 8.23 release day is Friday.";
    for record in [fact, fact_tr, limit, version] {
        p.run("", &["remember", record]);
    }
    for (prompt, expected) in [
        ("What is the closing time for Pine station 12?", fact),
        ("Yonca 31 numaralı mağazanın kapanış saati kaç?", fact_tr),
        ("What is the Pine device 21 export limit?", limit),
        ("What is the Pine build 8.23 release day?", version),
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(reply.contains(expected), "{prompt}: {reply}");
    }
    for prompt in [
        "What is the closing time for Pine station 19?",
        "What is the closing time for Pine station 45?",
        "Yonca 17 numaralı mağazanın kapanış saati kaç?",
        "Yonca 30 numaralı mağazanın kapanış saati kaç?",
        "What is the Pine device 240 export limit?",
        "What is the Pine build 8 release day?",
        "What is the Pine build 23.8 release day?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(!reply.contains("\"verify\":true"), "{prompt}: {reply}");
    }
}

#[test]
fn automatic_paraphrases_retain_the_requested_property() {
    let p = Project::new("paraphrase-anchors");
    let cache = "The Harbor desktop cache size is 65 MB.";
    let archive = "The Harbor archive retention period is 20 days.";
    let hours = "Harbor station 31 closing time is 22:10.";
    let backup = "The Harbor backup day is Tuesday.";
    let export = "Harbor production export limit is 640 rows.";
    for record in [cache, archive, hours, backup, export] {
        p.run("", &["remember", record]);
    }
    for (prompt, expected) in [
        ("How big is the cache for Harbor desktop?", cache),
        (
            "How much space did we give the Harbor desktop cache?",
            cache,
        ),
        ("How long do we keep Harbor archives?", archive),
        ("What's the closing time for station 31 at Harbor?", hours),
        ("When are we backing up Harbor?", backup),
        (
            "What's the cap on rows when exporting from Harbor in prod?",
            export,
        ),
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(reply.contains(expected), "{prompt}: {reply}");
        assert_eq!(reply.matches("\"verify\":true").count(), 1, "{reply}");
    }
    for prompt in [
        "How big is the cache for Harbor mobile?",
        "How big is the Harbor archive?",
        "How long do we keep Harbor logs?",
        "What is the opening time for station 31 at Harbor?",
        "How big is the Harbor backup?",
        "What is the cap on rows exported from Harbor staging?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(!reply.contains("\"verify\":true"), "{prompt}: {reply}");
    }
}

#[test]
fn automatic_numbers_distinguish_the_target_before_truncating_results() {
    let p = Project::new("crowded-clocks");
    let fact = "Pine station 19 closing time is 21:30.";
    let mut rows = vec![json!({"id":"correct","kind":"decision","text":fact})];
    for i in 100..130 {
        rows.push(json!({"id":format!("station{i}"),"kind":"decision",
                         "text":format!("Pine station {i} closing time is 19:30.")}));
    }
    let docs = p.root.join("docs/handoff");
    fs::create_dir_all(&docs).unwrap();
    fs::write(
        docs.join("CONTEXT.json"),
        json!({"decisions":rows}).to_string(),
    )
    .unwrap();
    let prompt = "What is the closing time for Pine station 19?";
    let reply = p.hook("crowded", SUBMIT, prompt);
    assert!(reply.contains(fact), "{reply}");
    assert_eq!(reply.matches("\"verify\":true").count(), 1, "{reply}");
}

#[test]
fn automatic_production_abbreviation_keeps_its_scope() {
    let p = Project::new("production-short");
    let fact = "Cobalt prod export limit is 80 rows.";
    p.run("", &["remember", fact]);
    p.run("", &["remember", "Cobalt product export limit is 40 rows."]);
    for prompt in [
        "What's the Cobalt prod export limit?",
        "What is the Cobalt production export limit?",
    ] {
        let reply = p.hook(prompt, SUBMIT, prompt);
        assert!(reply.contains(fact), "{reply}");
        assert_eq!(reply.matches("\"verify\":true").count(), 1, "{reply}");
    }
}

#[test]
fn numbered_hints_can_fall_back_and_do_not_use_hidden_numbers() {
    let p = Project::new("number-preview");
    let true_note = "The Copper station number 17 closing time is 16:20.";
    let wrong_note = "The Copper station 17 opening time is 08:30.";
    let hidden = format!(
        "The Copper station closing time is 18:30. {} Copper station 18",
        "x".repeat(175)
    );
    let docs = p.root.join("docs/handoff");
    fs::create_dir_all(&docs).unwrap();
    fs::write(
        docs.join("CONTEXT.json"),
        json!({"decisions":[
            {"id":"right","kind":"decision","text":true_note},
            {"id":"wrong","kind":"decision","text":wrong_note},
            {"id":"station-18","kind":"decision","text":hidden}
        ]})
        .to_string(),
    )
    .unwrap();
    let reply = p.hook(
        "fallback",
        SUBMIT,
        "What is the Copper station 17 closing time?",
    );
    assert!(
        reply.contains(true_note) && !reply.contains(wrong_note),
        "{reply}"
    );
    let bad = p.hook(
        "hidden",
        SUBMIT,
        "What is the Copper station 18 closing time?",
    );
    assert!(!bad.contains("\"verify\":true"), "{bad}");
}

#[test]
fn automatic_phrases_keep_the_subject_device_and_requested_property() {
    let p = Project::new("automatic-phrases");
    let face = "Kum odeme ekraninin yazi tipi Noto.";
    let color = "Kum odeme ekraninin yazi rengi gri.";
    let speed = "Kum karakter hareket hizi saniyede 6 metre.";
    let jump = "Kum karakter ziplama yuksekligi 2 metre.";
    let size = "The Cove mobile cache size is 21 MB.";
    let age = "The Cove mobile cache lifetime is 24 hours.";
    let other = "The Cove desktop cache size is 58 MB.";
    for fact in [face, color, speed, jump, size, age, other] {
        p.run("", &["remember", fact]);
    }
    for (prompt, expected) in [
        ("Kum kasasindaki fontu hatirlat", face),
        ("Kum oyuncusunun sicrama yuksekligi ne?", jump),
        ("Kum oyuncusu saniyede kac metre yol aliyor?", speed),
        ("What is the phone cache memory budget for Cove?", size),
        ("How much memory can the Cove desktop cache use?", other),
        ("What is the Cove phone cache lifetime?", age),
        ("Kum giris ekraninda hangi font var?", ""),
        ("Kum kasasindaki font boyutu ne?", ""),
        ("Kum asansoru saniyede kac metre yol aliyor?", ""),
        ("Kum oyuncusunun donus hizi ne?", ""),
        ("Kum karakteri kac defa ziplayabilir?", ""),
        (
            "What is the memory budget for the tablet cache on Cove?",
            "",
        ),
        ("What is the disk budget for the Cove mobile cache?", ""),
        ("What is the phone cache memory budget for Canton?", ""),
    ] {
        let mut cmd = p.command("");
        if prompt.starts_with("Kum") {
            cmd.env(
                "PLUTOS_WORDS",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
            );
        }
        let reply = p.hook_command(cmd, prompt, SUBMIT, prompt);
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            usize::from(!expected.is_empty()),
            "{prompt}: {reply}"
        );
        assert!(reply.contains(expected), "{prompt}: {reply}");
    }
}

#[test]
fn a_rate_or_limit_must_describe_the_requested_quantity() {
    let p = Project::new("question-dimensions");
    for note in [
        "Bora karakter donus hizi saniyede 56 derece.",
        "Bora kaplama cozunurlugu ust siniri 512 piksel.",
        "The Coral mobile cache size is 240 entries.",
        "The Echo desktop cache size on disk is 51 MB.",
    ] {
        p.run("", &["remember", note]);
    }
    for q in [
        "Bora oyuncusu saniyede kac metre gidiyor?",
        "Bora dokularinin boyutu en fazla kac MB?",
        "What is the Coral phone cache memory budget?",
        "What is the RAM budget of the Echo desktop cache?",
    ] {
        let mut cmd = p.command("");
        if q.starts_with("Bora") {
            cmd.env(
                "PLUTOS_WORDS",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
            );
        }
        let reply = p.hook_command(cmd, q, SUBMIT, q);
        assert!(!reply.contains("\"verify\":true"), "{q}: {reply}");
    }
}

#[test]
fn ordinary_questions_do_not_request_a_graph_for_nouns() {
    let p = Project::new("no-graph-for-nouns");
    let vocab = Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt");
    for (prompt, needs_code) in [
        ("Oyuncunun ziplama yuksekligi ne kadar?", false),
        ("Urunler ne siklikla guncelleniyor?", false),
        ("What is the mobile cache memory budget?", false),
        ("Urun resminin dosya turu ne?", false),
        ("Test ortaminda veritabani hangisi?", false),
        ("Oyuncunun hareket kodunu duzeltir misin?", true),
        ("Dosya turu icin testi guncelle, sorun ne?", true),
        ("Can you debug the cache memory budget?", true),
        ("What should I change in memory.rs?", true),
        ("Can you test the database?", true),
        ("Can you test environment variable parsing?", true),
        ("What is the memory limit of the phone cache?", false),
    ] {
        let mut cmd = p.command("");
        cmd.env("PLUTOS_WORDS", &vocab);
        let reply = p.hook_command(cmd, prompt, SUBMIT, prompt);
        assert_eq!(
            reply.contains("\"paths\":"),
            needs_code,
            "{prompt}: {reply}"
        );
    }
}

#[test]
fn automatic_units_filter_siblings_before_ranking() {
    let p = Project::new("crowded-cache");
    let fact = "The Vale phone cache size is 33 MB.";
    let mut rows = vec![json!({"id":"valid","kind":"decision","text":fact})];
    for i in 100..130 {
        rows.push(json!({"id":format!("other{i}"),"kind":"decision",
                         "text":format!("The Vale mobile cache size is {i} entries.")}));
    }
    let docs = p.root.join("docs/handoff");
    fs::create_dir_all(&docs).unwrap();
    fs::write(
        docs.join("CONTEXT.json"),
        json!({"decisions":rows}).to_string(),
    )
    .unwrap();
    let reply = p.hook(
        "size-check",
        SUBMIT,
        "What is the memory budget for the Vale mobile cache?",
    );
    assert!(reply.contains(fact), "{reply}");
    assert_eq!(reply.matches("\"verify\":true").count(), 1, "{reply}");
}

#[test]
fn automatic_aliases_preserve_explicit_names_units_and_roles() {
    let p = Project::new("alias-qualifiers");
    let facts = [
        "The Kite app cache size is 22 MB.",
        "The Kite browser cache size is 81 MB.",
        "The Owl client cache size is 17 MB.",
        "The Owl server cache size is 37 MB.",
        "The Cedar mobile cache size is 85 MB.",
        "The Cedar mobile cache size is 400 files.",
        "The Cedar mobile cache size is 60 images.",
        "Sahil menu2 rengi turuncu.",
        "Sahil menubar rengi bordo.",
        "Sahil menu baslik yazi tipi Noto.",
        "Sahil menu metin yazi tipi Ubuntu.",
        "Sahil karakter ziplama mesafesi 4 metre.",
        "Sahil karakter ziplama yuksekligi 120cm.",
    ];
    let rows: Vec<_> = facts
        .iter()
        .enumerate()
        .map(|(i, text)| json!({"kind":"decision","id":format!("row{i}"),"text":text}))
        .collect();
    let d = p.root.join("docs/handoff");
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("CONTEXT.json"),
        json!({"decisions":rows}).to_string(),
    )
    .unwrap();
    for (prompt, index) in [
        ("What is the Kite app cache size?", 0),
        ("What is the Owl client cache size?", 2),
        ("What is the Cedar mobile cache size in MB?", 4),
        ("Sahil menu2 rengi ne?", 7),
        ("Sahil menubar rengi ne?", 8),
        ("Sahil menu metin yazi tipi ne?", 10),
        ("Sahil karakter ziplama mesafesi kac metre?", 11),
        ("Sahil karakter ziplama yuksekligi kac metre?", 12),
    ] {
        let mut cmd = p.command("");
        cmd.env(
            "PLUTOS_WORDS",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
        );
        let reply = p.hook_command(cmd, prompt, SUBMIT, prompt);
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            1,
            "{prompt}: {reply}"
        );
        assert!(reply.contains(facts[index]), "{prompt}: {reply}");
    }
}

#[test]
fn time_cost_and_size_are_not_interchangeable() {
    let p = Project::new("measurements");
    for note in [
        "Lale tanitim afisinin boyutu 601 KB.",
        "Lale yillik raporu 45 sayfa.",
        "Lale sunuculari 12 dakikada bir taraniyor.",
        "Lale tanitim filminin cozunurlugu 1080p.",
        "Elm monthly invoices are 17 pages.",
        "The Linden cache size is 720 entries.",
        "Lale katalog taramasi 11 dakika suruyor.",
    ] {
        p.run("", &["remember", note]);
    }
    for (question, expected) in [
        ("Lale tanitim afisinin boyutu kac KB?", "601 KB"),
        ("Lale tanitim afisinin boyutu kac piksel?", ""),
        ("Lale tanitim filminin cozunurlugu kac piksel?", "1080p"),
        ("Lale yillik raporu kac lira?", ""),
        ("Lale yillik raporu kac dakika?", ""),
        ("Lale sunucularinin taranmasi kac dakika suruyor?", ""),
        ("How many hours are Elm monthly invoices?", ""),
        ("How many pages are Elm monthly invoices?", "17 pages"),
        ("What is the Linden cache capacity?", "720 entries"),
        ("What is the memory budget of the Linden cache?", ""),
        ("Lale katalog taramasi kac dakikada bir?", ""),
        ("Lale katalog taramasi kac dakika suruyor?", "11 dakika"),
    ] {
        let mut cmd = p.command("");
        cmd.env(
            "PLUTOS_WORDS",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
        );
        let reply = p.hook_command(cmd, question, SUBMIT, question);
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            usize::from(!expected.is_empty()),
            "{question}: {reply}"
        );
        assert!(reply.contains(expected), "{question}: {reply}");
    }
}

#[test]
fn external_phrases_require_adjacent_words_and_do_not_erase_ids() {
    let p = Project::new("external-phrases");
    let dict = p.root.join("glossary.txt");
    fs::write(&dict, "alias contact help_desk supportdesk*\n").unwrap();
    let fact = "The Pine help desk is downstairs.";
    p.run("", &["remember", fact]);
    for (q, found) in [
        ("Where is the Pine contact?", true),
        ("Where is the Pine supportdesk?", true),
        ("Where is the Pine supportdesk2?", false),
        ("Where is the Pine help reception desk?", false),
    ] {
        let mut cmd = p.command("");
        cmd.env("PLUTOS_WORDS", &dict);
        let answer = p.hook_command(cmd, q, SUBMIT, q);
        assert_eq!(answer.contains(fact), found, "{q}: {answer}");
    }
}

#[test]
fn long_questions_keep_devices_actions_and_explicit_types() {
    let p = Project::new("confirmation");
    let notes = [
        "The Finch phone cache remains valid for 39 minutes.",
        "The Finch tablet cache remains fresh for 6 hours.",
        "The Finch tablet archive cache storage limit is 7 MB.",
        "Koz Cicegi'nin odeme sayfasinin yazi tipi Lora.",
        "Koz Cicegi giris belgesi PDF olarak gonderilir.",
        "Koz Cicegi giris sayfasinin zemin rengi krem.",
    ];
    for note in notes {
        p.run("", &["remember", note]);
    }
    for (q, answer) in [
        (
            "How long does the Finch phone cache stay fresh?",
            "39 minutes",
        ),
        (
            "How long does the Finch tablet cache stay fresh?",
            "6 hours",
        ),
        (
            "Can I change the Finch tablet archive cache storage limit in settings?",
            "",
        ),
        (
            "Is the Finch tablet archive cache storage limit 7 MB?",
            "7 MB",
        ),
        ("Koz Cicegi'nda odeme ekranindaki fontun adi ne?", "Lora"),
        ("Koz Cicegi’nda odeme ekranindaki fontun adi ne?", "Lora"),
        ("Koz Cicegi giris belgesi hangi formatta?", "PDF"),
        ("Koz Cicegi giris belgesi CSV olarak gonderilir mi?", ""),
        ("Koz Cicegi giris sayfasi varsayilan olarak kapali mi?", ""),
    ] {
        let mut cmd = p.command("");
        if q.starts_with("Koz") {
            cmd.env(
                "PLUTOS_WORDS",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
            );
        }
        let reply = p.hook_command(cmd, q, SUBMIT, q);
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            usize::from(!answer.is_empty()),
            "{q}: {reply}"
        );
        assert!(reply.contains(answer), "{q}: {reply}");
    }
}

#[test]
fn a_similar_number_in_the_wrong_project_is_not_evidence() {
    let p = Project::new("project-anchors");
    let notice = "Alder media transfer requests expire after 18 days.";
    let limit = "Kiraz bayilerinin yazdirma siniri 18 sayfa.";
    p.run("", &["remember", notice]);
    p.run("", &["remember", limit]);
    for (q, expected) in [
        (
            "After how many days do Alder media transfer requests expire?",
            notice,
        ),
        (
            "After how many days do Birch media transfer requests expire?",
            "",
        ),
        (
            "After how many days do Alder refund transfer requests expire?",
            "",
        ),
        ("Kiraz bayilerinin yazdirma siniri kac sayfa?", limit),
        ("Kavak bayilerinin yazdirma siniri kac sayfa?", ""),
        ("Kiraz bayilerinin tarama siniri kac sayfa?", ""),
        ("Kiraz bayilerinin yazdirma ucreti ne kadar?", ""),
    ] {
        let mut cmd = p.command("");
        if !q.starts_with("After") {
            cmd.env(
                "PLUTOS_WORDS",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
            );
        }
        let reply = p.hook_command(cmd, q, SUBMIT, q);
        assert_eq!(
            reply.matches("\"verify\":true").count(),
            usize::from(!expected.is_empty()),
            "{q}: {reply}"
        );
        assert!(reply.contains(expected), "{q}: {reply}");
    }
}

#[test]
fn the_quantity_must_count_the_requested_noun() {
    let p = Project::new("counted-nouns");
    let fact = "Atlas egitim kampinda otuz bisiklet var.";
    p.run("", &["remember", fact]);
    for (q, found) in [
        ("Atlas egitim kampinda kac bisiklet var?", true),
        ("Atlas egitim kampinda kac ogrenci var?", false),
        ("Atlas egitim kampinda kac arac bulunuyor?", false),
        ("Atlas egitim kampinda kac gun kaliyoruz?", false),
    ] {
        let mut cmd = p.command("");
        cmd.env(
            "PLUTOS_WORDS",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
        );
        let reply = p.hook_command(cmd, q, SUBMIT, q);
        assert_eq!(reply.contains(fact), found, "{q}: {reply}");
    }
}
