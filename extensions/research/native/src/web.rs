// Only contacted by explicit public requests. Never forwards project context or cookies.
use std::{
    collections::HashMap,
    net::{IpAddr, ToSocketAddrs},
    thread,
    time::{Duration, Instant},
};
use texting_robots::Robot;
use ureq::{
    Agent,
    config::Config,
    tls::{RootCerts, TlsConfig, TlsProvider},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};
use url::Url;

pub fn clean(raw: &str) -> Result<Url, String> {
    let mut u = Url::parse(raw).map_err(|_| "Invalid public URL")?;
    if raw.len() > 2048
        || u.scheme() != "https"
        || u.port().is_some()
        || u.password().is_some()
        || !u.username().is_empty()
    {
        return Err("Only public HTTPS URLs on the standard port".into());
    }
    let Some(url::Host::Domain(host)) = u.host() else {
        return Err("A public DNS name is required".into());
    };
    let host = host.trim_end_matches('.');
    if !host.contains('.')
        || [".local", ".localhost", ".internal", ".home.arpa"]
            .iter()
            .any(|e| host.ends_with(e))
    {
        return Err("Public DNS names only".into());
    }
    if u.query_pairs().any(|(k, _)| {
        matches!(
            k.to_ascii_lowercase().as_str(),
            "key" | "access_token" | "token" | "password" | "api_key" | "apikey" | "signature"
        )
    }) {
        return Err("Do not supply private links".into());
    }
    u.set_fragment(None);
    Ok(u)
}
fn public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(a) => {
            !a.is_private()
                && !a.is_loopback()
                && !a.is_link_local()
                && !a.is_documentation()
                && !matches!(
                    a.octets(),
                    [0, ..]
                        | [224..=255, ..]
                        | [100, 64..=127, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                        | [198, 18..=19, ..]
                )
        }
        IpAddr::V6(a) => {
            matches!(a.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    a.segments(),
                    [0x2001, 0..=0x1ff, ..]
                        | [0x2001, 0xdb8, ..]
                        | [0x2002, ..]
                        | [0x3fff, 0..=0xfff, ..]
                )
        }
    }
}
#[derive(Debug, Default)]
struct PublicResolver(DefaultResolver);
impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let ips = self.0.resolve(uri, config, timeout)?;
        // The operator's configured proxy may be local. URL targets are checked separately.
        if !config.proxy().is_some_and(|p| uri.host() == Some(p.host()))
            && ips.iter().any(|a| !public(a.ip()))
        {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(ips)
    }
}
fn validate(u: &Url) -> Result<(), String> {
    let host = u.host_str().ok_or("No host")?.to_string();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || {
        let ok = (host.as_str(), 443).to_socket_addrs().is_ok_and(|mut ips| {
            ips.next().is_some_and(|a| public(a.ip())) && ips.all(|a| public(a.ip()))
        });
        let _ = tx.send(ok);
    });
    match rx.recv_timeout(Duration::from_secs(12)) {
        Ok(true) => Ok(()),
        _ => Err("Public DNS resolution failed".into()),
    }
}
struct Rule {
    at: Instant,
    robot: Option<Robot>,
    next: Instant,
}
pub struct Client {
    agent: Agent,
    rules: HashMap<String, Rule>,
    cooldown: HashMap<String, Instant>,
    pub calls: usize,
}
pub struct Response {
    pub url: Url,
    pub status: u16,
    pub mime: String,
    pub text: String,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub cache: bool,
    pub sitemap: Option<String>,
    pub ttl: Option<u64>,
}
const NAME: &str = "PlutosResearch";
impl Client {
    pub fn new() -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Config::builder()
            .tls_config(tls)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent("PlutosResearch/0.4.1 (local research assistant)")
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(6)))
            .build();
        Self {
            agent: Agent::with_parts(
                config,
                DefaultConnector::default(),
                PublicResolver::default(),
            ),
            rules: HashMap::new(),
            cooldown: HashMap::new(),
            calls: 0,
        }
    }
    fn request(
        &mut self,
        url: &Url,
        etag: Option<&str>,
        modified: Option<&str>,
    ) -> Result<ureq::http::Response<ureq::Body>, String> {
        let host = url.host_str().unwrap();
        if self.cooldown.get(host).is_some_and(|t| *t > Instant::now()) {
            return Err("Provider cooling down".into());
        }
        let mut req=self.agent.get(url.as_str()).header("Accept","text/html, application/json, application/rss+xml, application/atom+xml, text/plain, */*;q=0.1");
        if let Some(tag) = etag {
            req = req.header("If-None-Match", tag);
        }
        if let Some(time) = modified {
            req = req.header("If-Modified-Since", time);
        }
        self.calls += 1;
        let r = req
            .call()
            .map_err(|e| format!("HTTP request failed: {e}"))?;
        if r.status().as_u16() == 429 {
            let secs = header(&r, "retry-after")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(60)
                .clamp(5, 86400);
            self.cooldown
                .insert(host.to_string(), Instant::now() + Duration::from_secs(secs));
            return Err("HTTP 429, provider cooling down".into());
        }
        Ok(r)
    }
    fn permit(&mut self, url: &Url) -> Result<(), String> {
        validate(url)?;
        let host = url.host_str().unwrap();
        if !self
            .rules
            .get(host)
            .is_some_and(|r| r.at.elapsed() < Duration::from_secs(300))
        {
            let mut location = url.join("/robots.txt").unwrap();
            let mut hops = 0;
            let mut visited = std::collections::HashSet::new();
            let robot = loop {
                if !visited.insert(location.clone()) {
                    return Err("Robots redirect loop".into());
                }
                let mut r = self.request(&location, None, None)?;
                match r.status().as_u16() {
                    404 | 410 => break None,
                    301 | 302 | 303 | 307 | 308 if hops < 5 => {
                        location = policy_location(
                            &location,
                            &header(&r, "location").ok_or("Missing robots location")?,
                        )?;
                        hops += 1;
                    }
                    200 => {
                        let mime = header(&r, "content-type")
                            .unwrap_or_default()
                            .split(';')
                            .next()
                            .unwrap_or_default()
                            .trim()
                            .to_ascii_lowercase();
                        let data = r
                            .body_mut()
                            .with_config()
                            .limit(524288)
                            .read_to_vec()
                            .map_err(|_| "Cannot read robots.txt")?;
                        break parse_policy(&data, &mime, hops > 0 && location.path() == "/")?;
                    }
                    code => return Err(format!("Robots policy unavailable ({code})")),
                }
            };
            if self.rules.len() >= 64 {
                self.rules.retain(|_, v| {
                    v.next > Instant::now() || v.at.elapsed() < Duration::from_secs(300)
                });
            }
            if self.rules.len() >= 128 {
                return Err("Host limit reached".into());
            }
            let next = self
                .rules
                .get(host)
                .map(|r| r.next)
                .unwrap_or_else(Instant::now);
            self.rules.insert(
                host.into(),
                Rule {
                    robot,
                    at: Instant::now(),
                    next,
                },
            );
        }
        let entry = self.rules.get_mut(host).unwrap();
        if entry
            .robot
            .as_ref()
            .is_some_and(|r| !r.allowed(url.as_str()))
        {
            return Err("Disallowed by robots.txt".into());
        }
        let wait = entry.next.saturating_duration_since(Instant::now());
        if wait > Duration::from_secs(4) {
            return Err("Crawl delay active".into());
        }
        thread::sleep(wait);
        let delay = entry
            .robot
            .as_ref()
            .and_then(|r| r.delay)
            .unwrap_or(2.)
            .clamp(2., 86400.);
        entry.next = Instant::now()
            + Duration::from_secs_f32(if delay.is_finite() { delay } else { 86400. });
        Ok(())
    }
    pub fn get(
        &mut self,
        original: &Url,
        previous: Option<&str>,
        etag: Option<&str>,
        modified: Option<&str>,
    ) -> Result<Response, String> {
        let mut url = original.clone();
        for _ in 0..=4 {
            self.permit(&url)?;
            let mut r = if previous == Some(url.as_str()) {
                self.request(&url, etag, modified)?
            } else {
                self.request(&url, None, None)?
            };
            let status = r.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let dest = url
                    .join(&header(&r, "location").ok_or("Missing Location")?)
                    .map_err(|_| "Invalid redirect")?;
                if dest.origin() != original.origin()
                    || (original.path() != "/" && dest.path() == "/")
                {
                    return Err("Unrelated redirect".into());
                }
                url = clean(dest.as_str())?;
                continue;
            }
            if !matches!(status, 200 | 304) {
                return Err(format!("HTTP {status}"));
            }
            let mime = header(&r, "content-type")
                .unwrap_or_default()
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let control = r
                .headers()
                .get_all("cache-control")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .collect::<Vec<_>>()
                .join(",");
            let age = header(&r, "age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let (cache, mut ttl) = policy(&control, age);
            if ttl.is_none() && header(&r, "expires").is_some() {
                ttl = Some(0);
            }
            if status == 200
                && !matches!(
                    mime.as_str(),
                    "text/html"
                        | "text/plain"
                        | "text/markdown"
                        | "text/xml"
                        | "application/xml"
                        | "application/xhtml+xml"
                        | "application/json"
                        | "application/rss+xml"
                        | "application/atom+xml"
                        | "application/feed+json"
                        | "application/ld+json"
                )
            {
                return Err(format!("Unsupported content type {mime}"));
            }
            let text = if status == 304 {
                String::new()
            } else {
                let data = r
                    .body_mut()
                    .with_config()
                    .limit(4 * 1024 * 1024)
                    .read_to_vec()
                    .map_err(|_| "Unreadable or oversized page")?;
                String::from_utf8(data).map_err(|_| "Unsupported character encoding")?
            };
            let sitemap = self
                .rules
                .get(url.host_str().unwrap())
                .and_then(|rule| rule.robot.as_ref())
                .and_then(|r| {
                    r.sitemaps.iter().filter_map(|s| clean(s).ok()).find(|u| {
                        u.origin() == url.origin()
                            && u.query().is_none()
                            && u.path().ends_with(".xml")
                    })
                })
                .map(|u| u.to_string());
            return Ok(Response {
                sitemap,
                url,
                status,
                mime,
                text,
                cache,
                ttl,
                etag: header(&r, "etag"),
                modified: header(&r, "last-modified"),
            });
        }
        Err("Redirect limit reached".into())
    }
}
fn header(r: &ureq::http::Response<ureq::Body>, key: &str) -> Option<String> {
    r.headers()
        .get(key)?
        .to_str()
        .ok()
        .filter(|s| s.len() < 2048)
        .map(String::from)
}

fn policy(control: &str, age: u64) -> (bool, Option<u64>) {
    let mut ttl = None;
    for raw in control.split(',') {
        let (name, val) = raw.trim().split_once('=').unwrap_or((raw.trim(), ""));
        match name.trim().to_ascii_lowercase().as_str() {
            "no-store" | "private" => return (false, Some(0)),
            "no-cache" => ttl = Some(0),
            "max-age" => {
                let seconds = val.trim().trim_matches('"').parse::<u64>().unwrap_or(0);
                let ms = seconds.saturating_sub(age).saturating_mul(1000);
                ttl = Some(ms.min(ttl.unwrap_or(u64::MAX)));
            }
            _ => {}
        }
    }
    (true, ttl)
}
#[test]
fn freshness() {
    assert_eq!(policy("public, Max-Age=60", 8), (true, Some(52000)));
    assert_eq!(policy("max-age=0", 0), (true, Some(0)));
    assert_eq!(policy("no-cache, max-age=3600", 0), (true, Some(0)));
    assert_eq!(policy("no-store", 0), (false, Some(0)));
    assert_eq!(policy("private, max-age=60", 0), (false, Some(0)));
    assert_eq!(policy("", 0), (true, None));
}
fn policy_location(current: &Url, raw: &str) -> Result<Url, String> {
    let next = clean(
        current
            .join(raw)
            .map_err(|_| "Invalid robots redirect")?
            .as_str(),
    )?;
    if next.origin() != current.origin() || next.query().is_some() || next == *current {
        return Err("Unsupported robots redirect".into());
    }
    Ok(next)
}

// A generic redirect to the site's public home can be its missing-file
// response. Accept only a recognizable, unrestricted page with no directives.
// Never use homepage content as a source or as a robots rule.
fn parse_policy(data: &[u8], mime: &str, redirected_home: bool) -> Result<Option<Robot>, String> {
    let raw = std::str::from_utf8(data)
        .map_err(|_| "Invalid robots encoding")?
        .trim_start_matches('\u{feff}')
        .trim_start();
    if raw.starts_with('<') || mime == "text/html" {
        let html = raw.to_ascii_lowercase();
        if redirected_home
            && mime == "text/html"
            && html.contains("<html")
            && html.contains("<body")
            && html.contains("<title>")
            && html.contains("<a ")
            && ![
                "robots",
                "user-agent",
                "disallow",
                "allow:",
                "crawl-delay",
                "sitemap:",
                "captcha",
                "access denied",
                "just a moment",
                "challenge",
                "password",
                "<title>login",
                "<title>sign in",
                "http-equiv=\"refresh",
            ]
            .iter()
            .any(|s| html.contains(s))
        {
            return Ok(None);
        }
        return Err("Invalid robots response".into());
    }
    if raw.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        Robot::new(NAME, raw.as_bytes()).map_err(|_| "Invalid robots.txt")?,
    ))
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    #[test]
    fn redirects_remain_public_and_on_origin() {
        let u = Url::parse("https://sample.example/robots.txt").unwrap();
        assert_eq!(policy_location(&u, "/").unwrap().path(), "/");
        for dest in [
            "//other.example/",
            "/?token=private",
            "http://sample.example/",
            "/robots.txt",
            "/robots.txt#x",
        ] {
            assert!(policy_location(&u, dest).is_err());
        }
    }
    #[test]
    fn only_a_redirected_plain_public_home_is_a_missing_policy() {
        let home = "<html><title>Widgets</title><body><a href='/help'>Help</a>";
        assert!(
            parse_policy(home.as_bytes(), "text/html", true)
                .unwrap()
                .is_none()
        );
        assert!(parse_policy(home.as_bytes(), "text/html", false).is_err());
        for marker in [
            "captcha",
            "User-agent: *",
            "Disallow: /",
            "password",
            "robots",
            "Access Denied",
        ] {
            assert!(parse_policy(format!("{home}{marker}").as_bytes(), "text/html", true).is_err());
        }
        let r = parse_policy(
            b"User-agent: *\nDisallow: /restricted\n",
            "text/plain",
            true,
        )
        .unwrap()
        .unwrap();
        assert!(!r.allowed("https://sample.example/restricted"));
    }
}
