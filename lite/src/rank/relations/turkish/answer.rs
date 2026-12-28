//! The question word identifies the missing value. A close match to the
//! description of the subject cannot supply that value by itself.
use super::{aligned, attribute, dictionary, is_color, tokens, values};

#[derive(Clone, Copy)]
pub(super) enum Request {
    Other,
    Amount(Option<&'static str>),
    Items,
    Position,
    Distance,
    Duty,
    Reason,
    Clock,
    Month,
    Color,
}

impl Request {
    pub(super) fn from(input: &str) -> Self {
        let mut previous = "";
        let mut request = Self::Other;
        let mut terms = tokens(input).peekable();
        while let Some(w) = terms.next() {
            match (previous, w) {
                (_, "kacta" | "kactan" | "kactaydi") | ("saat", "kac" | "kacti" | "kaca") => {
                    return Self::Clock;
                }
                (_, "neresi" | "neresinde" | "nerede" | "nerde" | "nereye" | "neresine") => {
                    return Self::Position;
                }
                ("mesafe" | "mesafesi" | "uzaklik" | "uzakligi", "ne" | "nedir" | "neydi") => {
                    return Self::Distance;
                }
                (_, "neden" | "niye" | "nicin") => return Self::Reason,
                ("kimin", "gorevi" | "isi" | "sorumlulugu") => return Self::Duty,
                ("hangi", "saat" | "saatte") => return Self::Clock,
                ("hangi", "ay" | "ayda" | "ayin") => return Self::Month,
                ("hangi" | "ne", "renk" | "rengi" | "renkte" | "renkten" | "renge") => {
                    return Self::Color;
                }
                ("rengi" | "renk", "ne" | "nedir" | "neydi" | "hangisi") => return Self::Color,
                (_, "kac" | "kacti" | "kacar" | "kaciydi") | ("ne", "kadar" | "kadardi") => {
                    request = match terms.peek() {
                        Some(&("tane" | "adet")) => Self::Items,
                        next => Self::Amount(next.and_then(|s| unit(s))),
                    }
                }
                _ => (),
            }
            previous = w;
        }
        request
    }

    pub(super) fn requires_number(self) -> bool {
        matches!(self, Self::Amount(_) | Self::Items)
    }

    pub(super) fn is_position(self) -> bool {
        matches!(self, Self::Position)
    }

    pub(super) fn month(self) -> bool {
        matches!(self, Self::Month)
    }

    // A color already used to identify the subject cannot also be
    // the only evidence for the color of a different object.
    pub(super) fn echoes_color(self, query: &[&str], doc: &[&str], text: &str) -> bool {
        matches!(self, Self::Color)
            && !doc.contains(&"color")
            && !hex_color(text)
            && doc
                .iter()
                .filter(|s| is_color(s))
                .all(|s| query.iter().any(|q| aligned(q, s)))
    }

    pub(super) fn missing(self, doc: &[&str], text: &str, counted: Option<&str>) -> bool {
        match self {
            Self::Other | Self::Position => false,
            Self::Distance => !doc.iter().any(|s| *s == "unit" || super::axis(s)),
            Self::Duty => {
                !doc.iter()
                    .any(|s| matches!(*s, "role" | "task" | "approve" | "people"))
                    && !tokens(text).any(|s| {
                        matches!(s, "tarafindan" | "yonetici" | "ekip")
                            || s.ends_with("cisi")
                            || s.ends_with("cusu")
                    })
            }
            Self::Reason => {
                !doc.contains(&"cause")
                    && !tokens(text).any(|s| {
                        matches!(
                            s,
                            "icin"
                                | "diye"
                                | "dolayi"
                                | "cunku"
                                | "amaciyla"
                                | "yuzunden"
                                | "oturu"
                        ) || s.len() >= 6
                            && (s.ends_with("ince")
                                || s.ends_with("inca")
                                || s.ends_with("unca")
                                || s.ends_with("unce"))
                            || s.ends_with("digindan")
                            || s.ends_with("dugundan")
                    })
            }
            Self::Clock => !clock(text),
            Self::Month => !tokens(text).any(|w| attribute(w, month)),
            Self::Color => !doc.iter().any(|s| *s == "color" || is_color(s)) && !hex_color(text),
            Self::Items => {
                !amount(text, counted)
                    || counted.is_none()
                        && doc
                            .iter()
                            .any(|s| matches!(*s, "duration" | "money" | "mass" | "unit"))
                        && !doc.contains(&"count")
            }
            Self::Amount(unit_name) => {
                !amount(text, counted)
                    || unit_name.is_some_and(|label| !tokens(text).any(|w| unit(w) == Some(label)))
            }
        }
    }
}

// The ordinal in "ilk turda kaçıncı" identifies the round. It does
// not itself supply the missing rank.
pub(super) fn ordinal(input: &[&str], text: &str) -> bool {
    // The nth occurrence can also be written as a repetition threshold.
    if tokens(text).zip(tokens(text).skip(1)).any(|(n, t)| {
        (quantity(n) || values::numeric(n) || matches!(n, "bir" | "on"))
            && matches!(t, "kez" | "defa" | "kere")
    }) {
        return true;
    }
    tokens(text).any(|word| {
        if input.contains(&word) {
            return false;
        }
        // The final consonant of "dört" softens in "dördüncü".
        ["inci", "uncu", "nci", "ncu"].iter().any(|ending| {
            word.strip_suffix(ending).is_some_and(|root| {
                !root.is_empty() && values::numeric(root)
                    || matches!(root, "dord" | "bir" | "on" | "yuz")
            })
        }) || matches!(word, "ilk" | "son" | "sonuncu")
    }) || text.split_whitespace().any(|word| {
        word.strip_suffix('.')
            .is_some_and(|s| s.parse::<u32>().is_ok())
            || word.split_once(['\'', '’']).is_some_and(|(n, s)| {
                n.parse::<u32>().is_ok() && matches!(s, "inci" | "uncu" | "nci" | "ncu")
            })
    })
}

pub(super) fn fraction(text: &str) -> bool {
    tokens(text).any(|s| {
        matches!(
            s,
            "yariya"
                | "yarisi"
                | "yarisina"
                | "yarisini"
                | "yarisinda"
                | "yarisindan"
                | "yarisiyla"
                | "ceyregi"
                | "ceyregini"
                | "ceyregine"
        )
    })
}

// A number next to a measurement cannot by itself supply a date.
// Recognize inflected days, named months and delimited numeric dates.
pub(super) fn calendar(text: &str, doc: &[&str]) -> bool {
    if doc.iter().any(|s| {
        matches!(
            *s,
            "day" | "week" | "weekend" | "weekday" | "after" | "before" | "business" | "date"
        )
    }) {
        return true;
    }
    let mut previous = "";
    for s in tokens(text) {
        if attribute(s, values::weekday)
            || attribute(s, |d| matches!(d, "cumartesi" | "pazar"))
            || matches!(s, "dun" | "yarin" | "bugun" | "ertesi" | "gun")
            || attribute(s, month) && previous.parse::<u8>().is_ok_and(|n| (1..=31).contains(&n))
        {
            return true;
        }
        previous = s;
    }
    text.split_whitespace().any(|s| {
        let mut parts = s
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .split(['/', '.', '-']);
        let (Some(a), Some(b), Some(c)) = (parts.next(), parts.next(), parts.next()) else {
            return false;
        };
        let last = c.trim_end_matches(|c: char| !c.is_ascii_digit());
        let within = |s: &str, max| s.parse::<u16>().is_ok_and(|n| (1..=max).contains(&n));
        within(b, 12)
            && (a.len() == 4 && within(a, 9999) && within(last, 31)
                || within(a, 31) && matches!(last.len(), 2 | 4) && within(last, 9999))
    })
}

pub(super) fn month(s: &str) -> bool {
    matches!(
        s,
        "ocak"
            | "subat"
            | "mart"
            | "nisan"
            | "mayis"
            | "haziran"
            | "temmuz"
            | "agustos"
            | "eylul"
            | "ekim"
            | "kasim"
            | "aralik"
    )
}

fn hex_color(text: &str) -> bool {
    text.split('#').skip(1).any(|tail| {
        let n = tail.bytes().take_while(u8::is_ascii_hexdigit).count();
        matches!(n, 3 | 4 | 6 | 8) && !tail[n..].starts_with(char::is_alphanumeric)
    })
}

pub(super) fn clock(text: &str) -> bool {
    if values::clock(text) {
        return true;
    }
    let mut prev = "";
    for w in tokens(text) {
        if matches!(w, "ogle" | "oglen" | "geceyarisi")
            || prev == "saat"
                && (w.parse::<u8>().is_ok_and(|hour| hour < 24)
                    || attribute(w, |s| {
                        matches!(
                            s,
                            "bir"
                                | "iki"
                                | "uc"
                                | "dort"
                                | "bes"
                                | "alti"
                                | "yedi"
                                | "sekiz"
                                | "dokuz"
                                | "on"
                                | "onbir"
                                | "oniki"
                        )
                    }))
        {
            return true;
        }
        prev = w;
    }
    false
}

// Return the original measurement. Compatible metric scales can establish
// the same property, but never substitute a mass for a length or an area.
fn unit(s: &str) -> Option<&'static str> {
    let w = s.trim_start_matches(|c: char| c.is_ascii_digit());
    const UNITS: &[(&str, &str, &str)] = &[
        ("m2", "metrekare", "area"),
        ("mm", "milimetre", "length"),
        ("cm", "santim", "length"),
        ("km", "kilometre", "length"),
        ("m", "metre", "length"),
        ("kb", "kilobayt", "bytes"),
        ("mb", "megabayt", "bytes"),
        ("gb", "gigabayt", "bytes"),
        ("kg", "kilo", "mass"),
        ("g", "gram", "mass"),
        ("mg", "miligram", "mass"),
        ("ml", "mililitre", "volume"),
        ("l", "litre", "volume"),
        ("sn", "saniye", "seconds"),
        ("dk", "dakika", "minutes"),
        ("sa", "saat", "hours"),
    ];
    UNITS
        .iter()
        .find_map(|&(label, long, kind)| (w == label || w.starts_with(long)).then_some(kind))
}

// "Bir" is also an article, "altı" a position and folded "ön" a direction.
// Bind these spellings to the counted noun or a measurement, not any subject.
pub(super) fn amount(text: &str, counted: Option<&str>) -> bool {
    let mut iter = tokens(text).peekable();
    while let Some(s) = iter.next() {
        if matches!(s, "bir" | "alti" | "on" | "yuz") {
            if let Some(&next) = iter.peek()
                && let Some(word) = dictionary().tokens(next, true).next()
                && (counted.is_some_and(|noun| aligned(noun, word))
                    || matches!(
                        word,
                        "duration"
                            | "unit"
                            | "count"
                            | "money"
                            | "mass"
                            | "week"
                            | "month"
                            | "year"
                            | "times"
                    )
                    || matches!(
                        next,
                        "gece"
                            | "karis"
                            | "adim"
                            | "ayak"
                            | "parmak"
                            | "sene"
                            | "yudum"
                            | "avuc"
                            | "cimdik"
                            | "tutam"
                            | "kasik"
                            | "bardak"
                            | "damla"
                            | "kase"
                            | "ay"
                            | "yil"
                            | "yuz"
                            | "bin"
                            | "milyon"
                            | "milyar"
                            | "adet"
                            | "kez"
                    )
                    || s != "bir" && quantity(next))
            {
                return true;
            }
        } else if quantity(s) {
            // Do not turn the numeric component of an identifier (e.g. ISO-9001)
            // into an unrelated quantity.
            let start = s.as_ptr().addr() - text.as_ptr().addr();
            if text[..start]
                .strip_suffix('-')
                .is_none_or(|p| !p.ends_with(char::is_alphabetic))
            {
                return true;
            }
        }
    }
    false
}

fn quantity(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit())
        || matches!(
            s,
            "sifir"
                | "iki"
                | "uc"
                | "dort"
                | "bes"
                | "yedi"
                | "sekiz"
                | "dokuz"
                | "yirmi"
                | "otuz"
                | "kirk"
                | "elli"
                | "altmis"
                | "yetmis"
                | "seksen"
                | "doksan"
                | "bin"
                | "milyon"
                | "yarim"
                | "ceyrek"
                | "bucuk"
                | "birer"
                | "ikiser"
                | "ucer"
                | "dorder"
                | "beser"
                | "altisar"
                | "yediser"
                | "sekizer"
                | "dokuzar"
                | "onar"
                | "cift"
                | "sinirsiz"
                | "ucretsiz"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_must_have_the_requested_kind_and_unit() {
        for (question, good, bad) in [
            ("hangi ay", "eylulde", "23 kutu"),
            ("kacta", "saat beste", "bes saat"),
            ("kacta", "18:25", "28:25"),
            ("kac cm", "14 santimetre", "14 mililitre"),
            ("kac metre", "12cm", "12 metrekare"),
            ("kac kilobayt", "12 kb", "12 kilo"),
            ("kac gram", "12 kilogram", "12 santimetre"),
            ("kac tane", "ikiser paket", "utf-8 karakter"),
            ("hangi renk", "#03afce", "#23 numara"),
            ("ne renk", "mavidir", "mavilik"),
            ("neden", "korumak icin", "kutuda"),
        ] {
            let request = Request::from(question);
            assert!(!request.missing(&[good], good, None), "{question} / {good}");
            assert!(request.missing(&[bad], bad, None), "{question} / {bad}");
        }
    }

    #[test]
    fn ambiguous_number_words_need_an_object() {
        for (word, subject, other) in [
            ("bir", "bardak", "gunluk"),
            ("alti", "cicek", "cizili"),
            ("on", "tabak", "taraf"),
        ] {
            assert!(amount(&format!("{word} {subject}"), Some(subject)));
            assert!(!amount(&format!("{word} {other}"), Some(subject)));
        }
    }

    #[test]
    fn a_calendar_date_cannot_be_inferred_from_a_quantity() {
        for day in [
            "cuma",
            "pazartesiye",
            "yarin",
            "12 ekim'de",
            "2027-05-03",
            "19.08.26",
            "3/1/2027",
        ] {
            assert!(calendar(day, &[]), "{day}");
        }
        for fragment in [
            "saat 19.30",
            "85 santime",
            "6 urun",
            "20 ml",
            "25-03-2",
            "43.14.27",
        ] {
            assert!(!calendar(fragment, &[]), "{fragment}");
        }
    }
}
