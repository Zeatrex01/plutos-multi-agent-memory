//! Code that fits a description: "break long help lines to fit the terminal" finds `wrap`.
//!
//! No index and no model. One pass over the source counts the words of the question in every
//! definition: in its name, its comment, its first line and its body. `parseOptionsEnv` holds the
//! words parse, options and env. The ranking is BM25 with a weight for each of those places
//! (Robertson, Zaragoza and Taylor 2004, "Simple BM25 extension to multiple weighted fields").
use crate::graph::{self, Graph};
use crate::rank::{Term, fold};
use std::{collections::HashMap, path::Path};

/// How much one mention counts, by where it stands.
const NAME: f32 = 6.0;
const ABOVE: f32 = 2.0;
const LINE: f32 = 2.0;
const BODY: f32 = 1.0;
const PATH: f32 = 1.5;
/// A related word (`remove` for delete) counts less than the word itself.
const RELATED: f32 = 0.4;
/// BM25: how fast more mentions stop adding, and how much a long text is held back.
const MANY: f32 = 2.5;
const FLAT: f32 = 0.75;
/// How much of the score hangs on how many of the words are there.
const COVER: f32 = 0.6;
/// What the whole file adds to a place in it, and what is left for a test.
const WHOLE: f32 = 0.3;
const TEST: f32 = 0.7;
/// A place that holds less than this share of the question is a guess, not an answer.
const LEAST: f32 = 0.1;
/// How many files and how many places in each are named.
const FILES: usize = 6;
const PLACES: usize = 3;
/// How much source one question reads.
const BYTES: usize = 64_000_000;
/// A definition shorter than this many words is not taken for a better fit because it is short.
const SHORT: f32 = 30.0;

/// Files that hold code or say something about it. Data files only add noise.
fn readable(file: &str) -> bool {
    graph::source(file)
        && !file.ends_with(".json")
        && !file.ends_with(".gltf")
        && !file.ends_with(".tscn")
        && !file.ends_with(".tres")
}
/// The words of a line: `readFileSync2` is read, file, sync and 2, `HTTPServer` http and server.
pub fn words(line: &str, mut each: impl FnMut(&str)) {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_alphanumeric() && b[i] < 128 {
            i += 1;
            continue;
        }
        let start = i;
        let mut wide = false;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] >= 128) {
            wide |= b[i] >= 128;
            if i > start && !wide {
                let (last, now) = (b[i - 1], b[i]);
                let next = b.get(i + 1).is_some_and(u8::is_ascii_lowercase);
                if now.is_ascii_uppercase() && (!last.is_ascii_uppercase() || next)
                    || now.is_ascii_digit() != last.is_ascii_digit()
                {
                    break;
                }
            }
            i += 1;
        }
        if i - start < 40 {
            each(&line[start..i])
        }
    }
}
/// Lowercase and without marks, in a buffer that is used again.
fn plain(word: &str, into: &mut String) {
    into.clear();
    if word.is_ascii() {
        into.extend(word.chars().map(|c| c.to_ascii_lowercase()))
    } else {
        into.push_str(&fold(word))
    }
}
/// `saveThing` or `save_thing`: written like a name in code, not like a word.
pub fn name(word: &str) -> bool {
    word.len() >= 4
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        && (word.contains('_') || word.chars().skip(1).any(char::is_uppercase))
}
/// The names of code that a question spells out.
pub fn names(question: &str) -> Vec<&str> {
    let mut found: Vec<&str> = question
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
        .collect();
    found.retain(|w| name(w));
    found
}
/// A file that tests or shows other code. It repeats the words of what it tests.
fn test(file: &str) -> bool {
    let lower = file.to_lowercase();
    lower.split(['/', '.', '-', '_']).any(|part| {
        matches!(
            part,
            "test"
                | "tests"
                | "spec"
                | "specs"
                | "mock"
                | "mocks"
                | "fixtures"
                | "example"
                | "examples"
        )
    })
}
/// What one definition holds of the question.
struct Unit {
    file: usize,
    /// Index into the file's definitions; the top of the file has none.
    definition: Option<usize>,
    /// The best match of each term, 0 to 1, and the weighted number of matches.
    best: Vec<f32>,
    count: Vec<f32>,
    length: f32,
}
impl Unit {
    fn new(file: usize, definition: Option<usize>, terms: usize) -> Self {
        Self {
            file,
            definition,
            best: vec![0.0; terms],
            count: vec![0.0; terms],
            length: 0.0,
        }
    }
    fn add(&mut self, fit: &[f32], place: f32) {
        for ((best, count), fit) in self.best.iter_mut().zip(&mut self.count).zip(fit) {
            *best = best.max(*fit);
            *count += fit * place
        }
    }
}
/// Versioned names require lexical evidence beyond a matching number.
pub fn numbered(q: &str) -> bool {
    q.bytes().any(|c| c.is_ascii_digit())
        && q.chars().any(char::is_alphabetic)
        && q.chars().all(|c| c.is_alphanumeric() || c == '_')
}
pub fn component(text: &str, q: &str) -> bool {
    let compound = q.contains('_');
    text.split(|c: char| !c.is_alphanumeric() && (c != '_' || !compound))
        .any(|part| part.eq_ignore_ascii_case(q))
}

pub fn find(g: &Graph, root: &Path, question: &str) -> Vec<(String, Vec<String>)> {
    let numbered = numbered(question);
    let terms = Term::for_code(question);
    if terms.is_empty() {
        return vec![];
    }
    let n = terms.len();
    // Words of the source seen so far, with how well each fits every term. Most fit none.
    let mut known: HashMap<String, Option<Vec<f32>>> = HashMap::new();
    let mut weigh = move |word: &str, buffer: &mut String| -> Option<Vec<f32>> {
        plain(word, buffer);
        if let Some(fit) = known.get(buffer.as_str()) {
            return fit.clone();
        }
        let fit: Vec<f32> = terms
            .iter()
            .map(|t| match t.weight(buffer) as f32 {
                w if w < 0.6 => w.min(RELATED),
                w => w,
            })
            .collect();
        let fit = fit.iter().any(|w| *w > 0.0).then_some(fit);
        known.insert(buffer.clone(), fit.clone());
        fit
    };
    let mut buffer = String::new();
    let mut files: Vec<(&String, Vec<f32>)> = vec![];
    let mut units: Vec<Unit> = vec![];
    let mut sizes = vec![];
    let (mut total, mut length, mut bytes) = (0usize, 0f32, 0usize);
    let mut holds = vec![0f32; n];
    for file in g.names().filter(|f| readable(f)) {
        let Some(text) = graph::read_small(&root.join(file), 4_000_000) else {
            continue;
        };
        bytes += text.len();
        if bytes > BYTES {
            break;
        }
        if numbered && !component(file, question) && !component(&text, question) {
            continue;
        }
        // Machine-made code: one line holds everything, so no place in it can be named.
        if text.len() > 20_000 && text.len() / text.lines().count().max(1) > 400 {
            continue;
        }
        let mut path = vec![0f32; n];
        words(file, |w| {
            if let Some(fit) = weigh(w, &mut buffer) {
                for (p, f) in path.iter_mut().zip(&fit) {
                    *p = p.max(*f)
                }
            }
        });
        let definitions = g.definitions(file);
        let mut next = 0;
        let mut unit = Unit::new(files.len(), None, n);
        let mut size = 0f32;
        let mut close = |unit: Unit| {
            if unit.length == 0.0 {
                return;
            }
            total += 1;
            length += unit.length;
            size += unit.length;
            for (h, b) in holds.iter_mut().zip(&unit.best) {
                *h += f32::from(*b > 0.0)
            }
            if unit.best.iter().any(|b| *b > 0.0) {
                units.push(unit)
            }
        };
        for (row, line) in text.lines().enumerate() {
            while let Some((name, from, _)) = definitions.get(next)
                && *from as usize <= row
            {
                let fresh = Unit::new(files.len(), Some(next), n);
                close(std::mem::replace(&mut unit, fresh));
                words(name, |w| {
                    unit.length += 1.0;
                    if let Some(fit) = weigh(w, &mut buffer) {
                        unit.add(&fit, NAME)
                    }
                });
                next += 1
            }
            let place = match unit.definition.map(|d| definitions[d].2 as usize) {
                Some(at) if row < at => ABOVE,
                Some(at) if row == at => LINE,
                _ => BODY,
            };
            words(line, |w| {
                unit.length += 1.0;
                if let Some(fit) = weigh(w, &mut buffer) {
                    unit.add(&fit, place)
                }
            });
        }
        close(unit);
        files.push((file, path));
        sizes.push(size);
    }
    let average = (length / total.max(1) as f32).max(1.0);
    let rarity: Vec<f32> = holds
        .iter()
        .map(|h| (1.0 + (total as f32 - h + 0.5) / (h + 0.5)).ln())
        .collect();
    let whole: f32 = rarity.iter().sum();
    // The file as a whole: a file that is about the subject beats one that mentions it once.
    let mut sums = vec![(vec![0f32; n], 0f32); files.len()];
    for u in &units {
        for (s, c) in sums[u.file].0.iter_mut().zip(&u.count) {
            *s += c
        }
    }
    for (s, l) in sums.iter_mut().zip(&sizes) {
        s.1 = *l
    }
    let mean = (length / files.len().max(1) as f32).max(1.0);
    let spelled = names(question);
    let asked = question.to_lowercase().contains("test");
    let about: Vec<f32> = sums
        .iter()
        .enumerate()
        .map(|(f, (count, size))| {
            let norm = (1.0 - FLAT) + FLAT * size / mean;
            (0..n)
                .map(|i| {
                    let c = count[i] + files[f].1[i] * NAME;
                    rarity[i] * c * (1.0 + MANY) / (c + MANY * norm)
                })
                .sum()
        })
        .collect();
    let mut scored: Vec<(f32, &Unit)> = units
        .iter()
        .map(|u| {
            let path = &files[u.file].1;
            let norm = (1.0 - FLAT) + FLAT * u.length.max(SHORT) / average;
            let (mut score, mut covered) = (0.0, 0.0);
            for i in 0..n {
                let count = u.count[i] + path[i] * PATH;
                score += rarity[i] * count * (1.0 + MANY) / (count + MANY * norm);
                covered += rarity[i] * u.best[i].max(path[i] * 0.6)
            }
            // Many words of the question in one place mean more than one word many times.
            let share = covered / whole.max(0.01);
            if share < LEAST {
                return (0.0, u);
            }
            let score = score * ((1.0 - COVER) + COVER * share);
            let score = score + WHOLE * about[u.file];
            let named = u.definition.is_some_and(|d| {
                let name = g.definitions(files[u.file].0)[d].0.as_str();
                spelled.contains(&name)
            });
            let score = if named { score + 1000.0 } else { score };
            let minor = !asked && test(files[u.file].0);
            (if minor { score * TEST } else { score }, u)
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then((a.1.file, a.1.definition).cmp(&(b.1.file, b.1.definition)))
    });
    let mut found: Vec<(usize, Vec<String>)> = vec![];
    let top = scored.first().map_or(0.0, |s| s.0);
    for (score, unit) in scored {
        if score <= 0.0 || top < 1000.0 && score < top * 0.35 {
            break;
        }
        let at = found.iter().position(|(f, _)| *f == unit.file);
        let at = match at {
            Some(at) => at,
            None if found.len() < FILES => {
                found.push((unit.file, vec![]));
                found.len() - 1
            }
            None => continue,
        };
        if let Some(d) = unit.definition
            && found[at].1.len() < PLACES
        {
            let (name, _, row) = &g.definitions(files[unit.file].0)[d];
            found[at].1.push(format!("{name}:{}", row + 1))
        }
    }
    found
        .into_iter()
        .map(|(f, places)| (files[f].0.clone(), places))
        .collect()
}
