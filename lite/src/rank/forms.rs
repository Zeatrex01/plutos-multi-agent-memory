//! One parser for the shipped and user-supplied question vocabularies.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Form<'a> {
    pub name: &'a str,
    pub first: &'a str,
    pub second: Option<&'a str>,
}

// Wildcards require at least three letters. Collisions only add comparisons,
// since a lookup still checks both complete forms in file order.
pub fn bucket(word: &str) -> usize {
    let mut key = 0u8;
    for &byte in word.as_bytes().iter().take(3) {
        key = key.wrapping_mul(31).wrapping_add(byte);
    }
    usize::from(key)
}

pub fn parse(line: &str) -> impl Iterator<Item = (&str, Form<'_>)> {
    let valid = |s: &str| !s.is_empty() && s.chars().all(char::is_alphabetic);
    let mut parts = line.split_whitespace();
    let name = parts.next().filter(|n| valid(n)).unwrap_or_default();
    std::iter::once(name).chain(parts).filter_map(move |raw| {
        let (first, second) = raw
            .split_once('_')
            .map_or((raw, None), |(a, b)| (a, Some(b)));
        if name.is_empty()
            || ![Some(first), second].into_iter().flatten().all(|part| {
                part.strip_suffix('*')
                    .map_or_else(|| valid(part), |s| s.chars().count() >= 3 && valid(s))
            })
        {
            return None;
        }
        Some((
            raw,
            Form {
                name,
                first,
                second,
            },
        ))
    })
}
