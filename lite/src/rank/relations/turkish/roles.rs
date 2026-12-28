//! Turkish marks the two endpoints outside a proper name. The unordered words
//! of a question cannot distinguish "Ankara'dan İzmir'e" from the reverse trip.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Source,
    Destination,
}

impl Case {
    fn pronoun(self, s: &str) -> bool {
        match self {
            Self::Destination => matches!(s, "bana" | "bize" | "sana" | "size"),
            Self::Source => matches!(s, "benden" | "bizden" | "senden" | "sizden"),
        }
    }

    fn asks(self, s: &str) -> bool {
        matches!(
            (self, s),
            (Self::Destination, "kime") | (Self::Source, "kimden")
        )
    }
}

fn names(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '\'' | '’'))
        .filter_map(|word| {
            let (name, ending) = word.split_once(['\'', '’'])?;
            (name.len() >= 2 && name.chars().all(char::is_alphabetic)).then_some((name, ending))
        })
}

pub(super) fn participant(asks: &str, text: &str, name: &str, can_be_subject: bool) -> bool {
    let suffix = names(text).find_map(|(n, end)| (n == name).then_some(end));
    match asks {
        "kime" => matches!(suffix, Some("a" | "e" | "ya" | "ye")),
        "kimden" => matches!(suffix, Some("den" | "dan" | "tan" | "ten")),
        "kimi" => matches!(suffix, Some("i" | "u" | "yi" | "yu")),
        "kimin" => matches!(suffix, Some("in" | "un" | "nin" | "nun")),
        "kimde" | "kimdeydi" => matches!(suffix, Some("da" | "de" | "ta" | "te")),
        _ => suffix.is_none() && can_be_subject,
    }
}

fn roles(text: &str) -> impl Iterator<Item = (&str, Case)> {
    names(text).filter_map(|(name, ending)| {
        let role = match ending {
            "a" | "e" | "ya" | "ye" => Case::Destination,
            "dan" | "den" | "tan" | "ten" => Case::Source,
            _ => return None,
        };
        Some((name, role))
    })
}

pub(super) fn conflict(question: &str, raw: &[&str], text: &str) -> bool {
    if !text.contains(['\'', '’']) {
        return false;
    }
    // A record of what another party sent us does not establish what
    // we issued on that party's behalf.
    if raw.windows(2).any(|p| {
        p[1] == "adina"
            && names(text).any(|(n, s)| n == p[0] && matches!(s, "in" | "un" | "nin" | "nun"))
    }) && super::tokens(text).any(|s| matches!(s, "bize" | "bana"))
        && !raw.iter().any(|s| matches!(*s, "bize" | "bana"))
    {
        return true;
    }

    // With two named parties, the accusative marks the object even in
    // inverted order. Compare the suffixes before assuming a reversal.
    fn objects(s: &str) -> impl Iterator<Item = &str> {
        names(s)
            .filter(|(_, end)| matches!(*end, "i" | "u" | "yi" | "yu"))
            .map(|(n, _)| n)
    }
    for patient in objects(question) {
        if !objects(text).any(|x| x == patient)
            && super::tokens(text).any(|s| s == patient)
            && objects(text)
                .any(|other| raw.contains(&other) && !objects(question).any(|x| x == other))
        {
            return true;
        }
    }

    // A name can occur on both legs of a return trip. A matching pair
    // takes precedence over a different case elsewhere in the same note.
    for (name, role) in roles(question) {
        if roles(text).any(|(n, r)| n == name || r == role)
            && super::tokens(text).any(|s| s == name)
            && !roles(text).any(|p| p == (name, role))
        {
            return true;
        }
    }
    let mut source = false;
    let mut destination = false;
    for (name, role) in roles(text) {
        source |= role == Case::Source;
        destination |= role == Case::Destination;
        if raw.contains(&name)
            && !roles(question).any(|p| p == (name, role))
            && raw.iter().any(|s| role.pronoun(s) || role.asks(s))
            && !super::tokens(text).any(|s| role.pronoun(s))
        {
            return true;
        }
    }
    // A participant can retell a transfer from the other side. "X'e
    // verildi" can therefore answer "X kimden aldı?".
    source != destination
        && !roles(text).any(|(name, _)| raw.contains(&name))
        && raw.iter().any(|&s| {
            matches!(s, "kimden" | "nereden") && destination
                || matches!(s, "kime" | "nereye") && source
        })
}

#[cfg(test)]
mod tests {
    use super::{Case, conflict, roles};

    #[test]
    fn names_keep_their_case_but_times_and_amounts_do_not_become_endpoints() {
        let words = roles("08'den 13'e kadar kayseri'den ankara’ya iki aktarma");
        assert_eq!(words.count(), 2);
        assert!(roles("izmir'den").any(|(_, c)| c == Case::Source));
        assert!(roles("bursa’ya").any(|(_, c)| c == Case::Destination));
        let input = "izmir'den ankara'ya kacta";
        let raw: Vec<_> = super::super::tokens(input).collect();
        assert!(conflict(input, &raw, "ankara’dan izmir’e 13:20"));
        assert!(!conflict(
            input,
            &raw,
            "izmir'den ankara'ya 10:10, ankara'dan izmir'e 13:20"
        ));
    }
}
