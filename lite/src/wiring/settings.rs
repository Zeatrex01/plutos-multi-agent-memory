//! Parse the two clients' settings without running commands. Append only missing declarations.
//! User values (including long JSON integers, TOML comments and unrelated credentials) stay byte exact.
use super::*;
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{collections::BTreeMap, fmt};
use toml_edit::DocumentMut;
use toml_edit::Item;

fn toml_value(item: &Item) -> Value {
    if let Some(t) = item.as_table_like() {
        Value::Object(t.iter().map(|(k, v)| (k.into(), toml_value(v))).collect())
    } else if let Some(a) = item.as_array_of_tables() {
        Value::Array(
            a.iter()
                .map(|t| toml_value(&Item::Table(t.clone())))
                .collect(),
        )
    } else if let Some(a) = item.as_array() {
        Value::Array(
            a.iter()
                .map(|v| toml_value(&Item::Value(v.clone())))
                .collect(),
        )
    } else if let Some(b) = item.as_bool() {
        json!(b)
    } else {
        json!(item.as_str())
    }
}

pub(super) fn parse(source: &str, text: &str) -> Result<Value> {
    if source.ends_with(".toml") {
        let doc = toml(text)?;
        return Ok(toml_value(doc.as_item()));
    }
    let s = text.trim_start_matches('\u{feff}');
    let root = fields(s)?.0;
    for key in ["hooks", "mcpServers"] {
        if let Some(v) = root.get(key) {
            fields(v.get())?;
        }
    }
    serde_json::from_str(s).map_err(|_| "Invalid JSON settings".into())
}

// Existing arrays retain every handler, using the same order as the original file.
pub(super) fn add(s: &mut String, group: &str, key: &str, item: &Value) -> Result<(usize, usize)> {
    if s.is_empty() {
        s.push_str("{}");
    }
    let top = s.trim_start_matches('\u{feff}');
    let root = fields(top)?.0;
    let field = |key: &str, v: &Value| format!("{}:{}", json!(key), v);
    let array = group == "hooks";
    let val = if array { json!([item]) } else { item.clone() };
    let (container, first, extra) = if let Some(obj) = root.get(group) {
        let map = fields(obj.get())?.0;
        if let Some(a) = map.get(key) {
            if !array || !a.get().starts_with('[') {
                return Err("Unexpected settings entry".into());
            }
            (
                a.get(),
                a.get().trim_end_matches(']').trim_end() == "[",
                item.to_string(),
            )
        } else {
            (obj.get(), map.is_empty(), field(key, &val))
        }
    } else {
        (top, root.is_empty(), field(group, &json!({(key):val})))
    };
    let end = container.as_ptr() as usize - s.as_ptr() as usize + container.trim_end().len() - 1;
    let sep = if first { "" } else { "," };
    let addition = format!("{sep}{extra}");
    s.insert_str(end, &addition);
    Ok((end, addition.len()))
}

pub(super) fn add_server(s: &mut String, server: &Value, codex: bool) -> Result<(usize, usize)> {
    if !codex {
        return add(s, "mcpServers", "plutos", server);
    }
    let start = s.len();
    let nl = if s.contains("\r\n") { "\r\n" } else { "\n" };
    let cmd = toml_edit::Value::from(server["command"].as_str().unwrap());
    let args: toml_edit::Array = server["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    s.push_str(&format!(
        "{nl}[mcp_servers.plutos]{nl}command = {cmd}{nl}args = {args}{nl}"
    ));
    if let Some(cache) = server["env"]["PLUTOS_CACHE"].as_str() {
        let cache = toml_edit::Value::from(cache);
        s.push_str(&format!("env = {{ PLUTOS_CACHE = {cache} }}{nl}"));
    }
    toml(s).map_err(|_| "Cannot append a Plutos entry to this TOML layout")?;
    Ok((start, s.len() - start))
}

#[derive(Default)]
pub(super) struct Scan {
    // Disabled handler IDs are read only from user settings. Trust remains a client decision.
    pub off: std::collections::BTreeSet<String>,
    pub hooks: [Vec<String>; EVENTS.len()],
    pub mcp: Vec<String>,
    pub issues: Vec<String>,
    pub trust: Option<&'static str>,
    pub unscoped: bool,
    pub disabled_hooks: bool,
    pub disabled_mcp: bool,
    pub partial_mcp: bool,
    pub bad_hooks: bool,
    pub bad_mcp: bool,
}

impl Scan {
    pub fn scan(&mut self, source: &str, obj: &Value, spec: &Spec) -> Result<()> {
        if obj["disableAllHooks"] == true
            || obj["allow_managed_hooks_only"] == true
            || ["hooks", "codex_hooks"]
                .iter()
                .any(|key| obj["features"][*key] == false)
        {
            self.disabled_hooks = true;
            self.issues
                .push(format!("Hooks disabled or managed-only in {source}"));
        }
        for key in ["disabledMcpServers", "disabledMcpjsonServers"] {
            if obj[key]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|v| v == "plutos"))
            {
                self.disabled_mcp = true;
                self.issues.push(format!("Plutos MCP disabled in {source}"));
            }
        }
        if let Some(group) = obj.get(if spec.codex {
            "mcp_servers"
        } else {
            "mcpServers"
        }) {
            for (name, v) in group.as_object().ok_or("Invalid MCP settings")? {
                let cmd = v["command"].as_str().unwrap_or("");
                let named = name.eq_ignore_ascii_case("plutos");
                if !named
                    && !(cmd.to_ascii_lowercase().contains("plutos")
                        && matches!(v["args"][0].as_str(), Some("mcp" | "mcp-write")))
                {
                    continue;
                }
                if v["enabled"] == false || v["disabled"] == true {
                    self.disabled_mcp = true;
                    self.issues.push(format!("MCP disabled in {source}"));
                }
                let tools: &[&str] = if spec.codex {
                    &["plutos_recall", "session_start", "plutos_context_for_task"]
                } else {
                    &["plutos_recall"]
                };
                for &tool in tools {
                    if v["disabled_tools"]
                        .as_array()
                        .is_some_and(|tools| tools.iter().any(|s| s == tool))
                        || v["enabled_tools"]
                            .as_array()
                            .is_some_and(|tools| !tools.iter().any(|s| s == tool))
                    {
                        if spec.codex {
                            self.partial_mcp = true;
                        } else {
                            self.disabled_mcp = true;
                        }
                        self.issues.push(format!(
                            "Plutos MCP tool {tool} is unavailable in {source}. Review the tool restrictions."
                        ));
                    }
                }
                if !self.mcp.is_empty()
                    || name != "plutos"
                    || v["command"] != spec.server["command"]
                    || v["args"] != spec.server["args"]
                    || v["env"]["PLUTOS_CACHE"] != spec.server["env"]["PLUTOS_CACHE"]
                    || v["env"].get("PLUTOS_LITE_CACHE").is_some()
                    || v.get("url").is_some()
                {
                    self.bad_mcp = true;
                    self.issues
                        .push(format!("Duplicate or different Plutos MCP in {source}"));
                }
                self.mcp.push(source.into());
            }
        }
        for (idx, &(event, key)) in EVENTS.iter().enumerate() {
            let Some(rows) = obj["hooks"].get(event) else {
                continue;
            };
            for (group, row) in rows
                .as_array()
                .ok_or("Invalid hook groups")?
                .iter()
                .enumerate()
            {
                let handlers = row["hooks"].as_array().ok_or("Invalid hook handlers")?;
                for (index, h) in handlers.iter().enumerate() {
                    let cmd = h["command"].as_str().unwrap_or("");
                    let wanted = &spec.group["hooks"][0];
                    let refers_to_hook = ["command", "commandWindows", "command_windows"]
                        .iter()
                        .filter_map(|name| h[*name].as_str())
                        .any(|s| {
                            let s = s.to_ascii_lowercase();
                            s.contains("plutos") && (s.contains("hook") || h["args"][0] == "hook")
                        });
                    if cmd != wanted["command"] && !refers_to_hook {
                        continue;
                    }
                    if !self.off.is_empty() {
                        let path = source.strip_prefix("user ").map_or_else(
                            || spec.project.join(source),
                            |name| spec.profile().join(name),
                        );
                        let token = format!("{}:{key}:{group}:{index}", plain(&path).display());
                        if self.off.contains(&token)
                            || (cfg!(windows) && self.off.contains(&token.replace('/', "\\")))
                        {
                            self.disabled_hooks = true;
                            self.issues
                                .push(format!("Plutos {event} disabled in Codex /hooks"));
                        }
                    }
                    if cmd.trim_end().ends_with(" hook") || h["args"] == json!(["hook"]) {
                        if !self.unscoped {
                            self.issues.push(format!("Existing unscoped Plutos hook in {source}. Keep it and use plutos existing-hooks on with this build and plutos activity on, or review /hooks and retire overlapping entries before installing scoped hooks."));
                        }
                        self.unscoped = true;
                        self.bad_hooks = true;
                    } else if !self.hooks[idx].is_empty()
                        || h["type"] != "command"
                        || h["command"] != wanted["command"]
                        || h["args"] != wanted["args"]
                        || h.get("commandWindows").is_some()
                        || h.get("command_windows").is_some()
                        || h["async"] == true
                        || h["enabled"] == false
                        || h.get("if").is_some()
                        || row.get("matcher").is_some()
                    {
                        self.bad_hooks = true;
                        self.issues.push(format!(
                            "Duplicate, conditional or different Plutos {event} in {source}"
                        ));
                    }
                    self.hooks[idx].push(source.into());
                }
            }
        }
        Ok(())
    }
}

fn toml(s: &str) -> Result<DocumentMut> {
    s.trim_start_matches('\u{feff}')
        .parse()
        .map_err(|_| "Invalid Codex configuration".into())
}

// JSON edits replace exactly one scalar or insert one field. Unrelated settings may contain
// large numbers, comments in strings or credentials. Never serialize the entire configuration.
struct Fields<'a>(BTreeMap<String, &'a RawValue>);
impl<'de> Deserialize<'de> for Fields<'de> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Unique;
        impl<'de> Visitor<'de> for Unique {
            type Value = Fields<'de>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("unique object keys")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut data: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut names = BTreeMap::new();
                while let Some((key, val)) = data.next_entry()? {
                    if names.insert(key, val).is_some() {
                        return Err(serde::de::Error::custom("duplicate key"));
                    }
                }
                Ok(Fields(names))
            }
        }
        d.deserialize_map(Unique)
    }
}
fn fields(s: &str) -> Result<Fields<'_>> {
    serde_json::from_str(s).map_err(|_| "Expected an unambiguous JSON object".into())
}
