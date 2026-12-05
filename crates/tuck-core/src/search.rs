//! Per-segment fuzzy search (docs/SPEC.md, "Searching").
//!
//! Matching rules from the spec:
//! 1. Split the query and each key into segments on `.`.
//! 2. Each query segment must match a key segment, in order, by prefix, by
//!    the abbreviation table, or by subsequence (`pw` matches `password`).
//! 3. Key segments may be skipped: `postgres.pw` matches `postgres.local.password`.
//!
//! Matching ignores ASCII case. [`match_positions`] also says which
//! characters matched, so the popup can bold them: typed letters for a
//! subsequence match, the whole word for an abbreviation match. Within a
//! segment the first matching letters are taken, which is good enough for
//! highlighting until scoring picks better ones. [`matches`] is the yes/no
//! form of the same check, so the two never disagree. Both work on keys only;
//! filters (`ip:`, `*`, `@`), aliases, notes and ranking are not implemented
//! yet. The spec names the `nucleo` crate for fuzzy scoring within ranking
//! tiers (not added).

use crate::abbrev::Abbreviations;
use crate::key::Key;

/// Returns `true` if every segment of `query` matches a segment of `key`, in
/// order. Key segments may be skipped; an empty query segment (`stripe.`)
/// matches any key segment.
pub fn matches(query: &str, key: &Key, abbreviations: &Abbreviations) -> bool {
    match_positions(query, key, abbreviations).is_some()
}

/// Which characters of each key segment the query matched, or `None` if the
/// key does not match. One list per key segment, empty for skipped ones:
/// `postgres.pw` against `postgres.local.password` gives
/// `[[0, 1, ..., 7], [], [0, 4]]`.
pub fn match_positions(
    query: &str,
    key: &Key,
    abbreviations: &Abbreviations,
) -> Option<Vec<Vec<usize>>> {
    let segments = key.segments();
    let mut positions = vec![Vec::new(); segments.len()];
    let mut next = 0;

    for query_segment in query.split('.') {
        let (index, found) =
            segments
                .iter()
                .enumerate()
                .skip(next)
                .find_map(|(index, key_segment)| {
                    segment_positions(query_segment, key_segment, abbreviations)
                        .map(|found| (index, found))
                })?;
        positions[index] = found;
        next = index + 1;
    }
    Some(positions)
}

fn segment_positions(
    query_segment: &str,
    key_segment: &str,
    abbreviations: &Abbreviations,
) -> Option<Vec<usize>> {
    subsequence_positions(query_segment, key_segment).or_else(|| {
        abbreviations
            .expansion_in(query_segment, key_segment)
            .map(Iterator::collect)
    })
}

/// Positions of the query's characters in order inside `key_segment`, taking
/// the first match for each.
fn subsequence_positions(query_segment: &str, key_segment: &str) -> Option<Vec<usize>> {
    let mut key_chars = key_segment.chars().enumerate();
    query_segment
        .chars()
        .map(|query_char| {
            key_chars
                .find(|(_, key_char)| key_char.eq_ignore_ascii_case(&query_char))
                .map(|(position, _)| position)
        })
        .collect()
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

    fn positions(query: &str, key: &str) -> Option<Vec<Vec<usize>>> {
        match_positions(query, &Key::parse(key).unwrap(), &Abbreviations::default())
    }

    #[test]
    fn positions_mark_subsequence_letters() {
        assert_eq!(
            positions("postgres.pw", "postgres.local.password"),
            Some(vec![(0..8).collect(), vec![], vec![0, 4]])
        );
    }

    #[test]
    fn positions_mark_the_whole_word_for_abbreviations() {
        assert_eq!(
            positions("docs.link", "docs.wiki.url"),
            Some(vec![(0..4).collect(), vec![], vec![0, 1, 2]])
        );
    }

    #[test]
    fn positions_ignore_case() {
        assert_eq!(
            positions("GH", "github.work.token"),
            Some(vec![vec![0, 3], vec![], vec![]])
        );
    }

    #[test]
    fn positions_are_none_when_the_key_does_not_match() {
        assert_eq!(positions("aws.pw", "postgres.local.password"), None);
    }

    #[test]
    fn empty_query_matches_with_nothing_marked() {
        assert_eq!(
            positions("", "github.work.token"),
            Some(vec![vec![], vec![], vec![]])
        );
    }
}
