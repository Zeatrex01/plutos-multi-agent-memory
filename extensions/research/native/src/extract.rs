//! Static document extraction. Discovery returns candidates only. The caller
//! must apply its network and origin policy again before following any link.
use dom_query::{Document, Selection};
use serde_json::{Value, json};
use std::collections::HashSet;
use url::Url;

const MAX_LINKS: usize = 600;

fn clip(s: &str, n: usize) -> &str {
    if s.len() <= n {
        return s;
    }
    match s.char_indices().nth(n) {
        Some((end, _)) => &s[..end],
        None => s,
    }
}

fn clean(s: &str) -> String {
    if !s.contains('<') && !s.contains('&') {
        return s.trim().to_owned();
    }
    let doc = Document::from(s);
    doc.select("script,style,iframe,template,[hidden]").remove();
    doc.select_single("body").formatted_text().trim().to_owned()
}

fn attr(sel: &Selection<'_>, key: &str) -> String {
    sel.attr(key)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

#[derive(Default)]
struct Page {
    title: String,
    text: String,
    format: &'static str,
    links: Vec<Value>,
    seen: HashSet<String>,
    truncated: bool,
}

impl Page {
    fn offer(&mut self, base: &Url, href: &str, label: &str, kind: &str) {
        if self.links.len() >= MAX_LINKS
            || href.is_empty()
            || href.len() > 1200
            || href.starts_with('#')
        {
            return;
        }
        let Ok(mut target) = base.join(href) else {
            return;
        };
        target.set_fragment(None);
        if target.scheme() != "https"
            || target.query().is_some()
            || target.port().is_some()
            || !target.username().is_empty()
            || target.password().is_some()
            || target == *base
        {
            return;
        }
        let path = target.path().to_ascii_lowercase();
        if path.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| {
            matches!(
                p,
                "logout"
                    | "login"
                    | "signout"
                    | "subscribe"
                    | "delete"
                    | "checkout"
                    | "cart"
                    | "share"
                    | "register"
                    | "unsubscribe"
            )
        }) || matches!(
            path.rsplit('.').next(),
            Some(
                "zip"
                    | "rar"
                    | "exe"
                    | "pdf"
                    | "png"
                    | "jpg"
                    | "gif"
                    | "mp4"
                    | "mp3"
                    | "gz"
                    | "svg"
                    | "webp"
                    | "exr"
                    | "dmg"
            )
        ) {
            return;
        }
        if self.seen.insert(target.to_string()) {
            self.links
                .push(json!({"url":target.as_str(),"label":clip(label.trim(),220),"kind":kind}));
        }
    }

    fn entry(&mut self, base: &Url, target: &str, title: &str, summary: &str) {
        if title.is_empty() && summary.is_empty() {
            return;
        }
        self.offer(
            base,
            target,
            if title.is_empty() { summary } else { title },
            "feed-entry",
        );
        let excerpt = clip(summary, 12000);
        self.truncated |= excerpt.len() != summary.len();
        if !self.text.is_empty() {
            self.text.push_str("\n\n");
        }
        if !title.is_empty() {
            self.text.push_str(title);
            self.text.push('\n');
        }
        self.text.push_str(excerpt);
    }

    fn finish(self) -> Result<Value, String> {
        if self.text.trim().is_empty() && self.format != "link-index" {
            return Err("No readable static content".into());
        }
        let text = self.text;
        Ok(
            json!({"title":clip(&self.title,300),"markdown":text,"format":self.format,
            "metadataOnly":matches!(self.format,"json-ld"|"opengraph"|"link-index"),
            "truncated":self.truncated,"links":self.links}),
        )
    }
}

fn relation(s: &Selection<'_>) -> String {
    attr(s, "rel").to_ascii_lowercase()
}

fn collect_links(doc: &Document, base: &Url, out: &mut Page) {
    // Advertised public feeds survive the link cap on long home pages.
    for x in doc.select("link[rel][href][type]").iter() {
        let rel = relation(&x);
        if !rel.split_whitespace().any(|t| t == "alternate")
            || rel
                .split_whitespace()
                .any(|t| matches!(t, "nofollow" | "sponsored" | "ugc"))
        {
            continue;
        }
        let mime = attr(&x, "type").to_ascii_lowercase();
        if matches!(
            mime.split(';').next().unwrap_or("").trim(),
            "application/rss+xml" | "application/atom+xml" | "application/feed+json"
        ) {
            out.offer(
                base,
                &attr(&x, "href"),
                &attr(&x, "title"),
                "alternate-feed",
            );
            if out.links.len() >= 6 {
                break;
            }
        }
    }
    for x in doc.select("a[href]").iter() {
        if x.has_attr("download")
            || relation(&x)
                .split_whitespace()
                .any(|t| matches!(t, "nofollow" | "sponsored" | "ugc"))
        {
            continue;
        }
        let label = format!(
            "{} {} {}",
            attr(&x, "aria-label"),
            attr(&x, "title"),
            x.text().trim()
        );
        out.offer(base, &attr(&x, "href"), &label, "link");
        if out.links.len() >= MAX_LINKS {
            break;
        }
    }
}

// Keep only a single structured record, never a synthetic product assembled
// from multiple unrelated graph nodes. Remote contexts are deliberately inert.
fn consider(data: &Value, out: &mut Page, score: &mut u8) {
    let Some(kind) = data["@type"].as_str().or_else(|| data["@type"][0].as_str()) else {
        return;
    };
    let title = data["headline"]
        .as_str()
        .or_else(|| data["name"].as_str())
        .unwrap_or_default();
    let body = data["articleBody"].as_str().unwrap_or_default();
    let desc = data["description"]
        .as_str()
        .or_else(|| data["abstract"].as_str())
        .unwrap_or_default();
    if title.is_empty() && body.is_empty() && desc.is_empty() {
        return;
    }
    let primary = [
        "Article",
        "Posting",
        "Recipe",
        "Product",
        "Application",
        "Dataset",
        "CreativeWork",
        "Book",
        "Model",
    ]
    .iter()
    .any(|x| kind.contains(x));
    let rank =
        5 * u8::from(!body.is_empty()) + 3 * u8::from(primary) + 2 * u8::from(!desc.is_empty());
    if rank <= *score {
        return;
    }
    let offer = data["offers"].get(0).unwrap_or(&data["offers"]);
    let rating = &data["aggregateRating"];
    let mut fields = vec![clean(title), clean(desc), clean(body)];
    for (name, value) in [
        ("Date published", &data["datePublished"]),
        ("Date modified", &data["dateModified"]),
        (
            "License",
            data["license"].get("url").unwrap_or(&data["license"]),
        ),
        ("Version", &data["softwareVersion"]),
        ("Identifier", &data["identifier"]),
        ("Price", &offer["price"]),
        ("Currency", &offer["priceCurrency"]),
        ("Rating", &rating["ratingValue"]),
        ("Rating count", &rating["ratingCount"]),
    ] {
        let value = match value {
            Value::String(s) => clean(s),
            Value::Number(n) => n.to_string(),
            _ => continue,
        };
        if !value.is_empty() {
            fields.push(format!("{name}: {}", clip(&value, 300)));
        }
    }
    fields.retain(|x| !x.is_empty());
    let text = fields.join("\n");
    if text.chars().count() < 40 {
        return;
    }
    *score = rank;
    out.text = text;
    out.title = clean(title);
    out.format = "json-ld";
}

fn metadata(scripts: Selection<'_>, meta: Selection<'_>) -> Page {
    let mut out = Page::default();
    let mut score = 0;
    let mut left = 512 * 1024;
    for s in scripts
        .iter()
        .filter(|s| {
            attr(s, "type")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/ld+json")
        })
        .take(24)
    {
        let raw = s.text();
        if raw.len() > left {
            break;
        }
        left -= raw.len();
        let Ok(data) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let rows = data
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&data));
        for row in rows.iter().take(32) {
            consider(row, &mut out, &mut score);
            if let Some(nodes) = row["@graph"].as_array() {
                for node in nodes.iter().take(32) {
                    consider(node, &mut out, &mut score)
                }
            }
        }
    }
    if score > 0 {
        return out;
    }
    for tag in meta.iter() {
        let key = tag
            .attr("property")
            .or_else(|| tag.attr("name"))
            .unwrap_or_default()
            .to_ascii_lowercase();
        match key.as_str() {
            "og:title" | "twitter:title" if out.title.is_empty() => {
                out.title = clean(&attr(&tag, "content"))
            }
            "og:description" | "twitter:description" | "description" if out.text.is_empty() => {
                out.text = clean(&attr(&tag, "content"))
            }
            _ => {}
        }
    }
    if !out.text.is_empty() {
        if !out.title.is_empty() {
            out.text = format!("{}\n{}", out.title, out.text);
        }
        out.format = "opengraph";
    }
    out
}

// A small, fail-closed subset of article BBCode. Preserve paragraph boundaries
// and link labels, but never interpret media or turn attributes into URLs.
fn article_text(mut raw: &str) -> Option<String> {
    let mut out = String::new();
    while let Some((plain, rest)) = raw.split_once('[') {
        out.push_str(plain);
        let (tag, after) = rest.split_once(']')?;
        raw = after;
        match tag {
            "img" => {
                raw = after.split_once("[/img]")?.1;
                out.push(' ');
            }
            "list" | "/list" | "*" | "hr" | "/hr" | "h1" | "/h1" | "h2" | "/h2" | "h3" | "/h3" => {
                out.push_str("\n\n")
            }
            "b" | "/b" | "i" | "/i" | "u" | "/u" | "/url" => (),
            _ if tag.starts_with("url=") || tag.starts_with("url id=") => (),
            _ => return None,
        }
    }
    out.push_str(raw);
    let text = clean(&out);
    let text = text
        .split("\n\n")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    (text.chars().take(80).count() == 80).then_some(text)
}

// Only inspect known article attributes on a public canonical page. Reject
// ambiguity rather than searching arbitrary scripts, state or config trees.
fn embedded_article(
    base: &Url,
    title: &str,
    canonical: &str,
    nodes: Selection<'_>,
) -> Option<Page> {
    let mut target = base.clone();
    target.set_fragment(None);
    target.set_query(None);
    if nodes.length() != 1 || canonical != target.as_str() || target.scheme() != "https" {
        return None;
    }
    let faq = nodes.has_attr("data-faqstore");
    let raw = nodes.attr(if faq { "data-faqstore" } else { "data-article" })?;
    if raw.len() > 512 * 1024 {
        return None;
    }
    let data: Value = serde_json::from_str(&raw).ok()?;
    let row = if faq {
        let entries = data["faqs"].as_object()?;
        let (id, record) = entries.iter().next()?;
        let code = record["url_code"].as_str()?;
        if entries.len() != 1
            || record["faq_id"] != *id
            || code.is_empty()
            || target.path_segments()?.next_back()? != code
            || record["timestamp"].as_u64().unwrap_or_default() == 0
        {
            return None;
        }
        record
    } else {
        if data["url"] != canonical
            || data["visibility"] != "public"
            || data["status"] != "published"
        {
            return None;
        }
        &data
    };
    if [
        "private",
        "is_private",
        "draft",
        "is_draft",
        "requires_login",
        "paywalled",
        "hidden",
    ]
    .iter()
    .any(|k| row.get(k).is_some_and(|v| v != false))
        || row.get("visibility").is_some_and(|v| v != "public")
        || row.get("status").is_some_and(|v| v != "published")
    {
        return None;
    }
    let heading = row["title"].as_str()?.trim();
    if heading.is_empty() || title.rsplit(" :: ").next()?.trim() != heading {
        return None;
    }
    Some(Page {
        title: heading.to_owned(),
        text: article_text(row["content"].as_str()?)?,
        format: "embedded-article",
        ..Page::default()
    })
}

fn html(base: &Url, body: &str) -> Page {
    let doc = Document::from(body);
    let mut out = Page {
        title: doc.select_single("title").text().trim().to_owned(),
        format: "html",
        ..Page::default()
    };
    let embedded = doc.select("div[data-faqstore],div[data-article],article[data-article]");
    let canonical = attr(&doc.select_single("link[rel=canonical]"), "href");
    let scripts = doc.select("script[type]");
    let meta = doc.select("meta[content]");
    doc.select("style,script,template,noscript,iframe,svg,[hidden],[aria-hidden=true]")
        .remove();
    for el in doc.select("[style]").iter() {
        let style = attr(&el, "style")
            .to_ascii_lowercase()
            .split_whitespace()
            .collect::<String>();
        if style.contains("display:none") || style.contains("visibility:hidden") {
            el.remove();
        }
    }
    collect_links(&doc, base, &mut out);
    doc.select("nav,aside,footer,[role=navigation]").remove();
    for selector in ["main,[role=main]", "article", "body"] {
        let text = doc.select_single(selector).formatted_text();
        if !text.trim().is_empty() {
            out.text = text.trim().to_owned();
            break;
        }
    }
    if out.text.chars().take(800).count() < 800 {
        let lower = out.text.to_lowercase();
        if out.text.chars().count() < 120
            || lower.contains("enable javascript")
            || lower.contains("javascript is required")
            || lower.trim_end_matches(['.', '…']).ends_with("loading")
        {
            let alt = embedded_article(base, &out.title, &canonical, embedded)
                .unwrap_or_else(|| metadata(scripts, meta));
            if alt.text.chars().count() > out.text.chars().count() {
                if !alt.title.is_empty() {
                    out.title = alt.title;
                }
                out.text = alt.text;
                out.format = alt.format;
            }
        }
    }
    if out.text.is_empty() && !out.links.is_empty() {
        out.format = "link-index";
    }
    out
}

// Narrow RSS 2 and Atom text reader. Normalize RSS's paired <link> tag before
// HTML parsing because in HTML a link element is void. No external entities.
fn feed(base: &Url, body: &str) -> Result<Page, String> {
    if body.contains("<!DOCTYPE") || body.contains("<!ENTITY") {
        return Err("Unsupported XML declaration".into());
    }
    let xml = body
        .replace("<![CDATA[", "")
        .replace("]]>", "")
        .replace("<link>", "<feed-link>")
        .replace("</link>", "</feed-link>");
    let doc = Document::from(xml);
    doc.select("script,style,iframe,template,[hidden]").remove();
    if !doc.select_single("urlset").is_empty() {
        let mut out = Page {
            format: "link-index",
            ..Page::default()
        };
        let entries = doc.select("urlset > url > loc");
        out.truncated = entries.length() > MAX_LINKS;
        for item in entries.iter().take(MAX_LINKS) {
            let href = item.text();
            if let Ok(u) = Url::parse(href.trim())
                && u.origin() == base.origin()
            {
                out.offer(base, u.as_str(), "", "sitemap-entry");
            }
        }
        if out.links.is_empty() {
            return Err("No usable public sitemap links".into());
        }
        return Ok(out);
    }
    let (root, items, format) = if !doc.select_single("rss > channel").is_empty() {
        ("rss > channel > title", "rss > channel > item", "rss")
    } else if !doc.select_single("feed").is_empty() {
        ("feed > title", "feed > entry", "atom")
    } else {
        return Err("Expected RSS or Atom".into());
    };
    let mut out = Page {
        title: doc.select_single(root).text().trim().to_owned(),
        format,
        ..Page::default()
    };
    let entries = doc.select(items);
    out.truncated = entries.length() > 100;
    for item in entries.iter().take(100) {
        let title = clean(&item.select_single("title").text());
        let contents = item.select_single("summary,description,content");
        let summary = clean(&contents.formatted_text());
        let target = if format == "rss" {
            item.select_single("feed-link").text().trim().to_owned()
        } else {
            attr(
                &item.select_single("link[rel=alternate],link:not([rel])"),
                "href",
            )
        };
        out.entry(base, &target, &title, &summary);
    }
    if out.text.is_empty() {
        return Err("No feed entries".into());
    }
    Ok(out)
}

fn json_feed(base: &Url, body: &str) -> Result<Page, String> {
    let raw: Value = serde_json::from_str(body).map_err(|_| "Malformed JSON Feed")?;
    if !raw["version"]
        .as_str()
        .is_some_and(|s| s.starts_with("https://jsonfeed.org/version/"))
    {
        return Err("Expected JSON Feed".into());
    }
    let entries = raw["items"].as_array().ok_or("Missing feed items")?;
    let mut page = Page {
        title: clean(raw["title"].as_str().unwrap_or("")),
        format: "json-feed",
        truncated: entries.len() > 100,
        ..Page::default()
    };
    for item in entries.iter().take(100) {
        let title = clean(item["title"].as_str().unwrap_or(""));
        let summary = ["content_text", "summary", "content_html"]
            .iter()
            .find_map(|key| item[*key].as_str())
            .unwrap_or("");
        page.entry(
            base,
            item["url"].as_str().unwrap_or(""),
            &title,
            &clean(summary),
        );
    }
    Ok(page)
}

pub fn extract(base: &Url, content_type: &str, body: &str) -> Result<Value, String> {
    if body.len() > 4 * 1024 * 1024 {
        return Err("Response size limit".into());
    }
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let page = match mime.as_str() {
        "text/html" | "application/xhtml+xml" => html(base, body),
        "application/rss+xml" | "application/atom+xml" | "application/xml" | "text/xml" => {
            feed(base, body)?
        }
        "application/feed+json" => json_feed(base, body)?,
        "text/plain" | "text/markdown" | "application/json" | "application/ld+json" => Page {
            title: base.host_str().unwrap_or("").to_owned(),
            text: body.to_owned(),
            format: if mime.contains("json") {
                "json"
            } else {
                "text"
            },
            ..Page::default()
        },
        _ => return Err("Unsupported content type".into()),
    };
    page.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(mime: &str, s: &str) -> Value {
        extract(&Url::parse("https://example.org/dir/").unwrap(), mime, s).unwrap()
    }

    fn sample_article() -> String {
        let data = json!({"faqs":{"9":{"faq_id":"9","timestamp":12,"url_code":"guide","title":"Ölçüm","author":"private_field","content":"[h2]Deneme[/h2][img]private_image[/img][list][*]Read the [url=https://example.com/private_link]silhouette[/url] at actual gameplay scale.[*]Check direction under different lighting conditions.[/list]"}}});
        format!(
            r#"<title>Workshop :: Ölçüm</title><link rel="canonical" href="https://example.org/guide"><div style="display:none" data-config="private_config" data-faqstore='{}'></div><main>Loading…</main>"#,
            data.to_string().replace('"', "&quot;")
        )
    }

    #[test]
    fn embedded_faq_is_bound_to_page_and_sanitized() {
        let base = Url::parse("https://example.org/guide").unwrap();
        let page = extract(&base, "text/html", &sample_article()).unwrap();
        assert_eq!(page["format"], "embedded-article");
        assert_eq!(page["metadataOnly"], false);
        assert_eq!(page["title"], "Ölçüm");
        assert_eq!(
            page["markdown"],
            "Deneme\n\nRead the silhouette at actual gameplay scale.\n\nCheck direction under different lighting conditions."
        );
        assert!(!page.to_string().contains("private_"));
        assert_eq!(page["links"], json!([]));
    }

    #[test]
    fn embedded_articles_reject_unrelated_or_nonpublic_data() {
        let base = Url::parse("https://example.org/guide").unwrap();
        let s = sample_article();
        for html in [
            s.replace("example.org", "wrong.org"),
            s.replace("Workshop :: Ölçüm", "Other title"),
            s.replace("guide&quot;", "other&quot;"),
            s.replace("data-faqstore", "data-config"),
            s.replace("data-faqstore", "data-article"),
            s.replace(
                "&quot;timestamp&quot;",
                "&quot;private&quot;:true,&quot;timestamp&quot;",
            ),
            s.replace("[h2]", "[spoiler]"),
            s.replace("<div ", "<script ")
                .replace("</div>", "</script>"),
            s.replace("Loading…", &"Visible article ".repeat(30)),
            s.repeat(2),
        ] {
            let page = extract(&base, "text/html", &html).unwrap();
            assert_eq!(page["format"], "html", "{html}");
            assert!(!page.to_string().contains("silhouette"));
        }
    }

    #[test]
    fn explicit_public_article_attribute() {
        let data = json!({"url":"https://example.org/dir/","visibility":"public","status":"published","title":"Notes","content":"Public notes. ".repeat(10),"editor":"hidden_field"});
        let s = format!(
            r#"<title>Notes</title><link rel="canonical" href="https://example.org/dir/"><article data-article='{data}'>Loading…</article>"#
        );
        let page = parse("text/html", &s);
        assert_eq!(page["format"], "embedded-article");
        assert!(!page.to_string().contains("hidden_field"));
        assert_eq!(
            parse("text/html", &s.replace("published", "draft"))["format"],
            "html"
        );
    }

    #[test]
    fn sitemap_is_navigation_only() {
        let p = parse(
            "application/xml",
            r#"<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"><url><loc>https://example.org/guide</loc></url><url><loc>https://other.example.org/page</loc></url><url><loc>https://example.org/archive.zip</loc></url></urlset>"#,
        );
        assert_eq!(p["format"], "link-index");
        assert_eq!(p["links"].as_array().unwrap().len(), 1);
        assert_eq!(p["links"][0]["url"], "https://example.org/guide");
        assert_eq!(p["markdown"], "");
    }
    #[test]
    fn main_text_keeps_turkish_and_code() {
        let p = parse(
            "text/html; charset=utf-8",
            r#"<title>Ölçüm</title><nav>noise</nav><main><h1>Günlük</h1><script>noise()</script><p hidden>noise</p><div style="display: none">noise</div><pre>if x:
    print('İstanbul')</pre><footer>noise</footer></main>"#,
        );
        assert_eq!(p["format"], "html");
        assert_eq!(p["title"], "Ölçüm");
        let body = p["markdown"].as_str().unwrap();
        assert!(
            body.contains("Günlük") && body.contains("if x:\n    print('İstanbul')"),
            "{p}"
        );
        assert!(!body.contains("noise"));
    }

    #[test]
    fn metadata_is_a_separate_representation() {
        let p = parse(
            "text/html",
            r#"<script type="application/ld+json">{"@graph":[{"@type":"Organization","name":"irrelevant"},{"@type":"Product","name":"Wooden Table 02","offers":{"price":0,"priceCurrency":"USD"},"description":"Wooden table with detailed legs and a worn surface."}]}</script><main>Loading…</main>"#,
        );
        assert_eq!(p["format"], "json-ld", "{p}");
        assert_eq!(p["metadataOnly"], true);
        assert_eq!(p["title"], "Wooden Table 02");
        assert!(p["markdown"].as_str().unwrap().contains("Price: 0"));
        assert!(!p["markdown"].as_str().unwrap().contains("irrelevant"));
        let fallback = parse(
            "text/html",
            r#"<script type="application/ld+json">oops</script><meta property="og:description" content="Public &amp; static"><script>bad</script>"#,
        );
        assert_eq!(fallback["format"], "opengraph");
        assert_eq!(fallback["markdown"], "Public & static");
    }

    #[test]
    fn candidates_are_bounded_filtered_and_deduplicated() {
        let thin = parse(
            "text/html",
            r#"<link rel="alternate" type="application/atom+xml" href="/feed.xml">"#,
        );
        assert_eq!(thin["format"], "link-index");
        assert_eq!(thin["links"][0]["kind"], "alternate-feed");
        let mut s = String::from(
            r#"<nav><a href="/one#topic">Topic</a><a href="/one">Other</a></nav><a href="/share?key=1">skip</a><a rel="nofollow" href="/out">skip</a><a href="https://user:pw@example.org/">skip</a><a href="javascript:void(0)">skip</a>"#,
        );
        for i in 0..700 {
            s.push_str(&format!("<a href='page-{i}'>Article</a>"))
        }
        let p = parse("text/html", &s);
        assert_eq!(p["links"].as_array().unwrap().len(), 600);
        assert_eq!(p["links"][0]["url"], "https://example.org/one");
        assert_eq!(p["links"][1]["url"], "https://example.org/dir/page-0");
    }

    #[test]
    fn public_feeds_route_to_article_instead_of_api() {
        let rss = parse(
            "application/rss+xml",
            r#"<rss><channel><title>Haber</title><item><title>Bir</title><link>/article</link><description><![CDATA[<p>İçerik &amp; özet</p><script>noise</script>]]></description></item></channel></rss>"#,
        );
        let atom = parse(
            "application/atom+xml",
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Haber</title><entry><title>Bir</title><link rel="self" href="/api"/><link rel="alternate" href="/article"/><content type="html">&lt;p&gt;İçerik &amp;amp; özet&lt;/p&gt;</content></entry></feed>"#,
        );
        let json = parse(
            "application/feed+json",
            r#"{"title":"Haber","version":"https://jsonfeed.org/version/1.1","items":[{"title":"Bir","url":"/article","summary":"İçerik & özet"}]}"#,
        );
        for p in [rss, atom, json] {
            assert_eq!(p["title"], "Haber", "{p}");
            assert_eq!(p["links"][0]["url"], "https://example.org/article", "{p}");
            assert_eq!(p["links"][0]["kind"], "feed-entry");
            let text = p["markdown"].as_str().unwrap();
            assert!(
                text.contains("İçerik & özet") && !text.contains("noise"),
                "{p}"
            );
        }
    }

    #[test]
    fn preserve_tail_for_ranking_and_opaque_json() {
        let p = parse("text/plain", &"中".repeat(200001));
        assert_eq!(p["truncated"], false);
        assert_eq!(p["markdown"].as_str().unwrap().chars().count(), 200001);
        let json = r#"{"name":"Short API response"}"#;
        assert_eq!(parse("application/json", json)["markdown"], json);
        let base = Url::parse("https://example.org").unwrap();
        for (mime, body) in [
            ("application/xml", "<sitemap/>"),
            ("application/xml", "<!DOCTYPE rss><rss/>"),
            ("text/javascript", "alert(1)"),
        ] {
            assert!(extract(&base, mime, body).is_err())
        }
    }

    #[test]
    fn skip_openexr_asset_downloads() {
        let p = parse(
            "text/html",
            r#"<a href="/files/wooden_table.exr">Wooden table AO</a><a href="/files/wooden_table.EXR">Wooden table source</a><a href="/models/table">Details</a>"#,
        );
        assert_eq!(p["links"].as_array().unwrap().len(), 1);
        assert_eq!(p["links"][0]["url"], "https://example.org/models/table");
    }
}
