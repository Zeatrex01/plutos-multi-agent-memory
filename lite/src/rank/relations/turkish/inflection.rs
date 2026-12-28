//! Test two folded spellings for a common stem. Analyze endings only at
//! plausible split points, keeping noun and verb inflection separate. No
//! expansion of the on-disk index, and no derivational prefix matching.

fn vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn cases(end: &str) -> bool {
    matches!(
        end,
        "" | "a"
            | "e"
            | "i"
            | "u"
            | "in"
            | "un"
            | "da"
            | "de"
            | "ta"
            | "te"
            | "dan"
            | "den"
            | "tan"
            | "ten"
            | "la"
            | "le"
            | "daki"
            | "deki"
            | "taki"
            | "teki"
            | "dir"
            | "dur"
            | "tir"
            | "tur"
    )
}

fn after_vowel(s: &str) -> bool {
    matches!(
        s,
        "" | "ya"
            | "ye"
            | "yi"
            | "yu"
            | "nin"
            | "nun"
            | "yla"
            | "yle"
            | "da"
            | "de"
            | "dan"
            | "den"
            | "daki"
            | "deki"
            | "dir"
            | "dur"
    )
}

fn noun(end: &str, after: bool) -> bool {
    // Plural, then possessive, then case. The third person possessed
    // form takes a buffer n (kutusu-n-da).
    let plural = end.strip_prefix("lar").or_else(|| end.strip_prefix("ler"));
    let after = after && plural.is_none();
    let s = plural.unwrap_or(end);
    let (ordinary, third): (&[&str], &[&str]) = if after {
        if after_vowel(s) {
            return true;
        }
        (&["m", "n", "miz", "muz", "niz", "nuz"], &["si", "su"])
    } else {
        if cases(s) {
            return true;
        }
        (
            &["im", "um", "in", "un", "imiz", "umuz", "iniz", "unuz"],
            &["i", "u"],
        )
    };
    ordinary
        .iter()
        .any(|p| s.strip_prefix(p).is_some_and(cases))
        || third.iter().any(|p| {
            s.strip_prefix(p).is_some_and(|rest| {
                matches!(
                    rest,
                    "" | "na"
                        | "ne"
                        | "ni"
                        | "nu"
                        | "nin"
                        | "nun"
                        | "nda"
                        | "nde"
                        | "ndan"
                        | "nden"
                        | "ndaki"
                        | "ndeki"
                        | "yla"
                        | "yle"
                        | "dir"
                        | "dur"
                )
            })
        })
}

fn personal(end: &str) -> bool {
    matches!(
        end,
        "" | "im"
            | "um"
            | "sin"
            | "sun"
            | "iz"
            | "uz"
            | "siniz"
            | "sunuz"
            | "lar"
            | "ler"
            | "dir"
            | "dur"
            | "tir"
            | "tur"
    )
}

fn past(s: &str) -> bool {
    ["di", "du", "ti", "tu", "sa", "se"].iter().any(|tense| {
        s.strip_prefix(tense)
            .is_some_and(|p| matches!(p, "" | "m" | "n" | "k" | "niz" | "nuz" | "lar" | "ler"))
    })
}

fn verb(s: &str) -> bool {
    if past(s)
        || matches!(
            s,
            "ip" | "up"
                | "arak"
                | "erek"
                | "inca"
                | "ince"
                | "unca"
                | "unce"
                | "in"
                | "un"
                | "iniz"
                | "unuz"
                | "sin"
                | "sun"
                | "alim"
                | "elim"
                | "ayim"
                | "eyim"
                | "ken"
                | "incaya"
                | "inceye"
                | "uncaya"
                | "unceye"
                | "tikca"
                | "tikce"
                | "tukca"
                | "tukce"
                | "dikca"
                | "dikce"
                | "dukca"
                | "dukce"
        )
    {
        return true;
    }
    if ["mali", "meli", "makta", "mekte"].iter().any(|p| {
        s.strip_prefix(p).is_some_and(|rest| {
            personal(rest)
                || matches!(rest, "yim" | "yiz")
                || rest.strip_prefix('y').is_some_and(past)
        })
    }) {
        return true;
    }
    if [
        "iyor", "uyor", "yor", "ar", "er", "ir", "ur", "r", "mis", "mus", "acak", "ecek", "acag",
        "eceg",
    ]
    .iter()
    .any(|tense| {
        s.strip_prefix(tense)
            .is_some_and(|p| personal(p) || past(p) || p == "ken")
    }) {
        return true;
    }
    // Verbal nouns and participles can themselves be possessed and declined.
    [
        "ma", "me", "mak", "mek", "is", "us", "dik", "duk", "tik", "tuk", "dig", "dug", "tig",
        "tug", "an", "en", "acak", "ecek", "acag", "eceg",
    ]
    .iter()
    .any(|p| {
        s.strip_prefix(p)
            .is_some_and(|t| noun(t, vowel(p.as_bytes()[p.len() - 1])))
    })
}

// Vowel-final stems take a buffer y (bekle-y-en) or a passive n
// (bekle-n-di). Never treat -in/-un as a general reflexive stem extension:
// unrelated verbs such as düşmek and düşünmek would then coincide.
fn verbal(s: &str, last: u8) -> bool {
    let after_vowel = vowel(last);
    if after_vowel {
        if s.starts_with('t') || s.as_bytes().first().is_some_and(|c| vowel(*c)) {
            return false;
        }
        if matches!(last, b'a' | b'e')
            && let Some(passive) = s.strip_prefix('n')
        {
            return verb(passive);
        }
    }
    let rest = if after_vowel && !s.starts_with("yor") {
        s.strip_prefix('y').unwrap_or(s)
    } else {
        s
    };
    verb(rest)
        || ["il", "ul", "abil", "ebil"]
            .iter()
            .any(|p| rest.strip_prefix(p).is_some_and(verb))
}

// Match a full inflection, including the loss of the stem vowel in
// "başlıyor". A literal prefix is insufficient ("açık", "altında").
pub(super) fn form_of(word: &str, root: &str) -> bool {
    if let Some(rest) = word.strip_prefix(root) {
        return rest.is_empty() || verbal(rest, root.as_bytes()[root.len() - 1]);
    }
    root.strip_suffix(['a', 'e']).is_some_and(|stem| {
        word.strip_prefix(stem)
            .is_some_and(|s| (s.starts_with("iyor") || s.starts_with("uyor")) && verb(s))
    })
}

// Work on the original forms, before the word file can discard a light
// verb. A note that mentions both operations supports either direction.
pub(super) fn opposing_actions(question: &[&str], text: &str) -> bool {
    const CONTRASTS: &[(&[&str], &[&str])] = &[
        (&["ac"], &["kapa", "kapat"]),
        (&["basla", "baslat"], &["bit", "bitir", "sonlan"]),
        (&["artir", "yukselt"], &["azalt", "dusur"]),
        (&["onayla"], &["reddet", "redded"]),
    ];
    let pickup = |s: &str| form_of(s, "topla") || form_of(s, "toplan");
    let collect = question.iter().any(|s| pickup(s))
        || question.iter().any(|s| matches!(*s, "nereden" | "kimden"))
            && question.iter().any(|s| form_of(s, "al"));
    let delivery = |s: &str| form_of(s, "birak");
    let drop = question.iter().any(|s| delivery(s));
    if collect != drop && !question.contains(&"teslim") {
        let picked = super::tokens(text).any(pickup);
        let left = super::tokens(text).any(delivery);
        if picked != left && picked != collect && !super::tokens(text).any(|t| t == "teslim") {
            return true;
        }
    }
    let found = |s: &str, forms: &[&str]| forms.iter().any(|root| form_of(s, root));
    CONTRASTS.iter().any(|&(a, b)| {
        let left = question.iter().any(|w| found(w, a));
        let right = question.iter().any(|w| found(w, b));
        if left == right {
            return false;
        }
        let (asked, opposite) = if left { (a, b) } else { (b, a) };
        super::tokens(text).any(|w| found(w, opposite))
            && !super::tokens(text).any(|w| found(w, asked))
    })
}

fn same_endings(a: &str, b: &str, last: u8) -> bool {
    noun(a, vowel(last)) && noun(b, vowel(last))
        || (a.is_empty() || verbal(a, last)) && (b.is_empty() || verbal(b, last))
}

fn softened(x: u8, y: u8) -> bool {
    matches!((x, y), (b't', b'd') | (b'k', b'g') | (b'p', b'b'))
}

fn changes(base: &str, other: &str) -> bool {
    let (Some(&x), Some(&y)) = (base.as_bytes().first(), other.as_bytes().first()) else {
        return false;
    };
    // Consonant softening only before a vowel, e.g. kağıt/kağıdı.
    if softened(x, y)
        && other.as_bytes().get(1).is_some_and(|v| vowel(*v))
        && same_endings(&base[1..], &other[1..], x)
    {
        return true;
    }
    // The stem vowel can disappear before a progressive suffix: başla/başlıyor.
    if matches!(x, b'a' | b'e') && (other.starts_with("iyor") || other.starts_with("uyor")) {
        return (base.len() == 1 || verbal(&base[1..], x)) && verb(other);
    }
    // High vowel loss can coincide with softening (isim/ismi, kayıt/kaydı).
    matches!(x, b'i' | b'u')
        && base
            .as_bytes()
            .get(1)
            .is_some_and(|&c| c == y || softened(c, y))
        && !vowel(y)
        && other.as_bytes().get(1).is_some_and(|v| vowel(*v))
        && noun(&base[2..], false)
        && noun(&other[1..], false)
}

pub(super) fn matches(a: &str, b: &str) -> bool {
    if a.len().min(b.len()) < 3
        || a.as_bytes()[..2] != b.as_bytes()[..2]
        || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_alphabetic())
    {
        return false;
    }
    let shared = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[shared..], &b[shared..]);
    changes(x, y)
        || changes(y, x)
        || (3..=shared)
            .rev()
            .take(5)
            .any(|i| same_endings(&a[i..], &b[i..], a.as_bytes()[i - 1]))
}

// Compare complete finite endings before aliases hide an auxiliary verb.
// The negative marker can also undo consonant softening (ediyor/etmiyor).
fn negates(negative: &str, positive: &str) -> bool {
    if negative.len() < 5 || !negative.is_ascii() || !positive.is_ascii() {
        return false;
    }
    negative.match_indices('m').any(|(i, _)| {
        if i < 2 || i > positive.len() {
            return false;
        }
        let (stem, neg) = negative.split_at(i);
        let (other, pos) = positive.split_at(i);
        if stem != other
            && !(stem[..i - 1] == other[..i - 1]
                && softened(stem.as_bytes()[i - 1], other.as_bytes()[i - 1]))
        {
            return false;
        }
        match neg {
            "mamis" | "memis" => matches!(pos, "mis" | "mus"),
            "mayan" | "meyen" => matches!(pos, "an" | "en" | "yan" | "yen"),
            "maz" | "mez" => matches!(pos, "ar" | "er" | "ir" | "ur" | "r"),
            _ if neg.starts_with("miyor") || neg.starts_with("muyor") => {
                (pos.starts_with("iyor") || pos.starts_with("uyor") || pos.starts_with("yor"))
                    && verb(&neg[1..])
                    && verb(pos)
            }
            _ if neg.starts_with("ma") || neg.starts_with("me") => past(&neg[2..]) && past(pos),
            _ => false,
        }
    })
}

pub(super) fn polarity(question: &[&str], text: &str) -> bool {
    super::tokens(text).any(|v| {
        !question.contains(&v)
            && question.iter().any(|q| {
                q.as_bytes().first() == v.as_bytes().first() && (negates(q, v) || negates(v, q))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::{matches, polarity};
    use crate::rank::fold;

    #[test]
    fn complete_noun_and_verb_endings_work_in_both_directions() {
        for (plain, inflected) in [
            ("kitap", "kitabımızdan"),
            ("kalemleri", "kalemlerinizdeki"),
            ("kutu", "kutusunun"),
            ("köprü", "köprülerimizden"),
            ("isim", "ismi"),
            ("kayıt", "kaydını"),
            ("kayıp", "kaybını"),
            ("başladı", "başlıyoruz"),
            ("beklemek", "beklendi"),
            ("düzeltildi", "düzelteceğiz"),
            ("çalışmak", "çalışmalıyız"),
            ("durdurulacak", "durdurduk"),
        ] {
            let (a, b) = (fold(plain), fold(inflected));
            assert!(matches(&a, &b) && matches(&b, &a), "{plain} / {inflected}");
        }
    }

    #[test]
    fn finite_negation_survives_aliases() {
        for (a, b) in [
            ("etmiyoruz", "ediyoruz"),
            ("almiyor", "aliyor"),
            ("gelmedi", "geldi"),
            ("yapmayan", "yapan"),
            ("alinmamis", "alinmis"),
            ("surulmemis", "surulmus"),
            ("yapmaz", "yapar"),
        ] {
            assert!(polarity(&[a], b));
            assert!(polarity(&[b], a));
            assert!(!polarity(&[a], a));
        }
        assert!(!polarity(&["yapim"], "yapiyor"));
        assert!(!polarity(&["almiyor"], "geliyor"));
    }

    #[test]
    fn similar_spelling_is_insufficient() {
        for (a, b) in [
            ("düşmek", "düşünmek"),
            ("bulduk", "bulunduk"),
            ("ayırmak", "ayrıldık"),
            ("anlamak", "anlatmak"),
            ("işçi", "işlem"),
            ("öğretmen", "öğrenci"),
            ("çalışıyor", "çalışmıyor"),
            ("yapıldı", "yapılmadı"),
            ("kitap", "kitap2"),
            ("harf", "harfçik"),
            ("a", "abc"),
            ("", ""),
        ] {
            let (a, b) = (fold(a), fold(b));
            assert!(!matches(&a, &b) && !matches(&b, &a), "{a} / {b}");
        }
    }
}
