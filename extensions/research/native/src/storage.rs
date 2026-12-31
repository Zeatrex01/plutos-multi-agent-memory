// Project-local, disposable transport cache and immutable, shareable evidence.
use crate::web;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

pub fn hash(data: &str) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
fn folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let path = parent.join(name);
    let options = &mut fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        options.mode(0o700);
    }
    if let Err(e) = options.create(&path)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(err(e));
    }
    if !path.symlink_metadata().map_err(err)?.is_dir() {
        return Err("Research folder must be a real directory".into());
    }
    Ok(path)
}
pub fn base(root: &Path) -> Result<PathBuf, String> {
    folder(&folder(root, ".plutos")?, "research")
}
fn create(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(err)
}
fn put(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut file = create(path)?;
    file.write_all(data).map_err(err)?;
    file.sync_all().map_err(err)
}
fn read(path: &Path, max: u64) -> Option<Vec<u8>> {
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() || m.len() > max {
        return None;
    }
    let mut bytes = vec![];
    File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}
// Striped OS locks are released automatically even on process exit.
fn lock(dir: &Path, slot: &str) -> Result<File, String> {
    let path = dir.join(format!("lock-{slot}"));
    let f = match create(&path) {
        Ok(f) => f,
        Err(_) if path.symlink_metadata().is_ok_and(|m| m.is_file()) => {
            OpenOptions::new().write(true).open(path).map_err(err)?
        }
        Err(e) => return Err(e),
    };
    let start = Instant::now();
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(std::fs::TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(45) => {
                thread::sleep(Duration::from_millis(60))
            }
            Err(_) => return Err("Another agent is updating this cache slot".into()),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Page {
    pub url: String,
    pub final_url: String,
    pub at: u64,
    checked: u64,
    ttl: u64,
    pub mime: String,
    pub body: String,
    #[serde(default)]
    pub sitemap: Option<String>,
    hash: String,
    etag: Option<String>,
    modified: Option<String>,
    #[serde(skip)]
    pub hit: bool,
    #[serde(skip)]
    pub revalidated: bool,
}
const WEEK: u64 = 604800000;
const MAX: u64 = 6 * 1024 * 1024;
fn from_cache(file: &Path, url: &Url) -> Option<Page> {
    let row: Page = serde_json::from_slice(&read(file, MAX)?).ok()?;
    let target = web::clean(&row.final_url).ok()?;
    (row.url == url.as_str()
        && url.origin() == target.origin()
        && hash(&row.body) == row.hash
        && row.at <= row.checked
        && row.checked <= now())
    .then_some(row)
}
fn store_cache(dir: &Path, file: &Path, row: &Page) -> Result<(), String> {
    let bytes = serde_json::to_vec(row).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        if file.exists() {
            fs::remove_file(file).map_err(err)?;
        }
        return Ok(());
    }
    let _write = lock(dir, "budget")?;
    let mut used = 0u64;
    let mut items = Vec::new();
    for item in fs::read_dir(dir).map_err(err)?.flatten() {
        let path = item.path();
        if path == file || path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let name = item.file_name();
        let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
            continue;
        };
        if stem.len() != 64 || !stem.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        if let Ok(m) = path.symlink_metadata()
            && m.is_file()
        {
            used = used.saturating_add(m.len());
            items.push((m.modified().unwrap_or(UNIX_EPOCH), path, m.len()));
        }
    }
    items.sort();
    let n = items.len();
    for (i, (_, old, size)) in items.into_iter().enumerate() {
        if used.saturating_add(bytes.len() as u64) <= 64 * 1024 * 1024 && n - i < 256 {
            break;
        }
        fs::remove_file(old).map_err(err)?;
        used = used.saturating_sub(size);
    }
    let temp = dir.join(format!("new-{}-{}", std::process::id(), now()));
    put(&temp, &bytes)?;
    fs::rename(&temp, file).map_err(err)
}

pub fn fetch(
    root: &Path,
    client: &mut web::Client,
    url: &Url,
    fresh: bool,
) -> Result<Page, String> {
    let dir = folder(&base(root)?, "_http-v1")?;
    let key = hash(url.as_str());
    let _guard = lock(&dir, &key[..2])?;
    let file = dir.join(format!("{key}.json"));
    let mut old = from_cache(&file, url);
    if !fresh
        && let Some(mut row) = old.take_if(|r| {
            now().saturating_sub(r.checked) < r.ttl.min(WEEK) && now().saturating_sub(r.at) < WEEK
        })
    {
        row.hit = true;
        return Ok(row);
    }
    let r = client.get(
        url,
        old.as_ref().map(|p| p.final_url.as_str()),
        old.as_ref().and_then(|p| p.etag.as_deref()),
        old.as_ref().and_then(|p| p.modified.as_deref()),
    )?;
    let row = if r.status == 304 {
        let mut prior = old.ok_or("No saved representation for HTTP 304")?;
        if prior.final_url != r.url.as_str() {
            return Err("Revalidation target changed".into());
        }
        prior.revalidated = true;
        prior.sitemap = r.sitemap;
        prior.checked = now();
        if prior.checked.saturating_sub(prior.at) >= WEEK {
            prior.at = prior.checked;
        }
        prior.ttl = r.ttl.unwrap_or(prior.ttl);
        prior.etag = r.etag.or(prior.etag);
        prior.modified = r.modified.or(prior.modified);
        prior
    } else {
        let digest = hash(&r.text);
        let checked = now();
        let at = old
            .as_ref()
            .filter(|p| {
                p.hash == digest
                    && p.final_url == r.url.as_str()
                    && checked.saturating_sub(p.at) < WEEK
            })
            .map_or(checked, |p| p.at);
        Page {
            url: url.to_string(),
            final_url: r.url.to_string(),
            at,
            checked,
            ttl: r.ttl.unwrap_or(WEEK),
            mime: r.mime,
            hash: digest,
            body: r.text,
            sitemap: r.sitemap,
            etag: r.etag,
            modified: r.modified,
            hit: false,
            revalidated: false,
        }
    };
    if r.cache {
        store_cache(&dir, &file, &row)?
    } else if file.exists() {
        fs::remove_file(file).map_err(err)?
    }
    Ok(row)
}

// Publish a complete topic by rename. Node can add findings later without a rewrite by Rust.
pub fn publish(root: &Path, question: &str, pages: &[(Value, String)]) -> Result<String, String> {
    if pages.is_empty() {
        return Err("Cannot publish an empty topic".into());
    }
    let base = base(root)?;
    let stamp = now();
    let identity = serde_json::to_string(&(
        question,
        pages
            .iter()
            .map(|(m, _)| (&m["url"], &m["hash"], &m["fetchedAt"]))
            .collect::<Vec<_>>(),
    ))
    .map_err(|e| e.to_string())?;
    let key = hash(&identity);
    let id = format!("topic-{}", &key[..10]);
    let _guard = lock(&base, "publish")?;
    let final_path = base.join(&id);
    if let Ok(meta) = final_path.symlink_metadata() {
        if meta.is_dir()
            && let Some(raw) = read(&final_path.join("topic.json"), 4194304)
            && let Ok(t) = serde_json::from_slice::<Value>(&raw)
            && t["nativeKey"] == key
            && t["id"] == id
        {
            for (meta, _) in pages {
                let source = crate::local::read(
                    root,
                    &id,
                    meta["id"].as_str().ok_or("Missing source ID")?,
                    0,
                    1,
                )?;
                for field in ["hash", "url", "finalUrl", "fetchedAt"] {
                    if source["source"][field] != meta[field] {
                        return Err("Stored observation changed".into());
                    }
                }
            }
            return Ok(id);
        }
        return Err("Topic ID collision".into());
    }
    if fs::read_dir(&base)
        .map_err(err)?
        .flatten()
        .filter(|p| p.file_name().to_string_lossy().starts_with("topic-"))
        .take(200)
        .count()
        >= 200
    {
        return Err("Research topic limit reached".into());
    }
    let staging = base.join(format!(".pending-{id}-{}-{stamp}", std::process::id()));
    fs::create_dir(&staging).map_err(err)?;
    let sources = folder(&staging, "sources")?;
    for (meta, text) in pages {
        let sid = meta["id"].as_str().ok_or("Missing source ID")?;
        put(&sources.join(format!("{sid}.md")), text.as_bytes())?;
    }
    let topic = json!({"id":id,"title":question.chars().take(115).collect::<String>(),"question":question,
 "goal":"","nativeKey":key,"budget":{"pages":30,"depth":3},"createdAt":stamp,"updatedAt":stamp,
 "revision":1,"branches":[],"sources":pages.iter().map(|(m,_)|m).collect::<Vec<_>>(),
 "findings":[],"principles":[],"openQuestions":[]});
    put(&staging.join("topic.json"), topic.to_string().as_bytes())?;
    fs::rename(staging, final_path).map_err(err)?;
    Ok(id)
}
