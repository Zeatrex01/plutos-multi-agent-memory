//! Turkish questions can name a property in a different grammatical form
//! from the note. Align content words and check the requested value separately.
//! Only active with a Turkish word file. No terms are added to the index.
use super::{
    Choice, OnceLock, Phrases, dimension, includes, numeric, speech, temporal, tokens, values,
    words,
};

mod answer;
mod constraints;
mod inflection;
mod roles;

fn dictionary() -> &'static Phrases {
    static MAP: OnceLock<Phrases> = OnceLock::new();
    MAP.get_or_init(|| Phrases::relations(&words().turkish))
}

fn question(s: &str) -> bool {
    s.starts_with("hangisi")
        || s.starts_with("neresi")
        || s.starts_with("hatirlat")
        || matches!(
            s,
            "kacinci"
                | "kacinciydi"
                | "kacinciya"
                | "ne"
                | "neyle"
                | "kaca"
                | "kacar"
                | "kaciydi"
                | "kactan"
                | "kactaydi"
                | "kaclik"
                | "kimlere"
                | "kimlerdi"
                | "kimindi"
                | "neyleydi"
                | "kimdi"
                | "kimde"
                | "kimdeydi"
                | "kimler"
                | "neyin"
                | "miyiz"
                | "muyuz"
                | "neyi"
                | "neler"
                | "neye"
                | "neydi"
                | "nedir"
                | "neymis"
                | "neden"
                | "niye"
                | "nicin"
                | "hangi"
                | "nasil"
                | "kac"
                | "kacti"
                | "kacta"
                | "kim"
                | "kime"
                | "kimden"
                | "kimi"
                | "kimin"
                | "nerede"
                | "nereden"
                | "nereye"
                | "nerde"
                | "neredeydi"
        )
}

fn subject(s: &str) -> bool {
    !weak(s) && !definite(s) && s.len() >= 3 && !numeric(s) && !words().filler.contains(s)
}
fn weak(s: &str) -> bool {
    matches!(
        s,
        "skip"
            | "unit"
            | "count"
            | "times"
            | "each"
            | "maximum"
            | "minimum"
            | "limit"
            | "duration"
            | "money"
            | "mass"
            | "length"
            | "height"
            | "width"
            | "depth"
            | "thickness"
            | "location"
            | "time"
            | "way"
            | "type"
            | "cause"
            | "action"
            | "choose"
            | "use"
            | "require"
            | "available"
    )
}

fn aligned(a: &str, b: &str) -> bool {
    a == b || (inflection::matches(a, b) && !dictionary().contains(a) && !dictionary().contains(b))
}

// Distinguish a finite or subordinate verb from a noun with a
// similar final syllable. Short endings alone are ambiguous.
fn predicate(term: &str) -> bool {
    [
        "iyor", "uyor", "iyoruz", "uyoruz", "iyorduk", "uyorduk", "iyorum", "uyorum", "iyorsun",
        "uyorsun", "iyordu", "uyordu", "iyorsa", "uyorsa", "acagiz", "ecegiz", "acagim", "ecegim",
        "acak", "ecek", "acakti", "ecekti", "ilmis", "ulmus", "misti", "mustu", "mistik", "mustuk",
        "mistim", "mustum", "digim", "dugum", "digimiz", "dugumuz", "diginde", "dugunda", "diktan",
        "dikten", "tiktan", "tikten", "duktan", "tuktan", "erken", "arken", "ince", "inca", "arak",
        "erek", "madan", "meden", "maliyim", "meliyim", "maliyiz", "meliyiz", "abilirim",
        "ebilirim", "abiliriz", "ebiliriz", "ayim", "eyim", "alim", "elim",
    ]
    .iter()
    .any(|suffix| term.len() >= 3 + suffix.len() && term.ends_with(suffix))
}

// Generic relations can be implicit in the answer. Allow at most one
// and retain the veto from competing records that do mention it.
fn implied_relation(s: &str) -> bool {
    matches!(
        s,
        "create"
            | "travel"
            | "inspect"
            | "task"
            | "people"
            | "instant"
            | "mode"
            | "rule"
            | "property"
            | "center"
            | "await"
            | "identify"
            | "organize"
            | "visible"
            | "condition"
            | "tool"
            | "check"
            | "produced"
            | "order"
            | "pick"
            | "part"
            | "name"
            | "amount"
            | "state"
            | "submit"
            | "side"
            | "place"
            | "label"
    )
}

fn optional(s: &str) -> bool {
    predicate(s)
        || speech(s) && !s.ends_with("tur") && !s.ends_with("tir")
        || [
            "mis", "mus", "missa", "misse", "mussa", "musse", "erse", "irsa", "ursa", "irse",
            "seydik", "saydik", "sek", "sak", "mali", "tiginda", "yorduk", "agimiz", "ugumuz",
            "tilar", "yor", "yorum", "yoruz", "lardan", "ilan", "ilen", "ulan", "ulen", "ken",
            "unca", "adik", "edik", "misiz",
        ]
        .iter()
        .any(|end| s.len() >= 3 + end.len() && s.ends_with(end))
}

// A value may itself carry an ablative, possessive or copula. Restrict
// this to a known attribute and a complete ending, never a bare prefix.
fn attribute(word: &str, known: fn(&str) -> bool) -> bool {
    known(word)
        || word.char_indices().skip(3).any(|(i, _)| {
            let (base, ending) = word.split_at(i);
            known(base)
                && (super::super::phrases::noun_ending(ending) || matches!(ending, "tir" | "tur"))
        })
}
fn is_color(s: &str) -> bool {
    attribute(s, color)
}
fn color(s: &str) -> bool {
    matches!(
        s,
        "sari"
            | "kirmizi"
            | "turuncu"
            | "mavi"
            | "pembe"
            | "mor"
            | "siyah"
            | "beyaz"
            | "gri"
            | "yesil"
            | "lacivert"
            | "turkuaz"
            | "kahverengi"
            | "bordo"
            | "krem"
            | "eflatun"
            | "morumsu"
    )
}
fn is_material(s: &str) -> bool {
    matches!(
        s,
        "ahsap"
            | "metal"
            | "kagit"
            | "cam"
            | "tas"
            | "demir"
            | "plastik"
            | "aluminyum"
            | "celik"
            | "gumus"
            | "altin"
            | "bakir"
            | "bronz"
            | "porselen"
            | "pamuk"
            | "tahta"
            | "seramik"
            | "ipek"
            | "yun"
            | "keten"
            | "mermer"
            | "tunc"
            | "pirinc"
            | "kumas"
            | "deri"
            | "beton"
            | "lastik"
            | "karton"
            | "kaucuk"
            | "mercan"
            | "cinko"
            | "kalay"
            | "kirec"
            | "kil"
            | "granit"
            | "agac"
            | "kum"
            | "boya"
            | "sac"
            | "iplik"
            | "tugla"
            | "tel"
            | "folyo"
            | "tutkal"
    )
}
fn qualifier(word: &str) -> Option<(&str, bool)> {
    if !word.is_ascii() || word.len() < 5 {
        return None;
    }
    for (i, _) in word.match_indices(['l', 's']).filter(|(i, _)| *i >= 3) {
        let (root, suffix) = word.split_at(i);
        for form in ["li", "lu", "siz", "suz"] {
            if let Some(rest) = suffix.strip_prefix(form) {
                let ending = rest
                    .strip_prefix("lar")
                    .or_else(|| rest.strip_prefix("ler"))
                    .unwrap_or(rest);
                if super::super::phrases::noun_ending(ending) {
                    return Some((root, form.starts_with('l')));
                }
            }
        }
    }
    None
}

fn axis(s: &str) -> bool {
    matches!(
        s,
        "width" | "length" | "height" | "depth" | "thickness" | "spacing"
    )
}
fn definite(s: &str) -> bool {
    matches!(
        s,
        "west"
            | "east"
            | "south"
            | "north"
            | "northeast"
            | "northwest"
            | "southeast"
            | "southwest"
            | "front"
            | "back"
            | "left"
            | "right"
            | "first"
            | "last"
            | "second"
            | "third"
            | "main"
            | "extra"
    )
}

pub(super) struct Intent<'a> {
    input: &'a str,
    request: answer::Request,
    raw: Vec<&'a str>,
    terms: Vec<&'a str>,
    counted: Option<&'a str>,
    head: Option<&'a str>,
    activity: Option<&'a str>,
    action: Option<&'a str>,
    container: Option<&'a str>,
    leading: usize,
    front: bool,
    last: Option<&'a str>,
}

impl<'a> Intent<'a> {
    pub(super) fn new(input: &'a str) -> Option<Self> {
        if words().turkish.is_empty() {
            return None;
        }
        tokens(input).position(question)?;
        let terms: Vec<_> = dictionary().tokens(input, true).take(41).collect();
        if terms.len() > 40 {
            return None;
        }
        // A phrase can absorb the question word. Resolve its neighbors in
        // the original order, then apply the same vocabulary as the note.
        let raw: Vec<_> = tokens(input).take(81).collect();
        let normalized = |w: &&'a str| dictionary().tokens(w, true).next();
        // Even words ending in -ar/-er can name a counted object.
        let counted = raw
            .iter()
            .skip_while(|s| !matches!(**s, "kac" | "kacar"))
            .skip(1)
            .find(|s| !matches!(**s, "adet" | "tane" | "farkli" | "ayri" | "yeni"))
            .and_then(normalized)
            .filter(|s| subject(s));
        let head = raw
            .iter()
            .enumerate()
            .find_map(|(i, &word)| match word {
                "hangi" => raw.get(i + 1),
                "ne" if raw.get(i + 1) == Some(&"tur") => raw.get(i + 2),
                _ => None,
            })
            .and_then(normalized);
        let action = raw
            .windows(2)
            .find(|p| p[0] == "kim")
            .and_then(|p| normalized(&p[1]))
            .filter(|s| *s != "skip");
        let activity = raw
            .windows(2)
            .find(|p| {
                matches!(p[1], "kac" | "ne")
                    && p[0].len() >= 6
                    && (p[0].ends_with("mak") || p[0].ends_with("mek"))
            })
            .and_then(|p| normalized(&p[0]))
            .filter(|s| !weak(s));
        let container = raw
            .windows(2)
            .find(|p| {
                p[1].starts_with("neresi")
                    && p[0].len() >= 5
                    && (p[0].ends_with("in") || p[0].ends_with("un"))
            })
            .and_then(|p| normalized(&p[0]))
            .filter(|s| subject(s));
        let front = raw.contains(&"on");
        // File extensions, decimals and a final full stop are not
        // introductory sentences.
        let (leading, last) = input
            .rsplit_once(['.', '!'])
            .filter(|(_, tail)| tail.starts_with(char::is_whitespace) && tokens(tail).any(question))
            .map_or((0, None), |(lead, tail)| {
                (
                    dictionary().tokens(lead, true).count().min(terms.len()),
                    Some(tail),
                )
            });
        Some(Self {
            input,
            request: answer::Request::from(last.unwrap_or(input)),
            raw,
            terms,
            counted,
            head,
            activity,
            action,
            container,
            leading,
            front,
            last,
        })
    }

    // A definite or plural object can be the only difference between
    // two actions involving the same team, place or subject.
    pub(super) fn missing_object(&self, word: &str, text: &str) -> bool {
        !self.request.requires_number()
            && !self.terms.iter().any(|s| matches!(*s, "spacing" | "count"))
            && self.terms.contains(&word)
            && !dictionary().contains(word)
            && [
                "lar", "ler", "lari", "leri", "larin", "lerin", "larini", "lerini", "sini", "sunu",
                "sinde", "sunda", "ndaki", "ndeki",
            ]
            .iter()
            .any(|s| word.len() >= 3 + s.len() && word.ends_with(s))
            && !tokens(text).any(|w| aligned(w, word))
            && self.required_object(word, text)
    }

    // A missing possessor can be background to a matched head ("X'in Y'si").
    // A missing participle naming the actual people still matters.
    fn required_object(&self, word: &str, text: &str) -> bool {
        let Some(i) = self.raw.iter().position(|s| *s == word) else {
            return true;
        };
        let following = &self.raw[i + 1..];
        if word.ends_with("lar") || word.ends_with("ler") {
            return true;
        }
        if word.ends_with("larin") || word.ends_with("lerin") {
            if word.ends_with("anlarin") || word.ends_with("enlerin") {
                return true;
            }
            let shared = following.iter().take(2).any(|s| {
                s.len() >= 4 && !question(s) && !optional(s) && tokens(text).any(|d| aligned(s, d))
            });
            return !shared;
        }
        if word.ends_with("ndaki") || word.ends_with("ndeki") {
            return !following.first().is_some_and(|s| {
                s.len() >= 4 && !question(s) && tokens(text).any(|d| aligned(s, d))
            });
        }
        if (word.ends_with("masini") || word.ends_with("mesini")) && self.raw.contains(&"nasil") {
            return false;
        }
        if (word.ends_with("lari") || word.ends_with("leri"))
            && self
                .raw
                .windows(2)
                .any(|p| matches!(p, ["nasil", "bir"] | ["neye", "gore"]))
        {
            return false;
        }
        true
    }
    pub(super) fn asks_who(&self) -> bool {
        // A measured property can be the object ("sıcaklığı kim ölçtü?").
        // A question asking for the actor still needs a person.
        tokens(self.last.unwrap_or(self.input))
            .filter(|s| question(s))
            .last()
            == Some("kim")
    }
    pub(super) fn tail(&self) -> Option<&'a str> {
        self.last
    }
    pub(super) fn parse<'b>(&self, text: &'b str) -> Vec<&'b str> {
        dictionary().tokens(text, true).collect()
    }

    // A named participant can answer a person question even when the note
    // also mentions a measurement. Keep competing evidence in the same pool.
    pub(super) fn offer_person(
        &self,
        text: &str,
        folded: &str,
        doc: &[&str],
        raw: &str,
        pool: &mut Choice,
    ) -> bool {
        let Some(ix) = self.raw.iter().position(|w| {
            matches!(
                *w,
                "kim"
                    | "kimdi"
                    | "kime"
                    | "kimden"
                    | "kimin"
                    | "kimler"
                    | "kimlerdi"
                    | "kimi"
                    | "kimde"
                    | "kimdeydi"
            )
        }) else {
            return false;
        };
        let (mask, literal, missing, nearby) = Self::align(&self.terms, doc);
        let hits = mask.count_ones() as usize;
        if hits < 2 || hits == 2 && !nearby {
            return false;
        }
        // Compare the original predicate even if the dictionary folds it
        // into a general operation or drops it as a common auxiliary.
        let tail = self.raw[ix + 1..].last();
        if tail.is_some_and(|p| !tokens(folded).any(|s| *p == s || inflection::matches(p, s))) {
            return false;
        }
        let mut gaps = missing;
        while gaps != 0 {
            let i = gaps.trailing_zeros() as usize;
            gaps &= gaps - 1;
            if !matches!(self.terms[i], "task" | "people" | "role")
                && !self.incidental(i, mask, nearby)
            {
                return false;
            }
        }
        let names = tokens(text)
            .filter(|s| {
                s.chars().count() >= 3
                    && s.starts_with(char::is_uppercase)
                    && s.chars().all(char::is_alphabetic)
            })
            .filter(|&s| {
                let name = super::fold(s);
                if self.raw.iter().any(|q| aligned(q, &name))
                    || attribute(&name, values::weekday)
                    || attribute(&name, answer::month)
                    || is_color(&name)
                    || numeric(&name)
                    || question(&name)
                    || dictionary()
                        .tokens(&name, true)
                        .next()
                        .is_some_and(|t| dictionary().contains(t))
                {
                    return false;
                }
                roles::participant(
                    self.raw[ix],
                    folded,
                    &name,
                    tail.is_some() || !text.starts_with(s),
                )
            });
        if names.take(2).count() != 1 {
            return false;
        }
        pool.observe(mask);
        pool.consider(mask, (hits, literal), raw, missing != 0 && hits < 3);
        true
    }

    fn supports(&self, kind: Option<&str>, doc: &[&str], values: &[&str], text: &str) -> bool {
        let q = &self.terms;
        let number = self.request.requires_number()
            || values.iter().any(|s| numeric(s))
            || answer::amount(text, self.counted);
        if self.head.is_some_and(|s| {
            subject(s)
                && !doc.iter().any(|d| aligned(s, d))
                && !matches!(
                    s,
                    "material"
                        | "color"
                        | "ay"
                        | "direction"
                        | "part"
                        | "property"
                        | "label"
                        | "name"
                        | "method"
                        | "condition"
                        | "instant"
                        | "side"
                        | "measurement"
                        | "setting"
                        | "info"
                        | "state"
                        | "mode"
                        | "amount"
                )
        }) {
            return false;
        }
        if q.iter()
            .any(|s| matches!(*s, "money" | "mass") && !doc.contains(s) && !values.contains(s))
        {
            return false;
        }
        if self.head == Some("measurement")
            && !doc.contains(&"measurement")
            && !doc.contains(&"unit")
            && !doc.iter().any(|s| axis(s))
        {
            return false;
        }
        if self.head == Some("side")
            && !doc.iter().any(|s| {
                matches!(
                    *s,
                    "front"
                        | "left"
                        | "right"
                        | "back"
                        | "side"
                        | "west"
                        | "east"
                        | "north"
                        | "south"
                        | "inside"
                        | "outside"
                        | "bottom"
                        | "top"
                )
            })
        {
            return false;
        }
        if q.contains(&"material")
            && !doc.contains(&"material")
            && !doc.iter().any(|s| attribute(s, is_material))
        {
            return false;
        }
        if q.contains(&"unit") || q.iter().any(|s| axis(s) && *s != "spacing") {
            return (doc.contains(&"unit") || values.contains(&"length"))
                && !values.contains(&"speed")
                && (number || q.iter().any(|s| axis(s) && doc.contains(s)));
        }
        if q.iter()
            .any(|s| matches!(*s, "minimum" | "maximum" | "limit" | "count"))
            && !number
            && !doc
                .iter()
                .any(|s| matches!(*s, "limit" | "minimum" | "maximum" | "count"))
        {
            return false;
        }
        if q.contains(&"color") && !doc.contains(&"color") {
            return doc.iter().any(|s| is_color(s));
        }
        if q.contains(&"direction")
            && !doc.contains(&"direction")
            && !doc.iter().any(|s| {
                matches!(
                    *s,
                    "north"
                        | "south"
                        | "west"
                        | "east"
                        | "northeast"
                        | "southeast"
                        | "northwest"
                        | "southwest"
                        | "left"
                        | "right"
                        | "back"
                        | "front"
                )
            })
        {
            return false;
        }
        if q.contains(&"day")
            && !doc.contains(&"day")
            && !values.iter().any(|w| super::weekday(w))
            && !values.contains(&"days")
        {
            return false;
        }
        match kind {
            Some("person") => {
                includes("person", values, text)
                    || (self.action.is_none()
                        && self.terms.len() >= 4
                        && self
                            .terms
                            .iter()
                            .any(|s| matches!(*s, "approve" | "people" | "equal"))
                        && doc
                            .iter()
                            .any(|s| matches!(*s, "approve" | "people" | "equal")))
            }
            Some("count") => {
                includes("count", values, text)
                    || self.counted.is_some() && number && !values.iter().any(|w| dimension(w))
            }
            Some("frequency")
                if values.iter().any(|v| temporal(v))
                    && tokens(text).any(|t| matches!(t, "bir" | "her")) =>
            {
                true
            }
            Some("date") if self.request.month() => true,
            Some("date") if q.contains(&"day") => doc.contains(&"day") && !doc.contains(&"next"),
            Some("frequency") if q.contains(&"spacing") => {
                doc.contains(&"spacing") || doc.contains(&"unit")
            }
            Some("duration") => {
                (includes("duration", values, text)
                    || number && values.iter().any(|s| temporal(s)) && !values.contains(&"speed"))
                    && !values
                        .iter()
                        .any(|s| temporal(s) && !q.contains(&"duration") && q.contains(&"times"))
            }
            Some("clock") if !q.contains(&"spacing") => answer::clock(text),
            Some("place") => {
                includes("place", values, text)
                    && !q.iter().any(|s| *s == "add" && !doc.contains(s))
            }
            Some("clock") if q.contains(&"spacing") => values.iter().any(|v| temporal(v)),
            Some(k) => includes(k, values, text),
            None => true,
        }
    }

    // A query can repeat a word or use two forms that would both align to the
    // same token. Allocate the literal matches first and consume each witness
    // only once. The caller only passes the visible excerpt.
    fn align(terms: &[&str], doc: &[&str]) -> (u64, usize, u64, bool) {
        let mut remaining = 0u64;
        for (i, &term) in terms.iter().enumerate() {
            if !weak(term) && term.len() >= 2 && !terms[..i].contains(&term) {
                remaining |= 1 << i;
            }
        }
        // A 156-character excerpt has at most 78 nonempty word tokens.
        // The query is capped at 40 terms in new().
        let mut positions = [0u8; 40];
        let mut used = 0u128;
        let mut matched = 0u64;
        let mut literal = 0;
        for exact in [true, false] {
            let mut pending = remaining;
            while pending != 0 {
                let i = pending.trailing_zeros() as usize;
                pending &= pending - 1;
                let term = terms[i];
                let Some(j) = doc.iter().take(128).enumerate().find_map(|(j, &s)| {
                    let free = used & (1 << j) == 0;
                    (free && if exact { term == s } else { aligned(term, s) }).then_some(j)
                }) else {
                    continue;
                };
                positions[i] = j as u8;
                used |= 1 << j;
                matched |= 1 << i;
                remaining &= !(1 << i);
            }
            if exact {
                literal = matched.count_ones() as usize;
            }
        }
        // Use the positions actually assigned above, in question order.
        let mut seen = matched;
        let mut prior = None;
        let mut nearby = false;
        while seen != 0 {
            let j = positions[seen.trailing_zeros() as usize];
            seen &= seen - 1;
            nearby |= prior.is_some_and(|p| p < j && j - p <= 5);
            prior = Some(j);
        }
        (matched, literal, remaining, nearby)
    }

    // A missing predicate is less informative than a missing subject.
    // For two hits, require proximity or evidence of the requested type.
    fn incidental(&self, i: usize, matches: u64, nearby: bool) -> bool {
        let word = self.terms[i];
        if self.head == Some(word) || dictionary().contains(word) || words().specific.contains(word)
        {
            return false;
        }
        let end = i + 1 == self.leading || self.terms[i + 1..].iter().all(|s| weak(s));
        let after_question = || {
            self.raw
                .iter()
                .position(|s| *s == word)
                .is_some_and(|p| self.raw[..p].iter().any(|s| question(s)))
        };
        predicate(word)
            || end && optional(word)
            || end && matches >> i == 0 && after_question()
            || nearby
                && matches.count_ones() >= 3
                && ["nde", "nda", "den", "dan"]
                    .iter()
                    .any(|s| word.ends_with(s))
    }

    pub(super) fn consider(
        &self,
        kind: Option<&str>,
        doc: &[&str],
        values: &[&str],
        text: &str,
        raw: &str,
        pool: &mut Choice,
    ) {
        let q = &self.terms;
        let (mask, literal, mut missing, nearby) = Self::align(q, doc);
        pool.observe(mask);
        let hits = mask.count_ones() as usize;
        let measured = self.request.requires_number()
            || matches!(
                self.request,
                answer::Request::Month | answer::Request::Clock | answer::Request::Color
            )
            || kind.is_some_and(|k| {
                dimension(k) || matches!(k, "duration" | "clock" | "count" | "date")
            });

        // A single subject is useful only alongside a checked value.
        // With only dictionary concepts, require two distinct content words
        // among three witnesses. Units and ordinals cannot serve as subjects.
        let content = q.iter().enumerate().filter_map(|(i, &s)| {
            (mask & (1 << i) != 0 && s.len() >= 4 && subject(s)).then_some(s)
        });
        let plain = content.clone().any(|s| !dictionary().contains(s));
        if !plain && (hits < 3 || content.count() < 2)
            || hits == 1 && !measured
            || self
                .counted
                .is_some_and(|s| !doc.iter().any(|d| aligned(s, d)))
        {
            return;
        }
        let mut gaps = 0;
        let mut implied = false;
        while missing != 0 {
            let i = missing.trailing_zeros() as usize;
            missing &= missing - 1;
            let term = q[i];
            // A value can supply the requested property. The check in supports()
            // still needs to see that value. A setting can also be a qualifier.
            if matches!(
                term,
                "material" | "color" | "direction" | "measurement" | "day"
            ) || self.head == Some(term) && matches!(term, "info" | "setting")
            {
                continue;
            }
            if hits < 2 || hits < 3 && !nearby && !measured {
                return;
            }
            // A preceding sentence may set the scene. Keep definite
            // qualifiers and require evidence in the question itself.
            if i < self.leading
                && (mask >> self.leading).count_ones() >= 2
                && (measured || nearby)
                && !definite(term)
                && !words().specific.contains(term)
            {
                continue;
            }
            // A time adverb may describe the current rule, but cannot
            // turn a historical value into a current answer.
            if matches!(term, "artik" | "hemen")
                && gaps == 0
                && hits >= 2
                && nearby
                && !doc
                    .iter()
                    .any(|d| matches!(*d, "before" | "eski" | "eskiden" | "gecmiste"))
            {
                gaps += 1;
                continue;
            }
            if implied_relation(term) {
                if implied || !measured && hits < 3 {
                    return;
                }
                implied = true;
            } else if !self.incidental(i, mask, nearby) {
                return;
            }
            gaps += 1;
            if gaps > 2 {
                return;
            }
        }
        if q.iter().any(|s| {
            matches!(*s, "each" | "minimum" | "maximum")
                && !doc.contains(s)
                && !doc
                    .iter()
                    .any(|d| matches!(*d, "limit" | "each" | "maximum" | "minimum"))
                && !values.iter().any(|d| numeric(d))
        }) || !self.supports(kind, doc, values, text)
        {
            return;
        }
        pool.consider(mask, (hits, literal), raw, gaps > 0 && hits < 3);
    }
}

#[cfg(test)]
mod tests {
    use super::Intent;

    #[test]
    fn one_form_cannot_supply_two_query_terms() {
        let terms = ["bardaklar", "bardak", "bardak"];
        assert_eq!(Intent::align(&terms, &["bardak"]), (2, 1, 1, false));
        assert_eq!(
            Intent::align(&terms, &["bardak", "bardaklar"]),
            (3, 2, 0, false)
        );
        assert_eq!(
            Intent::align(&terms, &["bardaklar", "bardak"]),
            (3, 2, 0, true)
        );
        assert_eq!(
            Intent::align(&terms, &["bardaktan", "bardak"]),
            (3, 1, 0, true)
        );
    }
}
