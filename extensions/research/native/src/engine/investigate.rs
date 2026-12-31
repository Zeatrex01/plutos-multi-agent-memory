use super::{Args, Engine, Mode, catalog, local, rank, same_site, text, valid, web};
use serde_json::{Value, json};
impl Engine {
    pub(super) fn investigate(&mut self, a: &Args) -> Result<Value, String> {
        if !valid(&a.query, 1024) {
            return Err("Provide a local research query".into());
        }
        let context = crate::context::check(&self.root, &a.query);
        let mut result = if !a.fresh
            && a.seeds.is_empty()
            && a.required.is_empty()
            && a.id.is_empty()
            && a.kind.is_empty()
            && crate::context::decision(&context, &a.query)
        {
            json!({"status":"project_candidates","sources":[],"notice":"Verify this decision locally. For an independent external fact use fresh=true and approved public keywords or seeds."})
        } else {
            self.evidence(a)?
        };
        result["projectContext"] = context;
        Ok(result)
    }

    fn evidence(&mut self, a: &Args) -> Result<Value, String> {
        if !a.fresh && a.kind.is_empty() && a.id.is_empty() {
            let evidence = local::search(&self.root, &a.query, 20, &a.seeds, &a.required)?;
            let matches = evidence["matches"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| {
                    r["stale"] == false
                        && r["metadataOnly"] != true
                        && rank::passage(text(r, "passage"), &a.query, &a.required).is_some()
                        && (a.seeds.is_empty()
                            || a.seeds.iter().any(|seed| same_site(seed, text(r, "url"))))
                })
                .take(a.limit.unwrap_or(2))
                .cloned()
                .map(|mut r| {
                    r["excerpt"] = r["passage"].take();
                    r
                })
                .collect::<Vec<_>>();
            if !matches.is_empty() {
                return Ok(
                    json!({"status":"local_candidates","sources":matches,"notice":"Local matches only. Use fresh=true to check current sources."}),
                );
            }
        }
        if !a.seeds.is_empty() {
            return self.collect(a, Mode::Explore);
        }
        if !a.id.is_empty() && a.kind.is_empty() {
            return Err("Provide the catalog kind for this ID".into());
        }
        if !a.kind.is_empty() && a.kind != "web" {
            if !a.id.is_empty() {
                return self.collect(a, Mode::Resolve);
            }
            let discovery = self.catalog(a)?;
            let Some(id) = unique_match(&a.kind, &a.public_query, &discovery) else {
                return Ok(discovery);
            };
            let mut target = a.clone();
            target.id = id.to_owned();
            let mut result = self.collect(&target, Mode::Resolve)?;
            result["selectedId"] = json!(id);
            result["discovery"] = discovery;
            return Ok(result);
        }
        if !valid(&a.public_query, 512) {
            return Ok(
                json!({"status":"needs_public_topic_or_seeds","notice":"No network request. Provide approved public keywords separately from the local query."}),
            );
        }
        let discovery = self.sources(a)?;
        let mut urls = Vec::new();
        if let Some(list) = discovery["candidates"].as_array() {
            for v in list {
                if urls.len() >= 4 {
                    break;
                }
                if text(v, "kind") == "paper" {
                    if let Ok(routes) = catalog::routes("paper", text(v, "id")) {
                        for url in routes {
                            if urls.len() < 4 {
                                urls.push(url)
                            }
                        }
                    }
                } else if let Ok(u) = web::clean(text(v, "url"))
                    && (a.external
                        || matches!(u.host_str(), Some("en.wikipedia.org" | "tr.wikipedia.org")))
                {
                    urls.push(u.to_string())
                }
            }
        }
        if urls.is_empty() {
            return Ok(discovery);
        }
        let mut result = self.collect(a, Mode::Candidates(urls))?;
        result["discovery"] = discovery;
        Ok(result)
    }
}
// Never silently pick the most popular homonym. Partial or ambiguous
// catalog results require the agent to select the intended publisher.
fn unique_match<'a>(kind: &str, query: &str, discovery: &'a Value) -> Option<&'a str> {
    let query = query.trim();
    let mut matched = discovery["candidates"].as_array()?.iter().filter_map(|v| {
        let id = v["id"].as_str()?;
        let name = match kind {
            "repo" | "model" => id.rsplit('/').next()?,
            "paper" => text(v, "label"),
            "asset" => id,
            _ => return None,
        };
        (id.eq_ignore_ascii_case(query)
            || name.eq_ignore_ascii_case(query)
            || (kind == "asset" && id.replace('_', " ").eq_ignore_ascii_case(query)))
        .then_some(id)
    });
    let id = matched.next()?;
    matched.next().is_none().then_some(id)
}

#[test]
fn selection_requires_one_exact_candidate() {
    let results = json!({"candidates":[{"id":"foo/lib"},{"id":"bar/lib"},{"id":"foo/lib2"}]});
    assert_eq!(unique_match("repo", "lib", &results), None);
    assert_eq!(unique_match("repo", "lib2", &results), Some("foo/lib2"));
    assert_eq!(unique_match("repo", "foo/lib", &results), Some("foo/lib"));
    assert_eq!(unique_match("repo", "foo", &results), None);
}
