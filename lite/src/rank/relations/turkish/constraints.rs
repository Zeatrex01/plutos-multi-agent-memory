//! Reject an otherwise close match when it answers a different question.
//! Both literal and paraphrase lookup check the same visible excerpt.
use super::{
    Intent, aligned, axis, definite, dictionary, is_color, numeric, optional, qualifier, speech,
    subject,
};

impl Intent<'_> {
    pub(in crate::rank::relations) fn contradicts(&self, doc: &[&str], text: &str) -> bool {
        self.missing_answer(doc, text)
            || self.different_value(doc, text)
            || self.missing_clause(doc, text)
            || self.missing_subject(doc)
            || self.opposed(doc)
            || super::roles::conflict(self.input, &self.raw, text)
            || self.negated(doc, text)
            || self.wrong_object(doc, text)
            || self.target_conflict(text)
            || super::inflection::opposing_actions(&self.raw, text)
    }

    fn missing_answer(&self, doc: &[&str], text: &str) -> bool {
        use super::answer::{Request, calendar};
        if self.request.missing(doc, text, self.counted) {
            let implicit = match self.request {
                Request::Amount(None) => {
                    self.raw
                        .windows(2)
                        .any(|p| matches!(p, ["ne", "kadar" | "kadardi"]))
                        && super::answer::fraction(text)
                }
                Request::Reason => self.explanatory_clause(doc, text),
                _ => false,
            };
            if !implicit {
                return true;
            }
        }
        if self.request.echoes_color(&self.terms, doc, text) {
            return true;
        }
        if self
            .raw
            .iter()
            .any(|s| matches!(*s, "kacinci" | "kacinciydi" | "kacinciya"))
            && !super::answer::ordinal(&self.raw, text)
        {
            return true;
        }
        // Compound questions can ask for more than the first property.
        // "Nerede, ne renk?" needs a color even after a location match.
        self.raw.windows(2).any(|pair| match pair {
            ["ne" | "hangi", "renk" | "renkte" | "renge"] => {
                !matches!(self.request, Request::Color) && Request::Color.missing(doc, text, None)
            }
            ["hangi", "gun" | "gunu" | "gunde" | "tarihte"]
            | [
                "gunu" | "tarihi",
                "hangisi" | "hangisiydi" | "nedir" | "neydi" | "ne",
            ] => !calendar(text, doc),
            _ => false,
        })
    }

    // A trailing clause can supply the reason without "çünkü", as in
    // "vanayı değiştirdik, vana çatlak". Require both a known subject
    // and a new property, with independent support in the preceding text.
    fn explanatory_clause(&self, doc: &[&str], text: &str) -> bool {
        let Some((_, tail)) = text.rsplit_once([',', ':', ';']) else {
            return false;
        };
        let clause = self.parse(tail);
        let mentioned = |word: &str| self.terms.iter().any(|s| aligned(s, word));
        let (mask, _, _, near) = Self::align(&self.terms, doc);
        near && mask.count_ones() >= 4
            && clause.len() >= 2
            && clause
                .last()
                .is_some_and(|s| subject(s) && !optional(s) && !mentioned(s))
            && clause.iter().any(|s| subject(s) && mentioned(s))
    }

    // Joint conditions and sequencing can change the answer even when all
    // the names in the question occur together. Check the full clause.
    fn missing_clause(&self, doc: &[&str], text: &str) -> bool {
        let q = &self.terms;
        if self
            .raw
            .iter()
            .any(|s| matches!(*s, "ama" | "fakat" | "ancak" | "ragmen"))
        {
            let absent = q.iter().filter(|s| {
                s.len() >= 4
                    && subject(s)
                    && !matches!(**s, "ama" | "fakat" | "ancak" | "ragmen")
                    && !doc.iter().any(|d| aligned(s, d))
            });
            if absent.take(2).count() >= 2 {
                return true;
            }
        }
        // With “X de Y de”, an equality on X followed by a preference
        // for the larger Y does not establish that both values are tied.
        if q.contains(&"equal")
            && self
                .raw
                .iter()
                .filter(|s| matches!(**s, "da" | "de"))
                .count()
                >= 2
            && !super::tokens(text)
                .any(|s| matches!(s, "ve" | "da" | "de" | "ikisi" | "ikisinin" | "ikisiyle"))
            && super::tokens(text).any(|s| {
                matches!(
                    s,
                    "yuksek" | "dusuk" | "buyuk" | "kucuk" | "daha" | "az" | "fazla"
                )
            })
        {
            return true;
        }
        // A destination for the first event says nothing about the next.
        q.contains(&"after")
            && !doc.contains(&"after")
            && (q.contains(&"repeat") && !doc.contains(&"repeat")
                || self.request.is_position()
                    && q.iter().any(|s| {
                        s.len() >= 8
                            && [
                                "diktan", "dikten", "duktan", "dukten", "tiktan", "tikten",
                                "tuktan", "tukten",
                            ]
                            .iter()
                            .any(|suffix| s.ends_with(suffix))
                    }))
    }

    // A conditional threshold on the total states a lower bound.
    fn lower_bound(&self, doc: &[&str], text: &str) -> bool {
        self.terms.contains(&"minimum")
            && doc.contains(&"total")
            && super::tokens(text).any(|s| {
                matches!(
                    s,
                    "ulastiginda"
                        | "ulasinca"
                        | "ulasirsa"
                        | "astiginda"
                        | "asinca"
                        | "asarsa"
                        | "gectiginde"
                        | "gecerse"
                        | "gecince"
                )
            })
    }

    fn different_value(&self, doc: &[&str], text: &str) -> bool {
        let w = &self.terms;
        // "Duruyor" can mean a location, so only contrast it with
        // starting when the question requests a numerical threshold.
        if self.request.requires_number()
            && (w.contains(&"start")
                && !doc.contains(&"start")
                && super::tokens(text).any(|s| s == "duruyor")
                || doc.contains(&"start") && !w.contains(&"start") && self.raw.contains(&"duruyor"))
        {
            return true;
        }
        if self.request.requires_number()
            && (w
                .iter()
                .any(|s| matches!(*s, "digit" | "thickness") && !doc.contains(s))
                || w.contains(&"open") && !doc.contains(&"open") && !w.contains(&"duration"))
        {
            return true;
        }
        if w.contains(&"spacing")
            && w.contains(&"length")
            && !self.request.requires_number()
            && !doc.contains(&"unit")
            && !doc.iter().any(|s| axis(s))
        {
            return true;
        }
        let explicit = |s: &str| axis(s) && s != "spacing";
        if w.iter().any(|s| explicit(s))
            && doc.iter().any(|s| explicit(s))
            && !w.iter().any(|s| explicit(s) && doc.contains(s))
        {
            return true;
        }
        if w.iter().any(|s| explicit(s))
            && doc.contains(&"spacing")
            && !doc.iter().any(|s| explicit(s))
            && !w.contains(&"spacing")
        {
            return true;
        }
        if (w.contains(&"average")
            || w.contains(&"total")
            || w.contains(&"maximum")
            || w.contains(&"minimum"))
            && !self.lower_bound(doc, text)
            && !w.iter().any(|s| {
                matches!(*s, "average" | "total" | "maximum" | "minimum") && doc.contains(s)
            })
            && doc
                .iter()
                .any(|s| matches!(*s, "average" | "total" | "maximum" | "minimum" | "initial"))
        {
            return true;
        }
        false
    }

    fn missing_subject(&self, doc: &[&str]) -> bool {
        let w = &self.terms;
        // A sublocation refers to the named container ("X'in neresinde").
        // Never supply an unrelated place when the container is absent.
        if self.container.is_some_and(|name| {
            !doc.iter().any(|s| aligned(s, name))
                && !(self.raw.contains(&"neresini")
                    && (doc.contains(&"on") || doc.contains(&"back") || doc.contains(&"front"))
                    && Self::align(w, doc).0.count_ones() >= 3)
                && !(doc.iter().any(|d| matches!(*d, "left" | "right"))
                    && doc.iter().any(|d| matches!(*d, "top" | "bottom" | "side"))
                    && Self::align(w, doc).0.count_ones() >= 3)
        }) {
            return true;
        }
        // Preserve an explicit modifier attached to a component. If both
        // records name the component, their subjects must agree as well.
        if w.windows(2).any(|pair| {
            let (subject_word, part) = (pair[0], pair[1]);
            matches!(part, "part" | "surface")
                && doc.contains(&part)
                && subject(subject_word)
                && !dictionary().contains(subject_word)
                && !optional(subject_word)
                && !["da", "de", "ta", "te"]
                    .iter()
                    .any(|p| subject_word.ends_with(p))
                && !doc.iter().any(|s| aligned(subject_word, s))
        }) {
            return true;
        }
        if w.windows(2).any(|pair| {
            let (label, head) = (pair[0], pair[1]);
            subject(label)
                && !dictionary().contains(label)
                && !optional(label)
                && subject(head)
                && !dictionary().contains(head)
                && !doc.iter().any(|v| aligned(label, v))
                && doc
                    .windows(2)
                    .any(|p| definite(p[0]) && aligned(head, p[1]))
        }) {
            return true;
        }
        if w.iter().any(|s| {
            matches!(
                *s,
                "temporary" | "permanent" | "thin" | "thick" | "inactive" | "weekend" | "business"
            ) && !doc.contains(s)
        }) || (w.contains(&"first") || w.contains(&"before"))
            && !doc.contains(&"first")
            && !doc.contains(&"before")
            && !doc.contains(&"initial")
            && self.request.is_position()
            || self.request.requires_number()
                && self
                    .activity
                    .is_some_and(|s| !doc.iter().any(|d| aligned(s, d)))
        {
            return true;
        }

        if (w.contains(&"internal") || w.contains(&"external"))
            && doc.contains(&"cover")
            && !doc.contains(&"internal")
            && !doc.contains(&"external")
        {
            return true;
        }
        if w.contains(&"equal")
            && (w.contains(&"spacing") || w.contains(&"order"))
            && !doc.contains(&"equal")
        {
            return true;
        }
        if w.contains(&"stop")
            && (doc.contains(&"start") || w.contains(&"instant"))
            && !doc.contains(&"stop")
        {
            return true;
        }
        w.contains(&"color")
            && !doc.iter().any(|s| is_color(s) || *s == "color")
            && doc.iter().any(|s| numeric(s))
    }

    fn opposed(&self, doc: &[&str]) -> bool {
        let w = &self.terms;
        // Folded "ön" is also the number ten. Only compare an explicit
        // contrasting qualifier directly attached to the same noun.
        if w.windows(2).any(|p| {
            matches!(p[0], "on" | "last")
                && !doc.contains(&p[0])
                && subject(p[1])
                && doc.windows(2).any(|q| {
                    matches!((p[0], q[0]), ("on", "last") | ("last", "on")) && aligned(p[1], q[1])
                })
        }) {
            return true;
        }
        if self.front && (doc.contains(&"back") && !doc.contains(&"on") && !doc.contains(&"front"))
        {
            return true;
        }
        if w.iter().any(|s| {
            if w.contains(&"right")
                && w.contains(&"left")
                && matches!(*s, "left" | "right")
                && (doc.contains(&"side") || doc.iter().any(|w| w.starts_with("yanin")))
                && doc.contains(&"iki")
            {
                return false;
            }
            definite(s)
                && !doc.contains(s)
                && match *s {
                    "first" | "last" | "second" | "third" => doc
                        .iter()
                        .any(|d| matches!(*d, "first" | "last" | "second" | "third")),
                    "main" | "extra" => doc.contains(&"main") || doc.contains(&"extra"),
                    "back" => doc.contains(&"front") || doc.contains(&"on"),
                    _ => true,
                }
        }) {
            return true;
        }
        if w.contains(&"equal") && doc.contains(&"different") && !doc.contains(&"equal")
            || w.contains(&"different") && doc.contains(&"equal") && !doc.contains(&"different")
        {
            let same = if w.contains(&"equal") {
                "equal"
            } else {
                "different"
            };
            let other = if same == "equal" {
                "different"
            } else {
                "equal"
            };
            if !w.windows(2).any(|p| {
                p[0] == same
                    && subject(p[1])
                    && doc.windows(2).any(|d| {
                        d[0] == other
                            && subject(d[1])
                            && !aligned(p[1], d[1])
                            && w.iter().any(|s| aligned(s, d[1]))
                    })
            }) {
                return true;
            }
        }
        for (a, b) in [
            ("start", "end"),
            ("start", "stop"),
            ("open", "closed"),
            ("ascent", "descent"),
            ("departure", "return"),
            ("load", "remove"),
            ("child", "adult"),
            ("inside", "outside"),
            ("empty", "full"),
            ("each", "total"),
            ("before", "after"),
            ("minimum", "maximum"),
            ("small", "large"),
            ("business", "weekend"),
            ("morning", "evening"),
            ("morning", "night"),
            ("top", "bottom"),
            ("thin", "thick"),
            ("temporary", "permanent"),
            ("active", "inactive"),
            ("outgoing", "incoming"),
            ("gelen", "giden"),
            ("platform", "mobile"),
            ("production", "staging"),
            ("internal", "external"),
        ] {
            if w.contains(&a) && doc.contains(&b) && !doc.contains(&a)
                || w.contains(&b) && doc.contains(&a) && !doc.contains(&b)
            {
                return true;
            }
        }
        false
    }

    fn negated(&self, doc: &[&str], text: &str) -> bool {
        // A negative assertion may answer an explicit polar question.
        if !self.raw.iter().any(|s| matches!(*s, "miyiz" | "muyuz"))
            && super::inflection::polarity(&self.raw, text)
        {
            return true;
        }
        let w = &self.terms;
        if !w.contains(&"hicbir")
            && !w.iter().any(|s| matches!(*s, "fark" | "different"))
            && doc.iter().any(|word| {
                let Some((root, false)) = qualifier(word) else {
                    return false;
                };
                !w.contains(word)
                    && dictionary()
                        .tokens(root, true)
                        .any(|term| subject(term) && w.contains(&term))
            })
        {
            return true;
        }
        // Check -li and -siz before aliases can map both ücretli
        // and ücretsiz to the same concept.
        if self.raw.iter().any(|word| {
            let Some((root, positive)) = qualifier(word) else {
                return false;
            };
            !super::tokens(text).any(|v| qualifier(v) == Some((root, positive)))
                && super::tokens(text).any(|other| qualifier(other) == Some((root, !positive)))
        }) {
            return true;
        }
        w.iter().any(|s| {
            s.len() >= 6
                && (s.ends_with("meyen") || s.ends_with("mayan"))
                && !self.raw.windows(2).any(|p| {
                    p[1] == *s
                        && p[0].len() >= 4
                        && super::tokens(text)
                            .zip(super::tokens(text).skip(1))
                            .any(|(q, v)| {
                                aligned(p[0], q) && (v.ends_with("medi") || v.ends_with("madi"))
                            })
                })
                && !doc.iter().any(|d| aligned(s, d))
                && !super::tokens(text).any(|w| {
                    w.strip_suffix("madi")
                        .or_else(|| w.strip_suffix("medi"))
                        .is_some_and(|root| root == &s[..s.len() - 5])
                })
        })
    }

    // Measured results do not establish what was configured or planned.
    fn target_conflict(&self, text: &str) -> bool {
        use super::inflection::form_of;
        let intended = |s: &str| form_of(s, "ayarla") || s.starts_with("hedef");
        let measured = |s: &str| {
            form_of(s, "olc")
                || matches!(
                    s,
                    "gercek" | "fiili" | "gercekte" | "gerceklesen" | "fiilen"
                )
        };
        let set = self.raw.iter().any(|s| intended(s));
        let actual = self.raw.iter().any(|s| measured(s));
        set != actual
            && ((set && !super::tokens(text).any(intended) && super::tokens(text).any(measured))
                || (actual
                    && !super::tokens(text).any(measured)
                    && super::tokens(text).any(intended)))
    }
    fn wrong_object(&self, doc: &[&str], text: &str) -> bool {
        // A change of value alone only establishes the new setting.
        // A range with an explicit starting point can supply the old one.
        if (self
            .raw
            .iter()
            .any(|s| matches!(*s, "eskiden" | "eski" | "onceki" | "onceden" | "evvelce"))
            || self.raw.windows(2).any(|p| p == ["daha", "once"]))
            && (self.request.requires_number()
                || matches!(self.request, super::answer::Request::Clock))
            && !super::tokens(text).any(|s| {
                matches!(
                    s,
                    "eskiden"
                        | "onceki"
                        | "onceden"
                        | "evvelce"
                        | "oncesinde"
                        | "eski"
                        | "once"
                        | "iken"
                )
            })
            && !super::tokens(text)
                .zip(super::tokens(text).skip(1))
                .any(|(n, u)| {
                    numeric(n)
                        && ["dan", "den", "tan", "ten"]
                            .iter()
                            .any(|end| u.ends_with(end))
                })
            && super::tokens(text).any(|s| {
                [
                    "indir", "yukselt", "dusur", "azalt", "artir", "cikar", "ertele", "degistir",
                ]
                .iter()
                .any(|v| super::inflection::form_of(s, v))
            })
        {
            return true;
        }
        if super::tokens(text)
            .zip(super::tokens(text).skip(1))
            .any(|(a, b)| b == "olmayan" && self.raw.contains(&a) && !self.raw.contains(&b))
        {
            return true;
        }

        let w = &self.terms;
        // A measurement ending in -lik qualifies the following object.
        // An amount with a different object cannot answer the question.
        if self.raw.windows(3).any(|p| {
            p[0] == "kac"
                && !(p[1].starts_with("lira")
                    && doc.contains(&"money")
                    && self.terms.contains(&"minimum")
                    && (doc.contains(&"minimum") || self.lower_bound(doc, text)))
                && (p[1].ends_with("lik") || p[1].ends_with("luk"))
                && dictionary().tokens(p[1], true).any(|s| {
                    matches!(
                        s,
                        "unit" | "money" | "mass" | "duration" | "week" | "month" | "year"
                    )
                })
                && dictionary()
                    .tokens(p[2], true)
                    .any(|s| subject(s) && !optional(s) && !doc.iter().any(|d| aligned(s, d)))
        }) {
            return true;
        }
        if self.counted.is_some_and(|s| {
            matches!(s, "people" | "order")
                && !doc.contains(&s)
                && !(s == "people"
                    && doc
                        .iter()
                        .any(|v| matches!(*v, "participant" | "maximum" | "people" | "role")))
        }) {
            return true;
        }
        if let Some(noun) = self.counted
            && let Some(at) = doc.iter().position(|s| numeric(s))
        {
            let after = &doc[at + 1..];
            let appears_after = after.iter().any(|h| aligned(noun, h));
            // "X 3 kez" may be a complete labelled count. In "X 3 kez Y"
            // the number qualifies an event, not the subject X.
            let labelled = after == ["times"] && doc[..at].last().is_some_and(|h| aligned(noun, h));
            if !appears_after
                && !labelled
                && after
                    .first()
                    .is_some_and(|s| matches!(*s, "kat" | "kez" | "times" | "each"))
            {
                return true;
            }
            if !appears_after
                && doc[..at].iter().any(|s| aligned(noun, s))
                && ((doc.contains(&"each")
                    && doc.windows(2).any(|p| {
                        p[0] == "each" && aligned(noun, p[1])
                            || p[1] == "each" && aligned(noun, p[0])
                    }))
                    || doc.contains(&"maximum")
                    || doc[..at].contains(&"limit"))
                && after.iter().any(|s| subject(s) && !speech(s))
            {
                return true;
            }
        }
        if self.request.requires_number()
            && w.contains(&"each")
            && self
                .counted
                .is_some_and(|noun| !doc.iter().any(|s| aligned(noun, s)))
        {
            return true;
        }
        if self.head.is_some_and(|s| {
            s.len() >= 5
                && ["lar", "ler", "larla", "lerle"]
                    .iter()
                    .any(|suffix| s.ends_with(suffix))
                && !doc.iter().any(|d| aligned(s, d))
        }) {
            return true;
        }
        if self.action.is_some_and(|s| {
            (speech(s)
                || s.len() >= 4 && ["di", "du", "ti", "tu"].iter().any(|end| s.ends_with(end))
                || ["acak", "ecek", "maya", "meye"]
                    .iter()
                    .any(|p| s.ends_with(p)))
                && !doc.iter().any(|v| aligned(s, v))
        }) {
            return true;
        }
        if w.contains(&"each")
            && w.contains(&"duration")
            && w.contains(&"count")
            && !doc.contains(&"duration")
        {
            return true;
        }
        w.iter().skip(self.leading).any(|s| {
            s.len() >= 6
                && (s.ends_with("mak") || s.ends_with("mek"))
                && w.contains(&"duration")
                && self.request.requires_number()
                && !w.windows(2).any(|p| p[0] == *s && p[1] == "skip")
                && !doc.iter().any(|d| aligned(s, d))
        })
    }
}
