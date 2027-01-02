//! Bounded English inflections and actor checks for full questions.
use super::{evidence, lexicon, neutral, same, tokens};

/// Long questions can match several background nouns yet omit the
/// requested detail. Require evidence for a whole, bounded phrase, not
/// every word in a description. Measure words have their own value checks.
pub(super) fn unsupported_detail(query: &[&str], doc: &[&str], expanded: bool) -> bool {
    let absent = |w: &str| {
        w.len() >= 3 && !neutral(w) && !super::light(w) && !doc.iter().any(|d| same(w, d))
    };
    if let ["how", "can" | "do" | "should", "we" | "i", action, ..] = query
        && absent(action)
    {
        return true;
    }
    if query.iter().any(|w| matches!(*w, "maximum" | "minimum"))
        && !doc.iter().any(|w| {
            super::numeric(w) || matches!(*w, "maximum" | "minimum" | "restrict" | "capacity")
        })
    {
        return true;
    }
    // A setup clause can mention a setting which is not itself being
    // queried. Only this omission check follows the actual WH clause.
    // Explicit names, numbers and conflicts still use the entire prompt.
    let query = &query[query
        .iter()
        .rposition(|s| matches!(*s, "what" | "which" | "where" | "who"))
        .unwrap_or(0)..];
    query.windows(3).enumerate().any(|(i, p)| {
        let [marker, first, second] = [p[0], p[1], p[2]];
        let next = query.get(i + 3).copied();
        let bounded = next.is_none_or(neutral);
        let required = match marker {
            // A determiner can also introduce two qualifiers on a shared noun.
            "a" | "an" | "the" => {
                expanded && bounded
                    || next.is_some_and(|n| !neutral(n) && doc.iter().any(|d| same(n, d)))
            }
            // An introductory gerund can describe the task rather than a subject.
            "what" | "which" => {
                bounded
                    && (expanded || marker == "which")
                    && !first.ends_with("ing")
                    && !(first == "number" && doc.iter().any(|s| super::numeric(s)))
            }
            // A trailing state or event can change the scope of a policy.
            "is" | "are" | "was" | "were" => next.is_none() && first.ends_with("ing"),
            _ => false,
        };
        required && absent(first) && absent(second)
    })
}

// The longest common prefix can absorb part of an ending, e.g. the
// shared e in moves/moved and indexes/indexed. Compare complete pairs.
pub(super) fn forms(stem: &str, x: &str, y: &str) -> bool {
    let pair = |verb: &str, other: &str| match other {
        "d" => stem.len() >= 4 && stem.ends_with('e') && matches!(verb, "" | "s"),
        "ied" | "ies" => !stem.ends_with(['a', 'e', 'i', 'o', 'u']) && matches!(verb, "y" | "ying"),
        // Require longer stems for action nouns. Keep state distinct
        // from both statement and station.
        "ment" | "ments" => {
            stem.len() >= 5 && !stem.ends_with('e') && matches!(verb, "" | "s" | "ed" | "ing")
        }
        "ation" | "ations" | "ion" | "ions" => {
            stem.len() >= 5
                && (other.starts_with('a') || stem.ends_with("at"))
                && matches!(verb, "e" | "es" | "ed" | "ing")
        }
        _ => false,
    };
    pair(x, y) || pair(y, x)
}

fn active_role(verb: &str) -> bool {
    "own approve audit review lead manage maintain coordinate supervise oversee handle sign authorize edit chair"
        .split_whitespace().any(|v| same(v, verb))
}

pub(super) fn question_terms(input: &str) -> Vec<&str> {
    let mut terms: Vec<_> = lexicon().tokens(input, true).collect();
    // "Responsible for reviewing" asks for the reviewer, not the owner of
    // the object. Keep the actual requested action as the predicate.
    if let ["person", "is" | "was", "owner", verb, ..] = terms.as_slice()
        && verb.len() >= 5
        && verb.ends_with("ing")
    {
        terms.drain(1..3);
    }
    terms
}

// A capitalized first word counts as a name only if it performs the
// requested action on the requested object. "Annual reviews cover X" and
// "Quarterly audits of X" are noun phrases, not people performing reviews.
fn role_clause(q: &[&str], doc: &[&str]) -> bool {
    let [name, action, rest @ ..] = doc else {
        return false;
    };
    if neutral(name)
        || matches!(
            *name,
            "service"
                | "system"
                | "server"
                | "bot"
                | "software"
                | "app"
                | "script"
                | "product"
                | "nobody"
                | "none"
                | "nothing"
                | "someone"
                | "anyone"
                | "everyone"
        )
        || rest
            .iter()
            .any(|s| matches!(*s, "not" | "never" | "without" | "no"))
    {
        return false;
    }
    let (requested, object) = match q {
        ["person", "is" | "was", "owner" | "person", object @ ..] => ("owner", object),
        [
            "person",
            "is" | "was" | "are" | "were",
            object @ ..,
            verb,
            "by",
        ] => (*verb, object),
        ["person", verb, object @ ..] => (*verb, object),
        _ => return false,
    };
    let article = |s: &&str| matches!(*s, "the" | "a" | "an" | "our" | "all");
    let mut target = object.iter().copied().skip_while(article).peekable();
    let mut actual = rest.iter().copied().skip_while(article);
    same(requested, action)
        && target.peek().is_some()
        && target.all(|s| actual.next().is_some_and(|w| same(s, w)))
}

fn finite_role(text: &str) -> bool {
    tokens(text)
        .nth(1)
        .is_some_and(|verb| (verb.ends_with('s') || verb.ends_with("ed")) && active_role(verb))
}

pub(in crate::rank) fn named_actor(input: &str, text: &str) -> bool {
    finite_role(text) && role_clause(&question_terms(input), &evidence(text))
}

// Bare hooks also need to reject a noun that looks like the requested verb.
// Do not apply the direct-verb rule to a role label like "the owner of ...".
pub(super) fn misread_role(q: &[&str], doc: &[&str], text: &str) -> bool {
    matches!((q, doc), (["person", action, ..], [_, verb, ..]) if same(action, verb))
        && finite_role(text)
        && !role_clause(q, doc)
}

#[cfg(test)]
mod tests {
    use super::super::{conflict, names_match, same};
    #[test]
    fn absent_phrase_needs_two_independent_gaps() {
        let query = super::question_terms("which support contract does the field office use?");
        let doc = super::evidence("the field office opens at noon");
        assert!(super::unsupported_detail(&query, &doc, true));
        let doc = super::evidence("the field office uses yearly contracts");
        assert!(!super::unsupported_detail(&query, &doc, true));
    }
    #[test]
    fn distinguish_setup_from_a_requested_qualifier() {
        let doc = super::evidence("the field office uses yearly contracts");
        for input in [
            "while on a crowded bus, which contracts does the field office use?",
            "a visitor wondered which contracts the field office uses",
        ] {
            assert!(!super::unsupported_detail(
                &super::question_terms(input),
                &doc,
                true
            ));
        }
        assert!(conflict(&["weekly", "report"], &["monthly", "report"]));
        assert!(conflict(&["without", "sugar"], &["without", "salt"]));
        assert!(!conflict(&["without", "sugar"], &["without", "sugar"]));
    }

    #[test]
    fn english_forms_match_in_both_directions() {
        for forms in [
            ["move", "moves", "moved", "moving"],
            ["manage", "manages", "managed", "managing"],
            ["index", "indexes", "indexed", "indexing"],
            ["copy", "copies", "copied", "copying"],
            ["assign", "assigns", "assigned", "assignment"],
            ["expire", "expires", "expired", "expiration"],
            ["activate", "activates", "activated", "activation"],
        ] {
            for a in forms {
                for b in forms {
                    assert!(same(a, b), "{a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn grammatical_matches_preserve_names_and_constraints() {
        for (a, b) in [
            ("v2move", "v2moved"),
            ("see", "seed"),
            ("state", "station"),
            ("state", "statement"),
            ("assign", "assignee"),
            ("index", "indexable"),
            ("expire", "experiment"),
            ("east", "west"),
        ] {
            assert!(!same(a, b) && !same(b, a), "{a} vs {b}");
        }
        assert!(!names_match("Where is MOVE?", "moved to the attic"));
        assert!(same("renk", "rengi"));
        assert!(conflict(
            &["moves", "from", "east", "to", "west"],
            &["moved", "from", "west", "to", "east"]
        ));
    }
}
