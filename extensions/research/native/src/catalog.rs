//! Explicit public catalog queries. No destinations returned by providers are
//! fetched here. Only validated IDs build routes for later agent-selected reads.
use crate::discover::{encoded, paper_id, publication_urls, publications};
use serde_json::{Value, json};

fn slug(s: &str, dots: bool) -> bool {
    s.as_bytes()
        .first()
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || dots && c == b'.')
}

fn valid(kind: &str, id: &str) -> bool {
    id.len() <= 180
        && match kind {
            "repo" | "model" => id
                .split_once('/')
                .is_some_and(|(owner, name)| slug(owner, true) && slug(name, true)),
            "asset" => slug(id, false),
            "paper" => paper_id(id).is_some_and(|s| s.eq_ignore_ascii_case(id)),
            _ => false,
        }
}

pub fn routes(kind: &str, id: &str) -> Result<Vec<String>, String> {
    if !valid(kind, id) {
        return Err("Invalid catalog kind or identifier".into());
    }
    let (page, api) = match kind {
        "repo" => ("https://github.com/", "https://api.github.com/repos/"),
        "model" => (
            "https://huggingface.co/",
            "https://huggingface.co/api/models/",
        ),
        "asset" => (
            "https://polyhaven.com/a/",
            "https://api.polyhaven.com/info/",
        ),
        "paper" => (
            "https://api.crossref.org/works/",
            "https://api.openalex.org/works/https://doi.org/",
        ),
        _ => return Err("Unknown catalog".into()),
    };
    Ok(vec![format!("{page}{id}"), format!("{api}{id}")])
}

pub fn matches(kind: &str, id: &str, raw_json: &str) -> bool {
    if !valid(kind, id) || raw_json.len() > 2 * 1024 * 1024 {
        return false;
    }
    let Ok(item) = serde_json::from_str::<Value>(raw_json) else {
        return false;
    };
    let equal = |v: &Value| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(id));
    match kind {
        "repo" => equal(&item["full_name"]),
        "model" => item
            .get("id")
            .or_else(|| item.get("modelId"))
            .is_some_and(equal),
        "asset" => {
            // Poly Haven /info generally supplies the display name rather than an ID.
            // Refuse a mismatched explicit ID even if the name looks right.
            if let Some(key) = item.get("id").or_else(|| item.get("slug")) {
                return equal(key);
            }
            item["type"].is_number()
                && item["name"].as_str().is_some_and(|s| {
                    let normalize = |v: &str| {
                        v.split(|c: char| !c.is_alphanumeric())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("_")
                    };
                    normalize(s).eq_ignore_ascii_case(&normalize(id))
                })
        }
        "paper" => item["message"]["DOI"]
            .as_str()
            .or_else(|| item["doi"].as_str())
            .and_then(paper_id)
            .is_some_and(|key| key.eq_ignore_ascii_case(id)),
        _ => false,
    }
}

fn candidate(id: &str, label: &str, license: Option<&str>) -> Value {
    json!({"id":id,"label":label.chars().take(180).collect::<String>(),"licenseHint":license.map(|x|x.chars().take(160).collect::<String>())})
}

fn asset_list(data: &Value, q: &str) -> Result<Vec<Value>, String> {
    let words: Vec<_> = q.split([' ', '_', '-']).filter(|s| !s.is_empty()).collect();
    if words.is_empty() {
        return Err("Empty asset query".into());
    }
    let prefix = words.join("_");
    let mut rows = Vec::new();
    for (id, row) in data.as_object().ok_or("Invalid asset catalog")? {
        if !valid("asset", id) {
            continue;
        }
        let Some(label) = row["name"].as_str() else {
            continue;
        };
        let mut terms = format!("{id} {label}");
        for tag in ["tags", "categories"]
            .iter()
            .filter_map(|k| row[*k].as_array())
            .flatten()
            .filter_map(Value::as_str)
        {
            terms.push(' ');
            terms.push_str(tag);
        }
        let terms = terms.to_lowercase();
        if !words.iter().all(|w| terms.contains(w)) {
            continue;
        }
        let key = id.to_ascii_lowercase();
        let score = usize::from(key.starts_with(&prefix)) * 10
            + words
                .iter()
                .filter(|w| key.split('_').any(|s| s == **w))
                .count();
        rows.push((std::cmp::Reverse(score), id, label));
    }
    rows.sort_unstable();
    Ok(rows
        .into_iter()
        .take(5)
        .map(|(_, id, name)| candidate(id, name, None))
        .collect())
}

fn decode(kind: &str, provider: &str, query: &str, body: &str) -> Result<Vec<Value>, String> {
    if body.len() > 2 * 1024 * 1024 {
        return Err("Index body exceeds limit".into());
    }
    if kind == "paper" {
        return Ok(publications(provider, body)?
            .into_iter()
            .map(|(id, title)| candidate(&id, &title, None))
            .collect());
    }
    let data: Value = serde_json::from_str(body).map_err(|_| "Invalid catalog JSON")?;
    let q = query.to_lowercase();
    if kind == "asset" {
        return asset_list(&data, &q);
    }
    let list = if kind == "repo" {
        &data["items"]
    } else {
        &data
    };
    let mut found = Vec::new();
    for item in list
        .as_array()
        .ok_or("Invalid catalog response")?
        .iter()
        .take(5)
    {
        let (id, label, license) = if kind == "repo" {
            (
                &item["full_name"],
                &item["description"],
                item["license"]["spdx_id"].as_str(),
            )
        } else {
            let license = item["tags"].as_array().and_then(|tags| {
                tags.iter()
                    .filter_map(Value::as_str)
                    .find(|tag| tag.starts_with("license:"))
            });
            (&item["id"], &item["pipeline_tag"], license)
        };
        if let Some(key) = id.as_str().filter(|k| valid(kind, k)) {
            let exact = key.eq_ignore_ascii_case(&q)
                || key
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case(&q));
            found.push((
                !exact,
                candidate(key, label.as_str().unwrap_or(""), license),
            ));
        }
    }
    found.sort_by_key(|(other, _)| *other);
    Ok(found.into_iter().map(|(_, v)| v).collect())
}

pub fn catalog(
    kind: &str,
    query: &str,
    asset_type: &str,
    mut fetch: impl FnMut(&str) -> Result<String, String>,
) -> Result<Value, String> {
    if query.chars().take(161).count() > 160
        || !query.chars().any(char::is_alphanumeric)
        || query
            .chars()
            .any(|c| c.is_control() || "@:=?#&%\\".contains(c))
        || query
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .any(|s| s.len() >= 40)
    {
        return Err("Use short public catalog terms without private data or URLs".into());
    }
    let query = query.trim();
    let q = encoded(query);
    let urls = match kind {
        "paper" => publication_urls(query).to_vec(),
        "model" => vec![(
            "huggingface.co",
            format!("https://huggingface.co/api/models?search={q}&limit=5"),
        )],
        "repo" => {
            let mut routes = Vec::new();
            if slug(query, true) {
                routes.push((
                    "api.github.com",
                    format!(
                        "https://api.github.com/search/repositories?q={q}%20in%3Aname&per_page=5"
                    ),
                ));
            }
            routes.push((
                "api.github.com",
                format!("https://api.github.com/search/repositories?q={q}&per_page=5"),
            ));
            routes
        }
        "asset" => {
            let t = match asset_type {
                "" => "models",
                "models" | "textures" | "hdris" => asset_type,
                _ => return Err("Unknown Poly Haven asset type".into()),
            };
            vec![(
                "api.polyhaven.com",
                format!("https://api.polyhaven.com/assets?t={t}"),
            )]
        }
        _ => return Err("Choose repo, model, paper or asset".into()),
    };
    let mut attempts = Vec::new();
    let mut candidates = Vec::new();
    for (provider, url) in urls {
        match fetch(&url).and_then(|s| decode(kind, provider, query, &s)) {
            Ok(items) => {
                attempts.push(json!({"provider":provider,"count":items.len()}));
                if !items.is_empty() {
                    candidates = items;
                    break;
                }
            }
            Err(e) => {
                attempts.push(
                    json!({"provider":provider,"error":e.chars().take(120).collect::<String>()}),
                );
                if kind == "repo" {
                    break;
                } // Retry a broader query only after an empty, successful response.
            }
        }
    }
    Ok(
        json!({"kind":kind,"status":if candidates.is_empty(){"no_candidates"}else{"candidates_only"},
 "attempts":attempts,"candidates":candidates}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn api_identity() {
        assert!(matches(
            "repo",
            "Owner/Name",
            r#"{"full_name":"owner/name"}"#
        ));
        assert!(!matches("model", "a/b", r#"{"id":"other/model"}"#));
        assert!(matches(
            "asset",
            "wooden_table_02",
            r#"{"name":"Wooden Table 02","type":2}"#
        ));
        assert!(!matches(
            "asset",
            "wooden_table_02",
            r#"{"name":"Wooden Table 02","type":2,"slug":"table"}"#
        ));
        assert!(matches(
            "paper",
            "10.1234/thing/1",
            r#"{"doi":"https://doi.org/10.1234/THING/1"}"#
        ));
        assert!(matches(
            "paper",
            "10.1234/x",
            r#"{"message":{"DOI":"10.1234/X"}}"#
        ));
        for (kind, id) in [
            ("repo", "a/.."),
            ("model", "owner/.model"),
            ("asset", "a/b"),
            ("asset", "x?y"),
            ("paper", "10.1234/a/../b"),
        ] {
            assert!(routes(kind, id).is_err());
        }
        assert_eq!(
            routes("repo", "a/b").unwrap()[1],
            "https://api.github.com/repos/a/b"
        );
    }
    #[test]
    fn catalog_candidates() {
        let r=catalog("repo","dom_query","",|_| Ok(json!({"items":[{"full_name":"foo/jquery"},{"full_name":"niklak/dom_query","license":{"spdx_id":"MIT"}}]}).to_string())).unwrap();
        assert_eq!(r["candidates"][0]["id"], "niklak/dom_query");
        assert_eq!(r["candidates"][0]["licenseHint"], "MIT");
        let r = catalog("model", "embeddings", "", |_| {
            Ok(r#"[{"id":"team/embeddings","tags":["license:apache-2.0"]}]"#.into())
        })
        .unwrap();
        assert_eq!(r["candidates"][0]["licenseHint"], "license:apache-2.0");
        let r=catalog("asset","wooden table","models",|url|{
   assert!(!url.contains("wooden"));
   Ok(r#"{"stool":{"name":"Stool","tags":["wooden","table"]},"wooden_table_02":{"name":"Wooden table"},"other":{"name":"Chair"}}"#.into())
  }).unwrap();
        assert_eq!(r["candidates"][0]["id"], "wooden_table_02");
        assert_eq!(r["candidates"].as_array().unwrap().len(), 2);
    }
    #[test]
    fn paper_route_fallback() {
        let r=catalog("paper","interesting","",|url|if url.contains("openalex"){Err("429".into())}else{Ok(r#"{"message":{"items":[{"DOI":"10.1038/nature14539","title":["Deep learning"]}]}}"#.into())}).unwrap();
        assert_eq!(r["candidates"][0]["id"], "10.1038/nature14539");
        assert_eq!(r["attempts"].as_array().unwrap().len(), 2);
        assert!(catalog("asset", "x", "unknown", |_| panic!("no fetch")).is_err());
    }
}
