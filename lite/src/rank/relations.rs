//! A missing literal match may still have a witness in the visible text:
//! "how heavy" asks for a mass and a value in grams supplies one. Keep
//! evidence for the subject independent from evidence for its property.
use super::{fold, phrases::Phrases, tokens, words};
use std::sync::OnceLock;

fn lexicon() -> &'static Phrases {
    static DATA: OnceLock<Phrases> = OnceLock::new();
    DATA.get_or_init(|| Phrases::relations(&words().relations))
}

mod turkish;
mod values;
use values::{dimension, evidence, includes, numeric, shape, temporal, weekday};

fn subject_guard(input: &str, text: &str) -> bool {
    // Turkish nouns which are also English auxiliaries can be lost as stopwords.
    let turkish = input
        .split_whitespace()
        .any(|s| matches!(s, "ne" | "kac" | "hangi" | "nedir" | "neydi"));
    if tokens(input).any(|s| s.len() == 1 && !neutral(s) && !tokens(text).any(|w| w == s)) {
        return false;
    }
    if turkish && tokens(input).any(|w| w == "can") && !tokens(text).any(|w| w == "can") {
        return false;
    }
    if input.contains("hangi ")
        && tokens(input).any(|w| w.ends_with("lar") || w.ends_with("ler"))
        && tokens(text).any(numeric)
        && !tokens(input)
            .any(|w| (w.ends_with("lar") || w.ends_with("ler")) && tokens(text).any(|s| w == s))
    {
        return false;
    }
    true
}
fn counted(w: &[&str], doc: &[&str]) -> bool {
    let Some(i) = w.iter().position(|s| *s == "count") else {
        return true;
    };
    let Some(head) = w.get(i + 1) else {
        return true;
    };
    !doc.windows(2).any(|p| p[0] == "each" && same(p[1], head))
}
fn neutral(w: &str) -> bool {
    if light(w) {
        return false;
    }
    let v = words();
    v.stop.contains(w)
        || v.filler.contains(w)
        || matches!(
            w,
            "skip"
                | "one"
                | "each"
                | "where"
                | "again"
                | "period"
                | "much"
                | "time"
                | "s"
                | "m"
                | "t"
                | "i"
                | "if"
                | "en"
                | "my"
                | "your"
                | "its"
        )
}
fn light(w: &str) -> bool {
    matches!(
        w,
        "require"
            | "allow"
            | "capacity"
            | "each"
            | "restrict"
            | "hours"
            | "minimum"
            | "maximum"
            | "seconds"
            | "minutes"
            | "count"
            | "span"
            | "timer"
            | "duration"
            | "date"
            | "person"
            | "place"
            | "clock"
            | "frequency"
            | "schedule"
            | "filetype"
            | "color"
    ) || dimension(w)
}

// Keep whole words and common grammatical endings. A shared prefix by
// itself must not turn a distinct model, number or identifier into a match.
pub(super) fn same(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if !a.is_ascii() || !b.is_ascii() || a.bytes().chain(b.bytes()).any(|c| c.is_ascii_digit()) {
        return false;
    }
    let n = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    if n < 3 {
        return false;
    }
    let (x, y) = (&a[n..], &b[n..]);
    let plural = |s: &str| matches!(s, "" | "s" | "es" | "ed" | "ing" | "er" | "ers");
    if (plural(x) && plural(y))
        || matches!(
            (x, y),
            ("y", "ies") | ("ies", "y") | ("e", "ing") | ("ing", "e")
        )
    {
        return true;
    }
    let ending = |s: &str| {
        let s = s
            .strip_prefix("lar")
            .or_else(|| s.strip_prefix("ler"))
            .unwrap_or(s);
        super::phrases::noun_ending(s)
            || matches!(
                s,
                "" | "i"
                    | "u"
                    | "in"
                    | "un"
                    | "im"
                    | "um"
                    | "da"
                    | "de"
                    | "ta"
                    | "te"
                    | "si"
                    | "su"
                    | "ini"
                    | "unu"
                    | "leri"
                    | "li"
                    | "lu"
                    | "lik"
                    | "luk"
                    | "daki"
                    | "deki"
                    | "la"
                    | "le"
                    | "mda"
                    | "mde"
                    | "lenir"
                    | "lanir"
                    | "lendi"
                    | "landi"
                    | "lenen"
                    | "lanan"
                    | "ma"
                    | "me"
                    | "yi"
                    | "yu"
                    | "yla"
                    | "yle"
                    | "ya"
                    | "ye"
                    | "nin"
                    | "nun"
                    | "indan"
                    | "inden"
                    | "imiz"
                    | "umuz"
                    | "a"
                    | "e"
            )
    };
    if matches!(
        (x.as_bytes().first(), y.as_bytes().first()),
        (Some(b'k'), Some(b'g'))
            | (Some(b'g'), Some(b'k'))
            | (Some(b'p'), Some(b'b'))
            | (Some(b'b'), Some(b'p'))
            | (Some(b't'), Some(b'd'))
            | (Some(b'd'), Some(b't'))
    ) {
        return ending(&x[1..]) && ending(&y[1..]);
    }
    // The final high vowel of a Turkish noun can disappear before
    // a vowel-initial suffix (burun → burnu, fikir → fikri).
    let shortened = |base: &str, inflected: &str| {
        let b = base.as_bytes();
        b.len() == 2
            && matches!(b[0], b'i' | b'u')
            && inflected.len() >= 2
            && b[1] == inflected.as_bytes()[0]
            && matches!(inflected.as_bytes()[1], b'i' | b'u' | b'a' | b'e')
            && ending(&inflected[1..])
    };
    (ending(x) && ending(y))
        || shortened(x, y)
        || shortened(y, x)
        || (n >= 4 || x.len() >= 2 && y.len() >= 2) && super::phrases::same_action(x, y)
        || n >= 5
            && matches!(a.as_bytes()[n - 1], b'i' | b'u')
            && ending(&a[n - 1..])
            && ending(&b[n - 1..])
}

// The answer may state when a lifecycle ends instead of how long
// something is kept. These are implications, not interchangeable words.
fn supports(s: &str, kind: Option<&str>, doc: &[&str]) -> bool {
    match (s, kind) {
        ("keep", Some("duration" | "span")) => doc
            .iter()
            .any(|w| matches!(*w, "end" | "remove" | "duration" | "storage")),
        ("delay", Some("duration" | "span")) => {
            doc.contains(&"duration") || doc.contains(&"between")
        }
        ("sonra" | "after", Some("duration")) => doc.contains(&"duration"),
        ("finish", Some("clock")) => doc.contains(&"maximum"),
        ("finish", Some("duration")) => doc.contains(&"remain"),
        ("before", Some("duration")) => doc.contains(&"remain"),
        ("storage", Some("duration")) => doc.contains(&"keep") || doc.contains(&"remove"),
        ("people", Some("count")) => doc.contains(&"capacity"),
        ("again", Some("duration")) => doc.contains(&"duration") && doc.iter().any(|w| temporal(w)),
        _ => false,
    }
}

// Guard missing noun phrases as a unit. A shared action and project
// name are not enough if the entire object of that action is absent.
fn unsupported(q: &[&str], d: &[&str]) -> bool {
    if q.contains(&"delay")
        && !d.contains(&"delay")
        && d.iter().any(|w| matches!(*w, "validity" | "end"))
    {
        return true;
    }
    if q.contains(&"money")
        && q.iter().any(|w| matches!(*w, "below" | "above"))
        && !q
            .iter()
            .any(|w| matches!(*w, "below" | "above") && d.contains(w))
    {
        return true;
    }
    if q.iter().any(|w| matches!(*w, "minimum" | "maximum"))
        && !d.iter().any(|w| {
            matches!(
                *w,
                "minimum" | "maximum" | "restrict" | "capacity" | "remain"
            )
        })
        && d.iter().any(|s| dimension(s))
        && !d.iter().any(|s| dimension(s) && q.contains(s))
    {
        return true;
    }
    false
}
// Two supported endpoints still do not establish the direction.
fn reversed(q: &[&str], d: &[&str]) -> bool {
    let Some(start) = q.iter().position(|w| *w == "from") else {
        return false;
    };
    let Some(end) = q.iter().skip(start + 2).position(|w| *w == "to") else {
        return false;
    };
    let endpoint = start + 2 + end;
    let first = q[start + 1..endpoint].iter().find(|w| !neutral(w));
    let last = q[endpoint + 1..].iter().find(|w| !neutral(w));
    let (Some(a), Some(b)) = (first, last) else {
        return false;
    };
    let follows = |prep: &str, what: &str| d.windows(2).any(|w| w[0] == prep && same(w[1], what));
    !same(a, b) && (follows("to", a) && follows("from", b)) && !follows("from", a)
}
fn conflict(q: &[&str], d: &[&str]) -> bool {
    let weekend = |terms: &[&str]| {
        terms
            .iter()
            .any(|s| matches!(*s, "weekend" | "saturday" | "sunday" | "cumartesi"))
    };
    let repeated_schedule = q
        .iter()
        .any(|w| matches!(*w, "weekly" | "monthly" | "daily") && d.contains(w))
        && shape(q) == Some("schedule")
        && !d.iter().any(|w| {
            weekday(w)
                || numeric(w)
                || matches!(
                    *w,
                    "clock"
                        | "date"
                        | "weekday"
                        | "weekend"
                        | "before"
                        | "after"
                        | "until"
                        | "upon"
                )
        });
    repeated_schedule
        || q.contains(&"weekday") && weekend(d)
        || weekend(q) && d.contains(&"weekday")
        || unsupported(q, d)
        || reversed(q, d)
        || [
            ("allow", "require"),
            ("minimum", "maximum"),
            ("inside", "outside"),
            ("north", "south"),
            ("east", "west"),
            ("open", "close"),
        ]
        .iter()
        .any(|(a, b)| {
            q.contains(a) && d.contains(b) && !d.contains(a)
                || q.contains(b) && d.contains(a) && !d.contains(b)
        })
}
#[derive(Default)]
pub(crate) struct Matches {
    direct: Choice,
    paraphrase: Choice,
}
impl Matches {
    pub(crate) fn choice(&self) -> Option<&str> {
        if self.direct.high.0 > 0 {
            self.direct.choice()
        } else {
            self.paraphrase.choice()
        }
    }
}

#[derive(Default)]
struct Choice {
    // One bit per query term. The union detects a competing qualifier,
    // the repeated bits distinguish shared names from specific subjects.
    covered: u64,
    best: u64,
    high: (usize, usize),
    repeated: u64,
    soft: bool,
    value: Option<String>,
}
impl Choice {
    fn observe(&mut self, mask: u64) {
        self.repeated |= self.covered & mask;
        self.covered |= mask;
    }
    fn choice(&self) -> Option<&str> {
        // Never waive a qualifier that is present on a competing record.
        if self.best & self.covered != self.covered {
            return None;
        }
        if self.soft && (self.best & !self.repeated).count_ones() < 2 {
            return None;
        }
        self.value.as_deref()
    }
    fn consider(&mut self, mask: u64, score: (usize, usize), raw: &str, soft: bool) {
        if score > self.high {
            self.best = mask;
            self.soft = soft;
            self.high = score;
            self.value = Some(raw.to_string());
        } else if score == self.high {
            self.value = None;
        }
    }
}
fn required(w: &str) -> bool {
    w.len() < 3
        || words().specific.contains(w)
        || matches!(
            w,
            "not"
                | "except"
                | "without"
                | "never"
                | "degil"
                | "haric"
                | "olmayan"
                | "begin"
                | "finish"
                | "before"
                | "after"
                | "each"
                | "left"
                | "right"
                | "back"
                | "inside"
                | "outside"
                | "both"
                | "north"
                | "south"
                | "east"
                | "west"
                | "default"
                | "person"
                | "front"
                | "offline"
                | "mobile"
                | "control"
                | "file"
                | "command"
                | "document"
                | "option"
                | "duplicate"
                | "copy"
                | "original"
                | "alternate"
                | "alternative"
                | "replica"
                | "name"
                | "daily"
                | "weekly"
                | "monthly"
                | "weekday"
                | "weekend"
                | "morning"
                | "evening"
                | "gece"
                | "aksam"
                | "sabah"
                | "sonra"
                | "again"
        )
}
fn speech(w: &str) -> bool {
    w.len() >= 6
        && !w.ends_with("lar")
        && !w.ends_with("ler")
        && (super::phrases::finite_verb(w)
            || [
                "iyoruz", "iyorsun", "ecegim", "acagim", "iyordu", "uyordu", "uyorum", "digim",
                "dugum", "dim", "tim", "tum", "dum", "meden", "madan", "maliyim", "meliyim",
                "ersem", "arsam", "sem", "sam", "sak", "sek", "digimde", "dugumda", "diginde",
                "dugunda", "masi", "mesi", "ilmeli", "ulmali", "ilmeyen", "ilmiyor", "ulmuyor",
                "acaksam", "eceksem",
            ]
            .iter()
            .any(|s| w.len() >= s.len() + 3 && w.ends_with(s)))
}
enum Gap {
    Required,
    Modifier,
    Incidental,
}

pub(crate) struct Question<'a> {
    terms: Vec<&'a str>,
    kind: Option<&'a str>,
    pub(crate) input: &'a str,
    tr: Option<turkish::Intent<'a>>,
}

impl<'a> Question<'a> {
    pub(crate) fn new(input: &'a str) -> Self {
        let terms: Vec<_> = lexicon().tokens(input, true).collect();
        let tr = turkish::Intent::new(input);
        // Keep the complete prompt for subject and identifier checks. Only
        // the active question determines what sort of answer we need.
        let kind = match &tr {
            Some(intent) if intent.asks_who() => Some("person"),
            Some(intent) => intent.tail().map_or_else(
                || shape(&terms),
                |tail| shape(&lexicon().tokens(tail, true).collect::<Vec<_>>()),
            ),
            _ => shape(&terms),
        };
        Self {
            terms,
            kind,
            input,
            tr,
        }
    }
    pub(crate) fn missing_object(&self, word: &str, text: &str) -> bool {
        self.tr
            .as_ref()
            .is_some_and(|tr| tr.missing_object(word, text))
    }

    pub(crate) fn can_expand(&self) -> bool {
        const MAX_TERMS: usize = 40;
        let terms = &self.terms;
        if terms.len() > MAX_TERMS
            || terms.iter().any(|t| t.bytes().any(|b| b.is_ascii_digit()))
            || terms
                .iter()
                .any(|t| matches!(*t, "yokmu" | "mi" | "mu" | "varmi"))
            || matches!(
                terms.first(),
                Some(&("can" | "does" | "did" | "is" | "are" | "has" | "would"))
            ) && !terms.iter().any(|t| {
                matches!(
                    *t,
                    "what" | "which" | "when" | "where" | "how" | "count" | "duration"
                )
            })
        {
            return false;
        }
        let support = terms.iter().filter(|t| !neutral(t) && !light(t)).count();
        support >= 2 || (support == 1 && self.kind.is_some())
    }
    pub(crate) fn candidates(&self, narrow: bool) -> Option<String> {
        // On overflow, intersect untranslated stems and require every term
        // in the visible text. Never choose from a truncated posting list.
        let anchors: Vec<_> = self
            .terms
            .iter()
            .copied()
            .filter(|s| {
                s.len() >= 3 && !neutral(s) && !light(s) && !lexicon().contains(s) && !weekday(s)
            })
            .collect();
        let weak = anchors.is_empty();
        let stems = if weak {
            tokens(self.input)
                .filter(|s| s.len() >= 3 && !neutral(s))
                .collect()
        } else {
            anchors
        };
        let mut parts: Vec<_> = stems
            .into_iter()
            .map(|s| format!("\"{}\"*", s.chars().take(3).collect::<String>()))
            .collect();
        parts.sort_unstable();
        parts.dedup();
        if parts.is_empty() || narrow && (parts.len() < 2 || weak) {
            return None;
        }
        Some(parts.join(if narrow { " AND " } else { " OR " }))
    }
    // Even one missing qualifier can change the subject. A missing word
    // next to a measurement is acceptable only with independent evidence.
    fn gap(&self, i: usize, doc: &[&str]) -> Gap {
        let word = self.terms[i];
        let prev = self.terms[..i].last().copied();
        let next = self.terms.get(i + 1).copied();
        if required(word)
            || prev == Some("count")
            || self.kind == Some("schedule") && !speech(word)
            || next.is_some_and(|w| {
                matches!(w, "control" | "file" | "menu" | "format" | "screen")
                    || w.starts_with("ekran")
            })
        {
            return Gap::Required;
        }
        let activity = ["mak", "mek", "ing", "ma", "me"]
            .iter()
            .any(|s| word.ends_with(s));
        let measured = self.kind.is_some_and(|k| {
            !matches!(k, "speed" | "money")
                && (dimension(k) || matches!(k, "duration" | "span" | "count"))
        });
        if measured && !activity && !lexicon().contains(word) {
            let after_subject = next.is_none_or(|t| neutral(t) || light(t))
                && prev.is_some_and(|t| !neutral(t) && doc.iter().any(|w| same(t, w)));
            if after_subject || next.is_some_and(dimension) {
                return Gap::Modifier;
            }
        }
        if speech(word)
            && self.kind.is_none_or(|k| {
                matches!(
                    k,
                    "duration" | "span" | "count" | "clock" | "place" | "person" | "frequency"
                )
            })
        {
            Gap::Incidental
        } else {
            Gap::Required
        }
    }

    pub(crate) fn consider(&self, text: &str, raw: &str, narrow: bool, pool: &mut Matches) {
        let folded = fold(text);
        let doc = evidence(&folded);
        let mut matched = 0u64;
        let mut missing = 0;
        let mut exact = 0;
        let mut strict = false;
        let mut modifier = false;
        for (i, &s) in self.terms.iter().enumerate() {
            if neutral(s)
                || light(s)
                || self.terms[..i].contains(&s)
                || self.kind == Some("place") && matches!(s, "find" | "locate" | "look" | "kept")
                || self.kind == Some("person") && matches!(s, "yapiyor" | "yapar" | "yapan")
            {
                continue;
            }
            if let Some(d) = doc.iter().find(|d| same(s, d)) {
                matched |= 1 << i;
                exact += usize::from(*d == s);
            } else if weekday(s) && doc.contains(&"weekday") || supports(s, self.kind, &doc) {
                matched |= 1 << i;
            } else {
                missing += 1;
                match self.gap(i, &doc) {
                    Gap::Required => strict = true,
                    Gap::Modifier => modifier = true,
                    Gap::Incidental => (),
                }
            }
        }
        // A rejected record can still disprove a different candidate by
        // matching one of its omitted qualifiers, so collect the mask first.
        pool.direct.observe(matched);
        if let Some(tr) = &self.tr {
            let signals = tr.parse(&folded);
            if tr.contradicts(&signals, &folded) {
                return;
            }
            // Paraphrasing must not drop the predicate in a "who does X" question.
            if !narrow && !conflict(&self.terms, &doc) && subject_guard(self.input, &folded) {
                let person = self.kind == Some("person");
                let named =
                    person && tr.offer_person(text, &folded, &signals, raw, &mut pool.paraphrase);
                if !named && (!person || actor(&self.terms, &doc, &folded, false)) {
                    tr.consider(
                        self.kind,
                        &signals,
                        &doc,
                        &folded,
                        raw,
                        &mut pool.paraphrase,
                    );
                }
            }
        }
        let hits = matched.count_ones() as usize;
        if strict || hits == 0 || hits == 1 && self.kind.is_none() {
            return;
        }
        let plain = matches!(self.kind, None | Some("place" | "person"));
        if missing > 0
            && (narrow
                || hits < 2
                || missing > hits
                || self.kind.is_none() && hits < 3
                || modifier
                    && (missing > 1 || hits < 3 || exact < 2 || !doc.iter().any(|w| numeric(w))))
        {
            return;
        }
        if conflict(&self.terms, &doc) || !subject_guard(self.input, &folded) {
            return;
        }
        if self.kind.is_some_and(|kind| {
            if kind == "person" {
                !actor(&self.terms, &doc, &folded, false)
            } else {
                !includes(kind, &doc, &folded)
            }
        }) || self.kind == Some("count") && !counted(&self.terms, &doc)
        {
            return;
        }
        for &s in &self.terms {
            if matches!(s, "minimum" | "maximum" | "capacity" | "restrict")
                && !doc.iter().any(|w| {
                    matches!(*w, "capacity" | "restrict")
                        || *w == s
                        || numeric(w) && self.kind == Some("count")
                })
                && !(self.kind == Some("duration") && doc.contains(&"remain"))
            {
                return;
            }
            if temporal(s) && self.kind == Some("duration") && !doc.contains(&s) {
                return;
            }
        }
        pool.direct
            .consider(matched, (hits, exact), raw, missing > 0 && plain)
    }
}

/// An occupation or name need not be in the vocabulary. A passive verb,
/// an instrument or a number alone never supplies an actor.
fn actor(q: &[&str], doc: &[&str], text: &str, literal: bool) -> bool {
    let mut explicit = false;
    // In a direct "who does X" question the predicates must agree.
    // A repeated subject alone cannot justify substituting a new action.
    if let Some(index) = q.iter().position(|s| *s == "person") {
        let action = q[index + 1..]
            .iter()
            .copied()
            .find(|s| !neutral(s) && !light(s) && !matches!(*s, "yapiyor" | "yapar" | "yapan"));
        if let Some(s) = action {
            let verb = s.len() >= 5
                && [
                    "ar", "er", "ur", "ir", "di", "du", "ti", "tu", "iyor", "uyor", "mis", "mus",
                ]
                .iter()
                .any(|end| s.ends_with(end))
                || s.len() >= 4 && s.ends_with('s') && !s.ends_with("ss")
                || matches!(s, "file" | "open" | "close");
            explicit = verb && doc.iter().any(|d| same(s, d));
            let compound = matches!(
                q.last(),
                Some(&("alir" | "eder" | "verir" | "yapar" | "etmis" | "etmelidir"))
            );
            if !explicit && (verb || compound && !doc.iter().any(|d| same(s, d))) {
                return false;
            }
        }
    }
    if includes("person", doc, text) {
        return true;
    }
    let passive = doc.iter().any(|s| {
        [
            "lanir", "lenir", "ilir", "ulur", "lendi", "landi", "ildi", "uldu", "ilmistir",
            "ulmustur",
        ]
        .iter()
        .any(|suffix| s.ends_with(suffix))
    });
    if passive || !explicit && doc.iter().any(|s| dimension(s) || numeric(s)) {
        return false;
    }
    literal
        || doc.iter().any(|s| {
            s.len() >= 3
                && !neutral(s)
                && !light(s)
                && !numeric(s)
                && !weekday(s)
                && !matches!(*s, "using" | "without" | "via")
                && !q.iter().any(|t| same(s, t))
        })
}

/// Also check an otherwise literal hit. A number in a note may describe
/// time or weight instead of answering how many objects there are.
pub(crate) fn compatible(prompt: &Question<'_>, text: &str, missing: usize) -> bool {
    let input = prompt.input;
    if !subject_guard(input, text) {
        return false;
    }
    let q = &prompt.terms;
    let d = evidence(text);
    // Veto concrete contradictions. A missing term in the relation
    // vocabulary alone cannot disprove a strong primary match.
    if conflict(q, &d)
        || prompt
            .tr
            .as_ref()
            .is_some_and(|tr| tr.contradicts(&tr.parse(text), text))
    {
        return false;
    }
    let Some(kind) = prompt.kind else { return true };
    // A shared schedule or location cannot identify the object of an
    // operation. Reject an entire absent phrase, keeping grammatical
    // words, units and ordinary changes of inflection out of the gap.
    if missing >= 3
        && matches!(
            kind,
            "clock" | "duration" | "span" | "schedule" | "date" | "frequency"
        )
        && q.windows(3).any(|phrase| {
            phrase
                .iter()
                .all(|w| !neutral(w) && !light(w) && !speech(w) && !d.iter().any(|s| same(w, s)))
        })
    {
        return false;
    }
    if kind == "person" {
        return actor(q, &d, text, true);
    }
    if kind == "schedule" {
        return includes(kind, &d, text);
    }
    if kind == "count" && !counted(q, &d) {
        return false;
    }
    let measurement = d.iter().any(|s| {
        dimension(s)
            || numeric(s)
                && matches!(
                    kind,
                    "duration" | "span" | "money" | "clock" | "speed" | "mass"
                )
    }) || values::clock(text);
    if !measurement {
        return true;
    }
    if kind == "count" && missing < 2 && !tokens(input).any(|s| s == "many") {
        return true;
    }
    if matches!(
        kind,
        "mass"
            | "duration"
            | "span"
            | "amperage"
            | "wattage"
            | "voltage"
            | "temperature"
            | "clock"
            | "count"
            | "height"
            | "width"
            | "depth"
            | "thickness"
            | "speed"
            | "money"
            | "filetype"
    ) {
        return includes(kind, &d, text);
    }
    true
}

/// Capitalized names inside a sentence can distinguish a project or
/// product edition. Grammatical words and unit abbreviations still fold.
pub(crate) fn names_match(query: &str, excerpt: &str) -> bool {
    let mut text = String::new();
    let mut parts = tokens(query).peekable();
    let mut previous = parts.next().is_some_and(|first| {
        first.len() >= 3 && first.starts_with(char::is_uppercase) && !neutral(&fold(first))
    });
    while let Some(raw) = parts.next() {
        let grouped = previous;
        previous = raw.starts_with(char::is_uppercase) && !neutral(&fold(raw));
        if raw.len() < 3
            || !raw.starts_with(char::is_uppercase)
            || raw.chars().any(char::is_numeric)
        {
            continue;
        }
        let key = fold(raw);
        if neutral(&key)
            || light(&key)
            || weekday(&key)
            || lexicon()
                .tokens(&key, true)
                .any(|s| lexicon().contains(s) || neutral(s))
        {
            continue;
        }
        if text.is_empty() {
            text = fold(excerpt);
        }
        // A multi-word name, trailing variant or acronym must occur in the note.
        if (grouped
            || parts
                .peek()
                .is_none_or(|s| s.starts_with(char::is_uppercase))
            || raw.chars().all(char::is_uppercase))
            && !tokens(&text).any(|s| same(&key, s))
        {
            return false;
        }
    }
    true
}
