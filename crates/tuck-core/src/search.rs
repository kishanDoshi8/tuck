//! Per-segment fuzzy search (docs/SPEC.md, "Searching").
//!
//! Matching rules from the spec:
//! 1. Split the query and each key into segments on `.`.
//! 2. Each query segment must match a key segment, in order, by prefix, by
//!    the abbreviation table, or by subsequence (`pw` matches `password`).
//! 3. Key segments may be skipped: `postgres.pw` matches `postgres.local.password`.
//!
//! Start with a yes/no [`matches`] on keys only. Filters (`ip:`, `*`, `@`),
//! aliases, notes and ranking come later. The spec names the `nucleo` crate
//! for fuzzy scoring within ranking tiers: ask before adding it.

use crate::key::Key;

/// Returns `true` if every segment of `query` matches a segment of `key`, in order.
pub fn matches(query: &str, key: &Key) -> bool {
    todo!("does {query:?} match {key}?")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn full_key_matches_itself() {
        assert!(matches(
            "stripe.test.secret_key",
            &key("stripe.test.secret_key")
        ));
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn prefix_segments_can_skip_key_segments() {
        assert!(matches("stripe.sec", &key("stripe.test.secret_key")));
        assert!(matches("stripe.sec", &key("stripe.live.secret_key")));
        assert!(matches("google.em", &key("google.personal.email")));
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn subsequence_matches_a_segment() {
        assert!(matches("postgres.pw", &key("postgres.local.password")));
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn matching_ignores_case() {
        assert!(matches("github.tok", &key("GitHub.work.API_token")));
        assert!(matches("GITHUB.TOK", &key("github.work.token")));
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn segments_must_match_in_order() {
        assert!(!matches("postgres.pw", &key("github.work.token")));
        assert!(!matches("token.github", &key("github.work.token")));
    }
}
