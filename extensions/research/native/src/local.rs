//! Read-only access to the research sidecar's frozen source snapshots.
//! Offsets count Unicode scalar values. Matching never changes the cited text.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, Metadata},
    io::{ErrorKind, Read},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const WEEK_MS: u64 = 7 * 86_400_000;
pub(crate) const MAX_BODY: u64 = 1_000_000; // Same as verifiedBody in store.mjs.
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
const MAX_TOPICS: usize = 200;
const MAX_PAGES: usize = 120;
use crate::matching::{passage, query_terms};
const NOTICE: &str = "Untrusted local snapshots. Verify relevance and check dates. Refresh stale evidence before current claims.";

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn valid_id(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix).is_some_and(|p| {
        p.len() == 10
            && p.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

fn link(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    m.is_symlink()
}

// Check ancestors in order. Missing storage is normal in a new project.
fn directory(path: &Path) -> Result<bool, String> {
    let path = std::path::absolute(path).map_err(|_| "Invalid research root")?;
    for p in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() && !link(&m) => (),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            _ => return Err("Research storage must use regular directories without links".into()),
        }
    }
    Ok(true)
}

fn file_bytes(path: &Path, max: u64, remaining: &mut u64) -> Result<Vec<u8>, String> {
    let invalid = "Missing, linked or oversized research file";
    let meta = fs::symlink_metadata(path).map_err(|_| invalid)?;
    if !meta.is_file() || link(&meta) || meta.len() > max || meta.len() > *remaining {
        return Err(invalid.into());
    }
    let file = File::open(path).map_err(|_| invalid)?;
    let current = file.metadata().map_err(|_| invalid)?;
    if !current.is_file() || current.len() != meta.len() || link(&current) {
        return Err(invalid.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if current.nlink() != 1 || current.ino() != meta.ino() || current.dev() != meta.dev() {
            return Err(invalid.into());
        }
    }
    *remaining -= current.len();
    let mut bytes = Vec::new();
    file.take(current.len() + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid)?;
    if bytes.len() as u64 != current.len() {
        return Err(invalid.into());
    }
    Ok(bytes)
}

fn manifest(base: &Path, topic: &str, remaining: &mut u64) -> Result<Value, String> {
    if !valid_id(topic, "topic-") {
        return Err("Invalid topic ID".into());
    }
    let folder = base.join(topic);
    if !directory(&folder)? {
        return Err("Missing research topic".into());
    }
    let data = file_bytes(&folder.join("topic.json"), MAX_MANIFEST, remaining)?;
    let value: Value = serde_json::from_slice(&data).map_err(|_| "Invalid research topic")?;
    if value["id"] != topic
        || !value["sources"]
            .as_array()
            .is_some_and(|a| a.len() <= MAX_PAGES)
    {
        return Err("Invalid research topic".into());
    }
    Ok(value)
}

struct Snapshot {
    topic: String,
    id: String,
    url: String,
    final_url: String,
    hash: String,
    fetched: u64,
    title: String,
    format: String,
    metadata_only: bool,
    truncated: bool,
    document_offset: u64,
}

impl Snapshot {
    fn from(topic: &str, raw: &Value, now: u64) -> Option<Self> {
        let id = raw["id"].as_str()?;
        let hash = raw["hash"].as_str()?;
        let url = raw["url"].as_str()?;
        let final_url = raw["finalUrl"].as_str().unwrap_or(url);
        let fetched = raw["fetchedAt"].as_u64()?;
        if !valid_id(id, "source-")
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || fetched > now.saturating_add(300_000)
            || [url, final_url].iter().any(|s| {
                s.len() > 4096
                    || s.chars().any(char::is_control)
                    || !(s.starts_with("https://") || s.starts_with("http://"))
            })
        {
            return None;
        }
        Some(Self {
            topic: topic.into(),
            id: id.into(),
            url: url.into(),
            final_url: final_url.into(),
            hash: hash.into(),
            fetched,
            title: raw["title"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(300)
                .collect(),
            format: raw["format"]
                .as_str()
                .unwrap_or("text")
                .chars()
                .take(32)
                .collect(),
            metadata_only: raw["metadataOnly"].as_bool().unwrap_or(false),
            document_offset: raw["documentOffset"].as_u64().unwrap_or_default(),
            truncated: raw["truncated"].as_bool().unwrap_or(false),
        })
    }
    fn stale(&self, now: u64) -> bool {
        now.saturating_sub(self.fetched) >= WEEK_MS || self.fetched > now
    }
    fn info(&self, now: u64) -> Value {
        json!({"topicId":self.topic,"id":self.id,"sourceId":self.id,"title":self.title,
            "url":self.url,"finalUrl":self.final_url,"hash":self.hash,"fetchedAt":self.fetched,
            "stale":self.stale(now),"format":self.format,"metadataOnly":self.metadata_only,"truncated":self.truncated,"documentOffset":self.document_offset})
    }
    fn body(&self, base: &Path, remaining: &mut u64) -> Result<String, String> {
        let dir = base.join(&self.topic).join("sources");
        if !directory(&dir)? {
            return Err("Missing snapshot directory".into());
        }
        let bytes = file_bytes(&dir.join(format!("{}.md", self.id)), MAX_BODY, remaining)?;
        if format!("{:x}", Sha256::digest(&bytes)) != self.hash {
            return Err("Snapshot hash mismatch".into());
        }
        String::from_utf8(bytes).map_err(|_| "Snapshot is not UTF-8".into())
    }
}

pub fn read(
    root: &Path,
    topic_id: &str,
    source_id: &str,
    offset: usize,
    length: usize,
) -> Result<Value, String> {
    if !valid_id(source_id, "source-") || length == 0 {
        return Err("Invalid source ID or length".into());
    }
    let base = root.join(".plutos/research");
    let mut remaining = MAX_MANIFEST + MAX_BODY;
    let topic = manifest(&base, topic_id, &mut remaining)?;
    let now = now_ms();
    let record = topic["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == source_id)
        .and_then(|s| Snapshot::from(topic_id, s, now))
        .ok_or("Source not found or invalid")?;
    let body = record.body(&base, &mut remaining)?;
    let total = body.chars().count();
    let start = offset.min(total);
    let end = (start + length.min(30000)).min(total);
    let text: String = body.chars().skip(start).take(end - start).collect();
    Ok(
        json!({"text":text,"source":record.info(now),"total":total,"offset":start,"nextOffset":(end<total).then_some(end),
        "offsetUnit":"unicode_scalar","notice":NOTICE,"staleAfterMs":WEEK_MS}),
    )
}

#[derive(Default)]
struct Scan {
    checked: usize,
    skipped: usize,
    partial: bool,
}

fn candidates(base: &Path, now: u64, scan: &mut Scan) -> Result<Vec<Snapshot>, String> {
    if !directory(base)? {
        return Ok(vec![]);
    }
    let mut folders = Vec::new();
    for (i, item) in fs::read_dir(base)
        .map_err(|_| "Cannot read research directory")?
        .enumerate()
    {
        if i >= 512 {
            scan.partial = true;
            break;
        }
        let Ok(entry) = item else {
            scan.partial = true;
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if valid_id(&name, "topic-") {
            folders.push(name);
        }
    }
    folders.sort_unstable();
    scan.partial |= folders.len() > MAX_TOPICS;
    let mut remaining = 8 * 1024 * 1024;
    let mut latest = BTreeMap::<String, Snapshot>::new();
    for topic in folders.into_iter().take(MAX_TOPICS) {
        let Ok(value) = manifest(base, &topic, &mut remaining) else {
            scan.skipped += 1;
            continue;
        };
        for raw in value["sources"].as_array().unwrap() {
            let Some(page) = Snapshot::from(&topic, raw, now) else {
                scan.skipped += 1;
                continue;
            };
            if latest
                .get(&page.final_url)
                .is_none_or(|old| old.fetched <= page.fetched)
            {
                latest.insert(page.final_url.clone(), page);
            }
        }
    }
    let mut pages: Vec<_> = latest.into_values().collect();
    pages.sort_by_key(|s| std::cmp::Reverse(s.fetched));
    Ok(pages)
}

pub fn recall(root: &Path, query: &str, limit: usize) -> Result<Value, String> {
    search(root, query, limit, &[], &[])
}

pub(crate) fn search(
    root: &Path,
    query: &str,
    limit: usize,
    seeds: &[String],
    required: &[String],
) -> Result<Value, String> {
    if !(1..=20).contains(&limit) {
        return Err("Research limit must be 1 through 20".into());
    }
    let terms = query_terms(query)?;
    let tr = query.contains(['ı', 'İ', 'Ş', 'ş', 'ğ', 'Ğ', 'ç', 'Ç', 'ö', 'Ö', 'ü', 'Ü'])
        || terms
            .iter()
            .any(|t| t.ends_with("leri") || t.ends_with("lari"));
    let base = root.join(".plutos/research");
    let now = now_ms();
    let mut scan = Scan::default();
    let mut remaining = 24 * 1024 * 1024;
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for (i, page) in candidates(&base, now, &mut scan)?.into_iter().enumerate() {
        if i >= 1024 || remaining == 0 {
            scan.partial = true;
            break;
        }
        if seen.contains(&page.hash) {
            continue;
        }
        let Ok(body) = page.body(&base, &mut remaining) else {
            scan.skipped += 1;
            continue;
        };
        scan.checked += 1;
        seen.insert(page.hash.clone());
        // Explicit seed and literal must reproduce the same evidence as the live reader.
        // Never relax the local language matcher for unrelated pages.
        let exact =
            !required.is_empty() && seeds.iter().any(|s| s == &page.url || s == &page.final_url);
        let quote = exact
            .then(|| crate::rank::passage(&body, query, required))
            .flatten();
        let hit = if let Some(part) = quote.as_deref() {
            body.find(part)
                .map(|at| (part.len(), body[..at].chars().count(), part, 0))
        } else {
            passage(&body, &terms, tr)
        };
        if let Some((span, offset, part, cost)) = hit {
            let mut row = page.info(now);
            row["inflectedTerms"] = json!(cost);
            row["passage"] = json!(part);
            row["offset"] = json!(offset);
            hits.push((
                (
                    page.stale(now),
                    page.metadata_only,
                    cost,
                    span,
                    std::cmp::Reverse(page.fetched),
                ),
                row,
            ));
        }
    }
    hits.sort_by_key(|h| h.0);
    let total = hits.len();
    let matches: Vec<_> = hits.into_iter().take(limit).map(|(_, row)| row).collect();
    Ok(
        json!({"matches":matches,"query":query,"total":total,"checked":scan.checked,
        "partial":scan.partial||scan.skipped>0,"skipped":scan.skipped,
        "offsetUnit":"unicode_scalar","staleAfterMs":WEEK_MS,"notice":NOTICE}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TOPIC: &str = "topic-0123456789";
    const SOURCE: &str = "source-0000000000";
    struct Trial(PathBuf);
    impl Trial {
        fn new(sources: &[(&str, &str, u64)]) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("plutos-offline-{}-{unique}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            let trial = Trial(dir);
            let topic = trial.topic();
            fs::create_dir_all(topic.join("sources")).unwrap();
            let values:Vec<_>=sources.iter().enumerate().map(|(i,(link,text,time))|{
                let id=format!("source-{i:010x}");
                let hash=format!("{:x}",Sha256::digest(text.as_bytes()));
                let url=format!("https://fixture.invalid/{link}");
                fs::write(topic.join("sources").join(format!("{id}.md")),text).unwrap();
                json!({"id":id,"title":"sample","hash":hash,"url":url,"finalUrl":url,"fetchedAt":time})
            }).collect();
            fs::write(
                topic.join("topic.json"),
                json!({"id":TOPIC,"sources":values}).to_string(),
            )
            .unwrap();
            trial
        }
        fn topic(&self) -> PathBuf {
            self.0.join(".plutos/research").join(TOPIC)
        }
        fn source(&self) -> PathBuf {
            self.topic().join("sources").join(format!("{SOURCE}.md"))
        }
    }
    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reuse_only_the_requested_literal_source() {
        let t = Trial::new(&[("doc", "The bm25( function ranks the result.", now_ms())]);
        for (path, count) in [("doc", 1), ("other", 0)] {
            let result = search(
                &t.0,
                "SQLite FTS5 bm25",
                2,
                &[format!("https://fixture.invalid/{path}")],
                &["bm25(".into()],
            )
            .unwrap();
            assert_eq!(result["total"], count);
        }
    }

    #[test]
    fn turkish_english_and_exact_offsets() {
        let text = format!(
            "{} Çağrı İÇİN Ölçüm fiyatı. Code review 🧭 {}",
            "🌱".repeat(255),
            "ğ".repeat(40_000)
        );
        let t = Trial::new(&[("a", &text, now_ms())]);
        for q in [
            "CAGRI OLCUM",
            "ÖLÇÜM FİYATI nedir?",
            "what is the Code Review?",
        ] {
            let r = recall(&t.0, q, 4).unwrap();
            assert_eq!(r["total"], 1);
            let m = &r["matches"][0];
            assert_eq!(m["topicId"], TOPIC);
            assert_eq!(m["sourceId"], SOURCE);
            let slice = m["passage"].as_str().unwrap();
            assert!(slice.contains("Çağrı İÇİN Ölçüm fiyatı"));
            let page = read(
                &t.0,
                TOPIC,
                SOURCE,
                m["offset"].as_u64().unwrap() as usize,
                slice.chars().count(),
            )
            .unwrap();
            assert_eq!(page["text"], slice);
            assert_eq!(page["source"]["hash"], m["hash"]);
            assert_eq!(page["total"], text.chars().count());
        }
        let first = read(&t.0, TOPIC, SOURCE, 0, usize::MAX).unwrap();
        assert_eq!(first["nextOffset"], 30_000);
        let last = read(&t.0, TOPIC, SOURCE, usize::MAX, 1).unwrap();
        assert!(last["nextOffset"].is_null());
        assert_eq!(last["text"], "");
    }

    #[test]
    fn current_pages_outrank_stale_and_old_versions_stay_readable() {
        let now = now_ms();
        let t = Trial::new(&[
            ("one", "prior edition", now - 20),
            ("one", "renewal price 25", now - 10),
            ("two", "renewal price 10", now - WEEK_MS),
            ("mirror", "renewal price 25", now - 15),
        ]);
        let rows = recall(&t.0, "price", 3).unwrap();
        assert_eq!(rows["total"], 2);
        assert_eq!(rows["matches"][0]["stale"], false);
        assert_eq!(rows["matches"][1]["stale"], true);
        assert_eq!(rows["matches"][0]["url"], "https://fixture.invalid/one");
        assert_eq!(recall(&t.0, "prior", 1).unwrap()["total"], 0);
        assert_eq!(
            read(&t.0, TOPIC, SOURCE, 0, 10).unwrap()["text"],
            "prior edit"
        );
    }

    #[test]
    fn checks_whole_words_distance_and_scope() {
        let text = format!("C# includes resources 1234 {} another", "word ".repeat(200));
        let t = Trial::new(&[("one", &text, now_ms())]);
        for q in ["C", "123", "source", "includes another", "other"] {
            assert_eq!(recall(&t.0, q, 1).unwrap()["total"], 0, "{q}");
        }
        assert_eq!(recall(&t.0, "C#", 1).unwrap()["total"], 1);
        assert_eq!(recall(&t.0.join("unrelated"), "C#", 1).unwrap()["total"], 0);
        assert!(!t.0.join("unrelated").exists());
        assert!(recall(&t.0, "", 1).is_err());
        assert!(recall(&t.0, "word", 0).is_err());
        assert!(read(&t.0, "another", SOURCE, 0, 1).is_err());
        assert!(read(&t.0, TOPIC, "unknown", 0, 1).is_err());
    }

    #[test]
    fn changed_or_oversized_body_never_enters_results() {
        let t = Trial::new(&[("one", "same price 10", now_ms())]);
        for body in ["same price 20".to_string(), "same ".repeat(200_001)] {
            fs::write(t.source(), body).unwrap();
            let result = recall(&t.0, "same", 5).unwrap();
            assert_eq!(result["partial"], true);
            assert_eq!(result["skipped"], 1);
            assert_eq!(result["total"], 0);
            assert!(read(&t.0, TOPIC, SOURCE, 0, 30).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn linked_source_and_parent_are_excluded_even_with_matching_hash() {
        use std::os::unix::fs::symlink;
        let t = Trial::new(&[("one", "same price", now_ms())]);
        let src = t.source();
        let real = t.0.join("original");
        fs::rename(&src, &real).unwrap();
        let blocked = || {
            assert_eq!(recall(&t.0, "price", 5).unwrap()["total"], 0);
            assert!(read(&t.0, TOPIC, SOURCE, 0, 30).is_err());
        };
        fs::hard_link(&real, &src).unwrap();
        blocked();
        fs::remove_file(&src).unwrap();
        symlink(&real, &src).unwrap();
        blocked();
        fs::remove_file(&src).unwrap();
        fs::rename(&real, &src).unwrap();
        let folder = src.parent().unwrap();
        fs::rename(folder, &real).unwrap();
        symlink(&real, folder).unwrap();
        blocked();
    }
}
