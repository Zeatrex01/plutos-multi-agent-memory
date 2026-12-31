//! Public topic discovery. Candidates are unverified and never become sources
//! just by appearing here. Only three known indexes receive the public query.
use dom_query::Document;
use serde_json::{Value, json};
use url::{Url, form_urlencoded};

fn words(s: &str) -> Vec<String> {
    let stop = "the a an of and or to in for from on by with is are does do what how which why where who about bir ve veya ile için ne nasıl neden nedir hangi kim nerede hakkında";
    s.to_lowercase()
        .replace("i\u{307}", "i")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| !x.is_empty() && !stop.split_whitespace().any(|w| w == *x))
        .map(String::from)
        .collect()
}

pub(crate) fn encoded(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

fn wiki_title(topic: &str, lang: &str) -> String {
    let mut parts: Vec<_> = topic.split_whitespace().collect();
    if parts.len() > 2
        && matches!(
            parts[..2].join(" ").to_ascii_lowercase().as_str(),
            "what is" | "what are" | "who is"
        )
    {
        parts.drain(..2);
    }
    if parts.len() > 1
        && parts
            .last()
            .is_some_and(|t| matches!(t.to_lowercase().as_str(), "nedir" | "kimdir"))
    {
        parts.pop();
    }
    let title = parts.join("_");
    let mut chars = title.chars();
    let first = match chars.next() {
        Some('i') if lang == "tr" => "İ".into(),
        Some(c) => c.to_uppercase().collect::<String>(),
        None => String::new(),
    };
    encoded(&(first + chars.as_str()))
}

pub(crate) fn paper_id(s: &str) -> Option<String> {
    if s.len() > 200 {
        return None;
    }
    let s = s.to_ascii_lowercase();
    let id = s
        .strip_prefix("https://doi.org/")
        .or_else(|| s.strip_prefix("http://doi.org/"))
        .unwrap_or(&s);
    let (prefix, suffix) = id.strip_prefix("10.")?.split_once('/')?;
    if id.len() > 180
        || !(4..=9).contains(&prefix.len())
        || !prefix.bytes().all(|b| b.is_ascii_digit())
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._();:+-/".contains(&b))
        || suffix
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
    {
        return None;
    }
    Some(id.into())
}

// Suggestions only. The fetcher must still check addresses and robots at read time.
fn landing(raw: &str) -> Option<String> {
    if raw.len() > 1000 {
        return None;
    }
    let mut url = Url::parse(raw).ok()?;
    let domain = url.domain()?.trim_end_matches('.');
    if url.scheme() != "https"
        || url.port().is_some()
        || url.password().is_some()
        || !url.username().is_empty()
        || url.query().is_some()
        || !domain.contains('.')
        || matches!(
            domain.rsplit('.').next()?,
            "internal" | "local" | "localhost" | "onion" | "lan" | "home" | "invalid"
        )
        || url.path().to_ascii_lowercase().split('/').any(|s| {
            matches!(
                s,
                "login" | "logout" | "unsubscribe" | "delete" | "download"
            )
        })
    {
        return None;
    }
    url.set_fragment(None);
    Some(url.into())
}

fn score(title: &str, keys: &[String]) -> usize {
    let tokens = words(title);
    let hits = keys.iter().filter(|k| tokens.contains(k)).count();
    if 2 * hits < keys.len() {
        return 0;
    }
    let bonus = if tokens == keys {
        25
    } else if tokens.windows(keys.len()).any(|chunk| chunk == keys) {
        12
    } else {
        0
    };
    5 + 70 * hits / keys.len() + bonus
}

struct Entry {
    title: String,
    url: String,
    doi: Option<String>,
    providers: Vec<String>,
    score: usize,
}

fn index_entries(provider: &str, url: &str, body: &str) -> Result<Vec<Entry>, String> {
    if body.len() > 2 * 1024 * 1024 {
        return Err("Index body exceeds limit".into());
    }
    if provider.ends_with(".wikipedia.org") {
        // Only the article title is needed. Avoid materializing an entire wiki DOM.
        let head = &body[..body.floor_char_boundary(65536)];
        let doc = Document::from(head);
        let title = doc.select("title").first().text();
        let title = title
            .trim()
            .trim_end_matches(" - Wikipedia")
            .trim_end_matches(" - Vikipedi");
        if title.is_empty() {
            return Err("Missing encyclopedia title".into());
        }
        return Ok(vec![Entry {
            title: title.chars().take(200).collect(),
            url: url.into(),
            doi: None,
            providers: vec![provider.into()],
            score: 0,
        }]);
    }
    let data: Value = serde_json::from_str(body).map_err(|_| "Invalid catalog JSON")?;
    let rows = if provider == "api.openalex.org" {
        &data["results"]
    } else {
        &data["message"]["items"]
    };
    let items = rows.as_array().ok_or("Invalid catalog response")?;
    Ok(items
        .iter()
        .take(5)
        .filter_map(|item| {
            let raw = item["title"]
                .as_str()
                .or_else(|| item["title"][0].as_str())?;
            let title = raw.trim().chars().take(200).collect::<String>();
            let link = item["primary_location"]["landing_page_url"]
                .as_str()
                .or_else(|| item["URL"].as_str());
            let doi = item["doi"]
                .as_str()
                .or_else(|| item["DOI"].as_str())
                .or_else(|| link.filter(|s| s.starts_with("https://doi.org/")));
            let (url, doi) = match doi {
                Some(s) => {
                    let id = paper_id(s)?;
                    (format!("https://doi.org/{id}"), Some(id))
                }
                None => (landing(link?)?, None),
            };
            Some(Entry {
                url,
                doi,
                title,
                providers: vec![provider.into()],
                score: 0,
            })
        })
        .collect())
}

pub(crate) fn publication_urls(topic: &str) -> [(&'static str, String); 2] {
    let q = encoded(topic);
    [
        (
            "api.openalex.org",
            format!("https://api.openalex.org/works?search={q}&per_page=5"),
        ),
        (
            "api.crossref.org",
            format!("https://api.crossref.org/works?query.title={q}&rows=5"),
        ),
    ]
}

pub(crate) fn publications(provider: &str, body: &str) -> Result<Vec<(String, String)>, String> {
    Ok(index_entries(provider, "", body)?
        .into_iter()
        .filter_map(|row| Some((row.doi?, row.title)))
        .collect())
}

pub fn discover(
    query: &str,
    lang: &str,
    mut fetch: impl FnMut(&str) -> Result<String, String>,
) -> Result<Value, String> {
    if !matches!(lang, "en" | "tr")
        || query.chars().take(161).count() > 160
        || !query
            .chars()
            .all(|c| c.is_alphanumeric() || " .,’'()+_&!?#-".contains(c))
        || query
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .any(|p| p.len() >= 40)
    {
        return Err(
            "Use a short public topic in en or tr. No credentials, URLs or private data.".into(),
        );
    }
    let topic = query.trim().trim_end_matches(['?', '!']).trim();
    let mut keys = Vec::new();
    for word in words(topic) {
        if !keys.contains(&word) {
            keys.push(word)
        }
    }
    if keys.is_empty() {
        return Err("Supply a meaningful public topic".into());
    }
    let wiki = format!("{lang}.wikipedia.org");
    let first = (
        wiki.as_str(),
        format!("https://{wiki}/wiki/{}", wiki_title(topic, lang)),
    );
    let urls = std::iter::once(first).chain(publication_urls(topic));
    let mut choices: Vec<Entry> = Vec::new();
    let mut attempts = Vec::new();
    for (provider, url) in urls {
        let rows = match fetch(&url).and_then(|body| index_entries(provider, &url, &body)) {
            Ok(rows) => rows,
            Err(e) => {
                attempts.push(
                    json!({"provider":provider,"error":e.chars().take(120).collect::<String>()}),
                );
                continue;
            }
        };
        attempts.push(json!({"provider":provider,"count":rows.len()}));
        for mut row in rows {
            row.score = score(&row.title, &keys);
            if row.score == 0 {
                continue;
            }
            if let Some(old) = choices
                .iter_mut()
                .find(|x| x.url.trim_end_matches('/') == row.url.trim_end_matches('/'))
            {
                if !old.providers.iter().any(|p| p == provider) {
                    old.providers.push(provider.into())
                }
                if old.score < row.score {
                    old.title = row.title;
                    old.score = row.score;
                }
            } else {
                choices.push(row)
            }
        }
    }
    choices.sort_by_key(|x| std::cmp::Reverse(x.score));
    let candidates:Vec<Value>=choices.into_iter().take(10).map(|x|{
        let mut item=json!({"url":x.url,"title":x.title,"score":x.score,"provider":x.providers[0],"providers":x.providers,"kind":"web"});
        if let Some(id)=x.doi {item["kind"]=json!("paper");item["id"]=json!(id);}
        item
    }).collect();
    Ok(
        json!({"status":if candidates.is_empty(){"no_candidates"}else{"candidates_only"},
      "attempts":attempts,"candidates":candidates,
      "notice":"Unverified public candidates from a direct encyclopedia title and two paper indexes. Lexical scores are not evidence. Multiple indexes for a DOI do not establish independent confirmation."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dedup_and_rank_public_catalogs() {
        let mut calls = 0;
        let r=discover("deep learning","en",|url|{
   calls+=1;
   if url.ends_with("/wiki/Deep_learning"){return Ok("<title>Deep learning - Wikipedia</title>".into())}
   if url.contains("openalex"){
    return Ok(json!({"results":[{"title":"deep learning","doi":"https://doi.org/10.1038/NATURE14539"},{"title":"Deep learning and art","primary_location":{"landing_page_url":"https://research.example.org/item#name"}},{"title":"unrelated","doi":"10.1234/a"}]}).to_string())
   }
   Ok(json!({"message":{"items":[{"title":["Deep learning"],"DOI":"10.1038/nature14539"}]}}).to_string())
  }).unwrap();
        assert_eq!(calls, 3);
        assert_eq!(r["candidates"].as_array().unwrap().len(), 3);
        assert_eq!(r["candidates"][1]["providers"].as_array().unwrap().len(), 2);
        assert_eq!(r["candidates"][1]["id"], "10.1038/nature14539");
        assert_eq!(
            r["candidates"][2]["url"],
            "https://research.example.org/item"
        );
    }
    #[test]
    fn partial_tr_and_unresolved() {
        let r = discover("istanbul nedir?", "tr", |url| {
            if url == "https://tr.wikipedia.org/wiki/%C4%B0stanbul" {
                Ok("<title>İstanbul - Vikipedi</title>".into())
            } else if url.contains("openalex") {
                Err("429".into())
            } else {
                Ok("Not JSON".into())
            }
        })
        .unwrap();
        assert_eq!(r["candidates"][0]["title"], "İstanbul");
        assert_eq!(r["attempts"][1]["error"], "429");
        let r = discover("example", "en", |_| Err("offline".into())).unwrap();
        assert_eq!(r["status"], "no_candidates");
    }
    #[test]
    fn validation() {
        for q in ["https://example.org", "owner@example.org", "   ", "what is"] {
            assert!(discover(q, "en", |_| panic!("network must be idle")).is_err());
        }
        assert_eq!(
            paper_id("10.7551/mitpress/11171.001.0001").as_deref(),
            Some("10.7551/mitpress/11171.001.0001")
        );
        for id in [
            "10.1234/abc/../def",
            "10.1234/x?q",
            "10.1234/#abc",
            "10.1234//x",
        ] {
            assert!(paper_id(id).is_none())
        }
        for url in [
            "https://127.0.0.1/a",
            "https://x.internal/a",
            "https://localhost/",
            "https://example.org/?a=b",
            "http://example.org",
        ] {
            assert!(landing(url).is_none())
        }
    }
}
