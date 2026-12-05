//! Per-segment fuzzy search (docs/SPEC.md, "Searching").
//!
//! Matching rules from the spec:
//! 1. Split the query and each key into segments on `.`.
//! 2. Each query segment must match a key segment, in order, by prefix, by
//!    the abbreviation table, or by subsequence (`pw` matches `password`).
//! 3. Key segments may be skipped: `postgres.pw` matches `postgres.local.password`.
//!
//! Matching ignores ASCII case. [`matches`] is a yes/no check on keys only;
//! filters (`ip:`, `*`, `@`), aliases, notes and ranking are not implemented
//! yet. The spec names the `nucleo` crate for fuzzy scoring within ranking
//! tiers (not added).

use crate::abbrev::Abbreviations;
use crate::key::Key;

/// Returns `true` if every segment of `query` matches a segment of `key`, in
/// order. Key segments may be skipped; an empty query segment (`stripe.`)
/// matches any key segment.
pub fn matches(query: &str, key: &Key, abbreviations: &Abbreviations) -> bool {
    // Shared across query segments, so matching never moves backwards.
    let mut key_segments = key.segments().iter();

    for query_segment in query.split('.') {
        let found = key_segments
            .any(|key_segment| segment_matches(query_segment, key_segment, abbreviations));
        if !found {
            return false;
        }
    }
    true
}

/// A query segment matches a key segment by subsequence (which covers
/// prefixes) or through the abbreviation table (`link` matches `url`).
fn segment_matches(query_segment: &str, key_segment: &str, abbreviations: &Abbreviations) -> bool {
    is_subsequence(query_segment, key_segment)
        || abbreviations.expands_to(query_segment, key_segment)
}

/// `true` if the characters of `query_segment` appear in `key_segment` in
/// order, ignoring ASCII case: `pw` matches `password`. A prefix is a special
/// case of this; ranking will tell the two apart.
fn is_subsequence(query_segment: &str, key_segment: &str) -> bool {
    let mut key_chars = key_segment.chars();
    query_segment
        .chars()
        .all(|query_char| key_chars.any(|key_char| key_char.eq_ignore_ascii_case(&query_char)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `matches` with the default abbreviation table.
    fn found(query: &str, key: &str) -> bool {
        matches(query, &Key::parse(key).unwrap(), &Abbreviations::default())
    }

    #[test]
    fn full_key_matches_itself() {
        assert!(found("stripe.test.secret_key", "stripe.test.secret_key"));
    }

    #[test]
    fn prefix_segments_can_skip_key_segments() {
        assert!(found("stripe.sec", "stripe.test.secret_key"));
        assert!(found("stripe.sec", "stripe.live.secret_key"));
        assert!(found("google.em", "google.personal.email"));
    }

    #[test]
    fn subsequence_matches_a_segment() {
        assert!(found("postgres.pw", "postgres.local.password"));
    }

    #[test]
    fn abbreviation_matches_a_segment_that_is_not_a_subsequence() {
        assert!(found("docs.link", "docs.wiki.url"));
        assert!(found("docs.url", "docs.wiki.link"));
    }

    #[test]
    fn abbreviations_come_from_the_given_table() {
        let empty = Abbreviations::new(Vec::new());
        let key = Key::parse("docs.wiki.url").unwrap();
        assert!(!matches("docs.link", &key, &empty));
    }

    #[test]
    fn matching_ignores_case() {
        assert!(found("github.tok", "GitHub.work.API_token"));
        assert!(found("GITHUB.TOK", "github.work.token"));
    }

    #[test]
    fn segments_must_match_in_order() {
        assert!(!found("postgres.pw", "github.work.token"));
        assert!(!found("token.github", "github.work.token"));
    }

    #[test]
    fn subsequence_letters_must_be_in_order() {
        assert!(!found("postgres.wp", "postgres.local.password"));
        assert!(!found("stripe.xyz", "stripe.test.secret_key"));
    }

    #[test]
    fn trailing_dot_while_typing_still_matches() {
        assert!(found("stripe.", "stripe.test.secret_key"));
    }

    #[test]
    fn empty_query_matches_everything() {
        assert!(found("", "stripe.test.secret_key"));
    }

    #[test]
    fn more_query_segments_than_key_segments_do_not_match() {
        assert!(!found(
            "stripe.test.secret_key.extra",
            "stripe.test.secret_key"
        ));
    }
}
