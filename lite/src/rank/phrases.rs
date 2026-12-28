//! Optional vocabulary for automatic questions. Keep the index literal. Fold
//! a spelling or a two-word expression only while reading matching questions
//! and excerpts, never when comparing two stored decisions.
use super::forms::{self, Form};
use std::collections::HashMap;

struct Index {
    lines: &'static [&'static str],
    names: &'static [&'static str],
    buckets: [&'static [[u16; 5]]; 256],
}

impl Index {
    fn forms(&self, key: usize) -> impl Iterator<Item = Form<'static>> {
        self.buckets[key].iter().map(|ranges| {
            let [line, name_len, start, first_end, end] = ranges.map(usize::from);
            let text = self.lines[line];
            Form {
                name: &text[..name_len],
                first: &text[start..first_end],
                second: (end > first_end).then(|| &text[first_end + 1..end]),
            }
        })
    }
}

include!(concat!(env!("OUT_DIR"), "/relations.rs"));

#[derive(Default)]
pub(super) struct Phrases {
    index: Option<&'static Index>,
    by_start: HashMap<usize, Vec<Form<'static>>>,
    variants: HashMap<&'static str, Vec<&'static str>>,
}

fn matches(word: &str, form: &str) -> bool {
    match form.strip_suffix('*') {
        // Never erase an identifier embedded in a word such as menu2.
        Some(stem) => word
            .strip_prefix(stem)
            .is_some_and(|tail| tail.chars().all(char::is_alphabetic)),
        None => word == form,
    }
}

impl Phrases {
    pub(super) fn relations(lines: &[&'static str]) -> Self {
        // A missing, edited or extra vocabulary must work exactly as supplied.
        // Select a preset only when every rule matches, including its order.
        if let Some(index) = [&BUILTIN, &COMBINED, &TURKISH]
            .into_iter()
            .find(|i| i.lines == lines)
        {
            return Self {
                index: Some(index),
                ..Self::default()
            };
        }
        let mut map = Self::default();
        for line in lines {
            map.insert(line, false);
        }
        map
    }

    pub(super) fn add(&mut self, line: &'static str) {
        self.insert(line, true);
    }
    fn insert(&mut self, line: &'static str, alternatives: bool) {
        for (raw, form) in forms::parse(line) {
            let variants = self.variants.entry(form.name).or_default();
            self.by_start
                .entry(forms::bucket(form.first))
                .or_default()
                .push(form);
            if alternatives {
                variants.push(raw);
            }
        }
    }
    fn candidates(&self, first: &str) -> impl Iterator<Item = Form<'static>> {
        let key = forms::bucket(first);
        let runtime = self.by_start.get(&key).into_iter().flatten().copied();
        self.index
            .into_iter()
            .flat_map(move |i| i.forms(key))
            .chain(runtime)
    }
    pub(super) fn contains(&self, name: &str) -> bool {
        match self.index {
            Some(index) => index.names.binary_search(&name).is_ok(),
            None => self.variants.contains_key(name),
        }
    }

    pub(super) fn alternatives(&self, name: &str, parts: &mut Vec<String>) {
        if let Some(forms) = self.variants.get(name) {
            for form in forms {
                // FTS5 joins adjacent tokens with +. Only a marked ending is open.
                parts.push(
                    form.split('_')
                        .map(|part| match part.strip_suffix('*') {
                            Some(prefix) => format!("\"{prefix}\"*"),
                            None => format!("\"{part}\""),
                        })
                        .collect::<Vec<_>>()
                        .join(" + "),
                );
            }
        }
    }

    pub(super) fn tokens<'a>(
        &self,
        input: &'a str,
        normalize: bool,
    ) -> impl Iterator<Item = &'a str> {
        // An apostrophe separates a Turkish proper noun from its suffix.
        // Keep the same letters as a standalone word (for example, NDA).
        let mut words = input
            .split(['\'', '’'])
            .enumerate()
            .flat_map(move |(ix, chunk)| {
                let attached = normalize && ix > 0 && chunk.starts_with(char::is_alphanumeric);
                super::tokens(chunk)
                    .enumerate()
                    .filter_map(move |(i, word)| {
                        let suffix = matches!(
                            word,
                            "nda"
                                | "nde"
                                | "ndan"
                                | "nden"
                                | "daki"
                                | "deki"
                                | "taki"
                                | "teki"
                                | "ndaki"
                                | "ndeki"
                                | "yla"
                                | "yle"
                        );
                        (!(attached && i == 0 && suffix)).then_some(word)
                    })
            })
            .peekable();
        std::iter::from_fn(move || {
            let first = words.next()?;
            let mut result = first;
            if normalize {
                for form in self.candidates(first) {
                    if !matches(first, form.first) {
                        continue;
                    }
                    if let Some(second) = form.second {
                        if words.peek().is_some_and(|next| matches(next, second)) {
                            words.next();
                            return Some(form.name);
                        }
                    } else {
                        result = form.name;
                    }
                }
            }
            Some(result)
        })
    }
}

/// Recognize measurements before filtering units. A unit can constrain
/// the requested property, but is never evidence of a subject on its own.
pub(super) fn properties(parts: &mut Vec<&str>) -> bool {
    let has = |word: &str| parts.contains(&word);
    let stem = |root: &str| parts.iter().any(|w| w.starts_with(root));
    let capacity = has("cache")
        && !has("disk")
        && parts.iter().any(|w| {
            matches!(
                *w,
                "capacity"
                    | "size"
                    | "big"
                    | "large"
                    | "room"
                    | "space"
                    | "storage"
                    | "megabytes"
                    | "gigabytes"
                    | "memory"
                    | "ram"
            )
        });
    let objects = has("cache")
        && has("many")
        && parts.iter().any(|w| {
            matches!(
                *w,
                "items" | "records" | "entries" | "files" | "images" | "pages" | "objects"
            )
        });
    let expiry = has("cache")
        && (has("lifetime") || has("long") || has("stale") || has("fresh") || has("expires"));
    let has_duration = has("days") || has("hours") || has("minutes");
    let speed = has("metre") && has("saniyede");
    let height = has("metre")
        && has("zipla")
        && !speed
        && !stem("mesafe")
        && !stem("uzaklik")
        && !stem("yatay");
    let threshold = has("ucretsiz") && (has("kargo") || stem("gonderim"));
    let cadence = (has("siklik") || has("bir") && has("dakikada"))
        && (has("yenilen") || stem("guncelle") || has("yenileme"));
    let release = (has("surum") || has("guncelleme")) && (stem("notlar") || stem("yazisi"));
    let media = has("format") || has("efekt") && stem("kayd");
    let fps = has("fps") || has("saniyede") && stem("kare");
    let image = has("doku")
        && (stem("piksel")
            || has("sinir")
            || has("cozunurluk")
            || (has("boyutu") && !parts.iter().any(|w| byte_unit(w))));
    let idle = has("hareketsizlik");
    let encoding = has("kodlama") || has("format") && stem("ses");
    let font = has("typeface");
    let menu = has("menu") && has("zemin");
    let device = has("tablet") || has("masaustu") || has("mobile");
    let wants_amount = has("esik") || has("kadarlik");
    let flat = has("duz") && has("kosu");
    for word in parts.iter_mut() {
        let w = *word;
        *word = match w {
            "memory" | "ram" | "budget" | "limit" | "cap" | "room" | "space" | "storage"
            | "maximum" | "megabytes" | "gigabytes" | "capacity" | "big" | "large"
                if capacity =>
            {
                "size"
            }
            "allowed" | "get" | "grow" | "reserved" | "allocate" | "allocated" | "aside"
            | "put" | "let" | "assign" | "assigned" | "allow" | "pick" | "its" | "forgot" | "i"
            | "available" | "dedicated" | "allotted"
                if capacity =>
            {
                ""
            }
            "hold" | "fit" | "store" if objects => "",
            "last" | "long" | "valid" | "expire" | "expires" | "live" | "fresh" | "stale"
                if expiry =>
            {
                "lifetime"
            }
            "stay" | "remain" | "still" | "go" | "pick" | "picked" | "period" if expiry => "",
            "before" if expiry && has_duration => "",
            "saniyede" if speed => "hiz",
            "metre" | "yukari" | "sinir" if height => "yukseklik",
            "yol" | "aliyor" if speed => "",
            "cikiyor" | "cikar" if height => "",
            "gecis" | "yapmak" | "tl" | "kadarlik" | "ulasinca" | "ulastiginda" if threshold => "",
            "limiti" | "limit" | "sinir" if threshold => "esik",
            "adi" if font => "",
            "kaydederken" | "yuklerken" if encoding || media => "",
            "cikis" if idle => "kapan",
            "kayit" if encoding => "",
            "yerde" | "yolda" if flat => "",
            w if menu && w.starts_with("ekran") => "",
            w if font && w.starts_with("tasarim") => "",
            "haftanin" | "haftada" | "haftalik" | "yeni" if release => "",
            "guncelleme" if release => "surum",
            "dosya" if media || encoding => "",
            "boyutu" | "boy" | "boyu" | "eni" | "eniyle" | "deger" if image => "cozunurluk",
            "piksele" if image => "",
            "urun" if threshold && wants_amount => "",
            "surum" if menu && device => "",
            "oyun" | "sirasinda" | "tutturmak" | "calismasini" if fps => "",
            "sinir" | "suresi" | "sure" if idle => "",
            "saniyede" | "performans" if fps => "fps",
            _ if speed
                && (w.starts_with("gid") || w.starts_with("ilerl") || w.starts_with("alabil")) =>
            {
                ""
            }
            _ if threshold
                && (w.starts_with("tutar")
                    || w.starts_with("sepet")
                    || w.starts_with("lira")
                    || w.starts_with("alisveris")) =>
            {
                "esik"
            }
            _ if threshold && w.starts_with("yapma") => "",
            _ if cadence && (w.starts_with("guncelle") || w.starts_with("yenile")) => "yenilen",
            _ if release && (w.ends_with("mak") || w.ends_with("mek")) => "",
            _ if release && w.starts_with("degisiklik") => "",
            _ if release && w.starts_with("yazisi") => "notlari",
            _ if release && w.starts_with("paylas") => "yayin",
            _ if media && w.starts_with("kayd") => "format",
            _ if (media || fps)
                && matches!(
                    w,
                    "oyunda" | "oyundaki" | "oyunun" | "oyununda" | "oyunundaki"
                ) =>
            {
                ""
            }
            _ if fps && w.starts_with("kare") => "fps",
            _ => w,
        }
    }
    parts.retain(|w| !w.is_empty());
    capacity || speed || height || threshold || cadence
}

/// Check what a visible value measures, even if the same nouns occur in
/// sibling records. No new index columns or stored fields are needed.
#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Measure {
    #[default]
    Any,
    Count,
    Length,
    Speed,
    Bytes,
    Capacity {
        memory: bool,
    },
    Interval,
    Duration {
        elapsed: bool,
    },
    Seconds,
    Currency,
    Pixels,
    Frames,
    Times,
}
fn byte_unit(w: &str) -> bool {
    matches!(
        w.trim_start_matches(|c: char| c.is_ascii_digit()),
        "bytes"
            | "bayt"
            | "kb"
            | "mb"
            | "gb"
            | "tb"
            | "kib"
            | "mib"
            | "gib"
            | "kilobytes"
            | "megabytes"
            | "gigabytes"
    )
}
impl Measure {
    pub(super) fn from(parts: &[&str]) -> Self {
        if parts.iter().any(|w| byte_unit(w)) {
            Self::Bytes
        } else if parts.contains(&"metre")
            && (parts.contains(&"kac") || parts.contains(&"saniyede") || parts.contains(&"many"))
        {
            if parts.contains(&"saniyede") {
                Self::Speed
            } else {
                Self::Length
            }
        } else if parts.windows(2).any(|p| {
            matches!(
                p[0],
                "dakikada" | "saatte" | "gunde" | "haftada" | "ayda" | "saniyede"
            ) && p[1] == "bir"
        }) {
            Self::Interval
        } else if let Some(pair) = parts.windows(2).find(|p| matches!(p[0], "kac" | "many")) {
            match pair[1] {
                "kez" | "kere" | "defa" => Self::Times,
                "piksel" | "px" | "pixels" => Self::Pixels,
                "kare" | "kareyle" | "karelik" => Self::Frames,
                "carpi" | "x" if parts.contains(&"cozunurluk") || parts.contains(&"doku") => {
                    Self::Pixels
                }
                "lira" | "tl" | "liraydi" | "liraya" | "liradir" | "lirayla" => Self::Currency,
                "saniye" | "seconds" => Self::Seconds,
                "dakikam" | "dakikamiz" | "dakikaydi" | "dakikayla" | "dakikaligina" | "saatti"
                | "saatim" | "saatimiz" | "gundu" | "gunum" | "gunumuz" | "dakika" | "saat"
                | "gun" | "dakikada" | "saatte" | "gunde" | "minutes" | "hours" | "days" => {
                    Self::Duration {
                        elapsed: parts.iter().any(|w| {
                            matches!(
                                *w,
                                "take" | "takes" | "suruyor" | "surer" | "surdu" | "suruyordu"
                            )
                        }),
                    }
                }
                _ if pair[0] == "kac" => Self::Count,
                _ => Self::Any,
            }
        } else if parts.contains(&"kac") {
            Self::Count
        } else {
            Self::Any
        }
    }

    pub(super) fn accepts(self, text: &str) -> bool {
        let has = |list: &[&str]| super::tokens(text).any(|w| list.contains(&w));
        // Keep Turkish case endings attached to a known unit. In a
        // speed, "saniyede" is the denominator, not an elapsed period.
        let inflected = |word: &str, bases: &[&str]| {
            let unit = word.trim_start_matches(|c: char| c.is_ascii_digit());
            !super::words().turkish.is_empty()
                && unit != "saniyede"
                && bases.iter().any(|base| {
                    unit.strip_prefix(base)
                        .is_some_and(|s| noun_ending(s) || matches!(s, "lik" | "luk"))
                })
        };

        let recurring = || {
            has(&[
                "every",
                "frequency",
                "interval",
                "siklik",
                "sikligi",
                "araligi",
                "periyodu",
                "periyodik",
                "gunluk",
                "haftalik",
                "aylik",
            ]) || super::tokens(text)
                .zip(super::tokens(text).skip(1))
                .any(|(word, next)| {
                    next == "bir"
                        && matches!(
                            word,
                            "saniyede"
                                | "dakikada"
                                | "saatte"
                                | "gunde"
                                | "haftada"
                                | "ayda"
                                | "yilda"
                        )
                })
        };
        match self {
            Self::Any => true,
            Self::Bytes => super::tokens(text).any(byte_unit),
            Self::Capacity { memory } => {
                !has(&["cost", "price"])
                    && !(memory && has(&["disk"]))
                    && (super::tokens(text).any(byte_unit)
                        || has(&["unlimited", "unbounded"])
                        || (!memory
                            && has(&["size", "capacity", "limit", "cap"])
                            && has(&[
                                "entries", "items", "records", "files", "objects", "images",
                                "pages", "blocks",
                            ])))
            }
            Self::Interval => recurring(),
            Self::Length | Self::Speed => {
                let distance = super::tokens(text).any(|word| {
                    matches!(
                        word.trim_start_matches(|c: char| c.is_ascii_digit()),
                        "metre" | "metres" | "meter" | "meters" | "m" | "cm" | "km"
                    ) || inflected(
                        word,
                        &["metre", "santimetre", "santim", "milimetre", "kilometre"],
                    )
                });
                let rate = has(&["saniyede", "saatte"])
                    || text.contains("m/s")
                    || ["per second", "per minute", "per hour"]
                        .iter()
                        .any(|u| text.contains(u));
                distance && (self == Self::Speed) == rate
            }
            Self::Times => has(&["kez", "kere", "defa", "adet", "hak", "hakki", "sayisi"]),
            Self::Seconds => super::tokens(text).any(|w| {
                let unit = w.trim_start_matches(|c: char| c.is_ascii_digit());
                matches!(
                    unit,
                    "saniye"
                        | "saniyedir"
                        | "saniyelik"
                        | "second"
                        | "seconds"
                        | "sec"
                        | "secs"
                        | "sn"
                ) || inflected(unit, &["saniye"])
                    || (w.len() > unit.len() && unit == "s")
            }),
            Self::Duration { elapsed } => {
                // The interval between runs is not the time one run takes.
                if elapsed && recurring() {
                    return false;
                }
                super::tokens(text).any(|w| {
                    let unit = w.trim_start_matches(|c: char| c.is_ascii_digit());
                    matches!(
                        unit,
                        "minute"
                            | "minutes"
                            | "min"
                            | "mins"
                            | "hours"
                            | "hour"
                            | "hr"
                            | "hrs"
                            | "days"
                            | "day"
                            | "seconds"
                            | "second"
                            | "sec"
                            | "secs"
                            | "saniye"
                            | "saniyedir"
                            | "saat"
                            | "saattir"
                            | "saatlik"
                            | "saniyelik"
                            | "saatte"
                            | "gun"
                            | "gundur"
                            | "gunde"
                            | "dakika"
                            | "dakikadir"
                            | "dakikalik"
                            | "dakikada"
                    ) || inflected(unit, &["saniye", "dakika", "saat", "gun"])
                        || (w.len() > unit.len() && matches!(unit, "s" | "h" | "d" | "sn" | "dk"))
                })
            }
            Self::Currency => {
                text.contains('₺')
                    || super::tokens(text).any(|w| {
                        matches!(
                            w.trim_start_matches(|c: char| c.is_ascii_digit()),
                            "lira" | "liradir" | "tl" | "try"
                        ) || inflected(w, &["lira"])
                    })
            }
            Self::Frames => has(&["fps", "kare", "frames"]) || text.contains("kare hiz"),
            Self::Pixels => {
                super::tokens(text).any(|w| {
                    let unit = w.trim_start_matches(|c: char| c.is_ascii_digit());
                    matches!(unit, "px" | "piksel" | "pixel" | "pixels")
                        || (unit == "p" && w.len() >= 4)
                }) || text.match_indices(['x', '×']).any(|(i, mark)| {
                    text[..i].trim_end().ends_with(|c: char| c.is_ascii_digit())
                        && text[i + mark.len()..]
                            .trim_start()
                            .starts_with(|c: char| c.is_ascii_digit())
                })
            }
            Self::Count => {
                text.bytes().any(|b| b.is_ascii_digit())
                    || has(&[
                        "bir", "iki", "uc", "dort", "bes", "alti", "yedi", "sekiz", "dokuz", "on",
                        "yirmi", "otuz", "kirk", "elli", "altmis", "yetmis", "seksen", "doksan",
                        "yuz", "bin", "milyon", "milyar", "sifir", "sinirsiz",
                    ])
            }
        }
    }
}

/// Turkish possessive and case endings can stack after a plural. Only
/// consider a complete ending after an established root. In particular a
/// shared beginning of two unrelated words is not a match.
pub(super) fn noun_ending(tail: &str) -> bool {
    let case = |s: &str| {
        matches!(
            s,
            "" | "a"
                | "e"
                | "i"
                | "u"
                | "in"
                | "un"
                | "na"
                | "ne"
                | "ni"
                | "nu"
                | "nin"
                | "nun"
                | "da"
                | "de"
                | "ta"
                | "te"
                | "dan"
                | "den"
                | "tan"
                | "ten"
                | "nda"
                | "nde"
                | "ndan"
                | "nden"
                | "daki"
                | "deki"
                | "taki"
                | "teki"
                | "ndaki"
                | "ndeki"
                | "yla"
                | "yle"
                | "ya"
                | "ye"
                | "dir"
                | "dur"
                | "di"
                | "du"
                | "ydi"
                | "ydu"
        )
    };
    case(tail)
        || [
            "si", "su", "i", "u", "imiz", "umuz", "iniz", "unuz", "miz", "muz",
        ]
        .into_iter()
        .any(|prefix| tail.strip_prefix(prefix).is_some_and(case))
}

const VERBS: &[&str] = &[
    "iyor",
    "uyor",
    "iyorlar",
    "uyorlar",
    "iyoruz",
    "uyoruz",
    "iyorduk",
    "uyorduk",
    "di",
    "du",
    "dik",
    "duk",
    "tik",
    "tuk",
    "ilmis",
    "ulmus",
    "mistik",
    "mustuk",
    "ilir",
    "ulur",
    "ar",
    "er",
    "ir",
    "ur",
    "ilacak",
    "ilecek",
    "ulacak",
    "ulecek",
    "mis",
    "mus",
    "mali",
    "meli",
    "malidir",
    "melidir",
    "acak",
    "ecek",
    "acagiz",
    "ecegiz",
    "irken",
    "urken",
    "arken",
    "erken",
    "abilir",
    "ebilir",
    "abiliyor",
    "ebiliyor",
    "abiliyoruz",
    "ebiliyoruz",
    "abilirim",
    "ebilirim",
    "abilmek",
    "ebilmek",
    "yabiliyor",
    "yebiliyor",
    "yabiliyoruz",
    "yebiliyoruz",
    "ildiginde",
    "uldugunda",
    "ildigi",
    "uldugu",
    "digimiz",
    "dugumuz",
    "tigimiz",
    "tugumuz",
];

/// Match an inflected action to the corresponding verbal noun. Check full
/// endings on both sides. Never strip a negative verb prefix as a suffix.
pub(super) fn same_action(a: &str, b: &str) -> bool {
    let noun = |suffix: &str| {
        [
            "ma", "me", "mak", "mek", "is", "us", "im", "um", "ilma", "ulma", "ilme", "ulme",
        ]
        .iter()
        .any(|s| suffix.strip_prefix(s).is_some_and(noun_ending))
    };
    (VERBS.contains(&a) && (noun(b) || VERBS.contains(&b))) || (VERBS.contains(&b) && noun(a))
}

pub(super) fn finite_verb(word: &str) -> bool {
    VERBS
        .iter()
        .any(|suffix| word.len() >= 4 + suffix.len() && word.ends_with(suffix))
}

/// Keep modifiers as well as the noun in a short Turkish question.
/// Matching "menu" and "colour" alone would conflate title and background.
pub(super) fn subject<'a>(parts: &[&'a str]) -> Vec<&'a str> {
    let mut head: Vec<&str> = Vec::new();
    let mut terms = parts.iter().copied();
    while let Some(word) = terms.next() {
        if matches!(
            word,
            "kac"
                | "kacti"
                | "kaca"
                | "kacta"
                | "ne"
                | "nedir"
                | "neydi"
                | "hangi"
                | "hangisi"
                | "neresi"
                | "nerede"
                | "hatirlatir"
                | "hatirlatabilir"
        ) {
            if word == "hangi"
                && let Some(attribute) = terms.next()
            {
                head.push(attribute);
            }
            // An introductory time clause may refer to a different
            // environment. Keep its words for ranking, not as hard constraints.
            if let Some(i) = head.windows(2).position(|p| {
                p[1] == "once" && (p[0].ends_with("madan") || p[0].ends_with("meden"))
            }) {
                head.drain(..i + 2);
            }
            // A long preamble need not describe the subject. Keep an
            // explicit "which <property>" or a measured amount anchored.
            let extended = head.len() > 6;
            let vocab = super::words();
            head.retain(|w| !vocab.filler.contains(w) && !vocab.stop.contains(w));
            if extended && word != "hangi" && !matches!(word, "kac" | "kaca" | "kacti") {
                return Vec::new();
            }
            return if (3..=6).contains(&head.len()) {
                head
            } else {
                Vec::new()
            };
        }
        if word.chars().count() >= 3
            && !matches!(
                word,
                "icin" | "bir" | "bana" | "bizim" | "acaba" | "etmek" | "yapmak" | "kalma" | "son"
            )
        {
            head.push(word);
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_spellings_survive_parsing_and_prefix_conflicts() {
        let mut custom = Phrases::default();
        for line in TURKISH.lines {
            assert_eq!(
                forms::parse(line).count(),
                line.split_whitespace().count(),
                "{line}"
            );
            custom.insert(line, false);
        }
        let input =
            super::super::fold("En az bir not alıyor izin aldı kısıtlı kişi seçenek geçmemeli");
        for rules in [Phrases::relations(TURKISH.lines), custom] {
            assert_eq!(
                rules.tokens(&input, true).collect::<Vec<_>>(),
                [
                    "minimum", "skip", "record", "approve", "limit", "people", "variant", "maximum"
                ]
            );
        }
    }

    #[test]
    fn preset_and_custom_rules_match_in_the_same_order() {
        for index in [&BUILTIN, &COMBINED, &TURKISH] {
            let preset = Phrases::relations(index.lines);
            assert!(preset.index.is_some());
            let mut custom = Phrases::default();
            for line in index.lines {
                custom.insert(line, false);
            }
            for name in index.names {
                assert!(custom.contains(name) && preset.contains(name));
            }
            for key in 0..index.buckets.len() {
                assert_eq!(
                    custom.by_start.get(&key).map_or(&[][..], Vec::as_slice),
                    index.forms(key).collect::<Vec<_>>()
                );
            }
        }
        let mut rules = TURKISH.lines.to_vec();
        rules.push("shade renk*");
        let changed = Phrases::relations(&rules);
        assert!(changed.index.is_none());
        assert_eq!(changed.tokens("renkli", true).next(), Some("shade"));
        assert_eq!(changed.tokens("renk2", true).next(), Some("renk2"));
    }
}
