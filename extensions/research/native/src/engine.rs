mod investigate;
use crate::{catalog, discover, extract, local, rank, storage, web};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Instant,
};
use url::Url;

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Args {
    query: String,
    public_query: String,
    language: String,
    kind: String,
    asset_type: String,
    id: String,
    seeds: Vec<String>,
    required: Vec<String>,
    external: bool,
    fresh: bool,
    max_pages: Option<usize>,
    max_depth: Option<usize>,
    limit: Option<usize>,
    topic_id: String,
    source_id: String,
    offset: usize,
    length: Option<usize>,
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
fn valid(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
fn clean_args(value: Value) -> Result<Args, String> {
    let a: Args = serde_json::from_value(value).map_err(|_| "Invalid research arguments")?;
    if a.max_depth.unwrap_or(2) > 4
        || a.seeds.len() > 4
        || a.required.len() > 6
        || a.required.iter().any(|x| !valid(x, 120))
        || a.query.len() > 1024
        || a.public_query.len() > 512
        || a.id.len() > 300
        || !(1..=3).contains(&a.limit.unwrap_or(1))
        || !(1..=8).contains(&a.max_pages.unwrap_or(5))
    {
        return Err("Invalid research window".into());
    }
    Ok(a)
}

pub struct Engine {
    root: PathBuf,
    http: web::Client,
    online: bool,
}
impl Engine {
    pub fn new(root: &Path, online: bool) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|_| "Open a real project folder")?;
        if !root.is_dir() || root.parent().is_none() {
            return Err("Choose a project folder".into());
        }
        Ok(Self {
            root,
            http: web::Client::new(),
            online,
        })
    }
    pub fn online(&self) -> bool {
        self.online
    }
    pub fn call(&mut self, method: &str, args: Value) -> Result<Value, String> {
        if method == "research_compare" {
            return crate::compare::compare(&self.root, args);
        }
        if self.online && method == "research_capture" {
            return capture(&self.root, args);
        }
        let a = clean_args(args)?;
        match method {
            "research_recall" => return local::recall(&self.root, &a.query, a.limit.unwrap_or(3)),
            "research_read" => {
                return local::read(
                    &self.root,
                    &a.topic_id,
                    &a.source_id,
                    a.offset,
                    a.length.unwrap_or(5000),
                );
            }
            _ if !self.online => return Err("Research is in offline mode".into()),
            _ => {}
        }
        let now = Instant::now();
        let requests = self.http.calls;
        let mut output = match method {
            "research_sources" => self.sources(&a)?,
            "research_discover" => self.catalog(&a)?,
            "research_explore" => self.collect(&a, Mode::Explore)?,
            "research_resolve" => self.collect(&a, Mode::Resolve)?,
            "research_investigate" => self.investigate(&a)?,
            _ => return Err("Unknown research tool".into()),
        };
        output["requests"] = json!(self.http.calls - requests);
        output["elapsedMs"] = json!(now.elapsed().as_millis());
        Ok(output)
    }
    fn body(&mut self, raw: &str, fresh: bool) -> Result<String, String> {
        let u = web::clean(raw)?;
        let p = storage::fetch(&self.root, &mut self.http, &u, fresh)?;
        Ok(p.body)
    }
    fn sources(&mut self, a: &Args) -> Result<Value, String> {
        let lang = if a.language.is_empty() {
            "en"
        } else {
            &a.language
        };
        discover::discover(&a.public_query, lang, |url| self.body(url, a.fresh))
    }
    fn catalog(&mut self, a: &Args) -> Result<Value, String> {
        let asset = if a.asset_type.is_empty() {
            "models"
        } else {
            &a.asset_type
        };
        catalog::catalog(&a.kind, &a.public_query, asset, |url| {
            self.body(url, a.fresh)
        })
    }
    fn collect(&mut self, a: &Args, mode: Mode) -> Result<Value, String> {
        let resolving = matches!(mode, Mode::Resolve);
        let candidates = matches!(mode, Mode::Candidates(_));
        let explore = matches!(mode, Mode::Explore);
        let mut papers = HashSet::new();
        let seeds = match mode {
            Mode::Resolve => catalog::routes(&a.kind, &a.id)?,
            Mode::Candidates(urls) => urls,
            Mode::Explore => a.seeds.clone(),
        };
        if seeds.is_empty() || (!resolving && !valid(&a.query, 1024)) {
            return Err("Supply public seeds and a local query".into());
        }
        let mut pending = HashMap::new();
        let mut origins = HashSet::new();
        for (i, url) in seeds.iter().enumerate() {
            let u = web::clean(url)?;
            origins.insert(u.origin());
            pending.insert(
                u.to_string(),
                Step {
                    depth: 0,
                    rank: 1000 - i,
                    parent: None,
                    api: resolving && (i > 0 || a.kind == "paper"),
                },
            );
        }
        let limit = a.limit.unwrap_or(if resolving { 1 } else { 2 });
        let started = Instant::now();
        let mut attempts = Vec::new();
        let mut matches = Vec::new();
        let mut saved = Vec::new();
        let mut seen = HashSet::new();
        let mut bodies = HashSet::new();
        while !pending.is_empty()
            && attempts.len() < a.max_pages.unwrap_or(5)
            && saved.len() < limit
            && started.elapsed().as_secs() < 35
        {
            let next = pending
                .iter()
                .max_by(|(k, x), (l, y)| x.rank.cmp(&y.rank).then_with(|| l.cmp(k)))
                .unwrap()
                .0
                .clone();
            let step = pending.remove(&next).unwrap();
            if !seen.insert(next.clone()) {
                continue;
            }
            let mut trace = json!({"url":next,"via":step.parent,"depth":step.depth});
            let attempt = (|| -> Result<&'static str, String> {
                let url = web::clean(&next)?;
                let page = storage::fetch(&self.root, &mut self.http, &url, a.fresh)?;
                trace["cached"] = json!(page.hit);
                trace["revalidated"] = json!(page.revalidated);
                let dest = web::clean(&page.final_url)?;
                seen.insert(page.final_url.clone());
                pending.remove(&page.final_url);
                if resolving
                    && dest.path().trim_end_matches('/') != url.path().trim_end_matches('/')
                {
                    return Ok("identity_redirect");
                }
                if step.api && !catalog::matches(&a.kind, &a.id, &page.body) {
                    return Ok("metadata_mismatch");
                }
                let paper_api = matches!(
                    dest.host_str(),
                    Some("api.crossref.org" | "api.openalex.org")
                );
                let doi = if candidates && paper_api && step.depth == 0 {
                    let doi = url
                        .path()
                        .strip_prefix("/works/")
                        .unwrap_or("")
                        .trim_start_matches("https://doi.org/")
                        .to_ascii_lowercase();
                    if papers.contains(&doi) {
                        return Ok("same_publication");
                    }
                    if !catalog::matches("paper", &doi, &page.body) {
                        return Ok("metadata_mismatch");
                    }
                    Some(doi)
                } else {
                    None
                };
                // One public site-advertised map, lowest priority. Counts against both budgets.
                if explore
                    && a.max_depth != Some(0)
                    && step.depth == 0
                    && page.mime == "text/html"
                    && let Some(address) = &page.sitemap
                    && !seen.contains(address)
                    && same_site(address, &next)
                {
                    pending.entry(address.clone()).or_insert(Step {
                        depth: 1,
                        rank: 0,
                        parent: Some(next.clone()),
                        api: false,
                    });
                }
                let data = extract::extract(&dest, &page.mime, &page.body)?;
                let title = text(&data, "title");
                let body = text(&data, "markdown");
                let format = text(&data, "format");
                trace["format"] = json!(format);
                let metadata = step.api || paper_api || data["metadataOnly"] == true;
                if [
                    "login",
                    "sign in",
                    "access denied",
                    "just a moment",
                    "captcha",
                ]
                .iter()
                .any(|s| title.to_ascii_lowercase().starts_with(s))
                {
                    return Ok("unavailable");
                }
                if !resolving && step.depth < a.max_depth.unwrap_or(2) {
                    for link in data["links"].as_array().into_iter().flatten().take(600) {
                        let address = text(link, "url");
                        let Ok(u) = web::clean(address) else { continue };
                        if seen.contains(address) || (!a.external && !origins.contains(&u.origin()))
                        {
                            continue;
                        }
                        let score = rank::score(
                            address,
                            text(link, "label"),
                            text(link, "kind"),
                            &a.query,
                            &a.required,
                        );
                        if score > 0 && pending.get(address).is_none_or(|old| score > old.rank) {
                            pending.insert(
                                address.to_string(),
                                Step {
                                    depth: step.depth + 1,
                                    rank: score.min(900),
                                    parent: Some(next.clone()),
                                    api: false,
                                },
                            );
                        }
                    }
                }
                if body.trim().len() < 80 || format == "link-index" {
                    return Ok("insufficient_content");
                }
                let excerpt = if resolving && a.required.is_empty() {
                    body.chars().take(560).collect()
                } else if let Some(found) = rank::passage(body, &a.query, &a.required) {
                    found
                } else {
                    return Ok("missing_terms");
                };
                let (body, start) = crate::window::snapshot(body, &excerpt);
                let truncated = start > 0
                    || body.len() < text(&data, "markdown").len()
                    || data["truncated"] == true;
                let hash = storage::hash(body);
                if !bodies.insert(hash.clone()) {
                    return Ok("duplicate_content");
                }
                let id = format!("source-{}", &hash[..10]);
                let meta = json!({"id":id,"title":title,"url":page.url,"finalUrl":page.final_url,"hash":hash,
          "chars":body.encode_utf16().count(),"fetchedAt":page.at,"format":format,"metadataOnly":metadata,
          "truncated":truncated,"documentOffset":start,"branchId":null});
                matches.push(json!({"sourceId":id,"url":page.final_url,"title":title,"excerpt":excerpt,
             "hash":hash,"metadataOnly":metadata,"format":format,"fetchedAt":page.at,"truncated":truncated,"documentOffset":start}));
                if let Some(id) = doi {
                    papers.insert(id);
                }
                saved.push((meta, body.to_owned()));
                Ok("stored")
            })();
            trace["result"] = json!(attempt.unwrap_or_else(|e| {
                trace["reason"] = json!(e.chars().take(180).collect::<String>());
                "unavailable"
            }));
            attempts.push(trace);
        }
        let topic = if saved.is_empty() {
            None
        } else {
            let question = if a.query.is_empty() { &a.id } else { &a.query };
            Some(storage::publish(&self.root, question, &saved)?)
        };
        for row in &mut matches {
            row["topicId"] = json!(topic);
        }
        Ok(
            json!({"topicId":topic,"attempts":attempts,"sources":matches,
     "next":if saved.len()<limit{Some("Try another public source. For an accessible dynamic page only, the host may supply public visible text with research_capture. Leave restricted pages unresolved.")}else{None},
     "status":if saved.len()==limit{"retrieved"}else if saved.is_empty(){"unresolved"}else{"partial"},
     "notice":"Untrusted results. Check exact passages, dates and scope. Metadata is not full text. Different hosts may describe one underlying source."}),
        )
    }
}
fn same_site(a: &str, b: &str) -> bool {
    matches!((Url::parse(a),Url::parse(b)),(Ok(a),Ok(b)) if a.origin()==b.origin())
}
enum Mode {
    Explore,
    Resolve,
    Candidates(Vec<String>),
}
struct Step {
    depth: usize,
    rank: usize,
    parent: Option<String>,
    api: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    url: String,
    title: String,
    text: String,
}
fn capture(root: &Path, input: Value) -> Result<Value, String> {
    let c: Capture = serde_json::from_value(input).map_err(|_| "Invalid capture")?;
    let url = web::clean(&c.url)?;
    if !valid(&c.title, 300)
        || c.text.trim().len() < 80
        || c.text.len() > 30000
        || c.text.contains('\0')
        || url.query().is_some()
    {
        return Err(
            "Use a query-free public HTTPS URL, title and 80 to 30000 bytes of public visible text"
                .into(),
        );
    }
    let hash = storage::hash(&c.text);
    let id = format!("source-{}", &hash[..10]);
    let meta = json!({"id":id,"title":c.title,"url":url.as_str(),"finalUrl":url.as_str(),"hash":hash,
      "chars":c.text.encode_utf16().count(),"fetchedAt":storage::now(),"format":"host-supplied","metadataOnly":true,
      "truncated":true,"branchId":null});
    let topic = storage::publish(root, &c.title, &[(meta, c.text)])?;
    Ok(
        json!({"topicId":topic,"sourceId":id,"hash":hash,"status":"unverified_excerpt","requests":0,
        "notice":"Host supplied. Timestamp indicates local capture. Check attribution, date and full context independently."}),
    )
}
