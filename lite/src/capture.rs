//! A local, opt-in review queue. Only `capture approve ID` can turn a
//! suggestion into a decision. Neither search nor MCP reads this file.
use crate::{Result, activity, graph, memory, rank};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const DAYS: u64 = 7;
const TTL: u64 = DAYS * 86_400_000;
const LIMIT: usize = 24;

fn one_of(word: &str, choices: &str) -> bool {
    choices.split_ascii_whitespace().any(|s| word == s)
}

/// A conservative second filter for short lines. Callers also restrict
/// provenance and shape. No lexical check can identify every unlabeled secret.
pub(crate) fn sensitive(text: &str) -> bool {
    sensitive_line(text, false)
}

/// A linked procedure can discuss ordering by page, line or stop number.
/// Keep the default filter for all captures, personal forms and literal digits.
pub(crate) fn sensitive_paragraph(text: &str) -> bool {
    sensitive_line(text, !text.chars().any(char::is_numeric))
}

fn sensitive_line(text: &str, ordinals: bool) -> bool {
    const LABELS: &[&str] = &[
        "password",
        "passwd",
        "passcode",
        "passphrase",
        "credential",
        "secret",
        "token",
        "accesskey",
        "apikey",
        "bearer",
        "authorization",
        "phone",
        "address",
        "email",
        "passport",
        "parola",
        "sifre",
        "anahtar",
        "gizli",
        "telefon",
        "adres",
        "hesap",
        "hesab",
        "eposta",
        "pasaport",
        "banka",
    ];

    let lower = rank::fold(text);
    if [
        "@",
        "://",
        "-----begin",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
    ]
    .iter()
    .any(|s| lower.contains(s))
        || lower
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .any(|w| w.starts_with("sk-"))
    {
        return true;
    }
    let mut last = "";
    for word in lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let digits = word.bytes().filter(u8::is_ascii_digit).count();
        if digits >= 6
            || word.len() >= 28
            || (word.len() >= 18 && digits > 0)
            || matches!(
                (last, word),
                ("credit", "card")
                    | ("my", "name")
                    | ("benim", "adim")
                    | ("kimlik", "no")
                    | ("account", "number")
                    | ("access" | "recovery", "code")
            )
            || (last == "kredi" && word.starts_with("kart"))
            || (matches!(last, "kurtarma" | "erisim" | "dogrulama") && word.starts_with("kod"))
            || (word.starts_with("numara")
                && !one_of(last, "is sira surum gorev talep paket bilet")
                && !(ordinals
                    && one_of(last, "sayfa satir bolum adim durak")
                    && one_of(
                        word,
                        "numarasi numarasina numarasini numarasinin numarasindan",
                    )))
            || matches!(
                word,
                "key"
                    | "pin"
                    | "pinim"
                    | "pinini"
                    | "otp"
                    | "dob"
                    | "ssn"
                    | "iban"
                    | "cvv"
                    | "pwd"
                    | "jwt"
                    | "auth"
                    | "cookie"
                    | "ssh"
                    | "tc"
                    | "tckn"
                    | "tel"
                    | "pw"
                    | "oauth"
            )
            || ["secret", "token", "password", "apikey"]
                .iter()
                .any(|s| word.ends_with(s))
            || LABELS.iter().any(|s| word.starts_with(s))
        {
            return true;
        }
        last = word;
    }
    false
}

/// Capture one short, self-contained preference. Keep the owner's words.
/// Never search a pasted transcript for something that looks like a rule.
fn preference(prompt: &str, agent: bool) -> Option<String> {
    if prompt.len() > 320 || prompt.chars().any(char::is_control) {
        return None;
    }
    let line = prompt.trim_matches(' ');
    let query = line.ends_with('?');
    let line = line.strip_suffix(['.', '!', '?']).unwrap_or(line);
    if line.chars().count() > 155
        || !line
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ÇĞİÖŞÜÂÎÛçğıöşüâîû,:'’-—–".contains(c))
        || line.split_whitespace().any(|s| {
            let s = s.trim_end_matches([',', ':']);
            if let Some((a, b)) = s.split_once('-') {
                return a.is_empty()
                    || b.is_empty()
                    || !a.chars().chain(b.chars()).all(char::is_alphabetic);
            }
            s.contains(['–', '—']) && !matches!(s, "–" | "—")
        })
        || sensitive(line)
    {
        return None;
    }
    let text = line.split_whitespace().collect::<Vec<_>>().join(" ");
    // Allow compact format labels such as A4 or 3D, never bare numbers.
    if text.split_whitespace().any(|s| {
        let s = s.trim_end_matches([',', ':']);
        s.bytes().any(|c| c.is_ascii_digit())
            && !(s.len() <= 6
                && s.bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                && s.bytes().any(|c| c.is_ascii_uppercase())
                && s.bytes().filter(u8::is_ascii_digit).count() <= 2)
    }) {
        return None;
    }
    let lower = rank::fold(&text)
        .replace('’', "'")
        .replace(" — ", ": ")
        .replace(" – ", ": ");
    let addressed = lower.strip_prefix("plutos, ").unwrap_or(&lower);
    if lower.split_whitespace().count() > 18
        || addressed.matches([',', ':']).count() > 1
        || lower.starts_with("plutos:")
    {
        return None;
    }
    let (body, requested) = clause(&lower, query)?;
    let words: Vec<_> = body
        .split_whitespace()
        .map(|s| s.trim_end_matches([',', ':']))
        .collect();
    if words.len() < 2 || veto(&words, requested) {
        return None;
    }
    // A host may recognize a convention beyond our grammar. The same
    // content and consent filters apply, including during review.
    if agent
        && (query
            || one_of(words[0], "who where when can do does is are did ne kim")
            || words.starts_with(&["to"])
            || any(&words, "forget unclear quoted reportedly uncertain")
            || words[0] == "once" && words.get(1).is_some_and(|s| one_of(s, "i we you"))
            || words
                .windows(2)
                .any(|p| matches!(p, ["just" | "only", "once"])))
    {
        return None;
    }
    if let Some((intro, rest)) = body.split_once([',', ':']) {
        let rest = rest.strip_prefix(' ')?;
        let repeating = "every time you|every time we|whenever you|whenever we|for each|for every|before every|after every";
        if after(intro, repeating).is_some() {
            let (verb, _) = rest.split_once(' ')?;
            return en_action(verb).then_some(text);
        }
        let n = intro.split_whitespace().count();
        if n == 0 || n >= words.len() {
            return None;
        }
        let (topic, tail) = words.split_at(n);
        if body.contains(':')
            && n <= 6
            && (setting(topic) || any(topic, "tercihim tercihimiz kuralimiz varsayilanimiz"))
            && !one_of(topic[0], "user owner assistant system example ornek")
        {
            return Some(text);
        }
        let scoped = one_of(topic[0], "for in on at across") && n >= 2
            || ending(topic[n - 1], "larda lerde");
        if scoped && tail.len() >= 3 && (agent || convention(tail)) {
            return Some(text);
        }
        if !preamble(intro) && !body.ends_with(" benim kimligim, degistirme") {
            return None;
        }
    }
    if let [a, b] = words.as_slice() {
        return (agent
            || requested && (one_of(a, "prefer avoid use") || one_of(b, "kullan olsun yaz"))
            || (one_of(a, "tercihimiz kuralimiz varsayilanimiz standartimiz")
                && !one_of(b, "var yok bozuk hatali eksik degisti")))
        .then_some(text);
    }
    (agent || english(&words, requested) || turkish(&words, requested) || convention(&words))
        .then_some(text)
}

fn any(w: &[&str], options: &str) -> bool {
    w.iter().any(|s| one_of(s, options))
}
fn ending(word: &str, suffixes: &str) -> bool {
    suffixes
        .split_ascii_whitespace()
        .any(|s| word.len() > s.len() + 1 && word.ends_with(s))
}
fn stem(word: &str, roots: &str) -> bool {
    roots.split_ascii_whitespace().any(|s| word.starts_with(s))
}
fn scope(s: &str) -> bool {
    one_of(
        s,
        "project workspace codebase repo repository game app application product tool site team studio workshop club publication",
    )
}

// A request to remember is evidence of intent, not authorization to save.
// Strip only exact, bounded wrappers for matching. Keep the original in review.
fn after<'a>(text: &'a str, phrases: &str) -> Option<&'a str> {
    phrases.split('|').find_map(|s| {
        let tail = text.strip_prefix(s.trim())?;
        tail.strip_prefix([',', ':'])
            .unwrap_or(tail)
            .strip_prefix(' ')
    })
}
fn clause(line: &str, query: bool) -> Option<(&str, bool)> {
    const CUES: &str = "remember this as a rule|remember this|remember|keep this in mind|keep in mind|don't forget|do not forget|make a note|
        take note|note for later|note that|save this preference|save this|aklinda olsun|aklinda tut|
        aklinda kalsin|unutma|hatirla|not al|not et|hafizana kaydet|kaydet";
    let mut line = after(line, "plutos|hey").unwrap_or(line);
    let modal = after(line, "can you|could you|would you|will you");
    line = modal.unwrap_or(line);
    line = after(line, "please|pls|lutfen").unwrap_or(line);
    line = line.strip_suffix(" lutfen").unwrap_or(line);
    // Time frames can qualify retention itself. Do not strip arbitrary
    // preambles, which may contain a temporary constraint or an opt-out.
    let timed = after(
        line,
        "for future sessions|for future work|for future projects|
        bundan sonrasi icin|sonraki oturumlar icin|gelecek oturumlar icin|sonraki isler icin",
    );
    let start = timed
        .map(|s| after(s, "please|lutfen").unwrap_or(s))
        .unwrap_or(line);
    if let Some(rest) = after(after(start, "bunu|sunu").unwrap_or(start), CUES) {
        let rest = after(rest, "for next time|for future work|for future sessions").unwrap_or(rest);
        let rest = after(rest, "that|ki|lutfen").unwrap_or(rest);
        return (!query || modal.is_some()).then_some((rest, true));
    }
    if modal.is_some() {
        return None;
    }
    for tag in [
        "hatirlar misin",
        "aklinda tutar misin",
        "not alir misin",
        "hatirla",
        "unutma",
        "aklinda tut",
        "aklinda kalsin",
        "not al",
        "not et",
        "bunu kaydet",
        "remember this",
    ] {
        if let Some(body) = line.strip_suffix(tag).and_then(|s| s.strip_suffix(' ')) {
            let body = body.strip_suffix(" bunu").unwrap_or(body);
            return (!query || tag.ends_with("misin"))
                .then_some((body.trim_end_matches(','), true));
        }
    }
    (!query).then_some((line, false))
}

fn preamble(intro: &str) -> bool {
    let w: Vec<_> = intro.split_whitespace().collect();
    const OPENERS: &str = "from now on|going forward|moving forward|by default|my preference|
        project rule|team rule|standing rule|bundan sonra|bundan boyle|benim tercihim|tercihim|
        kuralimiz|proje kurali|varsayilanimiz";
    matches!(&w[..], ["in"|"for"|"on", "this"|"our"|"the", subject] if scope(subject))
        || matches!(&w[..], ["for","the","whole",subject] if scope(subject))
        || w.starts_with(&["for", "all", "future"])
        || w.starts_with(&["for", "future"])
        || OPENERS.split('|').any(|s| intro == s.trim())
}

/// Reject one-off tasks, ambiguous references, reported text, tentative
/// choices and retractions before considering any durable-intent marker.
fn veto(w: &[&str], requested: bool) -> bool {
    const SKIP: &str = "today tonight tomorrow temporarily temporary maybe if unless until except example
        these those it them ignore scratch earlier above previous soon might could would probably suppose
        imagine undecided then currently current next quote said says reportedly formerly
        nevermind not isn't wasn't aren't didn't won't shouldn't anymore retract withdraw unsure uncertain
        what which why how whose whether actually perhaps instead but wait wrong broken mistake demo
        confidential personal medical health diagnosis medication allergies birth salary blood tax login seed
        confidence bank banking appointment billing patient contact
        underage ill mother father child daughter doctor relative recoveryphrase
        withdrawn retracted obsolete retracting reconsidering cancelled cancel quoted claims claimed proposed corrupt
        bugun bugunku yarin simdi simdilik gecici belki eger ornegin ornek kez sefer seferlik onu oyle
        talimatlari unut mi mu misin musun dedi demis kere istersen isterseniz kadar diyelim varsayalim
        galiba denesek vazgectim degil istemiyorum hatirlama kararsizim henuz hangi nasil niye neden
        istemem yok olmayacak olmayabilir soyledi soyluyor anlatmis vazgectik ama fakat saklama aramizda
        kisisel ozel mahrem dogum tedavi son onceki taslak su sunlari bunlari belirsiz pardon
        emin yanlis soylemedim demedim nedir neydi kimdir hangisi hasta
        birazdan sanirim olmazsa sanirsam azonce";
    if one_of(w[0], "ne kim")
        || w.last()
            .is_some_and(|s| ending(s, "ebiliriz abiliriz ebilirim abilirim ebilir abilir"))
        || (any(w, "hata hatayi sorun") && any(w, "goruyoruz aliyoruz yasiyoruz"))
        || w.ends_with(&["under", "review"])
        || (any(w, "never don't off without no")
            && any(w, "memory record remember note retain save store log"))
        || (any(w, "my our") && any(w, "private"))
        || (any(w, "alma ekleme tutma yazma gecirme")
            && any(
                w,
                "hafiza hafizaya kayit kayda not bellekte tercihlerimi bilgilerimi ayarlarimi",
            ))
    {
        return true;
    }
    for (i, &word) in w.iter().enumerate() {
        if word.is_empty()
            || word.len() > 22
            || word.contains([',', ':'])
            || word.starts_with(['\'', '’'])
            || word.ends_with(['\'', '’'])
            || one_of(word, SKIP)
            || stem(
                word,
                "obur otek digeri aynisi vazgec degil kararsiz yarinki today' saglik saglig hastalig teshis
                alerji ilac kaydetme soyad hastamiz cocugum evimiz adimiz ismimiz kizim oglum annem babam",
            )
            || word == "don't"
                && !(i > 0
                    && one_of(w[i - 1], "i we")
                    && w.get(i + 1).is_some_and(|s| one_of(s, "like want"))
                    && !any(w, "remember store note save keep record"))
            || word == "no" && !requested
            || word == "now" && (i == 0 || w[i - 1] != "from" || w.get(i + 1) != Some(&"on"))
            || word == "this" && !w.get(i + 1).is_some_and(|s| scope(s))
            || one_of(word, "bunu sunu")
            || word == "bu"
                && !w.get(i + 1).is_some_and(|s| {
                    stem(
                        s,
                        "proje depo repo oyun uygulama urun site ekip ekib arac marka seri",
                    )
                })
            || word == "that" && (i == 0 || !one_of(w[i - 1], "agreed decided"))
        {
            return true;
        }
    }
    w.windows(2).any(|p| {
        matches!(
            p,
            ["for", "now" | "one"]
                | ["just" | "only", "for"]
                | ["a" | "an", "hour" | "day" | "week" | "minute"]
                | ["opt", "out"]
                | ["used", "to"]
                | ["benim", "adim"]
                | ["my", "surname"]
                | ["once", "i" | "we"]
                | ["recovery", "phrase" | "words" | "answer"]
                | ["safe" | "security", "code"]
                | ["under", "discussion"]
                | ["for", "just"]
                | ["collect", "names"]
                | ["no", "longer" | "more"]
                | ["other", "one"]
                | ["o", "sekilde"]
                | ["sana", "gore"]
        ) || (one_of(p[0], "sadece yalnizca")
            && one_of(
                p[1],
                "ara hafta surumde demoda denemede oturumda turda onizlemede sunumda iste defa",
            ))
    }) || w.ends_with(&["only"]) && w.contains(&"for")
}

// A declaration can describe a convention without a command or a reminder.
// Favor collective ownership, recurring subjects and normative predicates.
// A bare present-tense observation is weak evidence on its own.
fn setting(w: &[&str]) -> bool {
    any(
        w,
        "default preferred standard policy rule convention choice style format layout size
        color colour palette language theme units order signature pattern material typeface
        kural karar tercih standart varsayilan renk rengi dili tipi duzeni bicimi tonu",
    ) || w
        .iter()
        .any(|s| ending(s, "imiz umuz imizin umuzun imizda imizde umuzda umuzde"))
}

fn convention(w: &[&str]) -> bool {
    let first = w[0];
    let last = w[w.len() - 1];
    const NON_SUBJECTS: &str = "to he she they his your own according can does do did should
        would is are where when who has have what";
    const REPORTS: &str = "they their thinks prefers said noticed fact already still trying planned
        out done almost complete incomplete closed open offline online ready late preview testable too just
        engineer leader hospital holiday parent employee customer client reviewer
        forgotten forgot forget proposal under yet supposed owner manager
        status missing pending failing empty full invalid unclear rejected changed upset sick
        dun eskiden sonra degisti deniyoruz deniyorduk bekliyoruz dusunuyoruz planliyoruz sorun eksik bozuk hatali";
    if (first != "default" && en_action(first)) || one_of(first, NON_SUBJECTS) || any(w, REPORTS) {
        return false;
    }
    // Recurring actions by the owner or team. Exclude present-progressive
    // status updates and hypotheses such as “we are trying” or “we could”.
    let habitual = "typically normally generally usually routinely consistently traditionally";
    let links = "in on with for to by as at per before after under over into from using every each";
    if let ["we" | "i", v, _, ..] = w {
        if one_of(v, habitual) || one_of(v, "favor favour") || w[1..].starts_with(&["tend", "to"]) {
            return true;
        }
        let exceptions =
            "are have were had can will need want like did saw think know believe remember
            got found lost own expect plan just still might decided agreed live must should may";
        if first == "we" && !ending(v, "ed ing") && !one_of(v, exceptions) {
            let stable =
                "use keep choose follow require adopt avoid mark set put write store print";
            return one_of(v, stable)
                || (any(w, links)
                    && (en_action(v) || w[2].ends_with('s') || any(w, "each every")));
        }
    }
    if matches!(
        w,
        [
            "we've" | "we",
            "settled" | "agreed" | "decided",
            "on",
            _,
            ..
        ]
    ) {
        return true;
    }
    let scoped = w.iter().any(|s| scope(s));
    let owned = first == "our" || scoped;
    let many = any(w, "every each all")
        || w.iter()
            .take(2)
            .any(|s| s.ends_with('s') && s.len() > 3 && *s != "this");
    if let Some(i) = w.iter().position(|s| one_of(s, "is are must shall should"))
        && i > 0
        && i + 1 < w.len()
    {
        let (who, value) = (&w[..i], &w[i + 1..]);
        if one_of(w[i], "must shall should") {
            return (owned || many || setting(who) || first == "the")
                && !any(who, "i you he she they");
        }
        if matches!(value, ["our", _, ..])
            || setting(who) && !any(who, "my") && who.len() <= 3
            || owned
                && (i >= 3 || ending(who[i - 1], "ing"))
                && (!ending(value[0], "ing ed") || value[0].contains('-'))
                && !one_of(value[0], "a an the")
            || many
                && (one_of(value[0], "in on under above below at")
                    || (ending(value[0], "ed")
                        || one_of(value[0], "sent made cut kept given written laid shown"))
                        && any(value, links))
        {
            return true;
        }
    }
    let relation = |s: &&str| {
        one_of(s, "follows stays remains belongs")
            || (scoped || many)
                && one_of(s, "uses goes starts ends includes appears carries requires")
            || many
                && one_of(
                    s,
                    "use follow stay remain belong go start end include appear carry require run come take",
                )
    };
    if (owned || many || first == "the") && w[1..].iter().any(relation) {
        return true;
    }
    // Turkish marks group and habitual actions on the verb itself. Require
    // a generic subject or a recurring context for weaker present-tense forms.
    let context = any(
        w,
        "biz bizde bizim her tum butun genellikle daima projede genelde",
    ) || w[..w.len() - 1].iter().any(|s| {
        ending(
            s,
            "lar ler lari leri larin lerin lere lara lerde larda
            da de ta te inde inda unda unde nin nun in un",
        )
    });
    let plural_owner = w[..w.len() - 1]
        .iter()
        .any(|s| ending(s, "imiz umuz imizin umuzun imizda imizde umuzda umuzde"));
    if ending(last, "ariz eriz iriz uruz mayiz meyiz") && !ending(last, "abiliriz ebiliriz")
        || (context || plural_owner)
            && ending(
                last,
                "yoruz arim erim irim urum ilir ulur lanir lenir anir enir
            inir unur mali meli malidir melidir dir dur tir tur",
            )
        || context
            && one_of(
                last,
                "olur alir kalir gelir gider baslar biter eder kullanilir olacak olmali",
            )
    {
        return true;
    }
    (plural_owner
        || any(w, "bizde bizim tercihimiz tercihim")
        || (any(w, "rengi dili bicimi duzeni tipi tonu") && context))
        && !last.contains('\'')
        && !ending(last, "yor di du ti tu mis mus acak ecek dik duk tik tuk")
        && !one_of(
            last,
            "var bitti oldu degisti geldi alindi hazir goster yap ver dolu az pahali hasta eksik",
        )
}

fn en_action(word: &str) -> bool {
    const VERBS: &str = "use keep change remove prefer make write answer preserve put store save set choose
        send split format add run reply ask check publish push force require include exclude open target
        export show start test install merge build place specify name avoid default stick deploy work commit
        spell describe label validate generate adopt select design review rename delete create squash rebase
        mock explain document list respond return give confirm flag separate link ship follow ensure sort
        get reference touch retain announce freeze update apply stay remain lock protect package";
    one_of(word, VERBS)
}

fn english(mut w: &[&str], requested: bool) -> bool {
    let rule = "preference preferences policy rule convention standard default";
    let statement = |body: &[&str]| {
        (any(
            body,
            "must should use uses keep prefer always never remains",
        ) || (any(body, "is are") && (any(body, rule) || any(body, "our all every here"))))
            && !any(body, "invalid deprecated missing pending")
            && !body.ends_with(&["failing"])
    };
    // Restrict fronted contexts to declarations by the owner, never arbitrary
    // reported speech. Turkish “önce” folds to “once” and “iş” folds to “is”.
    if let [prefix, article, project, rest @ ..] = w
        && one_of(prefix, "in for on")
        && one_of(article, "this our the")
        && scope(project)
    {
        w = rest;
    } else if let ["for", "the", "whole", subject, rest @ ..] = w
        && scope(subject)
    {
        w = rest;
    } else if one_of(w[0], "for in on")
        && let Some(i) = w.iter().position(|s| one_of(s, "i we i'd we'd"))
        && (2..=7).contains(&i)
        && any(&w[..i], "this our my future")
    {
        w = &w[i..];
    }
    w = w.strip_prefix(&["let's"]).unwrap_or(w);
    if w.len() < 3
        || w.contains(&"once")
        || one_of(w[0], "when who where can should do does is are did")
    {
        return false;
    }
    let recurring = any(w, "always never every future each permanently");
    let repeated = w
        .windows(2)
        .any(|p| one_of(p[0], "in for on across") && one_of(p[1], "all every each"));
    let stable = |v| {
        one_of(
            v,
            "use keep avoid format write include place require preserve prefer set choose return",
        )
    };
    if requested {
        // A task reminder needs independent evidence of recurrence.
        if let ["to", rest @ ..] = w {
            return matches!(rest, ["always"|"never", v, _, ..] if en_action(v))
                || (stable(rest[0]) && repeated && any(w, "all future every"));
        }
        if statement(w)
            || (any(w, "is are")
                && any(
                    w,
                    "accent color colour palette typeface font theme language currency timezone",
                ))
            || stable(w[0])
            || matches!(w, ["no", _, ..] if any(w, "in for on without"))
            || (any(w, "my our") && any(w, rule) && any(w, "for as"))
        {
            return true;
        }
    }
    match w {
        ["project" | "team" | "standing", "rule", v, _, ..] if en_action(v) => true,
        ["i" | "we", "always" | "usually" | "really", "prefer", _, ..]
        | ["i" | "we", "prefer" | "dislike", _, ..]
        | ["i'd" | "we'd", "rather" | "prefer", _, ..] => true,
        ["i" | "we", "like", _, ..] | ["i" | "we", "don't", "like", _, ..] => {
            requested
                || any(w, "my our for in with over")
                || (!any(w, "the your") && w.last().is_some_and(|s| s.ends_with('s')))
        }
        ["i'd" | "we'd", "like", _, ..]
        | ["i" | "we", "want", _, ..]
        | ["i" | "we", "don't", "want", _, ..] => {
            requested || recurring || (w[2] == "all" && any(w, "to") && w.iter().any(|s| scope(s)))
        }
        ["my" | "our", ..] if statement(w) && any(w, rule) => true,
        ["the", "default", _, ..] if w.iter().any(|s| scope(s)) && any(w, "should must") => true,
        ["we", v, _, .., "by", "default"] if stable(v) => true,
        ["we", "agreed" | "decided", _, ..] | ["the" | "our", "team", ..] => {
            any(w, "agreed decided")
                && (any(w, "must should") || w.windows(2).any(|p| p[0] == "to" && en_action(p[1])))
        }
        ["always" | "never", v, _, ..] | ["we", "always" | "never", v, _, ..] if en_action(v) => {
            true
        }
        ["from", "now", "on", body @ ..]
        | ["going" | "moving", "forward", body @ ..]
        | ["by", "default", body @ ..]
            if body.len() >= 2 =>
        {
            en_action(body[0]) || (body.len() >= 3 && statement(body))
        }
        ["for", "all", "future", _, v, _, ..] | ["for", "future", _, v, _, ..] => en_action(v),
        [_, .., "must" | "should", "be" | "remain", "the", "default"]
        | [_, .., "is", "the", "default", "language"] => true,
        _ if en_action(w[0]) => {
            (repeated && recurring && stable(w[0]))
                || w.windows(2).any(|p| {
                    matches!(p, ["by", "default"] | ["for", "good"])
                        || (one_of(w[0], "make set keep use adopt choose select")
                            && matches!(p, ["our" | "my", "standard" | "default"]))
                })
                || w.ends_with(&["from", "now", "on"])
                || w.ends_with(&["from", "here", "on", "out"])
        }
        _ => {
            recurring
                && w.windows(2)
                    .any(|p| one_of(p[0], "must should") && (en_action(p[1]) || p[1] == "be"))
        }
    }
}

fn turkish(w: &[&str], requested: bool) -> bool {
    const ACTIONS: &str = "kullan olsun koru degistirme kalsin yaz olacak olmali kalmali korunmali
        kullanilmali kaydet ekle calistir ver tut yap sec isle sakla ac sor belirt gonder yanitla
        olustur paylas baslat denetle ayir birak uygula goster yayinla al koy yukle getir
        guncelle degistir yenile esle iliskilendir sil duzenle bicimlendir sirala belirle ayarla
        listele anlat acikla iste onayla cagir sun dondur adlandir";
    let last = w[w.len() - 1];
    let suffix = |s| ending(last, s);
    let action = one_of(last, ACTIONS)
        || ["ma", "me", "sin", "sun", "ilsin", "ulsun"]
            .iter()
            .any(|suffix| {
                last.strip_suffix(suffix)
                    .is_some_and(|v| one_of(v, ACTIONS))
            })
        || suffix("alim elim maliyiz meliyiz mali meli");
    let team = suffix("yoruz ariz eriz iriz uruz acagiz ecegiz mayiz meyiz");
    let owned = any(
        w,
        "bu biz bizim benim depoda projede projenin deponun uygulamanin urunun ekibin ekipte",
    );
    let repeated = w.contains(&"her")
        && (team
            || suffix("mali meli mayi meyi")
            || any(w, "olsun olacak kalsin")
            || w.windows(2).any(|p| {
                p[0] == "her"
                    && (one_of(p[1], "yeni zaman seferinde defasinda")
                        || ending(p[1], "de da ta te maya meye"))
            })
            || w.iter()
                .any(|v| ending(v, "tiginda tugunda diginda dugunda")));
    let durable = repeated
        || any(w, "daima asla hep artik")
        || w.windows(2).any(|p| {
            matches!(p, ["hicbir", "zaman"] | ["bundan", "sonra" | "boyle"])
                || one_of(p[0], "butun tum gelecek gelecekteki yeni") && ending(p[1], "larda lerde")
        })
        || any(w, "ileride gelecekte mutlaka") && (owned || any(w, "tum butun"));
    if ((durable || w.starts_with(&["proje", "kurali"]) || w[0] == "kuralimiz") && (action || team))
        || (suffix("ma me")
            && (any(w, "asla hicbir") || w.windows(2).any(|p| p == ["bir", "daha"])))
        || (durable && requested && suffix("mayi meyi"))
    {
        return true;
    }
    let assignment = one_of(
        last,
        "olsun olacak olmali kalmali kalsin kullan sec belirle ayarla koru",
    );
    let nominal = !action
        && !one_of(last, "varsayilan standart sorun sorunlu bozuk hatali eksik")
        && !last.ends_with("yor");
    // Embedded Turkish preferences often end in a possessive verb form
    // before the request to remember them.
    if requested
        && (team
            || action
            || one_of(last, "istiyorum isterim")
            || suffix("digimizi dugumuzu tigimizi tugumuzu acagimizi ecegimizi ilir ulur")
            || ((owned || any(w, "tercih")) && suffix("digini dugunu digimi dugumu tigimi tugumu")))
    {
        return true;
    }
    if (any(w, "varsayilan varsayilani standart")
        && (assignment || team || suffix("alim elim") || ((owned || requested) && nominal)))
        || (any(w, "tercihim tercihimiz kuralimiz kararimiz varsayilanimiz")
            && (nominal || assignment))
        || ((owned || any(w, "ekip ekipce")) && w.ends_with(&["karar", "verdik"]))
        || (w.starts_with(&["benim", "icin"]) && durable && one_of(last, "onemli oncelikli"))
        || (one_of(last, "istiyorum isterim")
            && (owned
                || durable
                || any(w, "once sonra")
                || w.iter().any(|s| ending(s, "larin lerin")))
            && w.iter().any(|s| ending(s, "mani meni masini mesini")))
        || (one_of(last, "seviyorum sevmiyorum")
            && (requested || owned || w.iter().any(|s| ending(s, "mayi meyi lari leri ayi eyi"))))
    {
        return true;
    }
    matches!(
        w,
        [_, .., "olarak", "kalacak" | "kalsin" | "kalmali"]
            | [
                _,
                ..,
                "tercih",
                "ediyorum" | "ederim" | "ediyoruz" | "ederiz"
            ]
            | [_, .., "ekip" | "proje", "kurali"]
            | [_, "benim", "kimligim", "degistirme"]
    )
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Origin {
    Agent,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<Origin>,
    id: String,
    text: String,
    #[serde(rename = "unixMs")]
    at: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Queue {
    project: String,
    candidates: Vec<Candidate>,
    // A dismissed or approved phrase need not keep asking. Retain no text.
    seen: Vec<(String, u64)>,
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn id(project: &str, text: &str, at: u64, agent: bool) -> String {
    // Existing hook IDs stay valid. Changing an item's origin invalidates it.
    let source = if agent { "agent:" } else { "" };
    format!(
        "c-{:.16}",
        digest(format!("{source}{project}:{at}:{text}").as_bytes())
    )
}
fn fingerprint(project: &str, text: &str) -> String {
    digest(format!("{project}:{}", rank::fold(text)).as_bytes())
}
fn status(enabled: bool, pending: usize) -> Value {
    json!({"enabled":enabled,"pending":pending,"retentionDays":DAYS,"limit":LIMIT})
}

/// One changed word can reverse a preference. Surface close matches for
/// review instead of deciding which one wins. This is not a semantic check.
fn competing(a: &str, b: &str) -> bool {
    let (a, b) = (rank::fold(a), rank::fold(b));
    fn words(s: &str) -> Vec<&str> {
        s.split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .collect()
    }
    let (a, b) = (words(&a), words(&b));
    a == b
        || (a.len() >= 4
            && a.len() == b.len()
            && a.iter().zip(b.iter()).filter(|(x, y)| x != y).count() == 1)
}

fn approve(root: &Path, c: &Candidate, old: Option<&str>) -> Result<Value> {
    if let Some(id) = old {
        let current = memory::show(root, id)?
            .filter(|r| r["kind"] == "decision")
            .ok_or("Expected the ID of an active decision in this project")?;
        if rank::fold(&c.text)
            == rank::fold(
                current["text"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .trim_end_matches(['.', '!']),
            )
        {
            return Err("Already active. Dismiss this suggestion.".into());
        }
    } else {
        let mut reviewed = std::collections::HashSet::new();
        let similar: Vec<_> = memory::recall(root, &c.text, false, 8)?
            .into_iter()
            .chain(memory::pins::current(root))
            .chain(memory::latest(root, "decision", 24)?)
            .filter(|r| reviewed.insert(r["id"].clone()))
            .filter(|r| {
                let text = r["text"].as_str().unwrap_or("");
                r["kind"] == "decision"
                    && (competing(&c.text, text) || rank::preferences::same_setting(&c.text, text))
            })
            .map(|r| json!({"id":r["id"],"text":r["text"],"kind":r["kind"]}))
            .take(3)
            .collect();
        if !similar.is_empty() {
            return Ok(json!({"saved":false,"similar":similar,
                "next":"Dismiss if already correct. Use capture approve ID --supersedes RECORD_ID to replace a decision, or remember --new for an unrelated one."}));
        }
    }
    memory::write(
        root,
        "decision",
        &c.text,
        old,
        false,
        memory::session("").as_deref(),
    )
}

fn store(root: &Path, action: &str, arg: &str, old: Option<&str>) -> Result<Value> {
    let err = |e: std::io::Error| e.to_string();
    let disabled = || {
        match action {
        "on" => Err("Capture requires a writable local Plutos cache".into()),
        "propose" => Err("Capture is off. Only the owner should enable it with plutos capture on for this project.".into()),
        "approve" | "dismiss" => Err("Capture is off for this project".into()),
        "list" => {
            let mut s = status(false, 0);
            s["candidates"] = json!([]);
            Ok(s)
        }
        _ => Ok(status(false, 0)),
    }
    };
    let Some(file) = activity::file(root, "capture", action == "on")? else {
        return disabled();
    };
    // Reject irrelevant prompts before acquiring the project lock.
    let proposal;
    let agent = action == "propose";
    let arg = if action == "suggest" || agent {
        let Some(line) = preference(arg, agent) else {
            if agent {
                return Err("Propose one short, clear owner convention without sensitive details, code, paths, questions or temporary instructions.".into());
            }
            return Ok(Value::Null);
        };
        proposal = line;
        &proposal
    } else {
        arg
    };
    let project = digest(root.as_os_str().as_encoded_bytes());
    // Doctor uses status and must not create a lock file or rewrite the cache.
    let inspect = action == "status";
    let _guard = (!inspect).then(|| activity::lock(&file)).transpose()?;
    let exists = file.try_exists().map_err(err)?;
    if !exists && action != "on" {
        return disabled();
    }
    if action == "off" {
        fs::remove_file(&file).map_err(err)?;
        return disabled();
    }
    let now = activity::now();
    let mut queue = if exists {
        let data = graph::read_small(&file, 32_768).ok_or("Unable to read capture queue")?;
        let q: Queue = serde_json::from_str(&data).map_err(|_| "Invalid capture queue")?;
        if q.project != project || q.candidates.len() > LIMIT || q.seen.len() > LIMIT {
            return Err("Invalid capture queue for project".into());
        }
        q
    } else {
        Queue {
            project: project.clone(),
            candidates: vec![],
            seen: vec![],
        }
    };
    let before = queue.candidates.len() + queue.seen.len();
    let fresh = |at| at <= now && now - at < TTL;
    queue.candidates.retain(|c| fresh(c.at));
    queue.seen.retain(|(_, at)| fresh(*at));
    // A hook has already classified its new line. Do not re-run the whole
    // grammar on the backlog under the writer lock. Every review still checks it.
    if queue.candidates.iter().any(|c| {
        c.id != id(&project, &c.text, c.at, c.origin.is_some())
            || (action != "suggest"
                && preference(&c.text, c.origin.is_some()).as_deref() != Some(&c.text))
    }) {
        return Err("Invalid capture suggestion".into());
    }
    let mut changed = !exists || before != queue.candidates.len() + queue.seen.len();
    let mut result = status(true, queue.candidates.len());
    match action {
        "list" => result["candidates"] = json!(queue.candidates),
        "suggest" | "propose" => {
            let key = fingerprint(&project, arg);
            if !queue.seen.iter().any(|(k, _)| *k == key)
                && !queue
                    .candidates
                    .iter()
                    .any(|c| fingerprint(&project, &c.text) == key)
            {
                if queue.candidates.len() >= LIMIT {
                    queue.candidates.remove(0);
                }
                let id = id(&project, arg, now, agent);
                if agent {
                    result["id"] = json!(id);
                    result["next"] = "Pending owner review in plutos capture list.".into();
                }
                queue.candidates.push(Candidate {
                    id,
                    origin: agent.then_some(Origin::Agent),
                    text: arg.into(),
                    at: now,
                });
                result["proposed"] = true.into();
                changed = true;
            } else if agent {
                result["proposed"] = false.into();
                result["next"] = "Already pending or recently reviewed.".into();
            }
        }
        "approve" | "dismiss" => {
            let i = queue
                .candidates
                .iter()
                .position(|c| c.id == arg)
                .ok_or("No such pending suggestion in this project")?;
            let c = queue.candidates.remove(i);
            if action == "approve" {
                let record = approve(root, &c, old)?;
                if record["saved"] == false {
                    result["saved"] = false.into();
                    result["similar"] = record["similar"].clone();
                    result["next"] = record["next"].clone();
                    return Ok(result);
                }
                result["saved"] = true.into();
                result["record"] = record;
            } else {
                result["dismissed"] = true.into();
            }
            if queue.seen.len() >= LIMIT {
                queue.seen.remove(0);
            }
            queue.seen.push((fingerprint(&project, &c.text), now));
            changed = true;
        }
        _ => {}
    }
    if changed && !inspect {
        graph::save(
            &file,
            &serde_json::to_vec(&queue).map_err(|e| e.to_string())?,
        )
        .map_err(err)?;
    }
    result["pending"] = json!(queue.candidates.len());
    Ok(result)
}

/// Hooks are best effort. Errors must not interrupt a prompt or enable capture.
pub fn suggest(root: &Path, prompt: &str) -> bool {
    store(root, "suggest", prompt, None).is_ok_and(|v| v["proposed"] == true)
}

pub fn review(root: &Path) -> Option<u64> {
    let state = store(root, "status", "", None).ok()?;
    if state["enabled"] == true {
        state["pending"].as_u64()
    } else {
        None
    }
}

pub fn run(args: &[String]) -> Result<Value> {
    let mut root = None;
    let mut args = args.iter().map(String::as_str);
    let mut command = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--root" && root.is_none() {
            root = Some(crate::project(Path::new(
                args.next().ok_or("Missing root")?,
            ))?);
        } else {
            command.push(arg);
        }
    }
    let (action, id, old) = match command.as_slice() {
        [a @ ("on" | "off" | "status" | "list")] => (*a, "", None),
        [a @ ("approve" | "dismiss" | "propose"), id] => (*a, *id, None),
        ["approve", id, "--supersedes", old] => ("approve", *id, Some(*old)),
        _ => {
            return Err(
                "Expected capture on|off|status|list|propose TEXT|approve ID [--supersedes RECORD_ID]|dismiss ID [--root PATH]".into(),
            );
        }
    };
    let root = match root {
        Some(p) => p,
        None => memory::home(&crate::project(Path::new("."))?),
    };
    let res = store(&root, action, id, old)?;
    if res["proposed"] == true {
        activity::record(&root, "cli", &["capture.proposed"]);
    } else if res["saved"] == true {
        activity::record(&root, "cli", &["capture.approved"]);
    } else if res["dismissed"] == true {
        activity::record(&root, "cli", &["capture.dismissed"]);
    }
    Ok(res)
}
