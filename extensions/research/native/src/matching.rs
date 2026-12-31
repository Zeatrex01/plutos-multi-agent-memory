//! Local language matching, independent of I/O.
const MAX_PASSAGE: usize = 768;
fn tokens(s: &str) -> impl Iterator<Item = (usize, &str)> {
    let separator = |c: char| !c.is_alphanumeric() && !matches!(c, '_' | '#' | '+' | '\u{307}');
    let mut at = 0;
    s.split_inclusive(separator).filter_map(move |part| {
        let start = at;
        at += part.len();
        let token = part.trim_end_matches(separator);
        (!token.is_empty()).then_some((start, token))
    })
}

fn fold(word: &str, out: &mut String) {
    out.clear();
    if word.is_ascii() {
        out.push_str(word);
        out.make_ascii_lowercase();
        return;
    }
    for c in word.chars().flat_map(char::to_lowercase) {
        out.push(match c {
            'ı' => 'i',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ü' => 'u',
            '\u{307}' => continue,
            _ => c,
        });
    }
}

pub(crate) fn query_terms(query: &str) -> Result<Vec<String>, String> {
    if query.len() > 1024 {
        return Err("Research query exceeds 1024 bytes".into());
    }
    let mut terms = Vec::new();
    let mut term = String::new();
    for (_, raw) in tokens(query) {
        fold(raw, &mut term);
        if matches!(
            term.as_str(),
            "" | "what"
                | "when"
                | "where"
                | "who"
                | "does"
                | "do"
                | "did"
                | "was"
                | "were"
                | "many"
                | "much"
                | "from"
                | "hangi"
                | "kac"
                | "nerede"
                | "kim"
                | "how"
                | "is"
                | "are"
                | "can"
                | "the"
                | "a"
                | "an"
                | "which"
                | "and"
                | "of"
                | "for"
                | "in"
                | "to"
                | "bir"
                | "ve"
                | "ile"
                | "icin"
                | "ne"
                | "nedir"
                | "kadar"
                | "nasil"
                | "mi"
        ) {
            continue;
        }
        if !terms.contains(&term) {
            terms.push(term.clone());
        }
    }
    if terms.is_empty() || terms.len() > 16 {
        return Err("Supply 1 to 16 meaningful research terms".into());
    }
    Ok(terms)
}

// Expand only at nominal boundaries in multi-term searches. Keep identifiers,
// single-word searches and numeric terms exact. Never rewrite source text.
fn nominal_pair(a: &str, b: &str, tr: bool) -> bool {
    if a.as_bytes().first() != b.as_bytes().first() || a.len().abs_diff(b.len()) > 8 {
        return false;
    }
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    if short.len() < 2 || !short.is_ascii() || !long.bytes().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    if !tr {
        return short.len() >= 4
            && match long.strip_prefix(short) {
                Some("s") => !short.ends_with('s'),
                Some("es") => ["sh", "ch", "ss", "x", "z"]
                    .iter()
                    .any(|s| short.ends_with(s)),
                _ => false,
            };
    }
    let suffix = if let Some(s) = long.strip_prefix(short) {
        s
    } else {
        let Some(stem) = long.strip_prefix(&short[..short.len() - 1]) else {
            return false;
        };
        let Some(pair) = short.bytes().last().zip(stem.bytes().next()) else {
            return false;
        };
        if !matches!(
            pair,
            (b'p', b'b') | (b'c', b'c') | (b't', b'd') | (b'k', b'g')
        ) {
            return false;
        }
        &stem[1..]
    };
    match suffix {
        "i" | "u" => short.len() >= 3 || short.ends_with('c'),
        "a" | "e" | "yi" | "yu" | "ya" | "ye" | "si" | "su" | "in" | "un" | "nin" | "nun"
        | "lar" | "ler" | "lari" | "leri" | "da" | "de" | "ta" | "te" | "dan" | "den" | "tan"
        | "ten" | "na" | "ne" | "nda" | "nde" | "ndan" | "nden" | "ni" | "nu" | "larin"
        | "lerin" | "lardan" | "lerden" | "larinda" | "lerinde" | "sina" | "sine" | "suna"
        | "sunu" | "sinda" | "sinde" | "sindan" | "sinden" => short.len() >= 3,
        _ => false,
    }
}

// Reject a reversal around an apparent English predicate. The other
// keywords remain unordered. This is a precision guard, not a parser.
fn coherent(
    terms: &[String],
    positions: &[usize],
    sentences: &[usize],
    tr: bool,
    window: &str,
) -> bool {
    let n = terms.len();
    let low = *sentences.iter().min().unwrap();
    let high = *sentences.iter().max().unwrap();
    if low != high {
        // Allow adjacent supporting sentences only when both contain a
        // multi-word anchor. A stray noun in the next sentence is insufficient.
        let hits = sentences.iter().filter(|&&s| s == low).count();
        if high - low > 1 || hits < 2 || n - hits < 2 {
            return false;
        }
    }
    // A query spanning neighboring statements must retain the local
    // grouping of nouns. Conflicting quantities often signal separate facts.
    if low != high && sentences.windows(2).filter(|p| p[0] != p[1]).count() > 1 {
        return false;
    }
    if n >= 3
        && terms.iter().any(|q| q.bytes().all(|x| x.is_ascii_digit()))
        && tokens(window)
            .any(|(_, w)| w.bytes().all(|x| x.is_ascii_digit()) && !terms.iter().any(|q| q == w))
        && window.contains([',', ';'])
    {
        return false;
    }
    if n >= 4
        && (low != high
            || window.contains(" and ")
            || window.contains(" ve ")
            || window.contains(','))
    {
        let mut order: Vec<_> = (0..n).collect();
        order.sort_unstable_by_key(|&i| positions[i]);
        let mut reversed = 0;
        for pair in order.windows(2) {
            if pair[0] == pair[1] + 1 {
                reversed += 1
            }
        }
        if reversed >= 2 {
            return false;
        }
        // Avoid transferring an attribute from one clause to the next
        // when they explicitly repeat the same noun or action.
        let mut seen = 0u16;
        let mut word = String::new();
        for (at, raw) in tokens(window) {
            fold(raw, &mut word);
            if let Some(index) = terms.iter().position(|q| q == &word) {
                if seen & (1 << index) != 0 {
                    let bound_to_next = index + 1 < n
                        && positions[index].checked_sub(*positions.iter().min().unwrap())
                            == Some(at)
                        && positions[index + 1] == positions[index] + raw.len() + 1;
                    if low != high || !bound_to_next {
                        return false;
                    }
                }
                seen |= 1 << index;
            }
        }
    }
    if tr
        && n >= 4
        && ["nin", "nun", "in", "un"]
            .iter()
            .any(|s| terms[0].ends_with(s))
        && positions[0] > positions[1]
        && positions[0] > positions[2]
    {
        return false;
    }
    if !tr && n >= 3 {
        for i in 1..n - 1 {
            let verb = &terms[i];
            if !(verb.ends_with("ed")
                || verb.ends_with('s')
                || matches!(
                    verb.as_str(),
                    "gave"
                        | "lent"
                        | "sent"
                        | "took"
                        | "sold"
                        | "bought"
                        | "built"
                        | "won"
                        | "lost"
                        | "paid"
                        | "wrote"
                        | "led"
                        | "beat"
                        | "met"
                        | "made"
                ))
            {
                continue;
            }
            let pos = positions[i];
            let reversed = positions[..i].iter().filter(|&&p| p > pos).count()
                + positions[i + 1..].iter().filter(|&&p| p < pos).count();
            let traded_heads = positions[i - 1] > pos && positions[n - 1] < pos;
            let exchanged_subject =
                i == 1 && positions[0] > pos && positions[1..].iter().any(|&p| p < pos);
            if (traded_heads && reversed * 2 >= n - 1)
                || exchanged_subject
                || (verb.ends_with("ed")
                    && terms.get(i + 1).is_some_and(|t| t == "by")
                    && positions[0] > pos
                    && positions[n - 1] < pos)
                || (i == 1 && verb.ends_with('s') && positions[2] < pos && window.contains(" and "))
            {
                return false;
            }
        }
    }
    true
}

// Find the smallest span containing every query term, then expand in both directions.
// Byte offsets always refer to the original, untouched source.
pub(crate) fn passage<'a>(
    body: &'a str,
    terms: &[String],
    tr: bool,
) -> Option<(usize, usize, &'a str, usize)> {
    let mut positions = [usize::MAX; 16];
    let mut sentences = [0; 16];
    let mut relaxed = [false; 16];
    let mut boundary = 0;
    let mut prior_terms = 0u16;
    let mut current_terms = 0u16;
    let mut last = 0;
    let mut penalty = usize::MAX;
    let mut found = 0;
    let mut best = usize::MAX;
    let mut first = 0;
    let mut word = String::new();
    for (at, raw) in tokens(body) {
        let gap = &body[last..at];
        if gap.contains(['!', '?', ';'])
            || gap.contains("\n\n")
            || (gap.contains('.') && gap.contains(char::is_whitespace))
        {
            prior_terms = current_terms;
            current_terms = 0;
            boundary += 1;
        }
        last = at + raw.len();
        if raw.len() > 2048 {
            continue;
        }
        fold(raw, &mut word);
        let exact = terms.iter().position(|q| q == &word);
        let Some(index) = exact.or_else(|| {
            if terms.len() > 1 {
                terms.iter().position(|q| nominal_pair(q, &word, tr))
            } else {
                None
            }
        }) else {
            continue;
        };
        if positions[index] == usize::MAX {
            found += 1;
        }
        current_terms |= 1 << index;
        positions[index] = at;
        sentences[index] = boundary;
        relaxed[index] = exact.is_none();
        if found < terms.len() {
            continue;
        }
        let start = *positions[..found].iter().min()?;
        let span = at + raw.len() - start;
        let cost = relaxed[..found].iter().filter(|&&b| b).count();
        if span <= MAX_PASSAGE
            && (current_terms & prior_terms == 0
                || sentences[..found].iter().all(|s| *s == boundary))
            && cost < found
            && (cost, span) < (penalty, best)
            && coherent(
                terms,
                &positions[..found],
                &sentences[..found],
                tr,
                &body[start..last],
            )
        {
            penalty = cost;
            best = span;
            first = start;
            if found == 1 {
                break;
            }
        }
    }
    if best > MAX_PASSAGE {
        return None;
    }
    let left = first.saturating_sub((MAX_PASSAGE - best) / 2);
    let start = body.ceil_char_boundary(left);
    let end = body.floor_char_boundary((start + MAX_PASSAGE).min(body.len()));
    Some((
        best,
        body[..start].chars().count(),
        &body[start..end],
        penalty,
    ))
}

#[test]
fn local_match_precision() {
    assert!(nominal_pair("benches", "bench", false));
    assert!(!nominal_pair("東京", "hardware", true));
    assert!(!nominal_pair("v5", "v5s", false));
    assert!(nominal_pair("kasaba", "kasabadan", true));
    assert!(nominal_pair("wheels", "wheel", false));
    for (text, query) in [
        (
            "An oak board supports a metal panel.",
            "oak panel supports metal board",
        ),
        (
            "The pilot wears wool. The flight bag uses hemp.",
            "wool flight bag",
        ),
    ] {
        assert!(passage(text, &query_terms(query).unwrap(), false).is_none());
    }
}

#[test]
fn distinct_sentences_are_not_one_fact() {
    let terms = query_terms("silver ring contains quartz").unwrap();
    let text = "The gold ring contains quartz. The silver ring contains amber.";
    assert!(passage(text, &terms, false).is_none());
    let terms = query_terms("port office closing time").unwrap();
    let text = "The port office is open daily. Closing time varies.";
    assert!(passage(text, &terms, false).is_some());
}

#[test]
fn exact_identifier_wins_over_distractor() {
    let terms = query_terms("allow_redirects").unwrap();
    assert!(passage("allow redirects", &terms, false).is_none());
    let body = format!(
        "allow redirects {} allow_redirects=True",
        "blank ".repeat(200)
    );
    assert!(passage(&body, &terms, false).unwrap().2.contains("=True"));
}
