//! Search the extracted document before fitting the evidence to the shared snapshot format.
use crate::local::MAX_BODY;

pub fn snapshot<'a>(body: &'a str, quote: &str) -> (&'a str, usize) {
    let cap = MAX_BODY as usize;
    if body.len() <= cap {
        return (body, 0);
    }
    // Prefer the prefix for early hits, so repeated reads share the same snapshot.
    let at = body
        .find(quote)
        .expect("excerpt is a verbatim source slice");
    let start = if at + quote.len() <= cap {
        0
    } else {
        body.ceil_char_boundary(at.saturating_sub(cap / 2).min(body.len() - cap))
    };
    let end = body.floor_char_boundary((start + cap).min(body.len()));
    (&body[start..end], body[..start].chars().count())
}

#[test]
fn tail_evidence_remains_readable() {
    for n in [110000, 600000] {
        let body = format!(
            "{}\n\nThe allow_redirects keyword controls navigation.",
            "ğğ".repeat(n)
        );
        let quote = crate::rank::passage(&body, "allow_redirects", &[]).unwrap();
        let (stored, start) = snapshot(&body, &quote);
        assert!(stored.len() <= MAX_BODY as usize && stored.contains(&quote));
        assert!(body.chars().skip(start).eq(stored.chars()));
        assert_eq!(start > 0, n > 500000);
    }
}
