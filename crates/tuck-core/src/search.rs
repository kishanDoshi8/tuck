//! Per-segment fuzzy search (docs/SPEC.md, "Searching").
//!
//! Matching rules from the spec:
//! 1. Split the query and each key into segments on `.`.
//! 2. Each query segment must match a key segment, in order, by prefix, by
//!    the abbreviation table, or by subsequence (`pw` matches `password`).
//! 3. Key segments may be skipped: `postgres.pw` matches `postgres.local.password`.
//!
//! Matching ignores ASCII case. [`matches`] is a yes/no check on keys only;
//! the abbreviation table, filters (`ip:`, `*`, `@`), aliases, notes and
//! ranking are not implemented yet. The spec names the `nucleo` crate for
//! fuzzy scoring within ranking tiers (not added).

use crate::key::Key;

/// Returns `true` if every segment of `query` matches a segment of `key`, in
/// order. Key segments may be skipped; an empty query segment (`stripe.`)
/// matches any key segment.
pub fn matches(query: &str, key: &Key) -> bool {
    // Shared across query segments, so matching never moves backwards.
    let mut key_segments = key.segments().iter();

    for query_segment in query.split('.') {
        let found = key_segments.any(|key_segment| segment_matches(query_segment, key_segment));
        if !found {
            return false;
        }
    }
    true
}

/// `true` if the characters of `query_segment` appear in `key_segment` in
/// order, ignoring ASCII case: `pw` matches `password`. A prefix is a special
/// case of this; ranking will tell the two apart.
fn segment_matches(query_segment: &str, key_segment: &str) -> bool {
    let mut key_chars = key_segment.chars();
    query_segment
        .chars()
        .all(|query_char| key_chars.any(|key_char| key_char.eq_ignore_ascii_case(&query_char)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    #[test]
    fn full_key_matches_itself() {
        assert!(matches(
            "stripe.test.secret_key",
            &key("stripe.test.secret_key")
        ));
    }

    #[test]
    fn prefix_segments_can_skip_key_segments() {
        assert!(matches("stripe.sec", &key("stripe.test.secret_key")));
        assert!(matches("stripe.sec", &key("stripe.live.secret_key")));
        assert!(matches("google.em", &key("google.personal.email")));
    }

    #[test]
    fn subsequence_matches_a_segment() {
        assert!(matches("postgres.pw", &key("postgres.local.password")));
    }

    #[test]
    fn matching_ignores_case() {
        assert!(matches("github.tok", &key("GitHub.work.API_token")));
        assert!(matches("GITHUB.TOK", &key("github.work.token")));
    }

    #[test]
    fn segments_must_match_in_order() {
        assert!(!matches("postgres.pw", &key("github.work.token")));
        assert!(!matches("token.github", &key("github.work.token")));
    }

    #[test]
    fn subsequence_letters_must_be_in_order() {
        assert!(!matches("postgres.wp", &key("postgres.local.password")));
        assert!(!matches("stripe.xyz", &key("stripe.test.secret_key")));
    }

    #[test]
    fn trailing_dot_while_typing_still_matches() {
        assert!(matches("stripe.", &key("stripe.test.secret_key")));
    }

    #[test]
    fn empty_query_matches_everything() {
        assert!(matches("", &key("stripe.test.secret_key")));
    }

    #[test]
    fn more_query_segments_than_key_segments_do_not_match() {
        assert!(!matches(
            "stripe.test.secret_key.extra",
            &key("stripe.test.secret_key")
        ));
    }
}
