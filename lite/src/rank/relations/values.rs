//! Evidence from visible values. Quantities, clock times and deadlines
//! should not substitute for each other just because they are numbers.
use super::{lexicon, tokens, words};

pub(super) fn temporal(w: &str) -> bool {
    matches!(
        w,
        "seconds" | "minutes" | "hours" | "days" | "weeks" | "months" | "years"
    )
}
fn axis(w: &str) -> bool {
    matches!(w, "height" | "width" | "depth" | "thickness")
}
pub(super) fn dimension(w: &str) -> bool {
    temporal(w)
        || axis(w)
        || matches!(
            w,
            "percent"
                | "mass"
                | "length"
                | "area"
                | "speed"
                | "money"
                | "volume"
                | "rate"
                | "temperature"
                | "bytes"
                | "voltage"
                | "amperage"
                | "wattage"
        )
}
pub(super) fn numeric(w: &str) -> bool {
    w.as_bytes().iter().all(u8::is_ascii_digit)
        || matches!(
            w,
            "one"
                | "two"
                | "three"
                | "four"
                | "five"
                | "six"
                | "seven"
                | "eight"
                | "nine"
                | "ten"
                | "iki"
                | "uc"
                | "dort"
                | "bes"
                | "alti"
                | "yedi"
                | "sekiz"
                | "dokuz"
        )
}
// Abbreviations like 'a' and 'in' are not units in normal text. Interpret
// compact spellings and single-letter symbols only next to a number.
fn unit(w: &str) -> Option<&str> {
    let s = match w {
        "v" | "mv" | "kv" => "voltage",
        "a" | "ma" => "amperage",
        "w" | "kw" => "wattage",
        "m" => "length",
        "g" | "mg" => "mass",
        "l" => "volume",
        "c" | "f" => "temperature",
        "s" | "ms" => "seconds",
        "h" => "hours",
        _ => lexicon().tokens(w, true).next()?,
    };
    dimension(s).then_some(s)
}
pub(super) fn evidence(folded: &str) -> Vec<&str> {
    let mut out = Vec::with_capacity(24);
    for word in lexicon().tokens(folded, true) {
        let suffix = word.trim_start_matches(|c: char| c.is_ascii_digit());
        if !suffix.is_empty()
            && (suffix.len() < word.len() || out.last().is_some_and(|s: &&str| numeric(s)))
            && let Some(name) = unit(suffix)
        {
            if suffix.len() < word.len() {
                out.push(&word[..word.len() - suffix.len()]);
            }
            out.push(name);
        } else {
            out.push(word);
        }
    }
    if folded.contains(['$', '\u{20ac}', '\u{20ba}', '\u{a3}']) {
        out.push("money")
    }
    if folded.contains('%') {
        out.push("percent")
    }
    if folded.contains("m/s")
        || folded.contains("km/h")
        || out.windows(2).any(|p| p[0] == "each" && temporal(p[1])) && out.contains(&"length")
    {
        out.push("speed")
    }
    out
}
pub(super) fn clock(text: &str) -> bool {
    let b = text.as_bytes();
    b.iter().enumerate().any(|(i, c)| {
        if !matches!(*c, b':' | b'.')
            || i == 0
            || !b[i - 1].is_ascii_digit()
            || i + 2 >= b.len()
            || !matches!(b[i + 1], b'0'..=b'5')
            || !b[i + 2].is_ascii_digit()
            || b.get(i + 3).is_some_and(u8::is_ascii_digit)
        {
            return false;
        }
        let start = if i > 1 && b[i - 2].is_ascii_digit() {
            i - 2
        } else {
            i - 1
        };
        if start > 0 && b[start - 1].is_ascii_digit() || i - start == 2 && b[start..i] > b"23"[..] {
            return false;
        }
        *c == b':'
            || !text.contains(['$', '\u{20ac}', '\u{20ba}', '\u{a3}'])
                && !tokens(text).any(|s| {
                    dimension(s)
                        || matches!(
                            s,
                            "price"
                                | "cost"
                                | "costs"
                                | "lira"
                                | "usd"
                                | "eur"
                                | "tl"
                                | "cm"
                                | "kg"
                        )
                })
    })
}
pub(super) fn shape<'a>(w: &[&'a str]) -> Option<&'a str> {
    if let Some(kind) = w.windows(2).find_map(|s| {
        (matches!(s[0], "which" | "what" | "hangi")
            && matches!(s[1], "filetype" | "color" | "person" | "place"))
        .then_some(s[1])
    }) {
        return Some(kind);
    }
    if w.contains(&"frequency") {
        return Some("frequency");
    }
    if w.contains(&"speed") {
        return Some("speed");
    }
    if let Some(unit) = w.iter().copied().find(|t| dimension(t) && !temporal(t)) {
        return Some(unit);
    }
    if w.contains(&"clock") {
        return Some("clock");
    }
    if let Some(kind) = w
        .iter()
        .copied()
        .find(|t| matches!(*t, "person" | "place" | "color" | "filetype" | "date"))
    {
        return Some(kind);
    }
    if w.iter()
        .any(|s| matches!(*s, "duration" | "timer" | "remain"))
        || w.windows(2).any(|p| p[0] == "count" && temporal(p[1]))
        || w.iter().any(|s| temporal(s)) && w.iter().any(|s| matches!(*s, "before" | "after"))
        || (w.contains(&"before") && w.contains(&"minimum"))
        || (w.contains(&"much") && w.contains(&"time"))
        || (w.contains(&"delay") && !w.contains(&"count"))
    {
        return Some("duration");
    }
    if w.contains(&"span") {
        return Some("span");
    }
    if w.iter().any(|s| matches!(*s, "days" | "months" | "years")) && !w.contains(&"count") {
        return Some("date");
    }
    if w.contains(&"count") {
        return Some("count");
    }
    if w.contains(&"time") {
        return Some("clock");
    }
    if w.contains(&"schedule")
        || w.contains(&"when")
            && !w.iter().any(|s| {
                matches!(
                    *s,
                    "where" | "what" | "which" | "why" | "how" | "person" | "place" | "filetype"
                )
            })
    {
        return Some("schedule");
    }
    None
}
fn count_value(words: &[&str], text: &str) -> bool {
    // A time or a measurement elsewhere in the excerpt does not hide an
    // independent count. Don't count the hour, minute, or decimal part.
    let b = text.as_bytes();
    let mut pos = 0;
    for (i, &w) in words.iter().enumerate() {
        if !numeric(w) {
            continue;
        }
        let Some(at) = text[pos..].find(w) else {
            continue;
        };
        let start = pos + at;
        pos = start + w.len();
        let punct = |v: &u8| matches!(*v, b':' | b'.' | b',');
        if start > 1 && punct(&b[start - 1]) && b[start - 2].is_ascii_digit()
            || pos + 1 < b.len() && punct(&b[pos]) && b[pos + 1].is_ascii_digit()
        {
            continue;
        }
        if !words.get(i + 1).is_some_and(|unit| dimension(unit))
            && !text[..start].ends_with(['$', '\u{20ac}', '\u{20ba}', '\u{a3}'])
            && !text[pos..].starts_with('%')
        {
            return true;
        }
    }
    false
}
pub(super) fn includes(kind: &str, words: &[&str], text: &str) -> bool {
    match kind {
        "schedule" => {
            clock(text)
                || words.iter().any(|s| {
                    temporal(s)
                        || weekday(s)
                        || matches!(
                            *s,
                            "am" | "pm"
                                | "clock"
                                | "date"
                                | "noon"
                                | "midnight"
                                | "frequency"
                                | "before"
                                | "after"
                                | "until"
                                | "upon"
                                | "if"
                                | "when"
                                | "morning"
                                | "evening"
                                | "afternoon"
                                | "night"
                                | "today"
                                | "tomorrow"
                                | "weekday"
                                | "weekend"
                                | "daily"
                                | "weekly"
                                | "monthly"
                                | "saturday"
                                | "sunday"
                                | "aksam"
                                | "gece"
                                | "sabah"
                                | "cumartesi"
                                | "oglen"
                        )
                })
        }
        "duration" => {
            !words.contains(&"speed")
                && ((words.iter().any(|s| numeric(s)) && words.iter().any(|s| temporal(s)))
                    || words.contains(&"duration"))
        }
        "span" => includes("duration", words, text) || includes("length", words, text),
        "clock" => {
            clock(text)
                || words
                    .iter()
                    .any(|s| matches!(*s, "clock" | "noon" | "midnight" | "am" | "pm"))
        }
        "count" => count_value(words, text),
        "filetype" => {
            words.contains(&kind)
                || words.iter().any(|s| words_format(s))
                || words.contains(&"default")
                    && words
                        .iter()
                        .any(|s| matches!(*s, "export" | "import" | "file"))
        }
        "place" => {
            words.iter().any(|w| {
                matches!(
                    *w,
                    "place"
                        | "floor"
                        | "corner"
                        | "room"
                        | "left"
                        | "right"
                        | "near"
                        | "beside"
                        | "under"
                        | "behind"
                        | "above"
                        | "below"
                        | "opposite"
                        | "adres"
                        | "konum"
                )
            }) || !clock(text)
                && !words.iter().any(|w| temporal(w) || weekday(w))
                && words.iter().any(|w| {
                    matches!(*w, "at" | "in" | "on" | "to" | "from")
                        || [
                            "de", "da", "te", "ta", "ne", "na", "ya", "ye", "den", "dan", "ten",
                            "tan",
                        ]
                        .iter()
                        .any(|s| w.len() >= 6 && w.ends_with(s))
                })
        }
        "person" => words.iter().any(|w| {
            matches!(
                *w,
                "person"
                    | "owner"
                    | "contact"
                    | "team"
                    | "by"
                    | "sorumlu"
                    | "sorumlusu"
                    | "tarafindan"
                    | "staff"
                    | "manager"
                    | "lead"
                    | "director"
                    | "admin"
                    | "administrator"
                    | "operator"
                    | "member"
                    | "officer"
                    | "ekip"
                    | "yonetici"
                    | "mudur"
                    | "uyesi"
                    | "gorevli"
                    | "approval"
                    | "sorumludur"
                    | "responsible"
                    | "department"
            )
        }),
        "date" => words.iter().any(|w| {
            matches!(
                *w,
                "date" | "weekday" | "weekend" | "saturday" | "sunday" | "days"
            ) || weekday(w)
        }),
        "frequency" => {
            words.contains(&kind)
                || words.last().is_some_and(|w| {
                    matches!(
                        *w,
                        "hourly"
                            | "daily"
                            | "weekly"
                            | "monthly"
                            | "quarterly"
                            | "yearly"
                            | "annually"
                    )
                })
                || (words.contains(&"between") && words.iter().any(|s| temporal(s)))
                || words.windows(2).any(|p| p[0] == "each" && temporal(p[1]))
        }
        "length" => {
            words.contains(&kind) && !words.contains(&"speed") && !words.iter().any(|w| axis(w))
        }
        k if axis(k) => {
            words.contains(&kind)
                || (words.contains(&"length")
                    && words.contains(&"by")
                    && !words.iter().any(|w| axis(w) || *w == "speed"))
        }
        _ => words.contains(&kind),
    }
}
pub(super) fn words_format(w: &str) -> bool {
    words()
        .hints
        .iter()
        .any(|g| g.first() == Some(&"format") && g.contains(&w))
}
pub(super) fn weekday(w: &str) -> bool {
    matches!(
        w,
        "monday"
            | "tuesday"
            | "wednesday"
            | "thursday"
            | "friday"
            | "mondays"
            | "tuesdays"
            | "wednesdays"
            | "thursdays"
            | "fridays"
            | "pazartesi"
            | "sali"
            | "carsamba"
            | "persembe"
            | "cuma"
    )
}
