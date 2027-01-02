//! Separate a work request from a question, a resume request or a greeting.
//! Keep existing unbound hook triggers compatible.
pub(super) fn resume_requested(folded: &str) -> bool {
    crate::rank::words()
        .resume
        .iter()
        .any(|s| folded.contains(s))
}
/// Short questions and recall requests often have no project keyword.
/// Match whole words so a substring in a name does not trigger a lookup.
fn question(q: &str) -> bool {
    let request = q.trim().trim_start_matches("please ");
    request.ends_with('?')
        || [
            "check ",
            "show ",
            "look up ",
            "tell ",
            "remind ",
            "can you remind ",
            "could you remind ",
            "when ",
            "what ",
            "which ",
            "how ",
            "where ",
        ]
        .iter()
        .any(|prefix| request.starts_with(prefix))
        || request.split(|c: char| !c.is_alphanumeric()).any(|word| {
            matches!(
                word,
                "kac"
                    | "kacti"
                    | "kaca"
                    | "kacta"
                    | "nedir"
                    | "neydi"
                    | "ne"
                    | "nerede"
                    | "nasil"
                    | "hangi"
                    | "hangisi"
                    | "goster"
                    | "soyle"
                    | "soyler"
                    | "hatirlat"
                    | "hatirlatsana"
                    | "misin"
                    | "musun"
            )
        })
}
fn is_task(q: &str, asking: bool, connected: bool) -> bool {
    // Some task stems also occur in ordinary questions. Keep every other
    // code signal in the same prompt, even when it includes a reminder.
    crate::rank::words().task.iter().any(|stem| {
        q.match_indices(stem).any(|(i, _)| {
            if connected {
                // "latest" is not a test request. A topic such as "project",
                // "memory" or "decision" alone is not an order to scan source.
                if (stem.starts_with(char::is_alphanumeric)
                    && q[..i].ends_with(char::is_alphanumeric))
                    || matches!(
                        stem.as_str(),
                        "proje"
                            | "repo"
                            | "project"
                            | "memory"
                            | "decision"
                            | "karar"
                            | "hatirla"
                            | "remember"
                            | "hafiza"
                            | "devam"
                            | "kaldi"
                            | "resume"
                            | "continue"
                    )
                {
                    return false;
                }
                if asking
                    && matches!(
                        stem.as_str(),
                        "test"
                            | "review"
                            | "calis"
                            | "kayit"
                            | "oyun"
                            | "hata"
                            | "error"
                            | "bug"
                            | "dosya"
                    )
                    && !q[..i].trim_end().ends_with("you")
                    && i != 0
                {
                    return false;
                }
            }
            if !asking {
                return true;
            }
            let tail = &q[i..];
            let noun = |forms: &[&str]| forms.iter().any(|s| tail.starts_with(s));
            match stem.as_str() {
                "hatirla" => !tail.starts_with("hatirlat"),
                "incele" => !tail.starts_with("inceleme"),
                // A noun within a question isn't a request to walk the repo.
                // Explicit commands and other code signals still take priority.
                "oyun" => !noun(&["oyuncu", "oyundaki", "oyunundaki", "oyunun "]),
                "guncelle" => !noun(&["guncellen", "guncelleme "]),
                "dosya" => !noun(&["dosya tur", "dosya tip", "dosya format", "dosya bicim"]),
                "test" => {
                    let lead = q[..i].trim_end();
                    lead.ends_with("you")
                        || lead.ends_with("please")
                        || !noun(&["test ortam", "test sunucu", "test environment"])
                }
                "memory" => {
                    !(q.contains("cache")
                        && (noun(&[
                            "memory budget",
                            "memory limit",
                            "memory capacity",
                            "memory size",
                        ]) || q[..i].ends_with("how much ")))
                }
                "review" => {
                    let prefix = q[..i].trim_end();
                    prefix.is_empty()
                        || prefix.ends_with("you")
                        || prefix.ends_with("please")
                        || !q
                            .split(|c: char| !c.is_alphanumeric())
                            .any(|word| matches!(word, "when" | "date" | "day" | "time"))
                }
                _ => true,
            }
        })
    })
}

pub(super) struct Intent {
    pub asking: bool,
    pub request: bool,
    pub task: bool,
    pub resume: bool,
}
pub(super) fn resume(q: &str) -> bool {
    let q = q.trim().trim_end_matches(['?', '!', '.']);
    // "How many days are left?" must never replay a previous handoff.
    if [
        "kac gun",
        "kac saat",
        "ne kadar",
        "kac tane",
        "kac dakika",
        "ozgecmis",
        "curriculum vitae",
        "my resume",
        "a resume",
        "resume template",
    ]
    .iter()
    .any(|s| q.contains(s))
    {
        return false;
    }
    [
        "where did we leave",
        "where were we",
        "pick up where",
        "last session",
        "previous session",
        "continue from",
        "continue work",
        "what's left to do",
        "kaldigimiz yerden",
        "nerede kald",
        "nerde kald",
        "nerede kalmis",
        "nerde kalmis",
        "son oturum",
        "onceki oturum",
        "ne yapmistik",
        "ne yaptik",
        "naptik",
        "ne durumda",
        "devam edelim",
        "devam et",
        "devam edebilir",
        "devam etsene",
        "yarim kalan",
    ]
    .iter()
    .any(|s| q.contains(s))
        || matches!(
            q,
            "continue" | "please continue" | "devam" | "sirada ne var"
        )
        || crate::rank::words()
            .resume
            .iter()
            .filter(|s| !matches!(s.as_str(), "kaldi" | "devam"))
            .any(|s| {
                q.match_indices(s).any(|(i, _)| {
                    !q[..i].ends_with(char::is_alphanumeric)
                        && !q[i + s.len()..].starts_with(char::is_alphanumeric)
                })
            })
}
fn change_requested(q: &str) -> bool {
    work_request(q)
        || q.split_terminator(['.', '!', '?', '\n'])
            .skip(1)
            .any(work_request)
}
fn work_request(q: &str) -> bool {
    let words: Vec<_> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let mut w = words.as_slice();
    for prefix in [
        &["can", "you"][..],
        &["could", "you"],
        &["would", "you"],
        &["can", "we"],
        &["could", "we"],
        &["let", "s"],
        &["please"],
        &["go", "ahead", "and"],
    ] {
        w = w.strip_prefix(prefix).unwrap_or(w);
    }
    // Short follow-ups often point at the preceding task. Require an
    // actual change verb, even when the object was left implicit.
    if matches!(
        w,
        ["guncelle" | "yenile" | "duzelt" | "uygula", "o", "zaman"]
            | ["correct" | "adjust", "the" | "a" | "an" | "our", _, ..]
            | ["geri", "al"]
            | ["degisikligi", "geri", "al"]
            | ["eski", "haline", "dondur" | "cevir", ..]
    ) {
        return true;
    }
    if w.len() < 2 {
        return false;
    }
    let english = matches!(
        w.first(),
        Some(
            &("refresh"
                | "redesign"
                | "revise"
                | "rework"
                | "restyle"
                | "polish"
                | "improve"
                | "resolve"
                | "prevent"
                | "handle"
                | "reconcile"
                | "optimize"
                | "fix"
                | "update"
                | "change"
                | "build"
                | "implement"
                | "edit"
                | "remove"
                | "add"
                | "rewrite"
                | "refactor"
                | "create"
                | "deploy"
                | "repair"
                | "restore"
                | "revert"
                | "redraw"
                | "rebuild"
                | "review"
                | "test"
                | "check")
        )
    );
    if english {
        return true;
    }
    while w.len() > 1
        && matches!(
            w.last(),
            Some(
                &("misin"
                    | "musun"
                    | "miyiz"
                    | "muyuz"
                    | "lutfen"
                    | "peki"
                    | "sunu"
                    | "bunu"
                    | "artik"
                    | "ya")
            )
        )
    {
        w = &w[..w.len() - 1];
    }
    if w.ends_with(&["hale", "getir"]) || w.ends_with(&["hale", "getirelim"]) {
        return true;
    }
    let verb = w[w.len() - 1];
    if matches!(verb, "cevir" | "dondur" | "don") {
        return w
            .iter()
            .any(|s| matches!(*s, "orijinal" | "eski" | "onceki" | "geriye" | "geri"));
    }
    [
        "gelistir",
        "duzenle",
        "yenile",
        "iyilestir",
        "degistir",
        "guncelle",
        "duzelt",
        "uygula",
        "ekle",
        "doldur",
        "hazirla",
        "tasarla",
        "yayinla",
        "onar",
        "degistirme",
        "incele",
        "kontrol",
        "sagla",
        "hesapla",
        "sirala",
        "uyarla",
    ]
    .iter()
    .any(|stem| {
        verb.strip_prefix(*stem).is_some_and(|s| {
            matches!(
                s,
                "" | "elim"
                    | "lim"
                    | "yalim"
                    | "yelim"
                    | "alim"
                    | "ir"
                    | "er"
                    | "r"
                    | "ebilir"
                    | "yebilir"
                    | "yabilir"
                    | "sene"
                    | "sana"
                    | "in"
                    | "yin"
                    | "yun"
            )
        })
    })
}
/// Editorial and operational requests can rely on a linked rule without
/// being orders to scan the codebase. Only a connected project with a
/// matching source will emit anything for these verbs.
pub(super) fn source_request(q: &str) -> bool {
    q.split_terminator(['.', '!', '?', '\n']).any(|clause| {
        let clause = clause.trim().trim_start_matches("please ");
        if clause.split_whitespace().take(4).count() < 4 {
            return false;
        }
        if work_request(clause) {
            return true;
        }
        let last = clause.split_whitespace().next_back().unwrap_or_default();
        [
            "make sure ",
            "make the ",
            "make a ",
            "set up ",
            "sort ",
            "put ",
            "include ",
            "assign ",
            "schedule ",
            "organize ",
            "order ",
            "calculate ",
            "send ",
            "arrange ",
            "choose ",
            "set ",
        ]
        .iter()
        .any(|start| clause.starts_with(start))
            || matches!(
                last,
                "yap"
                    | "yapin"
                    | "ver"
                    | "verin"
                    | "isle"
                    | "isleyin"
                    | "ayarla"
                    | "ayarlayin"
                    | "ayarlayalim"
                    | "yazdir"
                    | "yazdirin"
            )
            || clause.ends_with("ele al")
            || clause.ends_with("ele alalim")
    })
}
/// An explicitly requested code context may be a terse feature description.
/// Ordinary questions still have to pass the strict answer checks.
pub(super) fn can_route(q: &str) -> bool {
    !question(q) || change_requested(q)
}
pub(super) fn detect(q: &str, connected: bool) -> Intent {
    let q = q.trim();
    let thanks = q
        .trim_end_matches(['.', '!', ' '])
        .ends_with("icin tesekkurler")
        || connected
            && !q.contains(['?', ',', '\n'])
            && ["thanks for ", "thank you for "]
                .iter()
                .any(|s| q.starts_with(s));
    let asking = question(q);
    let request = connected && change_requested(q);
    let resume = if connected {
        resume(q)
    } else {
        resume_requested(q)
    };
    let task = !thanks && (request || is_task(q, asking, connected));
    Intent {
        asking,
        request,
        resume: resume && !thanks,
        task,
    }
}
