mod forms;
mod phrases;
pub(crate) mod preferences;
pub(crate) mod relations;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Lowercase and drop Turkish diacritics, so either spelling finds the same note.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' | 'î' => 'i',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ü' | 'û' => 'u',
            'â' => 'a',
            c => c,
        })
        .collect()
}
fn tokens(folded: &str) -> impl Iterator<Item = &str> {
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Exactly one internal adjacent swap. Never reinterpret numbers or short labels.
pub fn swapped(a: &str, b: &str) -> bool {
    if a.len() != b.len() || !(6..=64).contains(&a.len()) || a.as_bytes()[..2] != b.as_bytes()[..2]
    {
        return false;
    }
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let Some(i) = a.iter().zip(b).position(|(x, y)| x != y) else {
        return false;
    };
    i + 1 < a.len()
        && a[i] == b[i + 1]
        && a[i + 1] == b[i]
        && a[i + 2..] == b[i + 2..]
        && a.iter().all(u8::is_ascii_alphabetic)
}

/// A manual, single-word miss may have one unambiguous spelling in the visible notes.
pub fn spelling<'a>(input: &str, rows: &'a [(String, String)]) -> Option<&'a str> {
    let word = fold(input.trim());
    if !(6..=40).contains(&word.len()) || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut found = None;
    for (title, body) in rows {
        for token in tokens(title).chain(tokens(body)) {
            if swapped(&word, token) && !words().stop.contains(token) {
                if found.is_some_and(|prev| prev != token) {
                    return None;
                }
                found = Some(token);
            }
        }
    }
    found
}

pub struct Words {
    stop: HashSet<&'static str>,
    filler: HashSet<&'static str>,
    specific: HashSet<&'static str>,
    groups: Vec<Vec<&'static str>>,
    hints: Vec<Vec<&'static str>>,
    phrases: phrases::Phrases,
    relations: Vec<&'static str>,
    turkish: Vec<&'static str>,
    /// Groups that only a search in code uses.
    kin: Vec<&'static str>,
    /// What a word of another language is called in code. The longest first entry that starts a
    /// word wins: `sayfa` is a page although `say` is count.
    mean: Vec<&'static str>,
    /// Prompt words that mark project work; `_` stands for a space.
    pub task: Vec<String>,
    /// Heading tags that hide a note.
    pub retired: Vec<&'static str>,
    /// Words that ask for the last handoff.
    pub resume: Vec<String>,
    /// A prompt word that starts with the first entry also searches code for the others.
    pub code: Vec<Vec<&'static str>>,
}
/// Word files for other languages: `PLUTOS_WORDS` (a path list), else `words-*.txt` beside the
/// program or one folder up, where the installer puts them so that an update keeps them.
fn extra() -> String {
    let mut files: Vec<std::path::PathBuf> = match std::env::var_os("PLUTOS_WORDS") {
        Some(list) => std::env::split_paths(&list).collect(),
        None => std::env::current_exe()
            .and_then(|exe| exe.canonicalize())
            .ok()
            .into_iter()
            .flat_map(|exe| {
                exe.ancestors()
                    .skip(1)
                    .take(2)
                    .map(std::path::Path::to_path_buf)
                    .collect::<Vec<_>>()
            })
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("words-") && name.ends_with(".txt")
            })
            .collect(),
    };
    files.sort();
    let mut extra = String::new();
    for mut text in files
        .iter()
        .take(8)
        .filter_map(|file| crate::graph::read_small(file, 200_000))
    {
        if text.is_ascii() {
            text.make_ascii_lowercase();
        } else {
            text = fold(&text);
        }
        if extra.is_empty() {
            extra = text;
        } else {
            extra.push('\n');
            extra.push_str(&text);
        }
    }
    extra
}
pub fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| {
        let more: &'static str = Box::leak(extra().into_boxed_str());
        let mut words = Words {
            stop: HashSet::new(),
            filler: HashSet::new(),
            specific: HashSet::new(),
            groups: vec![],
            hints: vec![],
            phrases: phrases::Phrases::default(),
            relations: vec![],
            turkish: vec![],
            kin: vec![],
            mean: vec![],
            task: vec![],
            retired: vec![],
            resume: vec![],
            code: vec![],
        };
        let spaced = |rest: &str| -> Vec<String> {
            rest.split_whitespace()
                .map(|w| w.replace('_', " "))
                .collect()
        };
        for line in include_str!("words.txt").lines().chain(more.lines()) {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("stop ") {
                words.stop.extend(rest.split_whitespace());
            } else if let Some(rest) = line.strip_prefix("filler ") {
                words.filler.extend(rest.split_whitespace());
            } else if let Some(rest) = line.strip_prefix("hook ") {
                words.hints.push(rest.split_whitespace().collect());
            } else if let Some(rest) = line.strip_prefix("alias ") {
                words.phrases.add(rest);
            } else if let Some(rest) = line.strip_prefix("relate ") {
                words.relations.push(rest);
            } else if let Some(rest) = line.strip_prefix("tr ") {
                words.turkish.push(rest);
            } else if let Some(rest) = line.strip_prefix("specific ") {
                words.specific.extend(rest.split_whitespace());
            } else if let Some(rest) = line.strip_prefix("task ") {
                words.task.extend(spaced(rest));
            } else if let Some(rest) = line.strip_prefix("retired ") {
                words.retired.extend(rest.split_whitespace());
            } else if let Some(rest) = line.strip_prefix("resume ") {
                words.resume.extend(spaced(rest));
            } else if let Some(rest) = line.strip_prefix("code ") {
                words.code.push(rest.split_whitespace().collect());
            } else if let Some(rest) = line.strip_prefix("kin ") {
                words.kin.push(rest);
            } else if let Some(rest) = line.strip_prefix("mean ") {
                words.mean.push(rest);
            } else if !line.starts_with('#') && !line.is_empty() {
                words.groups.push(line.split_whitespace().collect());
            }
        }
        words
    })
}

/// A vocabulary entry matches a word that carries only a short ending after it.
fn inflected(word: &str, entry: &str) -> bool {
    word.strip_prefix(entry).is_some_and(|ending| {
        let extra = ending.chars().count();
        extra == 0 || (entry.len() >= 4 && extra <= 5) || (entry.len() == 3 && extra <= 3)
    })
}

/// English consonant + y or its regular plural. Skip identifiers and numbers.
fn y_ending(word: &str) -> Option<(&str, bool)> {
    let (stem, plural) = if let Some(stem) = word.strip_suffix('y') {
        (stem, false)
    } else {
        (word.strip_suffix("ies")?, true)
    };
    (stem.len() >= 3
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
        && stem.bytes().all(|b| b.is_ascii_lowercase()))
    .then_some((stem, plural))
}

pub struct Term {
    word: String,
    /// The same word in the language of the code.
    meant: Vec<&'static str>,
    related: Vec<&'static str>,
}
impl Term {
    /// The words of a question about code, each with the words code uses for the same thing.
    pub fn for_code(question: &str) -> Vec<Self> {
        let vocabulary = words();
        // Only code lookups need to split the translation and synonym rows.
        // A short-lived prompt process usually does neither.
        type Rows = Vec<Vec<&'static str>>;
        static TRANSLATIONS: OnceLock<Rows> = OnceLock::new();
        static SYNONYMS: OnceLock<Rows> = OnceLock::new();
        let parse = |lines: &[&'static str]| -> Rows {
            lines
                .iter()
                .map(|line| line.split_whitespace().collect())
                .collect()
        };
        let means = TRANSLATIONS.get_or_init(|| parse(&vocabulary.mean));
        let kin = SYNONYMS.get_or_init(|| parse(&vocabulary.kin));
        let mut seen = HashSet::new();
        // `saveThing` asks for save and thing.
        let mut split = String::new();
        crate::find::words(question, |w| {
            split.push_str(&fold(w));
            split.push(' ')
        });
        tokens(&split)
            .filter(|w| !vocabulary.stop.contains(w) && seen.insert(w.to_string()))
            .take(24)
            .map(|w| {
                // Another language first: `sil` is delete, and delete is also clear and drop.
                let lines = means.iter().chain(&vocabulary.code);
                let lines = lines.filter(|line| match line[0].len() {
                    0..=2 => w == line[0],
                    3 => inflected(w, line[0]),
                    _ => w.starts_with(line[0]),
                });
                let longest = lines.clone().map(|line| line[0].len()).max();
                let meant: Vec<&'static str> = lines
                    .filter(|line| Some(line[0].len()) == longest)
                    .flat_map(|line| line[1..].iter().copied())
                    .collect();
                let own: Vec<&str> = std::iter::once(w).chain(meant.iter().copied()).collect();
                let near = vocabulary.groups.iter().chain(kin);
                let near = near.filter(|group| {
                    group
                        .iter()
                        .any(|entry| own.iter().any(|w| inflected(w, entry)))
                });
                let related = near.flatten().copied().collect();
                Term {
                    word: w.to_string(),
                    meant,
                    related,
                }
            })
            .collect()
    }
    /// A plural with a case or possessive suffix can be longer than the
    /// usual prefix window (rapor + lar + ımız + ı). Keep this out of code
    /// search and duplicate detection. Require a four-letter stem.
    fn memory_weight(&self, token: &str, query: &Query) -> f64 {
        let automatic = query.automatic;
        // A lexical match, plural or shared stem always agrees on the
        // first three bytes. Only aliases can cross that boundary.
        if self.word.as_bytes().get(..3) != token.as_bytes().get(..3)
            && self.meant.is_empty()
            && self.related.is_empty()
        {
            return 0.;
        }
        if automatic && self.word == "production" && token == "prod" {
            return 1.0;
        }
        if self.word.bytes().any(|b| b.is_ascii_digit()) {
            return if token == self.word { 1.0 } else { 0.0 };
        }
        // Match a regular plural both ways in keyword and question mode.
        // Deliberately keep this out of the duplicate check and code lookup.
        if self.word.len().abs_diff(token.len()) == 2
            && let Some((stem, plural)) = y_ending(&self.word)
            && token.strip_suffix(if plural { "y" } else { "ies" }) == Some(stem)
        {
            return 0.9;
        }
        let weight = self.lexical_weight(token, query.english_question);
        if weight >= 0.75
            || self.word.as_bytes().get(..3) != token.as_bytes().get(..3)
            || !self.word.is_ascii()
            || !token.is_ascii()
        {
            return weight;
        }
        let shared = self
            .word
            .bytes()
            .zip(token.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        if shared >= 3 {
            let ending = |s: &str| {
                let tail = s
                    .strip_prefix("lar")
                    .or_else(|| s.strip_prefix("ler"))
                    .unwrap_or(s);
                if automatic && phrases::noun_ending(tail) {
                    return true;
                }
                matches!(
                    tail,
                    "" | "i"
                        | "u"
                        | "in"
                        | "un"
                        | "ini"
                        | "unu"
                        | "inin"
                        | "unun"
                        | "nin"
                        | "nun"
                        | "inda"
                        | "inde"
                        | "unda"
                        | "si"
                        | "su"
                        | "miz"
                        | "muz"
                        | "mizi"
                        | "muzu"
                        | "imiz"
                        | "umuz"
                        | "imizi"
                        | "umuzu"
                        | "imizda"
                        | "imizde"
                        | "ledigimiz"
                        | "ladigimiz"
                )
            };
            let mut a = &self.word[shared..];
            let mut b = &token[shared..];
            // A final consonant can soften before a vowel (renk -> rengi).
            let softened = matches!(
                (a.as_bytes().first(), b.as_bytes().first()),
                (Some(b'p'), Some(b'b'))
                    | (Some(b'b'), Some(b'p'))
                    | (Some(b'k'), Some(b'g'))
                    | (Some(b'g'), Some(b'k'))
                    | (Some(b't'), Some(b'd'))
                    | (Some(b'd'), Some(b't'))
            );
            if softened {
                a = &a[1..];
                b = &b[1..];
            }
            if (shared >= 4 || softened) && ending(a) && ending(b) {
                return 0.8;
            }
            if automatic && shared >= 4 && phrases::same_action(a, b) {
                return 0.8;
            }
            // Match a verbal noun to a finite form with the same stem.
            // Do not accept unrelated pairs of verb endings.
            if shared >= 4
                && (matches!(
                    (a, b),
                    (
                        "niyor" | "niyoruz" | "yebiliyoruz" | "yabiliyoruz",
                        "ma" | "me"
                    ) | ("iyoruz" | "uyoruz", "eme" | "ama")
                ) || (automatic
                    && matches!(
                        (a, b),
                        ("iyoduk" | "uyoduk" | "iyorduk" | "uyorduk", "eme" | "ama")
                    )))
            {
                return 0.8;
            }
        }
        weight
    }
    /// 1 for the same word, less for another ending, a compound or a related word.
    pub fn weight(&self, token: &str) -> f64 {
        self.lexical_weight(token, false)
    }
    fn lexical_weight(&self, token: &str, english_question: bool) -> f64 {
        if token == self.word {
            return 1.0;
        }
        let size = self.word.chars().count();
        if size >= 3 && token.starts_with(&self.word) {
            return 0.9;
        }
        if self.meant.iter().any(|entry| inflected(token, entry)) {
            return 0.9;
        }
        let shared = token
            .chars()
            .zip(self.word.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let longest = size.max(token.chars().count());
        if shared >= 4 && shared * 5 >= size * 3 && longest - shared <= 5
            // A loose prefix is useful for exploration. In an English question,
            // require a grammatical ending before using it as evidence.
            && (!english_question || relations::same(&self.word, token))
        {
            return 0.75;
        }
        if self.related.iter().any(|entry| inflected(token, entry)) {
            return 0.55;
        }
        0.0
    }
}
/// Whether one text holds nearly every word of the other: a copy, or a copy with something
/// added. Two decisions that differ in one word ("staging" and "production", "Team A" and
/// "Team B") are not copies, and neither is anything shorter than three words.
pub fn copy(a: &str, b: &str) -> bool {
    let set = |text: &str| -> HashSet<String> {
        let folded = fold(text);
        tokens(&folded).map(str::to_string).collect()
    };
    let (mut small, mut large) = (set(a), set(b));
    if small.len() > large.len() {
        std::mem::swap(&mut small, &mut large)
    }
    // The same word with another ending counts as the same word.
    let same = |word: &String| {
        let term = Term {
            word: word.clone(),
            meant: vec![],
            related: vec![],
        };
        large.iter().any(|other| term.weight(other) >= 0.75)
    };
    small.len() >= 3 && small.iter().filter(|w| same(w)).count() * 10 >= small.len() * 9
}
/// Tokenization splits 17:30 and 8.23 into separate numbers. A component
/// of a clock or version is not evidence for a requested station or build.
/// If the excerpt numbers the same subject, keep its binding as well:
/// "device 21 limit 240" cannot answer a question about device 240.
pub struct Numbers {
    question: String,
    values: Vec<String>,
    subjects: Vec<(String, String)>,
}
impl Numbers {
    fn values(text: &str) -> impl Iterator<Item = &str> {
        let separator = |c| matches!(c, '.' | ':' | ',');
        text.split(move |c: char| !c.is_ascii_digit() && !separator(c))
            .map(move |s| s.trim_matches(separator))
            .filter(|s| !s.is_empty())
    }
    fn labels(text: &str) -> impl Iterator<Item = (&str, &str)> {
        tokens(text)
            .zip(tokens(text).skip(1))
            .filter(|(label, id)| {
                label.len() >= 3
                    && label.chars().all(char::is_alphabetic)
                    && id.bytes().all(|b| b.is_ascii_digit())
            })
    }
    fn new(input: &str) -> Self {
        Self {
            question: input.to_owned(),
            values: Self::values(input).take(24).map(str::to_owned).collect(),
            subjects: Self::labels(input)
                .take(24)
                .map(|(s, id)| (s.to_owned(), id.to_owned()))
                .collect(),
        }
    }
    pub fn present(&self, text: &str) -> bool {
        self.values
            .iter()
            .all(|id| Self::values(text).any(|value| value == id))
    }
    pub fn matches(&self, excerpt: &str) -> bool {
        self.present(excerpt)
            && self.subjects.iter().all(|(subject, id)| {
                let mut values = Self::labels(excerpt)
                    .filter_map(|(label, value)| (label == subject).then_some(value))
                    .peekable();
                values.peek().is_none() || values.any(|value| value == id)
            })
    }
}
/// Adjacent nouns are not enough when a schedule answers the wrong
/// question. Check the visible excerpt, including clocks with no "time" word.
fn matches_request(prompt: &str, text: &str, missing: usize) -> bool {
    let has = |s: &str, options: &[&str]| tokens(s).any(|w| options.contains(&w));
    let clock = || {
        has(
            text,
            &[
                "time", "hour", "noon", "midnight", "am", "pm", "saat", "saati",
            ],
        ) || text.as_bytes().windows(4).any(|v| {
            v[0].is_ascii_digit()
                && matches!(v[1], b':' | b'.')
                && v[2..].iter().all(u8::is_ascii_digit)
        })
    };
    if prompt.contains("what time") || has(prompt, &["saatini", "kacta"]) {
        return clock();
    }
    let schedule = || {
        clock()
            || tokens(text).any(|word| {
                unit(word)
                    || matches!(
                        word,
                        "day"
                            | "date"
                            | "pazartesi"
                            | "sali"
                            | "carsamba"
                            | "persembe"
                            | "cuma"
                            | "cumartesi"
                            | "pazar"
                    )
                    || ["gun", "tarih", "dakika", "saat"]
                        .iter()
                        .any(|stem| inflected(word, stem))
            })
    };
    if has(prompt, &["where", "nerede"]) && schedule() {
        return has(
            text,
            &[
                "address", "located", "location", "floor", "room", "adres", "adresi", "kat",
                "katta", "konum", "konumu", "yeri",
            ],
        );
    }
    if has(prompt, &["who", "kim"]) && schedule() {
        return has(
            text,
            &[
                "owner",
                "owned",
                "by",
                "team",
                "contact",
                "sorumlu",
                "sorumlusu",
                "ekip",
                "tarafindan",
            ],
        );
    }
    missing == 0 || !(prompt.contains("ne zaman") || prompt.contains("hangi gun")) || schedule()
}
fn unit(word: &str) -> bool {
    matches!(
        word,
        "minutes" | "hours" | "days" | "dakika" | "saat" | "gun" | "lira" | "kez"
    )
}
pub struct Query {
    terms: Vec<Term>,
    automatic: bool,
    english_question: bool,
    /// Short requests name a subject and its property. A query for an
    /// absent property must not return a different one from the same subject.
    require_all: bool,
    aliases: bool,
    measure: phrases::Measure,
    /// Only the lifetime of a numbered automatic lookup. Never written to the index.
    pub numbers: Option<Numbers>,
}
/// Use the same question for ranking, relation matching and evidence checks.
/// A subject clause such as "For billing, ..." must remain a constraint.
pub(crate) fn question_body(input: &str) -> &str {
    let input = input.trim_start();
    let input = input
        .split_once(',')
        .filter(|(lead, _)| {
            matches!(
                lead.trim(),
                "refresh my memory"
                    | "quick question"
                    | "out of curiosity"
                    | "just checking"
                    | "by the way"
                    | "hey"
                    | "hi"
            )
        })
        .map_or(input, |(_, rest)| rest.trim_start());
    // Only a closed set of conversational requests before an actual WH-word.
    let mut tail = input;
    for group in [
        &["can you ", "could you ", "would you ", "do you "][..],
        &["please "],
        &[
            "tell me ",
            "remind me ",
            "show me ",
            "remember ",
            "know ",
            "i would like to know ",
            "i'd like to know ",
            "i was wondering ",
        ],
    ] {
        if let Some(rest) = group.iter().find_map(|s| tail.strip_prefix(s)) {
            tail = rest.trim_start();
        }
    }
    match tail.split_whitespace().next() {
        Some("what" | "which" | "where" | "when" | "who" | "how" | "whose" | "why") => tail,
        _ => input,
    }
}

impl Query {
    pub fn new(text: &str) -> Self {
        Self::build(tokens(&fold(text)), false)
    }
    /// A hook supplies context without being asked to search. Keep its
    /// stricter matching and conversational vocabulary out of manual search,
    /// code lookup, and the duplicate check before writes.
    pub fn question(folded: &str) -> (Self, Vec<&str>) {
        let input = folded.split_once('?').map_or(folded, |(q, _)| q);
        let input = question_body(input);
        let vocabulary = words();
        let mut parts: Vec<_> = vocabulary.phrases.tokens(input, true).collect();
        // A yes/no question often shares every subject noun with a note on
        // a different policy. Also require the proposed action or condition.
        let confirmation = parts
            .iter()
            .any(|w| matches!(*w, "mi" | "mu" | "varmi" | "yokmu"))
            || (matches!(
                parts.first(),
                Some(&("do" | "does" | "did" | "can" | "is" | "are" | "will" | "has" | "have"))
            ) && !parts
                .iter()
                .any(|w| matches!(*w, "what" | "when" | "where" | "who" | "how" | "which")));
        let measure = phrases::Measure::from(&parts);
        let memory = parts.contains(&"memory")
            || parts.contains(&"ram")
            || measure == phrases::Measure::Bytes;
        let property = phrases::properties(&mut parts);
        let mut focus = phrases::subject(&parts);
        // A number about the right project can still count the wrong thing.
        // Keep the counted noun even when it follows the question word.
        if measure == phrases::Measure::Count
            && let Some(noun) = parts
                .iter()
                .skip_while(|w| **w != "kac")
                .skip(1)
                .find(|w| !matches!(**w, "adet" | "tane") && !vocabulary.stop.contains(*w))
            && !vocabulary.filler.contains(noun)
            // A word before the predicate can be a noun even when its
            // last syllable resembles a verb ending ("kaç defter satıldı").
            && (!phrases::finite_verb(noun)
                || parts.last().is_some_and(|last| last != noun && phrases::finite_verb(last)))
        {
            focus.push(*noun);
        }
        let mut parts = parts.into_iter().peekable();
        let mut subject = Vec::new();
        let mut english = false;
        let mut calendar = false;
        while let Some(word) = parts.next() {
            english |= matches!(
                word,
                "what"
                    | "which"
                    | "when"
                    | "where"
                    | "how"
                    | "who"
                    | "is"
                    | "will"
                    | "could"
                    | "would"
                    | "can"
                    | "tell"
                    | "remind"
                    | "show"
                    | "please"
                    | "the"
            );
            calendar |= matches!(word, "day" | "date");
            let word = match (word, parts.peek().copied()) {
                ("go" | "goes" | "going" | "went", Some("live")) => {
                    parts.next();
                    "launch"
                }
                // Announcing a date for a product asks for its publication
                // date. Asking when to announce it is a separate event.
                ("announce", Some("for")) if calendar => "publish",
                ("settle" | "settled" | "agree" | "agreed" | "decide" | "decided", Some("on")) => {
                    parts.next();
                    continue;
                }
                ("how", Some("big")) | ("much", Some("space")) => {
                    parts.next();
                    "size"
                }
                ("back" | "backing" | "backs" | "backed", Some("up")) => {
                    parts.next();
                    "backup"
                }
                ("prod", _) => "production",
                ("izin", Some("vermistik" | "veriyoruz" | "veriliyor"))
                    if input.contains("kac ") =>
                {
                    parts.next();
                    continue;
                }
                ("what", Some("time")) => {
                    parts.next();
                    continue;
                }
                ("ne", Some("zaman")) => {
                    parts.next();
                    continue;
                }
                ("yayina", Some(verb)) if verb.starts_with("gir") || verb.starts_with("cik") => {
                    parts.next();
                    "yayin"
                }
                _ if word.len() >= 11 && word.is_ascii() => word
                    .strip_suffix("yacagiz")
                    .or_else(|| word.strip_suffix("yecegiz"))
                    .unwrap_or(word),
                _ => word,
            };
            if !vocabulary.filler.contains(word) || unit(word) {
                subject.push(word);
            }
        }
        let mut query = Self::build(subject.into_iter(), true);
        query.measure = measure;
        if matches!(measure, phrases::Measure::Any | phrases::Measure::Bytes)
            && query.terms.iter().any(|t| t.word == "cache")
            && !query.terms.iter().any(|t| t.word == "disk")
            && let Some(term) = query.terms.iter_mut().find(|t| t.word == "size")
        {
            query.measure = phrases::Measure::Capacity { memory };
            term.related.extend([
                "budget",
                "capacity",
                "limit",
                "cap",
                "allocate",
                "storage",
                "megabytes",
                "gigabytes",
                "bytes",
                "mb",
                "gb",
                "kb",
                "mib",
                "gib",
            ]);
        }
        if query
            .terms
            .iter()
            .any(|t| t.word.bytes().any(|b| b.is_ascii_digit()))
        {
            query.numbers = Some(Numbers::new(input));
        }
        let mut topics = query.terms.iter().filter(|term| !unit(&term.word));
        let count = topics.clone().count();
        // Use the intersection only where the final evidence check already
        // requires both anchors, an explicit subject or a short English phrase.
        query.english_question = english;
        query.require_all = confirmation
            || (2..=6).contains(&count)
                && !input.contains(". ")
                && (property
                    || english
                    || count == 2
                    || topics.all(|term| focus.contains(&term.word.as_str())));
        (query, focus)
    }
    fn build<'a>(input: impl Iterator<Item = &'a str>, automatic: bool) -> Self {
        let vocabulary = words();
        let mut seen = HashSet::new();
        let terms: Vec<_> = input
            .filter(|w| !vocabulary.stop.contains(w) && seen.insert(*w))
            .take(24)
            .map(|w| Term {
                word: w.to_string(),
                meant: vec![],
                related: vocabulary
                    .groups
                    .iter()
                    .chain(vocabulary.hints.iter().filter(|_| automatic))
                    .filter(|group| group.iter().any(|entry| inflected(w, entry)))
                    .flatten()
                    .copied()
                    .collect(),
            })
            .collect();
        Self {
            measure: phrases::Measure::Any,
            aliases: automatic
                && terms.iter().any(|t| {
                    vocabulary.phrases.contains(&t.word)
                        || t.related.iter().any(|r| vocabulary.phrases.contains(r))
                }),
            terms,
            automatic,
            english_question: false,
            require_all: false,
            numbers: None,
        }
    }
    pub fn check_excerpt(&self) -> bool {
        self.numbers.is_some()
            || !matches!(
                self.measure,
                phrases::Measure::Any | phrases::Measure::Count
            )
    }
    pub fn accepts_excerpt(&self, text: &str) -> bool {
        self.measure.accepts(text) && self.numbers.as_ref().is_none_or(|n| n.matches(text))
    }
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }
    /// Score only the excerpt the agent would actually see. A unit or a
    /// single common word is weak evidence, even on a strong FTS hit.
    pub fn topic_score(
        &self,
        text: &str,
        focus: &[&str],
        prompt: &relations::Question<'_>,
    ) -> usize {
        let vocabulary = words();
        let topic = |word: &str| {
            (word.chars().count() >= 3 || word.bytes().any(|b| b.is_ascii_digit()))
                && !vocabulary.filler.contains(word)
        };
        let folded = fold(text);
        let words: Vec<_> = vocabulary
            .phrases
            .tokens(&folded, self.aliases)
            .filter(|w| topic(w))
            .collect();
        let mut seen = HashSet::new();
        let mut adjacent = false;
        let mut strong = false;
        let mut previous = None;
        let mut missing = 0;
        for term in self.terms.iter().filter(|t| topic(&t.word)) {
            // A related word can help search, but does not establish a named variant.
            let specific = vocabulary.specific.contains(term.word.as_str());
            let current = words
                .iter()
                .enumerate()
                .filter(|(_, word)| {
                    !specific
                        || **word == term.word
                        || (term.word == "production" && **word == "prod")
                        || (vocabulary.specific.contains(**word)
                            && (word.strip_suffix('s') == Some(term.word.as_str())
                                || term.word.strip_suffix('s') == Some(**word)))
                })
                .map(|(i, word)| (i, term.memory_weight(word, self)))
                .filter(|(i, score)| *score > 0.0 && !seen.contains(i))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((pos, score)) = current {
                strong |= score >= 0.75;
                seen.insert(pos);
                adjacent |= previous.is_some_and(|p| pos.abs_diff(p) == 1);
                previous = Some(pos);
            } else {
                if self.require_all
                    || specific
                    || matches!(
                        term.word.as_str(),
                        "format" | "typeface" | "kodlama" | "mobile"
                    )
                    || focus.contains(&term.word.as_str())
                    || prompt.missing_object(&term.word, &folded)
                    || term.word.bytes().any(|b| b.is_ascii_digit())
                {
                    return 0;
                }
                missing += 1;
                previous = None;
            }
        }
        if strong
            // Expanded words may add weak overlap. Preserve the original
            // long-question rule when there was no phrase expansion.
            && (!self.aliases || missing <= seen.len() || seen.len() >= 4)
            && (seen.len() >= 3 || (seen.len() == 2 && (adjacent || missing == 0)))
            && self.measure.accepts(&folded)
            && matches_request(prompt.input, &folded, missing)
            && relations::compatible(prompt, &folded, missing)
        {
            // A unit can break a tie, but cannot qualify a record by itself.
            let unit = self
                .terms
                .iter()
                .any(|term| unit(&term.word) && tokens(&folded).any(|word| word == term.word));
            2 * seen.len() + usize::from(unit)
        } else {
            0
        }
    }
    /// Give an explicit label plus identifier priority only for strict
    /// questions. Both tokens come from the alphanumeric tokenizer.
    pub fn numbered_phrase(&self) -> Option<(String, &str)> {
        let numbers = self.numbers.as_ref()?;
        let (label, id) = numbers.subjects.first()?;
        if !self.require_all || !self.terms.iter().any(|t| t.word == *label) {
            return None;
        }
        Some((format!("\"{label} {id}\""), &numbers.question))
    }
    /// Ordinary words allow endings. Numbers and mixed IDs must match exactly.
    pub fn candidates(&self) -> String {
        let mut clauses = Vec::new();
        for term in &self.terms {
            if self.require_all && unit(&term.word) {
                continue;
            }
            if term.word.bytes().any(|b| b.is_ascii_digit()) {
                clauses.push(format!("\"{}\"", term.word));
                continue;
            }
            // The fourth letter may soften before a Turkish suffix (renk /
            // rengi). Do not let an intersection discard that row before the
            // normal word scorer can check the ending.
            let softened = self.require_all
                && matches!(
                    term.word.as_bytes().get(3),
                    Some(b'k' | b'g' | b't' | b'd' | b'p' | b'b')
                );
            let prefix: String = term
                .word
                .chars()
                .take(if softened { 3 } else { 4 })
                .collect();
            let mut parts = vec![format!("\"{prefix}\"*")];
            // A four-character index prefix misses city/cities and copy/copies.
            // Add only the exact counterpart, never the broader three-letter prefix.
            if let Some((stem, plural)) = y_ending(&term.word)
                && stem.len() == 3
                && !softened
            {
                let ending = if plural { "y" } else { "ies" };
                parts.push(format!("\"{stem}{ending}\""));
            }
            parts.extend(term.related.iter().map(|s| {
                if s.bytes().any(|b| b.is_ascii_digit()) {
                    format!("\"{s}\"")
                } else {
                    format!("\"{s}\"*")
                }
            }));
            if self.aliases {
                // An equivalent expression can also be reached by a related term.
                // Apply the same spelling rules to the index and the excerpt.
                let phrases = &words().phrases;
                phrases.alternatives(&term.word, &mut parts);
                for related in &term.related {
                    phrases.alternatives(related, &mut parts);
                }
            }
            parts.sort();
            parts.dedup();
            if self.require_all {
                clauses.push(format!("({})", parts.join(" OR ")));
            } else {
                clauses.extend(parts);
            }
        }
        clauses.sort();
        clauses.dedup();
        clauses.join(if self.require_all { " AND " } else { " OR " })
    }
    /// Rank folded (title, body) pairs. Titles count twice. Keep token
    /// weights for one search only, borrowing keys from the folded input.
    pub fn best<'a>(
        &self,
        rows: impl Iterator<Item = (&'a str, &'a str)>,
        total: usize,
        limit: usize,
    ) -> Vec<usize> {
        let vocabulary = &words().phrases;
        let mut known = HashMap::new();
        let mut weights = Vec::new();
        let mut found = vec![0usize; self.terms.len()];
        let mut hits = Vec::with_capacity(rows.size_hint().0);
        for (title, body) in rows {
            let mut strongest = vec![0f64; self.terms.len()];
            let mut amount = vec![0f64; self.terms.len()];
            let mut length = 0f64;
            for (part, boost) in [(title, 2.0), (body, 1.0)] {
                for token in vocabulary.tokens(part, self.aliases) {
                    length += 1.0;
                    let range = known.entry(token).or_insert_with(|| {
                        let start = weights.len();
                        for (i, t) in self.terms.iter().enumerate() {
                            let w = t.memory_weight(token, self);
                            if w > 0.0 {
                                weights.push((i, w));
                            }
                        }
                        start..weights.len()
                    });
                    for &(i, w) in &weights[range.clone()] {
                        strongest[i] = strongest[i].max(w);
                        amount[i] += w * boost;
                    }
                }
            }
            for (i, w) in strongest.iter().enumerate() {
                found[i] += usize::from(*w > 0.0);
            }
            hits.push((strongest, amount, length));
        }
        let average = hits.iter().map(|h| h.2).sum::<f64>() / hits.len().max(1) as f64;
        // A word no row holds counts like a word one row holds. Otherwise the words around a question
        // ("reply with only the number") outweigh the ones that matter, most of all in a small memory.
        let rarity: Vec<f64> = found
            .iter()
            .map(|n| (1.0 + (total as f64 + 0.5) / ((*n).max(1) as f64 + 0.5)).ln())
            .collect();
        let whole: f64 = rarity.iter().sum();
        // Long prompts mention many things; two well matched words are enough there.
        let needed = (whole * 0.3).min(2.0 * whole / self.terms.len().max(1) as f64);
        let mut scored: Vec<(f64, usize)> = vec![];
        for (row, (strongest, amount, length)) in hits.iter().enumerate() {
            let covered: f64 = strongest.iter().zip(&rarity).map(|(w, r)| w * r).sum();
            if covered == 0.0 || covered < needed {
                continue;
            }
            let norm = 0.6 + 0.4 * length / average.max(1.0);
            let score = strongest
                .iter()
                .zip(amount)
                .zip(&rarity)
                .map(|((w, n), r)| w * r * n * 2.2 / (n + 1.2 * norm))
                .sum();
            scored.push((score, row));
        }
        // Newer rows come later, so they win a tie.
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        let top = scored.first().map_or(0.0, |s| s.0);
        scored
            .into_iter()
            .take_while(|(score, _)| *score >= top * 0.45)
            .take(limit)
            .map(|(_, row)| row)
            .collect()
    }
}

#[cfg(test)]
mod english_tests {
    use super::y_ending;
    #[test]
    fn plurals_only_expand_full_alphabetic_suffixes() {
        assert_eq!(y_ending("copy"), Some(("cop", false)));
        assert_eq!(y_ending("copies"), Some(("cop", true)));
        for word in [
            "day", "days", "keys", "essay", "relays", "toies", "copy3", "v2copy", "new_copy",
            "örneky",
        ] {
            assert_eq!(y_ending(word), None, "{word}");
        }
    }
}
