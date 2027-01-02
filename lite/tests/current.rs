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

    // Reject even after a hit. A foreign request must neither leak nor consume the pending notice.
    let rejected = reader.call(
        "plutos_recall",
        json!({"text":"deploy fridays","projectId":"0".repeat(64)}),
    );
    assert_eq!(rejected["isError"], true);
    assert_eq!(
        rejected["content"],
        json!([{"type":"text","text":"Project mismatch. Reconnect the intended project."}])
    );
    assert!(rejected.get("_meta").is_none());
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
    assert!(rules.contains("plutos_code_lookup") && rules.contains("plutos_context_for_task"));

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

fn expect_record(p: &Project, caption: &str, expected: &str, turkish: bool) {
    let mut cmd = p.command("");
    if turkish {
        cmd.env(
            "PLUTOS_WORDS",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("words/tr.txt"),
        );
    }
    let reply = p.hook_command(cmd, caption, SUBMIT, caption);
    assert_eq!(
        reply.matches("\"verify\":true").count(),
        usize::from(!expected.is_empty()),
        "{caption}: {reply}"
    );
    assert!(reply.contains(expected), "{caption}: {reply}");
}

#[test]
fn relation_time_is_not_a_count_or_a_price() {
    let p = Project::new("relation-dimensions");
    let duration = "The copper kiln holds the glaze for 36 minutes.";
    let count = "The copper kiln takes 12 tiles per tray.";
    let other = "The silver kiln holds the glaze for 19 minutes.";
    for note in [duration, count, other] {
        p.run("", &["remember", note]);
    }
    for (prompt, answer) in [
        (
            "What is the duration of the glaze hold in the copper kiln?",
            duration,
        ),
        ("How many tiles fit on each copper kiln tray?", count),
        (
            "What is the duration of the glaze hold in the silver kiln?",
            other,
        ),
        ("How many trays are in the copper kiln?", ""),
        ("How much does the copper kiln cost per minute?", ""),
        ("How long does the silver kiln take to cool?", ""),
        (
            "What is the duration of the glaze hold in the iron kiln?",
            "",
        ),
    ] {
        expect_record(&p, prompt, answer, false);
    }
}

#[test]
fn relation_seconds_are_evidence_for_duration_in_turkish() {
    let p = Project::new("relation-elapsed");
    let long = "Kehribar sensoru icin olcum 80 saniye surer.";
    let brief = "Mercan sensoru icin olcum 18 saniye surer.";
    let other = "Mercan sensoru icin baglanti 25 saniye surer.";
    for note in [long, brief, other] {
        p.run("", &["remember", note]);
    }
    for (prompt, answer) in [
        ("Mercan sensorunun olcum suresi ne kadar?", brief),
        ("Kehribar sensorunun olcum suresi ne kadar?", long),
        ("Mercan sensorunun baglanti suresi ne kadar?", other),
        ("Tas sensorunun olcum suresi ne kadar?", ""),
        ("Mercan sensorunun olcum araligi kac saniye?", ""),
        ("Mercan sensorunun olcum ucreti kac lira?", ""),
    ] {
        expect_record(&p, prompt, answer, true);
    }
}

#[test]
fn relation_measurements_do_not_answer_how_many() {
    let p = Project::new("relation-count");
    p.run(
        "",
        &[
            "remember",
            "The north observatory stores the sky charts for 24 hours.",
        ],
    );
    p.run(
        "",
        &[
            "remember",
            "The east locker holds steel tools weighing 480 grams.",
        ],
    );
    p.run("", &["remember", "The west shelf carries 8 stone molds."]);
    for prompt in [
        "How many sky charts are there in the north observatory?",
        "How many steel tools are there in the east locker?",
        "How much do the stone molds on the west shelf weigh?",
    ] {
        expect_record(&p, prompt, "", false);
    }
}

#[test]
fn relation_ambiguous_subject_does_not_pick_the_latest() {
    let p = Project::new("relation-ambiguity");
    for note in [
        "The morning glider lesson lasts 35 minutes.",
        "The evening glider lesson lasts 60 minutes.",
    ] {
        p.run("", &["remember", note]);
    }
    for prompt in [
        "What's the duration of the glider lesson?",
        "What is the duration of the afternoon glider lesson?",
        "What is the instructor's name for the evening glider lesson?",
    ] {
        expect_record(&p, prompt, "", false);
    }
}

#[test]
fn relation_same_subject_needs_the_right_property() {
    let p = Project::new("relation-properties");
    let cost = "Orion briefing costs $12.50 per guest.";
    let clock = "The Orion briefing starts at 14:35.";
    let length = "The Orion conveyor is 400 metres long.";
    let rate = "The Orion conveyor moves at 8 metres per second.";
    for fact in [cost, clock, length, rate, "The Orion client uses TLS."] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("What is the price of the Orion briefing?", cost),
        ("What time is the Orion briefing?", clock),
        ("How long is the Orion conveyor?", length),
        ("How fast is the Orion conveyor?", rate),
        ("How wide is the Orion conveyor?", ""),
        ("Which file format does the Orion client use?", ""),
        ("How many seconds does the Orion conveyor take?", ""),
        ("What is the weight of the Orion conveyor?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
}

#[test]
fn relation_compact_values_and_unfamiliar_names() {
    let p = Project::new("relation-units");
    let mass = "A Nacre cell is 70g.";
    let voltage = "A Nacre cell is rated at 3.2V.";
    let temperature = "The Coral glazing cycle targets 620 C.";
    let duration = "The Coral glazing cycle lasts 8h.";
    for fact in [
        mass,
        voltage,
        temperature,
        duration,
        "Atlas paketi 12 kilobayt.",
    ] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("How heavy is a Nacre cell?", mass),
        ("What is the voltage of a Nacre cell?", voltage),
        ("How hot should the Coral glazing cycle get?", temperature),
        ("How long does the Coral glazing cycle take?", duration),
        ("What is the amperage of a Nacre cell?", ""),
        ("What is the voltage of a Copper cell?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
    expect_record(&p, "Atlas paketi kac kilo?", "", true);
}

#[test]
fn relation_variants_and_numbers_are_local() {
    let p = Project::new("relation-roles");
    let seats = "Atlas seats: 15 for the 09:00 show.";
    for fact in [
        seats,
        "The Atlas Y battery weighs 180 grams.",
        "Orion allows 8 files.",
        "The Ember meeting costs $12.50 per guest.",
    ] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("How many Atlas seats?", seats),
        ("How heavy is the Atlas X battery?", ""),
        ("How many files does Orion require?", ""),
        ("What time is the Ember meeting?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
}

#[test]
fn relation_wide_postings_and_ineligible_rows_do_not_hide_the_subject() {
    let p = Project::new("relation-wide");
    let brain = p.root.join(".plutos/brain");
    for i in 0..75 {
        fs::write(brain.join(format!("r-history-{i}.json")),
            json!({"id":format!("r-history-{i}"), "kind":"session", "text":"Quartz casting mould trials."}).to_string()).unwrap();
        fs::write(brain.join(format!("r-other-{i}.json")),
            json!({"id":format!("r-other-{i}"), "kind":"decision", "text":format!("The amber casting mould batch B{i} is 84g.")}).to_string()).unwrap();
    }
    let fact = "The quartz casting mould is 140g.";
    p.run("", &["remember", fact]);
    expect_record(&p, "How heavy is the quartz casting mould?", fact, false);
    expect_record(&p, "How heavy is the amber casting mould?", "", false);
    expect_record(&p, "How heavy is the silver casting mould?", "", false);
}

#[test]
fn relation_updates_reach_readers_and_never_recall_hidden_evidence() {
    let p = Project::new("relation-notice");
    let q = "How heavy is the linen bundle?";
    let old = "The linen bundle is 110g.";
    let new = "The linen bundle is 135g.";
    let id = p.id(&p.run("", &["remember", old]));
    assert!(p.hook("reader", SUBMIT, q).contains(old));
    assert_eq!(p.hook("reader", SUBMIT, q), "");
    p.run("writer", &["supersede", &id, new]);
    assert!(p.hook("reader", SUBMIT, "Thanks").contains(new));
    assert_eq!(p.hook("reader", SUBMIT, "Thanks"), "");
    let reply = p.hook("new-reader", SUBMIT, q);
    assert!(reply.contains(new) && !reply.contains(old), "{reply}");
    p.run(
        "",
        &[
            "remember",
            &format!(
                "The satin bundle {} is 950g.",
                "contains woven threads. ".repeat(10)
            ),
        ],
    );
    expect_record(&p, "How heavy is the satin bundle?", "", false);
}

#[test]
fn batches_of_concurrent_readers_keep_isolated_notices() {
    let p = Project::new("mark-batches");
    let old = p.id(&p.run("", &["remember", "The velvet kit weighs 91 grams."]));
    let replacement = "The velvet kit weighs 85 grams.";
    for batch in 0..10 {
        std::thread::scope(|threads| {
            for r in 0..8 {
                let reader = format!("participant-{batch}-{r}");
                let project = &p;
                threads.spawn(move || {
                    let reply = project.hook(&reader, SUBMIT, "How heavy is the velvet kit?");
                    assert!(reply.contains("91 grams"), "{reader}: {reply}");
                });
            }
        });
    }
    p.run("writer", &["supersede", &old, replacement]);
    for batch in 0..10 {
        for r in 0..8 {
            let reader = format!("participant-{batch}-{r}");
            let note = p.hook(&reader, SUBMIT, "Thanks");
            assert!(note.contains(replacement), "{reader}: {note}");
            assert!(p.hook(&reader, SUBMIT, "Thanks").is_empty());
        }
    }
    assert!(p.hook("observer", SUBMIT, "Thanks").is_empty());
}

#[test]
fn relation_units_bind_to_the_requested_property() {
    let p = Project::new("partial-nouns");
    let item = "The cobalt line at Harrow has a 14-minute inspection cycle.";
    let outer = "The outer lining of the Indigo pack is 490 g.";
    let inner = "The inner lining of the Indigo pack is 130 g.";
    for fact in [item, outer, inner] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        (
            "How long does an inspection of the cobalt line at Harrow take?",
            item,
        ),
        (
            "What is the fabric weight of the Indigo pack's outer lining?",
            outer,
        ),
        (
            "What is the fabric weight of the Indigo pack's inner lining?",
            inner,
        ),
        ("What is the fabric weight of the Indigo pack lining?", ""),
        (
            "What is the cost of the outer lining of the Indigo pack?",
            "",
        ),
        ("How heavy is the outer lining of the Crimson pack?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
}

#[test]
fn relation_inflected_activities_are_distinct_from_new_subjects() {
    let p = Project::new("activities");
    let fact = "Kuzey terminalinde kutu sayimi 14 dakika surer.";
    p.run("", &["remember", fact]);
    for (q, w) in [
        (
            "Kuzey terminalinde kutu sayimina kac dakika ayirmaliyim?",
            fact,
        ),
        ("Kuzey terminalindeki kutu sayimi ne kadar suruyordu?", fact),
        (
            "Guney terminalinde kutu sayimina kac dakika ayirmaliyim?",
            "",
        ),
        (
            "Kuzey terminalindeki zarf sayimina kac dakika ayirmaliyim?",
            "",
        ),
        ("Kuzey terminalinde kutu sayimina kac kisi lazim?", ""),
    ] {
        expect_record(&p, q, w, true);
    }
}

#[test]
fn relation_an_unmentioned_activity_does_not_inherit_the_unit() {
    let p = Project::new("different-activity");
    p.run(
        "",
        &[
            "remember",
            "The alder cabin pump running speed is 6 meters per second.",
        ],
    );
    p.run(
        "",
        &[
            "remember",
            "Turna arabasinin ormanda surus hizi saniyede 8 metre.",
        ],
    );
    expect_record(
        &p,
        "What is the alder cabin pump cleaning speed?",
        "",
        false,
    );
    expect_record(&p, "Turna arabasinin ormanda kesme hizi ne?", "", true);
}

#[test]
fn relation_temporal_adjectives_are_not_intervals_or_prices() {
    let p = Project::new("temporal-adjectives");
    let sec = "Mercan vincinde 74 saniyelik fren testi yapilir.";
    let mins = "Kayis standinda 22 dakikalik alistirma yapilir.";
    let hrs = "Kiraz makarasinda 8 saatlik isil islem uygulanir.";
    for fact in [
        sec,
        mins,
        hrs,
        "Lacivert tezgah her 34 dakikada bir kontrol edilir.",
    ] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("Mercan vincinde fren testinin suresi kac saniye?", sec),
        ("Kayis standindaki alistirma kac dakika suruyor?", mins),
        ("Kiraz makarasinda isil islem kac saat suruyor?", hrs),
        ("Mercan vincinde fren testi kac lira?", ""),
        ("Lacivert tezgah kontrolu kac dakika suruyor?", ""),
    ] {
        expect_record(&p, q, w, true);
    }
}

#[test]
fn incomplete_receipt_keeps_earlier_reads_and_unrelated_sessions_separate() {
    let p = Project::new("interrupted-mark");
    let item = "The falcon duffel weighs 47 grams.";
    let old = p.id(&p.run("", &["remember", item]));
    let question = "How heavy is the falcon duffel?";
    let private = "example-local-session";
    assert!(p.hook(private, SUBMIT, question).contains(item));
    let ledger = fs::read_dir(p.base.join("cache"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "reads"))
        .unwrap();
    let text = fs::read_to_string(&ledger).unwrap();
    assert!(text.contains(&old));
    for data in [private, item, question] {
        assert!(!text.contains(data));
    }
    fs::OpenOptions::new()
        .append(true)
        .open(&ledger)
        .unwrap()
        .write_all(b"\n[\"partial")
        .unwrap();
    assert!(p.hook("bob", SUBMIT, question).contains(item));
    let next = "The falcon duffel weighs 24 grams.";
    p.run("admin", &["supersede", &old, next]);
    for key in [private, "bob"] {
        assert!(p.hook(key, SUBMIT, "Thanks").contains(next));
        assert!(p.hook(key, SUBMIT, "Thanks").is_empty());
    }
    assert!(p.hook("eve", SUBMIT, "Thanks").is_empty());
}

#[test]
fn unrecognized_receipt_format_falls_back_to_the_database() {
    let p = Project::new("receipt-compat");
    let item = "The spruce beam weighs 23 kilograms.";
    let id = p.id(&p.run("", &["remember", item]));
    let db = fs::read_dir(p.base.join("cache"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "sqlite"))
        .unwrap();
    let ledger = db.with_extension("reads");
    fs::write(&ledger, "Unrecognized").unwrap();
    assert!(
        p.hook("reader", SUBMIT, "How heavy is the spruce beam?")
            .contains(item)
    );
    let next = "The spruce beam weighs 18 kilograms.";
    p.run("writer", &["supersede", &id, next]);
    assert!(p.hook("reader", SUBMIT, "Thanks").contains(next));
    assert!(p.hook("reader", SUBMIT, "Thanks").is_empty());
    assert_eq!(fs::read_to_string(ledger).unwrap(), "Unrecognized");
}

#[test]
fn fresh_session_has_no_cursor_until_it_receives_context() {
    let p = Project::new("empty-session");
    let session = "fresh";
    let fact = "The amber crate weighs 32 grams.";
    p.run("", &["remember", fact]);
    let prompt = "How heavy is the amber crate?";
    let count = || fs::read_dir(p.base.join("cache/sessions")).map_or(0, |entries| entries.count());
    p.hook(session, "SessionStart", "");
    assert_eq!(count(), 0);
    assert!(p.hook(session, SUBMIT, "Thanks").is_empty());
    assert_eq!(count(), 0);
    assert!(p.hook(session, SUBMIT, prompt).contains(fact));
    assert_eq!(count(), 1);
    assert!(p.hook(session, SUBMIT, prompt).is_empty());
    p.hook(session, "SessionStart", "");
    assert!(p.hook(session, SUBMIT, prompt).contains(fact));
}

#[test]
fn relation_time_roles_and_question_heads_are_not_just_subject_filters() {
    let p = Project::new("role-questions");
    let plain = "The glass archive opens with a brass key.";
    let timetable = "The paper archive opens on Thursdays.";
    let sender = "The mail wagon goes from Auburn to Clover each evening.";
    let record = "Kulup odasinda yillik bultenler dosyalanir.";
    for fact in [plain, timetable, sender, record] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("When does the glass archive open?", ""),
        ("When does the paper archive open?", timetable),
        ("Which company opens the glass archive?", ""),
        ("When does the mail wagon go from Auburn to Clover?", sender),
        ("When does the mail wagon go from Clover to Auburn?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
    expect_record(
        &p,
        "Kulup odasinda yillik bultenleri kim dosyalar?",
        "",
        true,
    );
}
#[test]
fn relation_candidates_need_the_right_named_variant() {
    let p = Project::new("named-qualifiers");
    let alpha = "Orchid north wing emergency radio weighs 255 grams.";
    let beta = "The river patrol gives the dawn signal at 07:25.";
    p.run("", &["remember", alpha]);
    p.run("", &["remember", beta]);
    for (q, w) in [
        (
            "What is the weight of the Orchid north wing emergency radio?",
            alpha,
        ),
        (
            "What is the weight of the Orchid south wing emergency radio?",
            "",
        ),
        (
            "What is the weight of the Orchid north wing emergency radio Pro?",
            "",
        ),
        (
            "What is the weight of the Magenta north wing emergency radio?",
            "",
        ),
        ("When does the river patrol give the dawn signal?", beta),
        ("What is the cost of the river patrol dawn signal?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
}

#[test]
fn relation_actor_needs_the_same_action_and_schedule_needs_new_evidence() {
    let p = Project::new("role-bindings");
    let brass = "Çatı terasındaki fenerleri akşamları nöbetçi çırak yakar.";
    let foreman = "Yedek kumaşları dokuma sorumlusu sayar.";
    let manifest = "The dockside clerk files the weekly manifests.";
    let charter = "The guild charter hangs in the south chamber of the library.";
    for fact in [brass, foreman, manifest, charter] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("Çatı terasındaki fenerleri kim yakar?", brass),
        ("Çatı terasındaki fenerleri kim söndürür?", ""),
        ("Çatı terasındaki fenerleri kim tamir eder?", ""),
        ("Yedek kumaşları sayan kim?", foreman),
        ("Yedek kumaşları kim satın alır?", ""),
    ] {
        expect_record(&p, q, w, true);
    }
    for (q, w) in [
        ("Who files the weekly manifests?", manifest),
        ("When are the weekly manifests filed?", ""),
        ("Where can I find the guild charter?", charter),
        ("Where can I find the guild charter duplicate?", ""),
    ] {
        expect_record(&p, q, w, false);
    }
}

#[test]
fn relation_inflection_alternates_keep_the_object_distinct() {
    let p = Project::new("short-vowels");
    let stamp = "Pirinç mühür güney holündeki kasada durur.";
    let cloth = "Yedek kumaşları dokuma sorumlusu sayar.";
    for fact in [stamp, cloth] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        ("Pirinç mührü nerede bulabilirim?", stamp),
        ("Yedek kumaşların sayımını kim yapıyor?", cloth),
        ("Pirinç mühür kaç gram?", ""),
        ("Yedek kumaşlar kaç tane?", ""),
    ] {
        expect_record(&p, q, w, true);
    }
}

#[test]
fn relation_an_operation_and_location_do_not_supply_a_missing_object() {
    let p = Project::new("roles-and-objects");
    let one = "In the depot vault, scanned expense receipts expire after 16 days.";
    let two = "The field samples in the silver cooler are checked every six hours.";
    for fact in [one, two] {
        p.run("", &["remember", fact]);
    }
    for (q, w) in [
        (
            "When do scanned expense receipts expire in the depot vault?",
            one,
        ),
        (
            "When do signed employee contracts expire in the depot vault?",
            "",
        ),
        (
            "When do archived planning notes expire in the depot vault?",
            "",
        ),
        (
            "How often are field samples checked in the silver cooler?",
            two,
        ),
        (
            "How often are packaged spare filters checked in the silver cooler?",
            "",
        ),
    ] {
        expect_record(&p, q, w, false)
    }
}

#[test]
fn tr_connect_inflected_actions_and_measurements() {
    let p = Project::new("tr-actions");
    let coat = "Mercan perdelerin kuruması için 28 dakika beklenir.";
    let line = "Vitrindeki düğmeler arasında 18 milimetre boşluk bırakılır.";
    let size = "Yedek perçinlerin uzunluğu 23 milimetredir.";
    let box_limit = "Her çekmeceye en fazla altı mercek yerleştirilir.";
    for fact in [coat, line, size, box_limit] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        (
            "Mercan perdeleri yıkadım. Bunların kuruması ne kadar sürüyor?",
            coat,
        ),
        (
            "Vitrinin düğmelerinin aralığını kaç milimetre ayarlayayım?",
            line,
        ),
        ("Yedek perçinin boyu kaç mm?", size),
        (
            "Çekmece başına düşen mercek sayısının üst sınırı neydi?",
            box_limit,
        ),
        ("Yedek perçin kaç milimetre kalınlığında?", ""),
        ("Çekmecelere en fazla kaç ayna koyabiliyoruz?", ""),
        ("Mercan perdeleri yıkamak kaç dakika sürüyor?", ""),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_opposites_actions_and_counted_subjects_stay_distinct() {
    let p = Project::new("tr-property");
    let north = "Kuzey geçidinde yedi heykel sergileniyor.";
    let count = "Her heykelin önünde üç çelenk bulunur.";
    let old = "İlk baskıda çevirmenin adı kapakta yazılır.";
    let text = "Arka kapaktaki çizimlerin çevresi laciverttir.";
    for fact in [north, count, old, text] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Kuzey geçidinde kaç heykel var?", north),
        ("Heykel başına kaç çelenk düşüyor?", count),
        ("Güney geçidinde kaç heykel sergileniyor?", ""),
        ("Her çelengin önünde kaç heykel bulunur?", ""),
        ("İkinci baskıda çevirmenin adı nerede yazıyor?", ""),
        ("Ön kapaktaki çizimlerin çevresi hangi renk?", ""),
        ("Kuzey geçidindeki heykelleri kim sergiliyor?", ""),
        ("Arka kapaktaki çizimleri hangi kalemle yaptık?", ""),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_opposed_directions_spacing_and_rates() {
    let p = Project::new("tr-directives");
    let gate = "Atlas güneybatı kapısının rengi yeşil.";
    let shelf = "Atlas raf aralığı 35 cm.";
    let stock = "Atlas deposunda toplam 12 etiket var.";
    let label = "Ufuk ön yüz rengi mavi, arka yüz rengi gri.";
    let package = "Etiket kutularımızda her pakete dört kupon eklenir.";
    for fact in [gate, shelf, stock, label, package] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Atlas kuzeydoğu kapısının rengi ne?", ""),
        ("Atlas güneybatı kapısı ne renk?", gate),
        ("Atlas raf genişliği kaç cm?", ""),
        ("Atlas rafları arasındaki mesafe kaç santim?", shelf),
        ("Atlas deposunda paket başına kaç etiket var?", ""),
        ("Ufuk ön yüz rengi ne?", label),
        (
            "Etiket kutularında paket başına kaç kupon düşüyor?",
            package,
        ),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_opposite_traits_and_quantity_scope() {
    let p = Project::new("tr-traits");
    let price = "Kuzey pazarında tuzlu böreklerin fiyatı 65 lira.";
    let crate_color = "Batı ambarında kapalı kasaların rengi bordo.";
    let cart_weight = "Akçay geçidinde boş vagonların ağırlığı 860 kilogram.";
    let count = "Gümüş iskelesinde her tekneye altı halat bağlanır.";
    let wool = "Atölyede desensiz kumaşın eni 94 santimetre.";
    for fact in [price, crate_color, cart_weight, count, wool] {
        p.run("", &["remember", fact]);
    }
    for (question, want) in [
        ("Kuzey pazarında tuzlu böreklerin fiyatı kaç lira?", price),
        ("Kuzey pazarında tuzsuz böreklerin fiyatı kaç lira?", ""),
        ("Batı ambarında kapalı kasaların rengi nedir?", crate_color),
        ("Batı ambarında açık kasaların rengi nedir?", ""),
        (
            "Akçay geçidinde boş vagonların ağırlığı kaç kilo?",
            cart_weight,
        ),
        ("Akçay geçidinde dolu vagonların ağırlığı kaç kilo?", ""),
        ("Gümüş iskelesinde tekne başına kaç halat var?", count),
        ("Gümüş iskelesinde toplam kaç halat var?", ""),
        ("Gümüş iskelesinde kaç tekne var?", ""),
        ("Atölyede desenli kumaşın eni kaç santim?", ""),
    ] {
        expect_record(&p, question, want, true);
    }
}

#[test]
fn tr_counted_noun_and_missing_attribute_need_a_witness() {
    let p = Project::new("tr-counted-noun");
    let record = "Çınar iskelesinde tekneye altı paket yüklenir.";
    let code = "Kırmızı tepsideki ürünler kodlarına göre sıralanır.";
    for fact in [record, code] {
        p.run("", &["remember", fact]);
    }
    for (question, want) in [
        ("Çınar iskelesinde tekneye kaç paket yüklenir?", record),
        ("Çınar iskelesinde tekneye kaç hoparlör yüklenir?", ""),
        ("Çınar iskelesinde tekneye kaç defter yüklenir?", ""),
        (
            "Kırmızı tepsideki ürünlere ne tür adlarla kod veriyoruz?",
            "",
        ),
    ] {
        expect_record(&p, question, want, true);
    }
}

#[test]
fn tr_written_numbers_and_calendar_answers_stay_separate() {
    let p = Project::new("tr-calendar-and-counts");
    let hour = "Dokuma atölyesinin akşam oturumu saat beşte başlıyor.";
    let month = "Dokuma atölyesinin yeni sınıfları eylülde açılıyor.";
    let time = "Boyalı ipler bir gün dinlendiriliyor.";
    let count = "Açık rafların her bölümüne ikişer makara yerleştiriliyor.";
    for fact in [hour, month, time, count] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Dokuma atölyesinin akşam oturumu kaçta başlar?", hour),
        ("Dokuma atölyesinin sabah oturumu kaçta başlıyor?", ""),
        (
            "Dokuma atölyesinin yeni sınıfları hangi ay açılıyor?",
            month,
        ),
        ("Boyalı ipleri kaç gün dinlendiriyoruz?", time),
        ("Boyalı ipler kaç tane?", ""),
        (
            "Açık rafların her bölümüne kaçar makara yerleştiriliyor?",
            count,
        ),
        (
            "Kapalı rafların her bölümüne kaçar makara yerleştiriliyor?",
            "",
        ),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_a_close_description_cannot_stand_in_for_an_answer() {
    let p = Project::new("tr-missing-answer");
    let gap = "Geçici rayların arası 45 cm.";
    let work = "Bakım ekibi çalışmayan pompaları işaretliyor.";
    let one = "Depo nöbetçileri çıkışta bir anahtar teslim eder.";
    let position = "Ahşap eşiğin altı vernikli.";
    for fact in [gap, work, one, position] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Geçici rayların arası kaç santimetre?", gap),
        ("Geçici rayların arası kaç milimetre?", gap),
        ("Geçici rayların arası kaç mililitre?", ""),
        ("Kalıcı rayların arası kaç cm?", ""),
        ("Çalışmayan pompaları kim işaretliyor?", work),
        ("Çalışan pompaları kim işaretliyor?", ""),
        ("Depo nöbetçileri çıkışta kaç anahtar teslim eder?", one),
        ("Depo nöbetçileri çıkışta kaç koli teslim eder?", ""),
        ("Ahşap eşikte kaç çivi var?", ""),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_keep_negation_and_transfer_direction_before_expanding_a_question() {
    let p = Project::new("tr-action-qualifiers");
    let returns = "Lale mağazasında pazartesi günleri iadeleri almıyoruz.";
    let import = "Müşteri şablonunu içe aktarırken alanları virgülle ayırıyoruz.";
    let photos = "Kursun ilk haftasında fotoğraf çekilmedi.";
    for fact in [returns, import, photos] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Lale mağazasında hangi gün iadeleri almıyoruz?", returns),
        ("Lale mağazasında hangi gün iadeleri alıyoruz?", ""),
        (
            "Müşteri şablonunu içe aktarırken alanları neyle ayırıyoruz?",
            import,
        ),
        (
            "Müşteri şablonunu dışa aktarırken alanları neyle ayırıyoruz?",
            "",
        ),
        ("Kursun hangi haftasında fotoğraf çekilmedi?", photos),
        ("Kursun hangi haftasında fotoğraf çekildi?", ""),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_opposite_affixes_are_checked_before_synonyms() {
    let p = Project::new("tr-affixes");
    let bus = "Ücretli servislerde her yolcuya en fazla iki valiz ayrılır.";
    let entry = "Atölyeye gelen kargolar mavi etiketle işaretlenir.";
    let seal = "Mühürlenmiş zarfın üst kenarı 12 santimetredir.";
    for fact in [bus, entry, seal] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        (
            "Ücretli servislerde her yolcuya en fazla kaç valiz ayrılır?",
            bus,
        ),
        (
            "Ücretsiz servislerde her yolcuya en fazla kaç valiz ayrılır?",
            "",
        ),
        (
            "Atölyeye gelen kargolar hangi renk etiketle işaretlenir?",
            entry,
        ),
        (
            "Atölyeden giden kargolar hangi renk etiketle işaretlenir?",
            "",
        ),
        ("Mühürlenmiş zarfın üst kenarı kaç santimetre?", seal),
        ("Mühürlenmemiş zarfın üst kenarı kaç santimetre?", ""),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_one_attribute_cannot_identify_both_the_topic_and_the_answer() {
    let p = Project::new("tr-attribute-roles");
    let record = "Mavi şeritteki bisikletler için her sırada 4 park yeri var.";
    let complete = "Sarı şeritteki bisikletler için turuncu park işareti var.";
    for fact in [record, complete] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        (
            "Mavi şeritteki bisikletler için her sırada kaç park yeri var?",
            record,
        ),
        (
            "Mavi şeritteki bisikletler için hangi renk park işareti var?",
            "",
        ),
        (
            "Sarı şeritteki bisikletler için hangi renk park işareti var?",
            complete,
        ),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_an_event_and_its_aftermath_are_different_questions() {
    let p = Project::new("tr-event-order");
    let record = "Dağıtım ekibi boş sandıkları depodan iskeleye götürüyor.";
    let next = "Dolum bittikten sonra bidonlar hangara taşınıyor.";
    for fact in [record, next] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        (
            "Dağıtım ekibi boş sandıkları depodan nereye götürüyor?",
            record,
        ),
        (
            "Dağıtım ekibi boş sandıkları iskeleye götürdükten sonra nereye bırakıyor?",
            "",
        ),
        ("Dolum bittikten sonra bidonlar nereye taşınıyor?", next),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_keeps_the_direction_of_a_named_route() {
    let p = Project::new("tr-return-trip");
    let outward = "Mersin'den Ankara'ya trenin kalkış saati 08:30.";
    let back = "Ankara'dan Mersin'e trenin kalkış saati 12:15.";
    let question = "Mersin'den Ankara'ya trenin kalkış saati kaçtı?";
    p.run("", &["remember", back]);
    expect_record(&p, question, "", true);
    p.run("", &["remember", outward]);
    expect_record(&p, question, outward, true);
    expect_record(
        &p,
        "Ankara’dan Mersin’e trenin kalkış saati kaçtı?",
        back,
        true,
    );
    expect_record(
        &p,
        "Mersin'den Konya'ya trenin kalkış saati kaçtı?",
        "",
        true,
    );
}

#[test]
fn tr_a_unit_can_modify_the_object_of_an_action() {
    let p = Project::new("tr-requested-evidence");
    let price = "Yuva girişinde 8 liralık bilet kesilecek.";
    let level = "Haznede su seviyesi 32 santime düşünce dolum başlıyor.";
    let person = "Sahne direğinin montaj yüksekliğini Derya'nın önerisiyle 85 santime indirdik.";
    for fact in [price, level, person] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Yuva girişinde kaç liralık bilet kesilecek?", price),
        ("Yuva girişinde kaç liralık fatura kesilecek?", ""),
        (
            "Haznede su seviyesi hangi yüksekliğe inince dolum başlıyor?",
            level,
        ),
        (
            "Haznede su seviyesi hangi yüksekliğe çıkınca dolum bitiyor?",
            "",
        ),
        (
            "Sahne direğinin montaj yüksekliğini düşürmeyi kim önerdi?",
            person,
        ),
        ("Sahne direğinin montaj yüksekliği kaç santim?", person),
        (
            "Sahne direğinin montaj yüksekliğini düşürmeyi hangi gün önerdi?",
            "",
        ),
    ] {
        expect_record(&p, q, want, true);
    }
}

#[test]
fn tr_participants_can_be_expressed_from_either_point_of_view() {
    let p = Project::new("tr-transaction");
    let note = "Pelin turnike kartını Arda'ya teslim etti.";
    let fee = "Kıyı hattı için ayrıca ödeme almıyoruz.";
    for fact in [note, fee] {
        p.run("", &["remember", fact]);
    }
    for (q, want) in [
        ("Pelin turnike kartını kime teslim etti?", note),
        ("Arda turnike kartını kime teslim etti?", ""),
        ("Arda turnike kartını kimden aldı?", note),
        ("Kıyı hattı için ayrıca ödeme alıyor muyuz?", fee),
    ] {
        expect_record(&p, q, want, true);
    }
}
#[test]
fn tr_an_accusative_name_identifies_the_object_in_both_word_orders() {
    let p = Project::new("tr-accusative");
    let note = "Gamze, Sercan'ı çalışma salonunda saat 15:40'ta aradı.";
    let reverse = "Sercan, Gamze'yi çalışma salonunda saat 11:25'te aradı.";
    p.run("", &["remember", note]);
    expect_record(
        &p,
        "Sercan, Gamze'yi çalışma salonunda saat kaçta aradı?",
        "",
        true,
    );
    p.run("", &["remember", "--new", reverse]);
    for (question, answer) in [
        (
            "Sercan, Gamze’yi çalışma salonunda saat kaçta aradı?",
            reverse,
        ),
        ("Sercan'ı çalışma salonunda Gamze saat kaçta aradı?", note),
        ("Gamze, Sercan’ı çalışma salonunda saat kaçta aradı?", note),
    ] {
        expect_record(&p, question, answer, true);
    }
}

#[test]
fn tr_time_and_place_do_not_reverse_an_action() {
    let p = Project::new("tr-operations");
    let start = "Liman ekibi hafta içi vinç kapısını saat 07:35'te açıyor.";
    let end = "Liman ekibi hafta içi vinç kapısını saat 18:20'de kapatıyor.";
    p.run("", &["remember", end]);
    let a = "Liman ekibi hafta içi vinç kapısını saat kaçta açıyor?";
    expect_record(&p, a, "", true);
    p.run("", &["remember", "--new", start]);
    expect_record(&p, a, start, true);
    expect_record(
        &p,
        "Liman ekibi hafta içi vinç kapısını saat kaçta kapatıyor?",
        end,
        true,
    );
}

#[test]
fn tr_who_received_a_named_permission() {
    let p = Project::new("tr-permission");
    let delegated = "Muhasebe portalında iade talebi açma yetkisini Sibel'e verdik.";
    p.run("", &["remember", delegated]);
    for (q, want) in [
        (
            "Muhasebe portalında iade talebi açma yetkisi kime verildi?",
            delegated,
        ),
        (
            "Muhasebe portalında iade talebi açma yetkisi kimden alındı?",
            "",
        ),
        (
            "Muhasebe portalında iade talebi açma yetkisi hangi gün verildi?",
            "",
        ),
    ] {
        expect_record(&p, q, want, true);
    }
}
#[test]
fn tr_an_inflected_price_still_has_a_unit() {
    let p = Project::new("tr-price");
    let note = "Kamp ücretini 470 liraya yükselttik.";
    p.run("", &["remember", note]);
    for (q, result) in [
        ("Kamp ücretini kaç liraya yükselttik?", note),
        ("Kamp ücretini kaç lira yaptık?", note),
        ("Kamp ücreti eskiden kaç liraydı?", ""),
        ("Kamp ücretini kaç dakikaya yükselttik?", ""),
    ] {
        expect_record(&p, q, result, true);
    }
}

#[test]
fn tr_the_measured_temperature_is_not_the_setting_or_the_operator() {
    let p = Project::new("tr-temperature");
    let observed = "Deney odasında ortam sıcaklığını 17 derece olarak ölçtük.";
    let planned = "Deney odasında ortam sıcaklığını 21 dereceye ayarladık.";
    let read = "Deney odasında ortam sıcaklığını kaç derece olarak ölçtük?";
    let target = "Deney odasında ortam sıcaklığını kaç dereceye ayarladık?";
    p.run("", &["remember", observed]);
    expect_record(&p, target, "", true);
    expect_record(&p, "Deney odasında ortam sıcaklığını kim ölçtü?", "", true);
    p.run("", &["remember", "--new", planned]);
    expect_record(&p, read, observed, true);
    expect_record(&p, target, planned, true);
}

#[test]
fn tr_use_the_final_question_for_type_and_retain_identifiers() {
    let p = Project::new("tr-qualifiers");
    let event = "Liman ekibi hafta içi vinç kapısını saat 07:35'te açıyor.";
    p.run("", &["remember", event]);
    for intro in ["Teslimat ücreti kesinleşti.", "Teslimat ücreti otuz lira."] {
        expect_record(
            &p,
            &format!("{intro} Liman ekibi hafta içi vinç kapısını saat kaçta açıyor?"),
            event,
            true,
        );
    }
    for intro in ["İş emri 318.", "Sürüm 527.", "Teslimat ücreti 910 lira."] {
        expect_record(
            &p,
            &format!("{intro} Liman ekibi hafta içi vinç kapısını saat kaçta açıyor?"),
            "",
            true,
        );
    }
}

#[test]
fn tr_do_not_reuse_the_ordinal_in_the_question_as_the_rank() {
    let p = Project::new("tr-ordinal");
    let duration = "Bora ilk elemede parkuru 64 saniyede tamamladı.";
    let rank = "Bora son elemede parkuru dördüncü sırada bitirdi.";
    p.run("", &["remember", duration]);
    expect_record(
        &p,
        "Bora ilk elemede parkuru kaçıncı sırada tamamladı?",
        "",
        true,
    );
    p.run("", &["remember", "--new", rank]);
    expect_record(
        &p,
        "Bora son elemede parkuru kaçıncı sırada bitirdi?",
        rank,
        true,
    );
}

#[test]
fn english_keywords_rank_regular_plurals_without_broadening_prefixes() {
    let p = Project::new("english-plural");
    let export = "The export copy goes to the vault.";
    let backup = "Store backup copies for 45 days.";
    for record in [
        backup,
        export,
        "Copper wire arrives on Monday.",
        "The delivery city is Berlin.",
    ] {
        p.run("", &["remember", record]);
    }
    for (q, expected) in [
        ("export copies", export),
        ("backup copy", backup),
        ("cities", "The delivery city is Berlin."),
    ] {
        let result = p.run("", &["recall", q]);
        assert_eq!(result["matches"][0]["text"], expected, "{q}: {result}");
        assert!(!result["matches"].to_string().contains("Copper wire"));
    }
}

#[test]
fn english_questions_reject_lookalikes_but_keep_real_plurals() {
    let p = Project::new("english-lookalikes");
    let policy = "Only the Cedar team can edit the entry policy.";
    p.run("", &["remember", policy]);
    p.run("", &["remember", "Package registry server is Orion."]);
    for q in ["Who is the entry police?", "Which package region?"] {
        let hits = p.run("", &["recall", q]);
        assert_eq!(hits["matches"], json!([]), "{q}: {hits}");
    }
    assert_eq!(
        p.run("", &["recall", "Who can edit the entry policies?"])["matches"][0]["text"],
        policy
    );
}

#[test]
fn english_named_assignments_keep_the_role_and_predicate() {
    let p = Project::new("english-assignment");
    let city = "The quarantine city is Siena.";
    let host = "The content delivery cluster is Aster.";
    for record in [
        city,
        host,
        "The index server is Offline.",
        "The file server is Unknown.",
        "The billing server is Under maintenance.",
    ] {
        p.run("", &["remember", record]);
    }
    for (q, answer) in [
        ("Which cities are under quarantine?", city),
        ("Which cities are below quarantine?", ""),
        ("Which cities are under curfew?", ""),
        ("Which cluster hosts content deliveries?", host),
        ("Which cluster mirrors content delivery?", ""),
        ("Which cluster hosts private content delivery?", ""),
        ("Which server hosts the index?", ""),
        ("Which server hosts files?", ""),
        ("Which server hosts billing?", ""),
    ] {
        expect_record(&p, q, answer, false);
    }
}

#[test]
fn english_locations_and_approvals_keep_the_participants() {
    let p = Project::new("english-roles");
    let storage = "The archive stores tax forms and the shared drive stores signed receipts.";
    let actor = "Travel expenses require director approval.";
    let owner = "The Violet team owns the travel forms.";
    for record in [
        storage,
        actor,
        owner,
        "Travel forms are issued every Friday.",
        "The clerk stores draft receipts.",
        "The director requested approval for parking fees.",
        "The manager requests approval for taxi fees.",
        "Hotel bookings submitted by the director require approval.",
        "Meal vouchers are not approved by the officer.",
        "The vault stores payment invoice metadata.",
        "The archive stores paper copies. Digital copies arrive tomorrow.",
    ] {
        p.run("", &["remember", record]);
    }
    for (q, answer) in [
        ("Where is the signed receipt stored?", storage),
        ("Where are signed receipts kept?", storage),
        ("Where are draft receipts stored?", ""),
        ("Where is the shared drive stored?", ""),
        ("Where are digital copies stored?", ""),
        ("Where are payment invoices stored?", ""),
        ("Who approves travel expenses?", actor),
        ("Who must approve travel expenses?", actor),
        ("Who approves parking fees?", ""),
        ("Who approves taxi fees?", ""),
        ("Who approves hotel bookings?", ""),
        ("Who approves meal vouchers?", ""),
        ("Who is responsible for travel forms?", owner),
        ("Who submits travel expenses?", ""),
    ] {
        let out = p.run("", &["recall", q]);
        let hits = out["matches"].as_array().unwrap();
        assert_eq!(hits.len(), usize::from(!answer.is_empty()), "{q}: {out}");
        if !answer.is_empty() {
            assert_eq!(hits[0]["text"], answer, "{q}: {out}");
        }
    }
}

#[test]
fn english_sentence_evidence_stays_with_its_subject() {
    let p = Project::new("sentence-evidence");
    let reviewer = "Amina reviews all customer disputes.";
    let expiry = "Stale sessions expire after 15 minutes.";
    let cadence = "Audit reports are delivered monthly.";
    let size = "The steel casing weighs 6kg.";
    let shipping = "We ship desktop builds on Sundays.";
    for note in [
        reviewer,
        expiry,
        cadence,
        size,
        shipping,
        "Annual reviews cover the security policy.",
        "Quarterly audits of the financial report begin in July.",
        "Nobody signs the release form.",
        "Reports have a download duration of 12 seconds.",
        "The audit logs are stored after a delay of 3 days.",
        "The ledger storage is in maintenance mode.",
        "The payroll database is not assigned to the legal team.",
    ] {
        p.run("", &["remember", "--new", note]);
    }
    for (q, expected) in [
        ("Who reviews customer disputes?", reviewer),
        (
            "I was wondering who is responsible for reviewing customer disputes?",
            reviewer,
        ),
        ("Who approves customer disputes?", ""),
        ("Who reviews the security policy?", ""),
        ("Who audits the financial report?", ""),
        ("Who signs the release form?", ""),
        ("Which team is responsible for the payroll database?", ""),
        ("How long are reports kept?", ""),
        ("How long are audit logs kept?", ""),
        ("Where do we keep the ledger?", ""),
        (
            "Could you please remind me how long stale sessions are kept?",
            expiry,
        ),
        ("How frequently are audit reports delivered?", cadence),
        ("Just checking, how heavy is the steel casing?", size),
        ("How tall is the steel casing?", ""),
        ("On what day do we ship desktop builds?", shipping),
        ("On what day do we ship mobile builds?", ""),
    ] {
        let r = p.run("", &["recall", q]);
        let rows = r["matches"].as_array().unwrap();
        assert_eq!(rows.len(), usize::from(!expected.is_empty()), "{q}: {r}");
        if !expected.is_empty() {
            assert_eq!(rows[0]["text"], expected, "{q}: {r}");
        }
        expect_record(&p, q, expected, false);
    }
}

#[test]
fn english_subject_and_value_are_independent_evidence() {
    let p = Project::new("subject-value");
    let release = "The rendering pipeline uses Ember 12.";
    let schedule = "The sailing lessons are scheduled for 09:30 on Saturdays.";
    let deadline = "The library pass expires after 18 hours.";
    for record in [
        release,
        schedule,
        deadline,
        "Sable runs for 22 hours in the backup pipeline.",
        "The weekend course finishes at 11:00.",
        "Successful data transfers use the local bus.",
        "The field station printer sends invoices to the sales office.",
    ] {
        p.run("", &["remember", "--new", record]);
    }
    for (q, expected) in [
        (
            "What version of Ember runs in the rendering pipeline?",
            release,
        ),
        (
            "Which Ember version does our rendering pipeline use?",
            release,
        ),
        ("What version of Sable runs in the backup pipeline?", ""),
        (
            "What time on Saturdays do the sailing lessons start?",
            schedule,
        ),
        ("What time does the weekend course start?", ""),
        ("How long does the library pass stay valid?", deadline),
        (
            "Which paper size does the field station printer use for invoices?",
            "",
        ),
        ("How do failed data transfers use the local bus?", ""),
    ] {
        let r = p.run("", &["recall", q]);
        let rows = r["matches"].as_array().unwrap();
        assert_eq!(rows.len(), usize::from(!expected.is_empty()), "{q}: {r}");
        if !expected.is_empty() {
            assert_eq!(rows[0]["text"], expected, "{q}: {r}");
        }
    }
}

#[test]
fn explanations_need_a_reason_for_the_same_action() {
    let p = Project::new("reason");
    let label = "In the warehouse, we print shipping labels because the courier needs a barcode.";
    let batch =
        "The invoicing service uses batches because individual bank requests are expensive.";
    let profile = "We disabled guest profiles to prevent accidental sign-ins.";
    for fact in [
        label,
        batch,
        profile,
        "We chose to keep the payment logs.",
        "We moved weekly reports to the archive.",
        "A delay affects the billing screen.",
        "We lock the reading room. We close the garage because the gate jams.",
    ] {
        p.run("", &["remember", "--new", fact]);
    }
    for (i, (q, answer)) in [
        ("Why do we print shipping labels in the warehouse?", label),
        ("Why does the invoicing service use batches?", batch),
        ("Why did we disable guest profiles?", profile),
        ("Why did we choose to keep the payment logs?", ""),
        ("Why did we move weekly reports to the archive?", ""),
        ("Why is the billing screen delayed?", ""),
        ("Why do we shred the shipping labels?", ""),
        ("Why did we restore guest profiles?", ""),
        ("Why do we lock the reading room?", ""),
        ("Why do we print return labels in the warehouse?", ""),
        ("Why do we print shipping labels in the office?", ""),
        ("Why does the invoicing service avoid batches?", ""),
        ("Why did we disable guest profiles on Android?", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let rows = p.run("", &["recall", q]);
        assert_eq!(
            rows["matches"][0]["text"].as_str().unwrap_or(""),
            answer,
            "{q}: {rows}"
        );
        let note = p.hook(&format!("reason{i}"), "UserPromptSubmit", q);
        if answer.is_empty() {
            assert!(!note.contains("\"verify\":true"), "{q}: {note}");
        } else {
            assert!(note.contains(answer), "{q}: {note}");
        }
    }
}
