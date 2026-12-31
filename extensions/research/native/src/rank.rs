//! Local ranking only. Keep the original source untouched for later citation.
use std::cmp::Reverse;

const WIDTH: usize = 560;
const MAX_KEYS: usize = 18;
const MAX_REQUIRED: usize = 6;
const STOP: &str = "a an the and or by for in on of to it how when where why what which who does do are can from this that with is about ve bir bu şu o ya veya ile için ne nedir neyi nasil neden niçin hangi kim kimdir zaman nerede hakkinda mi mu mü";

// Keep one folded scalar per source scalar so offsets still address the original.
// Turkish dotted capital I lowercases to two scalars without the special case.
fn lower(c: char) -> char {
    match c {
        'İ' | 'ı' => 'i',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}
fn fold(s: &str) -> String {
    s.chars().map(lower).collect()
}

fn keys(query: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let normalized = fold(query);
    for t in normalized.split(|c: char| !c.is_alphanumeric()) {
        if t.is_empty()
            || t.chars().count() > WIDTH
            || STOP.split_whitespace().any(|x| x == t)
            || keys.iter().any(|x| x == t)
        {
            continue;
        }
        keys.push(t.to_owned());
        if keys.len() == MAX_KEYS {
            break;
        }
    }
    keys
}

fn overlap(label: &str, keys: &[String]) -> usize {
    let mut found = 0_u32;
    for t in label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        if let Some(i) = keys.iter().position(|q| q == t) {
            found |= 1 << i;
        }
    }
    found.count_ones() as usize
}

pub fn score(url: &str, label: &str, kind: &str, query: &str, required: &[String]) -> usize {
    let wanted = keys(query);
    let label = fold(label);
    // Use paths rather than host names. A host word in the query should
    // not make every link on that site equally interesting.
    let uri = url::Url::parse(url).ok();
    let path = uri.as_ref().map_or("", url::Url::path);
    let path = fold(
        &url::form_urlencoded::parse(path.as_bytes())
            .map(|(k, _)| k)
            .collect::<Vec<_>>()
            .join(" "),
    );
    let literal = required
        .iter()
        .take(MAX_REQUIRED)
        .filter(|x| !x.trim().is_empty())
        .filter(|r| {
            let term = fold(r.trim());
            label.contains(&term) || path.contains(&term)
        })
        .count();
    6 * literal
        + 3 * overlap(&label, &wanted)
        + overlap(&path, &wanted)
        + usize::from(kind == "alternate-feed")
}

#[derive(Clone, Copy, Default)]
struct Hit {
    first: usize,
    end: usize,
}

// Each match updates only its term's rightmost occurrence. A complete
// 560-character window can start at any scalar, including across chunk edges.
fn best_window(
    raw: &str,
    wanted: &[String],
    must: &[(String, usize, bool)],
) -> Option<(usize, usize, usize)> {
    let folded = fold(raw);
    let mut terms = [Hit::default(); MAX_KEYS];
    let mut required = [Hit::default(); MAX_REQUIRED];
    let mut best = None;
    let mut in_word = false;
    let mut right = 0;
    for (at, (byte, ch)) in folded.char_indices().enumerate() {
        let mut changed = false;
        let tail = &folded[byte..];
        let word = ch.is_alphanumeric() || ch == '_';
        if word && !in_word {
            let token = tail
                .split(|c: char| !c.is_alphanumeric())
                .next()
                .unwrap_or_default();
            if let Some(i) = wanted.iter().position(|q| q == token) {
                let end = at + token.chars().count();
                right = right.max(end);
                terms[i] = Hit { first: at, end };
                changed = true;
            }
        }
        for (i, (term, length, acronym)) in must.iter().enumerate() {
            if tail.starts_with(term)
                && (!acronym
                    || (!in_word
                        && !tail[term.len()..]
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_alphanumeric() || c == '_')))
            {
                let end = at + length;
                right = right.max(end);
                required[i] = Hit { first: at, end };
                changed = true;
            }
        }
        in_word = word;
        if !changed {
            continue;
        }
        let left = right.saturating_sub(WIDTH);
        let valid = |h: &Hit| h.end != 0 && h.first >= left;
        let literals = &required[..must.len()];
        if !literals.iter().all(valid) {
            continue;
        }
        let mut count = 0;
        let mut first = literals.iter().map(|hit| hit.first).min().unwrap_or(at);
        for hit in terms[..wanted.len()].iter().filter(|h| valid(h)) {
            first = first.min(hit.first);
            count += 1;
        }
        if must.is_empty() && count < wanted.len().min(2) {
            continue;
        }
        let rank = (count, Reverse(right - first), Reverse(first));
        if best.is_none_or(|old| rank > old) {
            best = Some(rank);
        }
    }
    best.map(|(count, Reverse(span), Reverse(first))| (count, span, first))
}

pub fn passage(text: &str, query: &str, required: &[String]) -> Option<String> {
    if required.len() > MAX_REQUIRED {
        return None;
    }
    let wanted = keys(query);
    let mut must = Vec::new();
    let identifiers = query
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|s| required.is_empty() && s.contains('_') && s.chars().any(char::is_alphanumeric));
    for s in required.iter().map(String::as_str).chain(identifiers) {
        if must
            .iter()
            .any(|(t, _, _): &(String, usize, bool)| t == &fold(s.trim()))
        {
            continue;
        }
        if must.len() == MAX_REQUIRED {
            return None;
        }
        let term = fold(s.trim());
        let len = term.chars().count();
        if len == 0 || len > WIDTH {
            return None;
        }
        // A short acronym like MIT should not match "commit" or "submitted".
        let acronym = s.contains('_')
            || (2..=6).contains(&len) && s.trim().bytes().all(|b| b.is_ascii_uppercase());
        must.push((term, len, acronym));
    }
    if must.is_empty() && wanted.is_empty() {
        return None;
    }
    let mut winner = None;
    let mut rank = None;
    let mut heading_match = false;
    let mut begin = 0;
    let mut offset = 0;
    // Blank lines (including CRLF), and explicit paragraph separators,
    // separate evidence. Keep ordinary hard wraps and code indentation.
    for line in text
        .split_inclusive(['\n', '\u{2029}'])
        .chain(std::iter::once(""))
    {
        offset += line.len();
        if !line.trim().is_empty() && !line.ends_with('\u{2029}') {
            continue;
        }
        let raw = text[begin..offset].trim();
        begin = offset;
        if raw.is_empty() {
            continue;
        }
        if let Some((count, span, start)) = best_window(raw, &wanted, &must) {
            // A bare heading like "License" is a fallback when prose ties on coverage.
            let has_context = raw
                .chars()
                .take(start)
                .chain(raw.chars().skip(start + span))
                .filter(|c| c.is_alphanumeric())
                .nth(2)
                .is_some();
            // Use a short preceding heading only as a tie-breaker. Never splice
            // it into the quote or use it to satisfy a required term.
            let quality = (count, has_context, heading_match, Reverse(span));
            if rank.is_none_or(|old| quality > old) {
                rank = Some(quality);
                winner = Some((raw, start, span));
            }
        }
        heading_match = raw.len() <= 96
            && raw.split_whitespace().take(7).count() <= 6
            && overlap(&fold(raw), &wanted) > 0;
    }
    let (raw, start, span) = winner?;
    let left = start
        .saturating_sub((WIDTH - span) / 2)
        .min(raw.chars().count().saturating_sub(WIDTH));
    let from = raw.char_indices().nth(left)?.0;
    let to = raw[from..]
        .char_indices()
        .nth(WIDTH)
        .map_or(raw.len(), |(i, _)| from + i);
    Some(raw[from..to].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_joins_distinct_paragraphs() {
        for gap in ["\n\n", "\r\n   \r\n", "\u{2029}"] {
            let text = format!("Fiyat 12 USD{gap}İndirim uygulanır");
            assert_eq!(passage(&text, "fiyat indirim", &[]), None);
            assert_eq!(
                passage(&text, "", &["fiyat".into(), "indirim".into()]),
                None
            );
        }
        let wrap = "İndirim\n    Fiyat 12 USD";
        assert_eq!(passage(wrap, "fiyat indirim", &[]).as_deref(), Some(wrap));
    }

    #[test]
    fn exact_literal_and_unicode_windows() {
        let required = ["sqlite3.connect(".into(), "İŞLEM".into()];
        let text = format!(
            "{}sqlite3.connect({}işlem{}",
            "🦊".repeat(784),
            "ğ".repeat(524),
            "𐐀".repeat(800)
        );
        let quote = passage(&text, "sqlite connection", &required).unwrap();
        assert!(
            text.contains(&quote) && quote.contains("sqlite3.connect(") && quote.contains("işlem")
        );
        assert!(quote.chars().count() <= WIDTH);
        assert!(passage("sqlite3-connect and işlem", "sqlite işlem", &required).is_none());
        assert!(passage(&text.replace("ğ", "ğğ"), "sqlite işlem", &required).is_none());
    }

    #[test]
    fn prefer_more_query_terms_and_ignore_unrelated_matches() {
        let src = "Light and chlorophyll.\n\nPhotosynthesis uses light absorbed by chlorophyll.";
        assert_eq!(
            passage(
                src,
                "How does photosynthesis use light and chlorophyll?",
                &[]
            )
            .unwrap(),
            "Photosynthesis uses light absorbed by chlorophyll."
        );
        assert_eq!(passage("Marketplace", "market", &[]), None);
        assert_eq!(passage("Everything", "the how and", &[]), None);
        assert!(passage("Fotosentez", "Fotosentez nasıl?", &[]).is_some());
        assert_eq!(
            passage("Türkiye'de IŞIK ve Klorofil", "ışık ve klorofil", &[]).as_deref(),
            Some("Türkiye'de IŞIK ve Klorofil")
        );
    }

    #[test]
    fn label_and_path_ranking() {
        let base = "https://example.org";
        assert_eq!(
            score(base, "Feeds", "alternate-feed", "photosynthesis", &[]),
            1
        );
        assert_eq!(score(base, "Other", "link", "example", &[]), 0);
        assert!(
            score(
                "https://example.org/%C4%B0%C5%9Flem",
                "",
                "link",
                "işlem",
                &[]
            ) > 0
        );
        assert!(
            score(base, "FTS5 full text", "link", "fts5 full text", &[])
                > score(base, "FTS5", "link", "fts5 full text", &[])
        );
        assert!(
            score(
                base,
                "API sqlite3.connect(",
                "link",
                "",
                &["sqlite3.connect(".into()]
            ) > 0
        );
    }

    #[test]
    fn scope_and_acronyms() {
        let must = ["MIT".into()];
        assert!(passage("Last commit submitted", "license", &must).is_none());
        let src = "License\n\nLicensed under MIT (LICENSE or license page)\n\nContribution\n\nContributions use the MIT license.";
        assert!(
            passage(src, "dom_query license", &must)
                .unwrap()
                .starts_with("Licensed under")
        );
    }
    #[test]
    fn prefer_evidence_over_repeated_license_headings() {
        let src = "License\n\nLICENSE\n\nLicensed under MIT (LICENSE or http://opensource.org/licenses/MIT)\n\nLicense";
        let q = passage(src, "niklak/dom_query", &["license".into()]).unwrap();
        assert!(q.contains("under MIT"));
        assert_eq!(
            passage("License", "license", &[]).as_deref(),
            Some("License")
        );
    }
}

#[test]
fn code_identifiers_are_indivisible() {
    for text in [
        "allow redirects",
        "disallow_redirects",
        "allow_redirects_extra",
    ] {
        assert!(passage(text, "allow_redirects", &[]).is_none());
    }
    assert!(
        passage(
            "allow redirects\n\nset allow_redirects=False",
            "allow_redirects",
            &[]
        )
        .unwrap()
        .contains("=False")
    );
}
