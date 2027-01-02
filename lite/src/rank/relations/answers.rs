//! A question can name the type of an answer that a record gives by value.
//! Require an ordered subject phrase, plus evidence for every omitted word.
use super::{includes, neutral, same, temporal, tokens};

/// A version belongs to the product next to it. An amount elsewhere in the
/// record (or a different product's version) cannot establish the version.
pub(super) fn product_version(q: &[&str], doc: &[&str]) -> bool {
    let product = match q {
        ["which" | "what", "version", "of", name, ..] | ["which" | "what", name, "version", ..] => {
            *name
        }
        _ => return false,
    };
    product.len() >= 2
        && !neutral(product)
        && doc.iter().enumerate().any(|(i, w)| {
            if *w != product {
                return false;
            }
            let mut rest = &doc[i + 1..];
            if let Some(component) = rest.first()
                && q.windows(2).any(|pair| pair == [product, *component])
                && !neutral(component)
                && *component != "version"
            {
                rest = &rest[1..];
            }
            let Some((tag, tail)) = rest.split_first() else {
                return false;
            };
            let number = tag.strip_prefix('v').unwrap_or(tag);
            !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
                && tail.first().is_none_or(|word| {
                    !temporal(word) && (neutral(word) || word.bytes().all(|b| b.is_ascii_digit()))
                })
        })
}

pub(super) fn supported(
    q: &[&str],
    kind: Option<&str>,
    doc: &[&str],
    text: &str,
    hits: u64,
    missing: u64,
) -> bool {
    if !q.iter().any(|s| {
        matches!(
            *s,
            "what"
                | "which"
                | "when"
                | "clock"
                | "span"
                | "place"
                | "date"
                | "percent"
                | "how"
                | "count"
        )
    }) || !q.windows(2).enumerate().any(|(i, pair)| {
        hits >> i & 3 == 3
            && pair.iter().all(|s| s.len() >= 3 && !neutral(s))
            && doc
                .windows(2)
                .any(|d| same(d[0], pair[0]) && same(d[1], pair[1]))
    }) {
        return false;
    }
    let event = || {
        doc.iter()
            .any(|w| matches!(*w, "whenever" | "when" | "if" | "upon" | "after"))
            || doc.windows(3).any(|w| w == ["as", "soon", "as"])
    };
    q.iter().enumerate().all(|(i, term)| {
        if missing & (1 << i) == 0 {
            return true;
        }
        match (*term, kind) {
            ("begin", Some("clock" | "date")) => {
                !doc.iter().any(|w| matches!(*w, "end" | "finish" | "close"))
            }
            ("event" | "trigger" | "triggers", _) => event(),
            ("live" | "meeting" | "meet", Some("place")) => doc
                .iter()
                .any(|s| matches!(*s, "place" | "room" | "floor" | "region" | "storage")),
            ("reserve" | "reserved" | "allocate" | "allocated", Some("span" | "duration")) => {
                includes("duration", doc, text) && !doc.contains(&"delay")
            }
            ("city", Some("place")) => {
                doc.contains(&"place")
                    && tokens(text).skip(1).any(|w| {
                        w.starts_with(char::is_uppercase)
                            && w.chars().skip(1).all(char::is_lowercase)
                    })
            }
            ("run" | "deadline" | "happen" | "happens", Some("date" | "schedule" | "clock")) => {
                includes("schedule", doc, text)
            }
            ("join" | "enter" | "attend" | "participate", Some("count")) => doc
                .iter()
                .any(|w| matches!(*w, "capacity" | "restrict" | "maximum")),
            ("go" | "out" | "send", Some("date" | "schedule" | "clock")) => doc
                .iter()
                .any(|s| matches!(*s, "send" | "ship" | "publish" | "deliver" | "delivered")),
            ("keep", Some("place")) => doc
                .iter()
                .any(|s| matches!(*s, "folder" | "directory" | "storage" | "file")),
            ("see" | "receive", Some("percent")) => doc.contains(&"percent"),
            ("choose" | "use" | "send" | "receive", Some("filetype")) => {
                includes("filetype", doc, text)
            }
            _ => false,
        }
    })
}

/// Last resort for an English sentence. Alternatives compete for *all* the
/// terms in the bounded result pool. The caller also requires two matches
/// which occur in no other candidate, and all normal evidence checks.
pub(super) fn distinctive(
    q: &[&str],
    kind: Option<&str>,
    doc: &[&str],
    hits: u64,
    absent: u64,
) -> bool {
    let has = |i: usize| hits & (1 << i) != 0;
    let missing = |i: usize| absent & (1 << i) != 0;
    let Some(wh) = q.iter().position(|s| {
        matches!(
            *s,
            "which"
                | "what"
                | "where"
                | "when"
                | "place"
                | "person"
                | "how"
                | "date"
                | "clock"
                | "count"
                | "frequency"
                | "span"
        )
    }) else {
        return false;
    };
    if super::english::unsupported_detail(q, doc, true)
        || q.iter().enumerate().any(|(i, w)| {
            missing(i)
                && (super::required(w)
                    || matches!(
                        *w,
                        "owner" | "approval" | "version" | "new" | "legacy" | "failure" | "success"
                    )
                    || i > 0 && matches!(q[i - 1], "the" | "a" | "an" | "my" | "our")
                    || i == wh + 2 && !neutral(q[wh + 1])
                    || q.get(i + 1).is_some_and(|s| !neutral(s)) && !w.ends_with("ed")
                    || i + 1 == q.len() && w.ends_with('s'))
        })
        || absent & (absent >> 1) != 0
    {
        return false;
    }
    // Require two subject words, not just a common person or action.
    let pair = q.windows(2).enumerate().any(|(i, p)| {
        has(i) && has(i + 1) && doc.windows(2).any(|d| same(p[0], d[0]) && same(p[1], d[1]))
    });
    let n = hits.count_ones();
    if !pair && n < 3 {
        return false;
    }
    match kind {
        Some("person") => q.get(wh + 1).is_some_and(|s| !neutral(s) && has(wh + 1)),
        Some("place") => doc.iter().any(|s| {
            matches!(
                *s,
                "place"
                    | "storage"
                    | "room"
                    | "folder"
                    | "directory"
                    | "floor"
                    | "region"
                    | "address"
                    | "inside"
                    | "outside"
            )
        }),
        Some("schedule" | "clock" | "date" | "frequency" | "duration" | "span" | "count") => {
            doc.iter().any(|s| {
                super::numeric(s)
                    || super::weekday(s)
                    || matches!(
                        *s,
                        "saturday"
                            | "sunday"
                            | "noon"
                            | "midnight"
                            | "daily"
                            | "monthly"
                            | "weekly"
                    )
            })
        }
        Some(k) => super::dimension(k) && doc.iter().any(|s| super::numeric(s)),
        None => {
            n >= 3
                && absent.count_ones() <= 2
                && !missing(wh + 1)
                && q.get(wh + 1).is_some_and(|s| has(wh + 1) || neutral(s))
                && pair
        }
    }
}
