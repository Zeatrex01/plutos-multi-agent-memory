//! An optional, bounded pass for short questions about standing project choices.
//! Search only active local decisions, require all topic words and abstain on ties.
//! The search index and literal keyword / archive queries keep their old meanings.
use super::{fold, phrases::Phrases, relations, tokens, words};
use std::{collections::HashMap, sync::OnceLock};

struct Vocabulary {
    terms: Phrases,
    values: HashMap<&'static str, Vec<&'static str>>,
}
fn lexicon() -> &'static Vocabulary {
    static MAP: OnceLock<Vocabulary> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut terms = Phrases::default();
        let mut values: HashMap<_, Vec<_>> = HashMap::new();
        for line in include_str!("preference_en.txt").lines().chain(
            include_str!("preference_tr.txt")
                .lines()
                .filter(|_| !words().turkish.is_empty()),
        ) {
            if let Some(rest) = line.strip_prefix("value ") {
                let mut items = rest.split_whitespace();
                if let Some(key) = items.next() {
                    values.entry(key).or_default().extend(items);
                }
            } else {
                terms.add(line)
            }
        }
        Vocabulary { terms, values }
    })
}
fn fields(text: &str, question: bool) -> Vec<&str> {
    let mut v = Vec::new();
    for word in lexicon().terms.tokens(text, true) {
        if word == "grammar" || v.contains(&word) {
            continue;
        }
        v.push(word);
    }
    if question {
        if v.contains(&"retry") && v.contains(&"count") {
            v.retain(|w| !matches!(*w, "times" | "time"));
        }
        if v.contains(&"discount") || v.contains(&"ratio") || v.contains(&"score") {
            v.retain(|w| !matches!(*w, "kac" | "kadar" | "how" | "much"));
        }

        // Only collapse an explicit comparison of two indentation styles.
        if v.contains(&"indentation") && v.contains(&"spaces") && v.contains(&"or") {
            v.retain(|w| !matches!(*w, "or" | "spaces"));
        }
        if v.contains(&"packages") {
            v.retain(|w| !matches!(*w, "install" | "installation") && !w.starts_with("kuruyor"));
        }
        if v.contains(&"test") || v.contains(&"runner") {
            v.retain(|w| !matches!(*w, "run" | "suite") && !w.starts_with("calistir"));
        }
        if v.contains(&"branch") && v.contains(&"git") {
            v.retain(|w| *w != "git")
        }
        if v.contains(&"demo") && v.contains(&"data") {
            v.retain(|w| *w != "data");
            v.push("dataset")
        }
        if v.contains(&"paper") {
            v.retain(|w| !matches!(*w, "print" | "printing" | "basalim" | "belgeyi"))
        }
        if v.contains(&"format") {
            v.retain(|w| *w != "up" && *w != "file")
        }
    } else {
        if v.contains(&"retry") && v.contains(&"times") {
            v.push("count");
        }
        // A value can identify a property. The reverse is deliberately false:
        // knowing that a currency is mentioned does not establish which one.
        for (name, values) in &lexicon().values {
            if !v.contains(name) && tokens(text).any(|w| values.contains(&w)) {
                v.push(*name)
            }
        }
    }
    v
}

pub(crate) struct Preference<'a> {
    words: Vec<&'a str>,
    query: &'a str,
}
impl<'a> Preference<'a> {
    pub fn new(query: &'a str, folded: &'a str) -> Option<Self> {
        if query.len() > 300
            || query.contains(['\n', '/', '\\', '`'])
            || query.matches('?').count() > 1
            || query.chars().any(char::is_numeric)
        {
            return None;
        }
        let terms = fields(folded, true);
        let specific = terms.iter().any(|w| {
            matches!(
                *w,
                "packages"
                    | "indentation"
                    | "commitmessage"
                    | "changelog"
                    | "screenshot"
                    | "runner"
                    | "reply"
                    | "timezone"
                    | "deadline"
                    | "paper"
                    | "filename"
                    | "meetingnote"
                    | "brandcolor"
            )
        });
        if terms.is_empty() || terms.len() > 10 || (!specific && terms.len() < 2) {
            return None;
        }
        Some(Self {
            words: terms,
            query,
        })
    }
    /// Select by recognized subjects or values. For an unfamiliar topic
    /// include bounded word prefixes too. The complete words and their
    /// grammatical endings must still match in the returned excerpt.
    pub fn candidates(&self) -> String {
        let table = lexicon();
        let mut clauses = Vec::new();
        for word in &self.words {
            table.terms.alternatives(word, &mut clauses);
            if !table.terms.contains(word) && word.len() >= 4 && word.is_ascii() {
                let n = word.len().min(5);
                clauses.push(format!("\"{}\"*", &word[..n]));
            }
            if let Some(values) = table.values.get(word) {
                clauses.extend(values.iter().map(|v| format!("\"{v}\"")));
            }
        }
        clauses.sort_unstable();
        clauses.dedup();
        clauses.join(" OR ")
    }
    pub fn accepts(&self, text: &str) -> bool {
        if !relations::names_match(self.query, text) || !evidence(&fold(self.query), text) {
            return false;
        }
        let folded = fold(text);
        let mut doc = fields(&folded, false);
        // A named locality followed by "time" can stand in for a zone.
        // A bare time of day is insufficient.
        if self.words.contains(&"timezone")
            && !doc.contains(&"timezone")
            && tokens(text).collect::<Vec<_>>().windows(2).any(|p| {
                p[0].len() >= 3
                    && p[0].starts_with(char::is_uppercase)
                    && p[1].eq_ignore_ascii_case("time")
                    && !matches!(
                        fold(p[0]).as_str(),
                        "local"
                            | "our"
                            | "each"
                            | "system"
                            | "current"
                            | "the"
                            | "start"
                            | "end"
                            | "every"
                            | "total"
                            | "this"
                            | "real"
                    )
            })
        {
            doc.push("timezone");
        }
        let scope = |w: &str| {
            matches!(
                w,
                "production"
                    | "staging"
                    | "desktop"
                    | "mobile"
                    | "android"
                    | "ios"
                    | "windows"
                    | "linux"
                    | "macos"
                    | "web"
                    | "frontend"
                    | "backend"
                    | "client"
                    | "server"
                    | "internal"
                    | "external"
                    | "public"
                    | "private"
                    | "daily"
                    | "weekly"
                    | "monthly"
                    | "gunluk"
                    | "haftalik"
                    | "aylik"
            )
        };
        if doc.iter().any(|w| scope(w) && !self.words.contains(w)) {
            return false;
        }
        let mut strong = 0;
        let mut related = 0;
        let mut omitted = 0;
        for w in &self.words {
            if doc.contains(w)
                || (!lexicon().terms.contains(w)
                    && !scope(w)
                    && doc
                        .iter()
                        .any(|other| !lexicon().terms.contains(other) && relations::same(w, other)))
            {
                strong += 1;
                continue;
            }
            if scope(w) || required(w) {
                return false;
            }
            // A related term never establishes a match on its own. Require
            // an independent anchor and at most one expansion per question.
            if w.len() >= 4
                && words().groups.iter().any(|group| {
                    group.len() <= 8
                        && group.contains(w)
                        && doc.iter().any(|v| !scope(v) && group.contains(v))
                })
            {
                related += 1;
            } else if conversational(w) {
                omitted += 1;
            } else {
                return false;
            }
        }
        (strong >= 2 && related <= 1 && omitted <= 2)
            || (strong == 1 && related == 1 && omitted == 0)
            || (strong == 1 && related == 0 && omitted == 0)
    }
}

fn required(word: &str) -> bool {
    matches!(
        word,
        "language"
            | "currency"
            | "timezone"
            | "encoding"
            | "format"
            | "brandcolor"
            | "accent"
            | "color"
            | "font"
            | "deadline"
            | "paper"
            | "size"
            | "height"
            | "width"
            | "weight"
            | "amount"
            | "count"
            | "limit"
            | "frequency"
            | "before"
            | "after"
            | "when"
            | "owner"
            | "why"
            | "who"
            | "where"
            | "date"
            | "duration"
            | "retention"
            | "visibility"
            | "price"
            | "discount"
            | "approval"
            | "platform"
            | "channel"
            | "default"
            | "version"
            | "nerede"
            | "kim"
            | "kac"
            | "nicin"
            | "neden"
            | "sure"
            | "ucret"
            | "saat"
            | "tarih"
            | "boy"
            | "en"
    )
}

/// A framing verb can be absent when two independent subject words agree.
/// Keep qualifiers and change verbs. They can reverse a stored choice.
fn conversational(word: &str) -> bool {
    matches!(
        word,
        "our"
            | "their"
            | "this"
            | "that"
            | "those"
            | "about"
            | "again"
            | "still"
            | "supposed"
            | "meant"
            | "has"
            | "gets"
            | "belongs"
            | "belongs_to"
            | "follow"
            | "goes"
            | "need"
            | "needs"
            | "say"
            | "said"
            | "chosen"
            | "selected"
            | "decided"
            | "decision"
            | "rule"
            | "policy"
            | "convention"
            | "setting"
            | "settings"
            | "preferred"
            | "preference"
            | "choose"
            | "please"
            | "know"
            | "normally"
            | "usually"
            | "every"
            | "biz"
            | "bizde"
            | "bizim"
            | "icin"
            | "gore"
            | "gerek"
            | "lazim"
            | "olsun"
            | "yine"
            | "peki"
            | "genelde"
            | "yapiyoruz"
            | "yapacagiz"
            | "yapacagim"
            | "secelim"
            | "seceyim"
            | "yazayim"
            | "yazmaliyim"
            | "vereyim"
            | "tutalim"
            | "tutayim"
            | "uygulayalim"
            | "hangisiydi"
            | "neydi"
            | "nasil"
            | "hangi"
            | "neyle"
    ) || [
        "konusmustuk",
        "kararlastir",
        "uyguluyor",
        "kullaniyor",
        "seciyor",
        "hazirliyor",
        "yapmali",
        "uygulamali",
        "uygulayacag",
        "koymali",
        "olacakti",
        "olmali",
        "gerekir",
        "gerekiyor",
    ]
    .iter()
    .any(|stem| word.starts_with(stem))
}

/// A matching subject is not enough for an actor or a storage-location
/// question. An instruction to use data does not tell anyone where to find it.
pub fn evidence(question: &str, text: &str) -> bool {
    let actor = tokens(question)
        .any(|s| matches!(s, "who" | "whom" | "kim" | "kimdi" | "kimin" | "kimler"));
    let location = tokens(question).any(|s| matches!(s, "where" | "nerede" | "nereden" | "nerde"))
        && tokens(question).any(|s| {
            matches!(
                s,
                "find"
                    | "locate"
                    | "stored"
                    | "save"
                    | "bulurum"
                    | "bulabilirim"
                    | "sakli"
                    | "saklaniyor"
                    | "tutuyoruz"
            )
        });
    let folded = fold(text);
    if actor {
        let name = tokens(text).enumerate().any(|(pos, w)| {
            w.len() >= 3
                && w.starts_with(char::is_uppercase)
                && !tokens(question).any(|q| q == fold(w))
                && (pos > 0
                    || text.contains(['’', '\''])
                    || w.chars().skip(1).all(char::is_lowercase)
                        && relations::named_actor(question, &folded))
        });
        // A role can name the approver in either voice. A requester
        // standing elsewhere in the sentence need not be the approver.
        let mut approver = false;
        if tokens(question).any(|s| matches!(s, "approve" | "approves")) {
            let d: Vec<_> = tokens(&folded)
                .filter(|w| !matches!(*w, "the" | "s"))
                .collect();
            let source = |p: &[&str]| matches!(p, ["approval" | "approved", "from" | "by"]);
            if d.iter()
                .any(|w| matches!(*w, "not" | "never" | "without" | "no"))
                || !d.windows(2).any(source)
                    && d.windows(2).any(|p| {
                        matches!(
                            p,
                            ["requests" | "requested" | "seeks" | "sought", "approval"]
                        )
                    })
            {
                return false;
            }
            let role = |w: &str| matches!(w, "director" | "officer");
            approver = d
                .windows(2)
                .any(|p| role(p[0]) && matches!(p[1], "approval" | "approves"))
                || d.windows(3).any(|p| source(&p[..2]) && role(p[2]));
        }
        if !name
            && !approver
            && !tokens(&folded).any(|s| {
                matches!(
                    s,
                    "lead"
                        | "team"
                        | "owner"
                        | "admin"
                        | "user"
                        | "author"
                        | "manager"
                        | "reviewer"
                        | "assigned"
                        | "we"
                        | "you"
                        | "i"
                        | "biz"
                        | "sen"
                        | "ben"
                ) || ["sorumlu", "sahib", "ekip", "yonetici", "takim", "kullanici"]
                    .iter()
                    .any(|p| s.starts_with(p))
            })
        {
            return false;
        }
    }
    // Do not lose the qualifier in a noun phrase such as "guest account
    // notifications". A high score for just "account notifications" would
    // describe a different user. Allow real synonyms and inflections.
    let q = fields(question, true);
    let doc = fields(&folded, false);
    let matches = |term: &str| doc.iter().any(|word| relations::same(term, word));
    let subject = q.strip_prefix(&["count"]).unwrap_or(&q);
    if let [head, noun, rest @ ..] = subject
        && head.len() >= 3
        && !conversational(head)
        && !matches!(*head, "why")
        && !["what type of ", "what kind of ", "what level of "]
            .iter()
            .any(|prefix| question.starts_with(prefix))
        && !matches(head)
        && !relations::property_in_text(head, &folded)
        && !relations::same_field(head, question, &folded)
        && matches(noun)
        && !matches!(
            *head,
            "when"
                | "where"
                | "whose"
                | "once"
                | "who"
                | "count"
                | "size"
                | "time"
                | "default"
                | "format"
                | "language"
                | "currency"
                | "timezone"
                | "how"
                | "many"
                | "long"
                | "much"
                | "often"
                | "frequently"
                | "kadar"
                | "sure"
                | "which"
                | "what"
                | "before"
                | "after"
                | "kac"
                | "kim"
                | "neden"
                | "daha"
                | "zaman"
                | "hangi"
        )
        && (rest.iter().any(|s| matches(s))
            || question.starts_with(head) && noun.len() >= 5 && rest.is_empty())
    {
        return false;
    }
    if [
        "which tool ",
        "what tool ",
        "hangi arac",
        "which program ",
        "what program ",
    ]
    .iter()
    .any(|term| question.contains(term))
        && !tokens(&folded).any(|w| {
            matches!(w, "tool" | "program" | "application" | "utility" | "cli")
                || w.starts_with("arac")
        })
        && !["build", "runner", "packages", "format"]
            .iter()
            .any(|name| {
                lexicon()
                    .values
                    .get(name)
                    .is_some_and(|values| tokens(&folded).any(|w| values.contains(&w)))
            })
        && !tokens(text)
            .skip(1)
            .any(|w| w.starts_with(char::is_uppercase) && !tokens(question).any(|t| t == fold(w)))
    {
        return false;
    }
    let destination = tokens(question)
        .any(|w| matches!(w, "destination" | "redirects" | "redirect"))
        || (tokens(question).any(|w| matches!(w, "nereye" | "nereyi" | "where"))
            && tokens(question).any(|w| {
                ["yonlendir", "acilsin", "baglan", "point", "redirect"]
                    .iter()
                    .any(|prefix| w.starts_with(prefix))
            }));
    if destination
        && !text.contains(['/', '\\'])
        && !tokens(&folded).any(|w| {
            [
                "redirect",
                "destination",
                "adres",
                "yonlendir",
                "gonder",
                "path",
                "route",
                "points",
            ]
            .iter()
            .any(|p| w.starts_with(p))
        })
    {
        return false;
    }
    !(location
        && !relations::active_storage(question, &folded)
        && !text.contains(['/', '\\'])
        && !tokens(&folded).any(|s| {
            [
                "stored",
                "folder",
                "directory",
                "location",
                "save",
                "path",
                "adres",
                "klasor",
                "dizin",
                "tutul",
                "sakla",
                "kaydet",
                "bulun",
                "konum",
            ]
            .iter()
            .any(|p| s.starts_with(p))
        }))
}

/// English and Turkish may share no value words. Compare the named setting
/// and its qualifiers only, never infer that a particular choice is correct.
pub(crate) fn same_setting(a: &str, b: &str) -> bool {
    fn setting(folded: &str) -> Option<Vec<&str>> {
        let mut keys = fields(folded, false);
        // Only compare an explicit property. A mention of a file type
        // or color in arbitrary prose is insufficient.
        let explicit = lexicon().terms.tokens(folded, true).any(|w| {
            matches!(
                w,
                "brandcolor"
                    | "color"
                    | "language"
                    | "currency"
                    | "timezone"
                    | "packages"
                    | "runner"
                    | "font"
                    | "theme"
            )
        });
        if !explicit {
            return None;
        }
        let values = &lexicon().values;
        keys.retain(|w| !values.values().any(|words| words.contains(w)));
        keys.sort_unstable();
        Some(keys)
    }
    let left = fold(a);
    let right = fold(b);
    let (Some(x), Some(y)) = (setting(&left), setting(&right)) else {
        return false;
    };
    !x.is_empty() && x == y
}

#[cfg(test)]
#[test]
fn leading_name_needs_an_active_role() {
    let owner = "Mara owns the database migration.";
    assert!(evidence("who owns the database migration?", owner));
    assert!(evidence(
        "who is responsible for the database migration?",
        owner
    ));
    assert!(evidence(
        "who is the protocol audited by?",
        "Vera audits the protocol."
    ));
    assert!(!evidence("who audits the database migration?", owner));
    assert!(!evidence(
        "who audits the protocol?",
        "Vera never audits the protocol."
    ));
    assert!(!evidence(
        "who audits the protocol?",
        "Protocol audits are scheduled."
    ));
    assert!(!evidence("who stores the logs?", "Nimbus stores the logs."));
}
