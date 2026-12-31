// Agent-selected observations. Verify the exact quotation against the stored
// snapshot, without implying that a matching value proves the interpretation.
use crate::local;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use url::Url;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Observation {
    topic_id: String,
    source_id: String,
    quote: String,
    value: String,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    scope: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Comparison {
    subject: String,
    property: String,
    observations: Vec<Observation>,
}

fn literal(quote: &str, value: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let decimal = |a: Option<char>, b: Option<char>| {
        matches!(a, Some('.' | ',')) && b.is_some_and(|x| x.is_ascii_digit())
    };
    quote.match_indices(value).any(|(i, _)| {
        let mut left = quote[..i].chars().rev();
        let mut right = quote[i + value.len()..].chars();
        let (l, r) = (left.next(), right.next());
        !l.is_some_and(word)
            && !r.is_some_and(word)
            && !matches!(l, Some('-' | '+' | '−'))
            && !decimal(l, left.next())
            && !decimal(r, right.next())
    })
}

pub fn compare(root: &Path, input: Value) -> Result<Value, String> {
    let c: Comparison = serde_json::from_value(input).map_err(|_| "Invalid comparison")?;
    let valid =
        |x: &str| !x.trim().is_empty() && x.len() <= 256 && !x.chars().any(char::is_control);
    if !valid(&c.subject) || !valid(&c.property) || !(2..=8).contains(&c.observations.len()) {
        return Err("Compare 2 to 8 observations about one subject and property".into());
    }
    let mut groups = BTreeMap::<String, BTreeSet<String>>::new();
    let mut hashes = BTreeSet::new();
    let mut hosts = BTreeSet::new();
    let mut items = Vec::new();
    for o in c.observations {
        if !valid(&o.value)
            || o.value.trim() != o.value
            || (!o.scope.is_empty() && !valid(&o.scope))
            || o.quote.trim().chars().count() < 8
            || o.quote.len() > 2048
            || !literal(&o.quote, &o.value)
        {
            return Err("Provide a specific quote containing the exact value".into());
        }
        let page = local::read(root, &o.topic_id, &o.source_id, o.offset, 30000)?;
        let text = page["text"].as_str().unwrap();
        let start = text
            .find(&o.quote)
            .ok_or("Quote absent from checked source window")?;
        let source = &page["source"];
        let url = Url::parse(source["finalUrl"].as_str().unwrap_or_default())
            .map_err(|_| "Invalid evidence URL")?;
        hosts.insert(url.host_str().unwrap_or_default().to_owned());
        let mirror = !hashes.insert(source["hash"].to_string());
        let scope = o.scope.trim().to_lowercase();
        groups
            .entry(scope.clone())
            .or_default()
            .insert(o.value.clone());
        items.push(
            json!({"source":source,"quote":o.quote,"offset":o.offset+text[..start].chars().count(),
            "value":o.value,"scope":scope,"repeatedContent":mirror}),
        );
    }
    let conflicts = groups
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, _)| k)
        .collect::<Vec<_>>();
    Ok(
        json!({"subject":c.subject,"property":c.property,"observations":items,"conflictingScopes":conflicts,
        "distinctHosts":hosts.len(),"distinctBodies":hashes.len(),"requests":0,
        "notice":"Literal comparison only. Check dates, scope, units, source independence and metadata flags before drawing conclusions."}),
    )
}
#[test]
fn literal_values() {
    for q in ["115", "15.8", "1,15", "-15", "15a", "15_"] {
        assert!(!literal(q, "15"));
    }
    assert!(literal("fiyat 15, KDV dahil", "15"));
}
