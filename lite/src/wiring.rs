//! Local configuration only. Never trust a hook, run another tool, alter global settings
//! or assume that an installed command was executed. Recovery data stays in the user cache.
mod settings;
mod undo;

use crate::{
    Result,
    graph::plain,
    usage::{claude_home, home},
};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

// Client event names and the corresponding Codex /hooks state keys.
const EVENTS: [(&str, &str); 4] = [
    ("SessionStart", "session_start"),
    ("UserPromptSubmit", "user_prompt_submit"),
    ("Stop", "stop"),
    ("SubagentStart", "subagent_start"),
];
type Insertions = [Vec<(usize, usize)>; 2];
struct Spec<'a> {
    project: &'a Path,
    agent: &'static str,
    codex: bool,
    files: [&'static str; 2],
    group: Value,
    server: Value,
}

fn codex_hook(exe: &str, project: &str, cache: Option<&str>, windows: bool) -> String {
    let quote = |s: &str| {
        if windows {
            format!(r#""{s}""#)
        } else {
            format!("'{}'", s.replace('\'', "'\"'\"'"))
        }
    };
    let cmd = if windows {
        // Local Codex defaults to PowerShell, where quoted commands need the call operator.
        // A plain executable token also works with the legacy cmd.exe fallback.
        let plain = exe
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || r":\/_-.".contains(c));
        if plain {
            exe.into()
        } else {
            format!("& {}", quote(exe))
        }
    } else {
        quote(exe)
    };
    let mut command = format!("{cmd} hook --agent codex --root {}", quote(project));
    if let Some(cache) = cache {
        command.push_str(" --cache ");
        command.push_str(&quote(cache));
    }
    command
}

fn text(p: &Path) -> Result<&str> {
    let s = p.to_str().ok_or("Use UTF-8 paths for client settings")?;
    if s.chars().any(char::is_control)
        || s.contains("${")
        || (cfg!(windows)
            && s.contains([
                '"', '%', '!', '^', '&', '|', '<', '>', '$', '`', '“', '”', '„',
            ]))
    {
        return Err(
            "This path is unsafe for a client hook. Use plain paths for the project, executable and cache."
                .into(),
        );
    }
    Ok(s)
}

pub(crate) fn server(project: &Path) -> Result<Value> {
    let exe = plain(&env::current_exe().map_err(|_| "Cannot locate Plutos")?);
    let dir = plain(project);
    let mut server = json!({"command":text(&exe)?,"args":["mcp",text(&dir)?]});
    // Most clients deliberately filter the environment of a stdio server. Carry
    // only an explicit cache override, so the CLI, MCP and hooks see the same consent.
    if ["PLUTOS_CACHE", "PLUTOS_LITE_CACHE"]
        .iter()
        .any(|k| env::var_os(k).is_some())
        && let Some(cache) = crate::graph::cache()
    {
        server["env"] = json!({"PLUTOS_CACHE":text(&plain(&cache))?});
    }
    Ok(server)
}

impl<'a> Spec<'a> {
    fn new(project: &'a Path, agent: &'static str) -> Result<Self> {
        let codex = agent == "codex";
        let files = if codex {
            [".codex/hooks.json", ".codex/config.toml"]
        } else {
            [".claude/settings.local.json", ".mcp.json"]
        };
        let server = server(project)?;
        let exe = server["command"].as_str().unwrap();
        let root = server["args"][1].as_str().unwrap();
        let cache = server["env"]["PLUTOS_CACHE"].as_str();
        let mut hook = json!({"type":"command","timeout":10,"statusMessage":"Plutos: checking project memory"});
        if codex {
            hook["command"] = json!(codex_hook(exe, root, cache, cfg!(windows)));
        } else {
            // Claude Code exec form skips shell parsing on Bash, PowerShell and Git Bash.
            let mut args = vec!["hook", "--agent", "claude", "--root", root];
            if let Some(cache) = cache {
                args.extend(["--cache", cache]);
            }
            hook["command"] = json!(exe);
            hook["args"] = json!(args);
        }
        Ok(Self {
            project,
            agent,
            codex,
            files,
            group: json!({"hooks":[hook]}),
            server,
        })
    }
    fn profile(&self) -> PathBuf {
        if self.codex {
            codex_home()
        } else {
            claude_home()
        }
    }
    fn detected(&self) -> bool {
        self.profile().is_dir()
            || (!self.codex
                && (home().join(".claude.json").is_file()
                    || self.project.join(".claude/settings.json").is_file()))
            || self.files.iter().any(|f| self.project.join(f).is_file())
            || env::var_os("PATH").is_some_and(|p| {
                env::split_paths(&p).any(|dir| {
                    let suffixes: &[&str] = if cfg!(windows) {
                        &[".exe", ".cmd", ".bat"]
                    } else {
                        &[""]
                    };
                    dir.is_absolute()
                        && suffixes
                            .iter()
                            .any(|s| dir.join(format!("{}{s}", self.agent)).is_file())
                })
            })
    }
    fn external(&self, scan: &mut settings::Scan) -> Result<()> {
        let user = self.profile();
        let local = self
            .project
            .join(if self.codex { ".codex" } else { ".claude" });
        // Profile directories may not exist yet, even when their parents alias the project.
        if plain(&user) == plain(&local)
            || (user.file_name() == local.file_name()
                && user.parent().and_then(|p| p.canonicalize().ok()).as_deref()
                    == Some(self.project))
            || (user.is_dir() && user.canonicalize().ok() == local.canonicalize().ok())
        {
            return Err("Project settings overlap the user profile".into());
        }
        let mut inspect = |name: &str, file: PathBuf| -> Result<()> {
            let Some(data) = undo::settings(&file).map_err(|e| format!("{name}: {e}"))? else {
                return Ok(());
            };
            let data = settings::parse(name, &data).map_err(|e| format!("{name}: {e}"))?;
            if name == "user config.toml" {
                if let Some(state) = data["hooks"]["state"].as_object() {
                    scan.off.extend(
                        state
                            .iter()
                            .filter(|(_, v)| v["enabled"] == false)
                            .map(|(k, _)| k.trim().to_owned()),
                    );
                }
                scan.trust = match data["projects"][plain(self.project).to_string_lossy().as_ref()]
                    ["trust_level"]
                    .as_str()
                {
                    Some("trusted") => Some("trusted"),
                    Some("untrusted") => Some("untrusted"),
                    _ => None,
                };
            }
            scan.scan(name, &data, self)?;
            if name == "user .claude.json"
                && let Some(row) =
                    data["projects"].get(plain(self.project).to_string_lossy().as_ref())
            {
                scan.scan("user .claude.json project", row, self)?;
            }
            Ok(())
        };
        if self.codex {
            #[cfg(windows)]
            let system = env::var_os("ProgramData").map(|p| PathBuf::from(p).join("OpenAI/Codex"));
            #[cfg(not(windows))]
            let system = Some(PathBuf::from("/etc/codex"));
            if let Some(system) = system {
                for file in ["hooks.json", "config.toml", "requirements.toml"] {
                    inspect(&format!("system {file}"), system.join(file))?;
                }
            }
            inspect("user config.toml", user.join("config.toml"))?;
            inspect("user hooks.json", user.join("hooks.json"))?;
        } else {
            let db = if env::var_os("CLAUDE_CONFIG_DIR").is_some() {
                user.join(".claude.json")
            } else {
                home().join(".claude.json")
            };
            inspect("user .claude.json", db)?;
            inspect("user settings.json", user.join("settings.json"))?;
            inspect(".claude/settings.json", local.join("settings.json"))?;
        }
        Ok(())
    }
    fn inspect(&self, files: &[Option<String>; 2]) -> Result<settings::Scan> {
        let mut scan = settings::Scan::default();
        self.external(&mut scan)?;
        for (file, s) in self.files.iter().zip(files) {
            if let Some(s) = s {
                let config = settings::parse(file, s).map_err(|e| format!("{file}: {e}"))?;
                scan.scan(file, &config, self)?;
            }
        }
        Ok(scan)
    }
    fn install(
        &self,
        scan: &settings::Scan,
        files: &mut [Option<String>; 2],
    ) -> Result<Insertions> {
        let mut added: Insertions = Default::default();
        for (i, &(event, _)) in EVENTS.iter().enumerate() {
            if scan.hooks[i].is_empty() {
                let hooks = files[0].get_or_insert_with(String::new);
                added[0].push(settings::add(hooks, "hooks", event, &self.group)?);
            }
        }
        if scan.mcp.is_empty() {
            let servers = files[1].get_or_insert_with(String::new);
            added[1].push(settings::add_server(servers, &self.server, self.codex)?);
        }
        Ok(added)
    }
}

#[derive(Default)]
struct Plan {
    edits: Vec<undo::Edit>,
    changed: Vec<&'static str>,
    blocked: bool,
    selected: usize,
    agents: serde_json::Map<String, Value>,
}

fn state(disabled: bool, bad: bool, found: usize, total: usize) -> &'static str {
    if disabled {
        "disabled"
    } else if bad {
        "conflict"
    } else if found == total {
        "configured"
    } else if found > 0 {
        "partial"
    } else {
        "missing"
    }
}

impl Plan {
    fn evaluate(&mut self, spec: &Spec, verb: &str, selected: bool) -> Result<Value> {
        let project = spec.project;
        let journal = undo::Journal::open(project, spec.agent)?;
        let managed = journal.as_ref().is_some_and(undo::Journal::managed);
        let backup = journal
            .as_ref()
            .filter(|j| j.managed())
            .map(|j| plain(&j.path));
        let [hooks_path, server_path] = spec.files;
        let before = [
            undo::settings(&project.join(hooks_path))?,
            undo::settings(&project.join(server_path))?,
        ];
        let mut after = before.clone();
        let remove = verb == "uninstall";
        let mut scan = match spec.inspect(&before) {
            Ok(s) => s,
            // Only an exact journal can justify undo if another profile
            // could not be read. Without one, an empty scan proves nothing.
            Err(e) if remove && managed => settings::Scan {
                bad_hooks: true,
                bad_mcp: true,
                issues: vec![e],
                ..Default::default()
            },
            Err(e) => return Err(e),
        };
        let hooks = state(
            scan.disabled_hooks,
            scan.bad_hooks,
            scan.hooks.iter().filter(|v| !v.is_empty()).count(),
            EVENTS.len(),
        );
        let mcp = match state(scan.disabled_mcp, scan.bad_mcp, scan.mcp.len(), 1) {
            "configured" if scan.partial_mcp => "partial",
            status => status,
        };
        let mut blocked = !scan.issues.is_empty() && !remove;
        if let Some(j) = &journal
            && let Err(e) = j.verify(&before)
        {
            scan.issues.push(format!(
                "{e} Review all settings first. If you manually removed every Plutos entry for this client, move the backup at {} aside before retrying.",
                plain(&j.path).display()
            ));
            blocked = true;
        }
        if remove
            && !managed
            && scan
                .hooks
                .iter()
                .flatten()
                .chain(&scan.mcp)
                .any(|s| spec.files.contains(&s.as_str()))
        {
            scan.issues.push(
                "No matching backup. Use the original Plutos cache or review the project settings manually.".into(),
            );
            blocked = true;
        }
        if selected && !blocked && verb != "doctor" {
            let mut added = Insertions::default();
            if !remove {
                added = spec.install(&scan, &mut after)?;
                let verified = spec.inspect(&after)?;
                if !verified.issues.is_empty() {
                    return Err(verified.issues.join(". "));
                }
                if verified.hooks.iter().any(Vec::is_empty) || verified.mcp.len() != 1 {
                    return Err("Could not validate new settings".into());
                }
            }
            if before != after || (remove && managed) {
                journal
                    .ok_or("Enable a private user cache for undo metadata")?
                    .prepare(before, after, spec, remove, self, added)?;
            }
        }
        if selected && blocked {
            self.blocked = true;
        }
        let sources: serde_json::Map<_, _> = EVENTS
            .iter()
            .zip(&scan.hooks)
            .map(|(&(event, _), v)| (event.to_owned(), json!(v)))
            .collect();
        let mut report = json!({"hooks":hooks,"mcp":mcp,"hookSources":sources,"mcpSources":scan.mcp,"managed":managed,
            "issues":scan.issues,"backup":backup,"execution":"unverified","unscopedHook":scan.unscoped});
        if spec.codex {
            report["recordedProjectTrust"] = json!(scan.trust.unwrap_or("unknown"));
        }
        if selected && verb == "install" {
            report["target"] = json!({"hook":spec.group["hooks"][0],"server":spec.server});
        }
        Ok(report)
    }
    fn build(project: &Path, verb: &str, agent: &str) -> Result<Self> {
        let mut plan = Plan::default();
        for name in ["codex", "claude"] {
            if agent != "auto" && agent != name {
                continue;
            }
            let spec = Spec::new(project, name)?;
            let detected = spec.detected();
            let selected = agent == name || detected;
            if selected {
                plan.selected += 1;
            }
            let mut report = plan.evaluate(&spec, verb, selected).unwrap_or_else(|e| {
                plan.blocked |= selected;
                json!({"hooks":"invalid","mcp":"invalid","issues":[e],"execution":"unverified"})
            });
            report["detected"] = json!(detected);
            report["selected"] = json!(selected);
            report["review"] = json!(if verb == "uninstall" {
                "Review the managed project changes first. After removal, restart and inspect /hooks and /mcp for remaining registrations."
            } else if verb == "doctor"
                && report["mcp"] != "configured"
                && report["hooks"] != "configured"
            {
                "Check the reported sources and any conflicts before connecting this client."
            } else if spec.codex {
                "Use local Codex in a trusted project, review /hooks and /mcp after restart. Cloud orchestration ignores local command hooks."
            } else {
                "Restart Claude Code and review the project hooks and server in /hooks and /mcp."
            });
            plan.agents.insert(name.into(), report);
        }
        Ok(plan)
    }
}

pub fn run(verb: &str, args: &[String]) -> Result<Value> {
    const USAGE: &str = "Use --auto or --agent codex|claude, optional --root PATH and --apply only for install or uninstall";
    let mut arg = args.iter();
    let (mut agent, mut root, mut apply) = (None, None, false);
    while let Some(a) = arg.next() {
        match a.as_str() {
            "--root" if root.is_none() => root = Some(arg.next().ok_or("Expected a project path")?),
            "--auto" if agent.is_none() => agent = Some("auto"),
            "--agent" if agent.is_none() => {
                let name = arg.next().map(String::as_str);
                if !matches!(name, Some("claude" | "codex")) {
                    return Err("Expected --agent codex or --agent claude".into());
                }
                agent = name;
            }
            "--apply" if !apply && verb != "doctor" => apply = true,
            _ => return Err(USAGE.into()),
        }
    }
    let project = crate::project(root.map_or(Path::new("."), Path::new))?;
    // Read-only diagnostics follow the same checkout as recall and capture.
    // A write still requires the working directory or an explicit --root.
    let project = if root.is_none() && verb == "doctor" {
        crate::memory::home(&project)
    } else {
        project
    };
    let agent = agent.unwrap_or("auto");
    let mut plan = Plan::build(&project, verb, agent)?;
    // A second installer must never roll back files written by its peer.
    // Check first without touching the cache, then re-read under one project lock.
    let _guard = if apply
        && !plan.blocked
        && plan.selected > 0
        && let Some(file) = crate::activity::file(&project, "wiring", true)?
    {
        let guard = crate::activity::lock(&file)?;
        plan = Plan::build(&project, verb, agent)?;
        Some(guard)
    } else {
        None
    };
    let blocked = plan.blocked || plan.selected == 0;
    let mut agents = plan.agents;
    if apply {
        if plan.selected == 0 {
            return Err(
                "No supported client detected. Choose --agent codex or --agent claude.".into(),
            );
        }
        if blocked {
            let problems = agents
                .values()
                .filter(|a| a["selected"] == true)
                .filter_map(|a| a["issues"].as_array())
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(". ");
            return Err(format!("Settings left unchanged. {problems}"));
        }
        undo::apply(&plan.edits)?;
        agents = Plan::build(&project, "doctor", agent)?.agents;
        if verb == "uninstall" {
            for client in agents.values_mut().filter(|a| a["selected"] == true) {
                client["review"] = json!(
                    "Restart the client. Check /hooks and /mcp for remaining registrations. Project memory and independent user settings are unchanged."
                );
            }
        }
        if verb == "install"
            && agents.values().any(|a| {
                a["selected"] == true && (a["hooks"] != "configured" || a["mcp"] != "configured")
            })
        {
            return Err(
                "Settings were written but the client configuration changed. Run doctor.".into(),
            );
        }
    }
    Ok(
        json!({"action":verb,"project":plain(&project),"agents":agents,"applied":apply,"blocked":blocked,"changed":plan.changed,
        "note":"Install and uninstall preview changes unless --apply is present. Client configuration is not proof of execution. Keep machine-specific files out of Git and keep your user cache for undo."}),
    )
}

fn codex_home() -> PathBuf {
    env::var_os("CODEX_HOME").map_or_else(|| home().join(".codex"), PathBuf::from)
}
