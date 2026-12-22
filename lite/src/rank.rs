use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Lowercase and drop Turkish diacritics, so either spelling finds the same note.
pub fn fold(text: &str) -> String {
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

struct Words {
    stop: HashSet<&'static str>,
    groups: Vec<Vec<&'static str>>,
}
fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| {
        let mut stop = HashSet::new();
        let mut groups = vec![];
        for line in include_str!("words.txt").lines() {
            if let Some(rest) = line.strip_prefix("stop ") {
                stop.extend(rest.split_whitespace());
            } else if !line.starts_with('#') && !line.is_empty() {
                groups.push(line.split_whitespace().collect());
            }
        }
        Words { stop, groups }
    })
}

/// A vocabulary entry matches a word that carries only a short ending after it.
fn inflected(word: &str, entry: &str) -> bool {
    word.strip_prefix(entry).is_some_and(|ending| {
        let extra = ending.chars().count();
        extra == 0 || (entry.len() >= 4 && extra <= 5) || (entry.len() == 3 && extra <= 3)
    })
}

struct Term {
    word: String,
    related: Vec<&'static str>,
}
impl Term {
    /// 1 for the same word, less for another ending, a compound or a related word.
    fn weight(&self, token: &str) -> f64 {
        if token == self.word {
            return 1.0;
        }
        let size = self.word.chars().count();
        if size >= 3 && token.starts_with(&self.word) {
            return 0.9;
        }
        let shared = token
            .chars()
            .zip(self.word.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let longest = size.max(token.chars().count());
        if shared >= 4 && shared * 5 >= size * 3 && longest - shared <= 5 {
            return 0.75;
        }
        if self.related.iter().any(|entry| inflected(token, entry)) {
            return 0.55;
        }
        0.0
    }
}
pub struct Query(Vec<Term>);
impl Query {
    pub fn new(text: &str) -> Self {
        let vocabulary = words();
        let mut seen = HashSet::new();
        let folded = fold(text);
        let terms = tokens(&folded)
            .filter(|w| !vocabulary.stop.contains(w) && seen.insert(w.to_string()))
            .take(24)
            .map(|w| Term {
                word: w.to_string(),
                related: vocabulary
                    .groups
                    .iter()
                    .filter(|group| group.iter().any(|entry| inflected(w, entry)))
                    .flatten()
                    .copied()
                    .collect(),
            })
            .collect();
        Self(terms)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// FTS5 expression that finds every row `best` could give a score to.
    pub fn candidates(&self) -> String {
        let mut parts: Vec<String> = vec![];
        for term in &self.0 {
            parts.push(term.word.chars().take(4).collect());
            parts.extend(term.related.iter().map(|s| s.to_string()));
        }
        parts.sort();
        parts.dedup();
        let quoted: Vec<_> = parts.iter().map(|p| format!("\"{p}\"*")).collect();
        quoted.join(" OR ")
    }
    /// Indexes of the best rows. `rows` holds (title, body); `total` is the size of the whole
    /// collection. Rows that share only a minor part of the query are left out.
    pub fn best(&self, rows: &[(String, String)], total: usize, limit: usize) -> Vec<usize> {
        let mut known: HashMap<String, Vec<f64>> = HashMap::new();
        let mut found = vec![0usize; self.0.len()];
        let mut hits = vec![];
        for (title, body) in rows {
            let mut strongest = vec![0f64; self.0.len()];
            let mut amount = vec![0f64; self.0.len()];
            let mut length = 0f64;
            for (part, boost) in [(title, 2.0), (body, 1.0)] {
                for token in tokens(&fold(part)) {
                    length += 1.0;
                    if !known.contains_key(token) {
                        let weights = self.0.iter().map(|t| t.weight(token)).collect();
                        known.insert(token.to_string(), weights);
                    }
                    for (i, w) in known[token].iter().enumerate() {
                        strongest[i] = strongest[i].max(*w);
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
        let rarity: Vec<f64> = found
            .iter()
            .map(|n| (1.0 + (total as f64 + 0.5) / (*n as f64 + 0.5)).ln())
            .collect();
        let whole: f64 = rarity.iter().sum();
        // Long prompts mention many things; two well matched words are enough there.
        let needed = (whole * 0.3).min(2.0 * whole / self.0.len().max(1) as f64);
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
