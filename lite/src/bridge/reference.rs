//! Source routing for implementation tickets. A topical match is never an
//! answer. Only the subsequent scoped search can return the linked paragraph.
use super::{Reference, Source, budgeted};
use crate::rank::{self, Query, relations};
use serde_json::json;

fn terms(text: &str) -> impl Iterator<Item = &str> {
    let words = rank::words();
    text.split(|c: char| !c.is_alphanumeric())
        .filter(move |word| {
            (3..=48).contains(&word.len())
                && word.chars().all(char::is_alphabetic)
                && relations::topic_word(word)
                && !matches!(
                    *word,
                    "all"
                        | "both"
                        | "either"
                        | "other"
                        | "another"
                        | "while"
                        | "also"
                        | "every"
                        | "regression"
                        | "automated"
                        | "preserve"
                        | "correct"
                        | "adjust"
                        | "make"
                        | "right"
                        | "proper"
                        | "expected"
                        | "gereken"
                        | "dogru"
                        | "gore"
                        | "someone"
                        | "uygun"
                        | "hale"
                        | "getir"
                )
                && !words.task.iter().any(|verb| verb.trim() == *word)
        })
}

fn contains(words: &[&str], term: &str) -> bool {
    words.iter().any(|w| relations::same(term, w))
}

// A named qualifier immediately before a subject can distinguish two products.
// An exact product identifier containing digits must not lose its variant.
fn qualified(input: &str, first: &str, text: &str) -> bool {
    let mut previous = None;
    for word in input.split_whitespace() {
        let key = rank::fold(word.trim_matches(|c: char| !c.is_alphanumeric()));
        if key == first
            && let Some(name) = previous.as_deref()
            && terms(name).next().is_some()
            && !terms(text).any(|w| relations::same(name, w))
        {
            return false;
        }
        if key.starts_with(char::is_alphabetic)
            && (key.contains(char::is_numeric) || key.contains('-'))
            && !text
                .split_whitespace()
                .any(|w| w.trim_matches(|c: char| !c.is_alphanumeric()) == key)
        {
            return false;
        }
        previous = word.starts_with(char::is_uppercase).then_some(key);
    }
    true
}

/// A follow-up question can change what the surrounding description asks
/// about. Require independent support for its subject in the offered line.
pub(super) fn supports_question(folded: &str, text: &str) -> bool {
    if (folded.contains("how long")
        || folded.contains("kac saniye")
        || folded.contains("kac dakika"))
        && !relations::span_witness(text, !folded.contains("how long"))
    {
        return false;
    }
    let question = rank::question_body(folded);
    if question.starts_with("why ")
        && !relations::Question::new(question).explains(text.rsplit(" · ").next().unwrap_or(text))
    {
        return false;
    }
    let Some((question, _)) = folded.split_once('?') else {
        // A shared heading and a single incidental word are insufficient
        // evidence for a detailed ticket.
        if let Some((_, body)) = text.rsplit_once(" · ") {
            let topic = Topic::new(folded);
            let needed = usize::from(topic.words.len() >= 5) + usize::from(topic.words.len() >= 6);
            if (topic.matches(body).count_ones() as usize) < needed {
                return false;
            }
        }
        return true;
    };
    let Some((_, tail)) = question.rsplit_once(['.', '!', '\n', ',']) else {
        return true;
    };
    let requested: Vec<_> = terms(tail).collect();
    if requested.len() < 2 {
        return true;
    }
    let body = text.rsplit(" · ").next().unwrap_or(text);
    let words: Vec<_> = terms(body).collect();
    if let Some((_, condition)) = tail.split_once(" that ")
        && terms(condition).any(|w| w.ends_with("ed") && !contains(&words, w))
    {
        return false;
    }
    let required = 1 + usize::from(requested.len() >= 4) + usize::from(requested.len() >= 6);
    let matched = requested
        .iter()
        .filter(|w| contains(&words, w))
        .take(required)
        .count();
    matched >= required
}

// The morphology matcher requires a shared three-byte prefix. Rule out
// unrelated paragraphs before allocating token lists or testing endings.
struct Topic<'a> {
    words: Vec<&'a str>,
    prefixes: [u64; 256],
}

fn bucket(b: &[u8]) -> usize {
    (b[0] as usize * 31 + b[1] as usize * 7 + b[2] as usize) & 255
}

impl<'a> Topic<'a> {
    fn new(folded: &'a str) -> Self {
        let mut words = vec![];
        let mut prefixes = [0; 256];
        for w in terms(folded).take(48) {
            if !contains(&words, w) {
                prefixes[bucket(w.as_bytes())] |= 1u64 << words.len();
                words.push(w);
            }
        }
        Self { words, prefixes }
    }

    // Only test words with compatible prefixes. Each query concept gets
    // one vote even when a paragraph repeats the same word many times.
    fn matches(&self, text: &str) -> u64 {
        let mut found = 0u64;
        for w in text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| (3..=48).contains(&w.len()))
        {
            let mut possible = self.prefixes[bucket(w.as_bytes())] & !found;
            while possible != 0 {
                let i = possible.trailing_zeros() as usize;
                possible &= possible - 1;
                if relations::same(w, self.words[i]) {
                    found |= 1 << i;
                    break;
                }
            }
        }
        found
    }
    fn selected(&self, mask: u64) -> impl Iterator<Item = &'a str> + '_ {
        self.words
            .iter()
            .enumerate()
            .filter(move |(i, _)| (1 << i) & mask != 0)
            .map(|(_, w)| *w)
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Score {
    body: usize,
    detail: usize,
    title: usize,
    declared: bool,
}

/// Rank body evidence separately from the section title. A repeated title
/// must not make every line under it look like the answer to a specific task.
fn support<'a>(topic: &Topic<'a>, text: &str, declared: bool) -> Option<(Score, Vec<&'a str>)> {
    let (path, body) = text.rsplit_once(" · ").unwrap_or(("", text));
    let head = path.rsplit(" · ").next().unwrap_or("");
    let title = topic.matches(head);
    let hits = topic.matches(body);
    let detail = hits & !title;
    let n = hits.count_ones() as usize;
    let extra = detail.count_ones() as usize;
    let h = title.count_ones() as usize;
    if h + extra < 2 {
        return None;
    }
    let named = (2..=6).contains(&h) && terms(head).take(7).count() == h;
    let direct = named && (h >= 3 || topic.words.len() <= 2 * h);
    let qualified = named && extra >= 2;
    // Without a named section, incidental matches accumulate quickly in
    // long paragraphs. Require independent detail and coverage of the ticket,
    // or an exact opening that repeats its subject in the same order.
    let body_match = extra >= 3 && (h >= 2 || (n >= 5 && 3 * (h + extra) >= topic.words.len()));
    let subject = h == 0 && n >= 3 && topic.words.iter().take(3).copied().eq(terms(body).take(3));
    let mut opening = None;
    if !(direct || qualified || body_match || subject) {
        if extra < 2 {
            return None;
        }
        let mut words = terms(body);
        let first = words.next()?;
        opening = topic.selected(detail).find(|w| relations::same(w, first));
        if opening.is_none() || !words.take(8).any(|w| w == first) {
            return None;
        }
    }
    let shared = opening
        .into_iter()
        .chain(topic.selected(title))
        .chain(topic.selected(detail).filter(|w| Some(*w) != opening))
        .take(4)
        .collect();
    Some((
        Score {
            body: n,
            detail: extra,
            title: h,
            declared,
        },
        shared,
    ))
}

pub(super) fn locate(
    input: &str,
    folded: &str,
    source: &Source<'_>,
    answered: bool,
    direct: Option<&str>,
) -> Option<Reference> {
    let topic = Topic::new(folded);
    if topic.words.len() < 2 {
        return None;
    }
    // A short, related line can win the excerpt search even though a
    // longer rule names more of the task. Require a clear advantage.
    let min_hits = if let Some(line) = direct {
        if topic.words.len() < 6 {
            return None;
        }
        let folded = rank::fold(line);
        let body = folded.rsplit(" · ").next()?;
        (topic.matches(body).count_ones() as usize + 2).max(4)
    } else {
        0
    };
    let mut best = None;
    let mut tied = false;
    for (i, row) in source.rows.iter().enumerate() {
        let text = &row.folded;
        let Some((score, shared)) = support(&topic, text, row.declared) else {
            continue;
        };
        // A rejected short answer needs independent support in the body.
        if score.body < min_hits
            || (!answered && i < source.automatic && (score.body < 3 || score.detail < 2))
        {
            continue;
        }

        if let Some((current, _, _)) = &best
            && score <= *current
        {
            tied |= score == *current;
            continue;
        }
        best = Some((score, row, shared.join(" ")));
        tied = false;
    }
    if tied {
        return None;
    }
    let (_, row, topic_query) = best?;
    let text = &row.folded;
    let first = topic_query.split_whitespace().next()?;
    let adding = ["add ", "build ", "include ", "create ", "schedule "]
        .iter()
        .any(|s| folded.trim_start_matches("please ").starts_with(s));
    let mut previous = None;
    for w in folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if w.starts_with("ekle")
            && let Some(word) = previous
            && terms(word).next().is_some()
            && !terms(text).any(|t| relations::same(t, word))
        {
            return None;
        }
        previous = Some(w);
    }
    // Do not promote an unrelated runner-up when the best row is private.
    if row.sensitive()
        || !relations::names_match(input, &row.text)
        || !qualified(input, first, text)
        || !supports_question(folded, text)
        || (adding && !terms(text).any(|w| relations::same(w, topic.words[0])))
    {
        return None;
    }
    let topic = topic_query;
    let query = Query::new(&topic);
    if query.is_empty() {
        return None;
    }
    budgeted(&query, &topic, &source.rows, &mut false)
        .any(|hit| std::ptr::eq(hit, row))
        .then(|| Reference {
            pointer: json!({"file":row.file,"line":row.line,"topic":topic,"verify":true}),
            revision: crate::graph::key(&row.text),
        })
}
