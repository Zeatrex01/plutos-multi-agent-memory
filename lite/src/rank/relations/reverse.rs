//! Start at the answer. A reason, location or named value must occur in
//! the same visible record as the subject. A second record sharing one
//! common word is not a competing explanation; a near tie is.
use super::{Question, conflict, light, neutral, required, same, subject_guard, tokens};

#[derive(Default)]
pub(super) struct Contrast {
    best: u32,
    second: u32,
    answer: Option<String>,
}

impl Contrast {
    pub(super) fn choice(&self) -> Option<&str> {
        (self.best >= self.second + 2)
            .then_some(self.answer.as_deref())
            .flatten()
    }

    pub(super) fn observe(&mut self, count: u32) -> bool {
        if count <= self.best {
            self.second = self.second.max(count);
            return false;
        }
        self.second = self.best;
        self.best = count;
        self.answer = None;
        count >= self.second + 2
    }

    pub(super) fn accept(&mut self, raw: &str) {
        self.answer = Some(raw.to_owned());
    }
}

fn member(term: &str, list: &str) -> bool {
    list.split_whitespace().any(|v| term == v)
}

// An infinitive in "agreed to keep" may be the action itself.
// A causal question needs evidence for something beyond that action.
fn reason(text: &str) -> bool {
    const PURPOSE: &str = "ensure prevent avoid reduce keep allow make help save protect improve give limit enable minimize discourage support simplify preserve maintain provide increase decrease let judge";
    const COMPLEMENT: &str =
        "agreed decided chose plan intend have need want required asked allowed able going used";
    let mut previous = "";
    let mut it = tokens(text).peekable();
    while let Some(word) = it.next() {
        let Some(&next) = it.peek() else { break };
        match word {
            "because" | "therefore" | "hence" => return true,
            "so" if !matches!(next, "many" | "much" | "far" | "long" | "on") => return true,
            "due" | "owing" if next == "to" => return true,
            "for"
                if matches!(
                    next,
                    "future" | "safety" | "privacy" | "security" | "accessibility"
                ) =>
            {
                return true;
            }
            "to" if !member(previous, COMPLEMENT) && member(next, PURPOSE) => return true,
            _ => previous = word,
        }
    }
    false
}

impl Question<'_> {
    // A reason on the next sentence may explain a different decision.
    // Retain explicit actions even when the preceding words are fillers.
    pub(crate) fn explains(&self, text: &str) -> bool {
        let folded = super::fold(text);
        let action = self.terms.windows(2).find_map(|pair| {
            (matches!(pair[0], "we" | "i" | "they" | "you") && !neutral(pair[1]) && !light(pair[1]))
                .then_some(pair[1])
        });
        folded.split(['.', '!', '?', ';', '\n']).any(|sentence| {
            if !reason(sentence) {
                return false;
            }
            let doc = super::evidence(sentence);
            let has = |word: &str| doc.iter().any(|w| same(word, w));
            action.is_none_or(has)
                && self
                    .terms
                    .iter()
                    .filter(|w| !neutral(w) && !light(w) && has(w))
                    .take(2)
                    .count()
                    >= 2
        })
    }

    // Only for the complete, bounded pool. Treat a matching subject
    // without a value of the requested type as an abstention.
    pub(super) fn reverse(
        &self,
        text: &str,
        folded: &str,
        doc: &[&str],
        hits: u64,
        absent: u64,
    ) -> bool {
        let q = &self.terms;
        let n = hits.count_ones();
        let gaps = absent.count_ones();

        const QUALIFIER: &str = "new legacy version failure success owner approval storage only no different other another avoid instead";
        let missing = |i: usize| absent >> i & 1 != 0;
        if gaps > 1
            || !matches!(q.first(), Some(&("why" | "what" | "place")))
            || q.iter()
                .enumerate()
                .any(|(i, w)| missing(i) && (required(w) || member(w, QUALIFIER)))
            || doc
                .iter()
                .any(|s| matches!(*s, "never" | "not" | "without") && !q.contains(s))
            || conflict(q, doc)
            || !subject_guard(self.input, folded)
        {
            return false;
        }
        let end = q
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, w)| !neutral(w) && !light(w))
            .take(2)
            .all(|(i, _)| hits >> i & 1 != 0);
        if q.first() == Some(&"why") {
            return gaps == 0 && end;
        }
        if super::english::unsupported_detail(q, doc, true) {
            return false;
        }
        if !end || n < 3 {
            return false;
        }
        match self.kind {
            Some("place") => {
                gaps == 0
                    && doc
                        .iter()
                        .any(|s| member(s, "in into at on near beside inside outside"))
            }
            None if q.first() == Some(&"what") => {
                let named = tokens(text).skip(1).any(|w| {
                    w.starts_with(char::is_uppercase) && !q.iter().any(|s| same(s, &super::fold(w)))
                });
                named
                    && !q
                        .iter()
                        .enumerate()
                        .any(|(i, _)| missing(i) && i > 0 && !neutral(q[i - 1]))
            }
            _ => false,
        }
    }
}
