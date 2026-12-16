//! Search and ranking (docs/SPEC.md, "Searching").
//!
//! Matching rules from the spec:
//! 1. Split the query and each key into segments on `.`.
//! 2. Each query segment must match a key segment, in order, by prefix, by
//!    the abbreviation table, or by subsequence (`pw` matches `password`).
//! 3. Key segments may be skipped: `postgres.pw` matches `postgres.local.password`.
//! 4. Words separated by spaces are segments in any order: `stripe sec` and
//!    `sec stripe` match as `stripe.sec` does, each word on its own key
//!    segment, and rank as the best order would.
//! 5. Words that do not fit the key together still match one by one, in
//!    aliases, comments, type names and non-secret values too, but rank no
//!    higher than a subsequence match. Secret values are never searched: a
//!    match would reveal something about them.
//!
//! A prefix match may start at any word of a segment (words are separated by
//! `_` or `-`), so `key` matches `secret_key` by prefix.
//!
//! Ranking: an exact key match comes first; typing a whole key always wins.
//! Next come items picked for this query before ([`crate::picks`]), strongest
//! first, even when their text no longer matches. Then the rest: every term
//! must match, and an item ranks by its weakest term ([`Tier`]). Within a
//! tier, a smaller penalty ranks higher: skipped segments, unmatched segments
//! and spread-out letters add to it. Ties go to the most used item, its uses
//! fading as picks do (frecency), then the most recently used, then
//! alphabetical order. With no terms, the most recently used come first.
//!
//! Matching ignores ASCII case. Highlights show which characters matched,
//! so the popup can bold them: the typed letters, or the whole word for an
//! abbreviation match that is not also a subsequence (`link` bolds `url`).

use std::cmp::Ordering;
use std::time::SystemTime;

use crate::abbrev::Abbreviations;
use crate::key::Key;
use crate::picks::{HALF_LIFE, Picks};
use crate::query::Query;
use crate::store::Entry;

/// How a term matched an item, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// The term is the whole key.
    Exact,
    /// Every query segment is a prefix of a key segment (or of a word in it).
    Prefix,
    /// At least one query segment matched only through the abbreviation table.
    Abbreviation,
    /// At least one query segment matched only as scattered letters.
    Subsequence,
    /// The term matched an alias, the comment or the type name.
    AliasOrNote,
    /// The term appears in the (non-secret) value.
    Value,
}

/// One search result.
#[derive(Debug, Clone)]
pub struct Hit<'a> {
    /// The matched item.
    pub entry: &'a Entry,
    /// The weakest tier among the query's terms.
    pub tier: Tier,
    /// Per key segment, the character positions the terms matched.
    pub highlights: Vec<Vec<usize>>,
    /// The query this item was picked for before, when that brought it up:
    /// for "picked for … before".
    pub picked_for: Option<String>,
    penalty: u32,
    /// The weight of the picks that apply; 0 for none.
    learned: f64,
}

/// Penalty weights. Skipping a segment in the middle of a match matters more
/// than an unmatched trailing segment or letters that are spread out.
const SKIPPED_SEGMENT: u32 = 10;
const UNMATCHED_SEGMENT: u32 = 2;
const NOT_AT_SEGMENT_START: u32 = 3;
const LETTER_GAP: u32 = 1;

/// Up to this many words are tried in every order as one dotted query
/// (5! = 120 orders); more than that only match one by one.
const MAX_JOINT_WORDS: usize = 5;

/// The entries matching `query`, best first. Filters (`ip:`, `*`, `@`, `#`) are
/// applied before ranking. `picks` brings items picked for this query before
/// to the top (see the module docs). With `@`, items that have not expired
/// yet come first, soonest expiry first, then expired ones, most recently
/// expired first: expired items are rarely what the user is after, and the
/// expiry order beats picks. `now` decides which items are expired and how
/// much picks and uses have faded.
pub fn search<'a>(
    query: &Query,
    entries: &'a [Entry],
    abbreviations: &Abbreviations,
    picks: &Picks,
    now: SystemTime,
) -> Vec<Hit<'a>> {
    let learned = picks.learned(&query.terms, now);
    let mut hits: Vec<Hit<'a>> = entries
        .iter()
        .filter(|entry| passes_filters(query, entry))
        .filter_map(|entry| {
            let picked = entry.id.as_ref().and_then(|id| learned.get(id));
            let mut hit = match rank(&query.terms, entry, abbreviations) {
                Some(hit) => hit,
                // A pick is evidence even when the text no longer matches
                // (an alias since removed): the item still shows, unhighlighted.
                None if picked.is_some() => Hit {
                    entry,
                    tier: Tier::Value,
                    highlights: vec![Vec::new(); entry.key.segments().len()],
                    picked_for: None,
                    penalty: u32::MAX,
                    learned: 0.0,
                },
                None => return None,
            };
            if let Some(picked) = picked {
                hit.learned = picked.weight;
                hit.picked_for = Some(picked.query.clone());
            }
            Some(hit)
        })
        .collect();
    hits.sort_by(|a, b| compare(query, now, a, b));
    hits
}

pub(crate) fn passes_filters(query: &Query, entry: &Entry) -> bool {
    (query.kinds.is_empty() || query.kinds.contains(&entry.kind))
        && (!query.secret_only || entry.secret)
        && (!query.expiring || entry.expires_at.is_some())
        && query.aliases.iter().all(|wanted| {
            entry
                .aliases
                .iter()
                .any(|alias| starts_with_ignore_case(alias, wanted))
        })
}

fn starts_with_ignore_case(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(start))
}

fn compare(query: &Query, now: SystemTime, a: &Hit<'_>, b: &Hit<'_>) -> Ordering {
    let expired = |hit: &Hit<'_>| hit.entry.is_expired(now);
    // With `@`, upcoming expiry beats a better text match on an expired item.
    let expired_last = if query.expiring {
        expired(a).cmp(&expired(b))
    } else {
        Ordering::Equal
    };
    let by_expiry = || {
        if !query.expiring {
            return Ordering::Equal;
        }
        if expired(a) {
            // Both expired (expired_last already split the groups): most
            // recently expired first.
            b.entry.expires_at.cmp(&a.entry.expires_at)
        } else {
            a.entry.expires_at.cmp(&b.entry.expires_at)
        }
    };
    let has_terms = !query.terms.is_empty();
    // An exact key first, then learned items, strongest first; with `@` the
    // expiry order matters more than habits.
    let group = |hit: &Hit<'_>| {
        if has_terms && hit.tier == Tier::Exact {
            0
        } else if hit.learned > 0.0 && !query.expiring {
            1
        } else {
            2
        }
    };
    let by_learned = || {
        if group(a) == 1 && group(b) == 1 {
            b.learned.total_cmp(&a.learned)
        } else {
            Ordering::Equal
        }
    };
    let by_frecency = || {
        if has_terms {
            frecency(b.entry, now).total_cmp(&frecency(a.entry, now))
        } else {
            Ordering::Equal
        }
    };
    expired_last
        .then(group(a).cmp(&group(b)))
        .then_with(by_learned)
        .then(a.tier.cmp(&b.tier))
        .then(a.penalty.cmp(&b.penalty))
        .then_with(by_expiry)
        .then_with(by_frecency)
        .then_with(|| recency(b.entry.last_used_at).cmp(&recency(a.entry.last_used_at)))
        .then_with(|| {
            let a_key = a.entry.key.to_string().to_ascii_lowercase();
            let b_key = b.entry.key.to_string().to_ascii_lowercase();
            a_key.cmp(&b_key)
        })
}

/// The item's use count, halved for every [`HALF_LIFE`] since its last use,
/// so an item used often long ago gives way to one used lately.
pub(crate) fn frecency(entry: &Entry, now: SystemTime) -> f64 {
    let Some(last) = entry.last_used_at else {
        return 0.0;
    };
    let age = now.duration_since(last).unwrap_or_default().as_secs_f64();
    f64::from(entry.use_count) * 0.5_f64.powf(age / HALF_LIFE.as_secs_f64())
}

/// Never-used items sort after used ones.
fn recency(time: Option<SystemTime>) -> SystemTime {
    time.unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Ranks one entry against all terms, or `None` if a term does not match.
fn rank<'a>(terms: &[String], entry: &'a Entry, abbreviations: &Abbreviations) -> Option<Hit<'a>> {
    if let Some(found) = joint_key_match(terms, &entry.key, abbreviations) {
        return Some(Hit {
            entry,
            tier: found.tier,
            highlights: found.highlights,
            picked_for: None,
            penalty: found.penalty,
            learned: 0.0,
        });
    }
    let mut hit = Hit {
        entry,
        tier: Tier::Exact,
        highlights: vec![Vec::new(); entry.key.segments().len()],
        picked_for: None,
        penalty: 0,
        learned: 0.0,
    };
    for term in terms {
        let found = rank_term(term, entry, abbreviations)?;
        hit.tier = hit.tier.max(found.tier);
        hit.penalty += found.penalty;
        for (all, new) in hit.highlights.iter_mut().zip(found.highlights) {
            all.extend(new);
            all.sort_unstable();
            all.dedup();
        }
    }
    // Words that only match one by one may share a key segment
    // (`postgres pw` in `postgres_pw_dir`) or match outside the key, so they
    // rank below every match that fits the key together.
    if terms.len() > 1 {
        hit.tier = hit.tier.max(Tier::Subsequence);
    }
    Some(hit)
}

/// Several words matched as one dotted query in the order that fits the key
/// best (the best tier, then the smallest penalty), so each word takes its
/// own key segment: `pw postgres` matches `postgres.local.password` as
/// `postgres.pw` does. `None` for a single term or when no order fits.
fn joint_key_match(terms: &[String], key: &Key, abbreviations: &Abbreviations) -> Option<KeyMatch> {
    if terms.len() < 2 || terms.len() > MAX_JOINT_WORDS {
        return None;
    }
    let mut best: Option<KeyMatch> = None;
    for order in orders(terms.len()) {
        let joined = order
            .iter()
            .map(|&index| terms[index].as_str())
            .collect::<Vec<_>>()
            .join(".");
        if let Some(found) = match_key(&joined, key, abbreviations) {
            let better = best.as_ref().is_none_or(|current| {
                (found.tier, found.penalty) < (current.tier, current.penalty)
            });
            if better {
                best = Some(found);
            }
        }
    }
    best
}

/// Every order of the numbers `0..count`.
fn orders(count: usize) -> Vec<Vec<usize>> {
    if count == 0 {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for shorter in orders(count - 1) {
        for at in 0..=shorter.len() {
            let mut order = shorter.clone();
            order.insert(at, count - 1);
            all.push(order);
        }
    }
    all
}

/// The best way `term` matches `entry`: in the key first, then aliases,
/// comment and type name, then the value. Matches outside the key highlight
/// nothing.
pub(crate) fn rank_term(
    term: &str,
    entry: &Entry,
    abbreviations: &Abbreviations,
) -> Option<KeyMatch> {
    if let Some(found) = match_key(term, &entry.key, abbreviations) {
        return Some(found);
    }
    // A key-shaped alias matches like a key; any other alias (`billing db`)
    // by its text, so every saved alias can be found.
    let in_alias = entry.aliases.iter().any(|alias| match Key::parse(alias) {
        Ok(alias) => match_key(term, &alias, abbreviations).is_some(),
        Err(_) => contains_ignore_case(alias, term),
    });
    let in_note = entry
        .comment
        .as_deref()
        .is_some_and(|comment| contains_ignore_case(comment, term));
    let is_type = entry.kind.filter_name().eq_ignore_ascii_case(term);
    if in_alias || in_note || is_type {
        return Some(KeyMatch::outside_key(Tier::AliasOrNote));
    }
    if !entry.secret && contains_ignore_case(&entry.value, term) {
        return Some(KeyMatch::outside_key(Tier::Value));
    }
    None
}

/// How a term matched an entry.
pub(crate) struct KeyMatch {
    pub(crate) tier: Tier,
    pub(crate) penalty: u32,
    pub(crate) highlights: Vec<Vec<usize>>,
}

impl KeyMatch {
    fn outside_key(tier: Tier) -> Self {
        Self {
            tier,
            penalty: 0,
            highlights: Vec::new(),
        }
    }
}

fn match_key(term: &str, key: &Key, abbreviations: &Abbreviations) -> Option<KeyMatch> {
    let segments = key.segments();
    if term.eq_ignore_ascii_case(&key.to_string()) {
        let highlights = segments
            .iter()
            .map(|segment| (0..segment.chars().count()).collect())
            .collect();
        return Some(KeyMatch {
            tier: Tier::Exact,
            penalty: 0,
            highlights,
        });
    }

    let query_segments: Vec<&str> = term.split('.').collect();
    if query_segments.len() > segments.len() {
        return None;
    }
    // Every way each query segment can match each key segment.
    let matches: Vec<Vec<Option<SegmentMatch>>> = query_segments
        .iter()
        .map(|query_segment| {
            segments
                .iter()
                .map(|key_segment| match_segment(query_segment, key_segment, abbreviations))
                .collect()
        })
        .collect();

    // A query segment can match several key segments (`pw` is a subsequence
    // of `pgpw_dir` and a prefix of `password`). Take the best assignment, not
    // the first: the best tier, then the smallest penalty.
    let (tier, path, mut penalty) = [Tier::Prefix, Tier::Abbreviation, Tier::Subsequence]
        .into_iter()
        .find_map(|limit| cheapest_path(&matches, limit).map(|(path, cost)| (limit, path, cost)))?;

    let mut highlights = vec![Vec::new(); segments.len()];
    for (query_index, &key_index) in path.iter().enumerate() {
        if let Some(found) = &matches[query_index][key_index] {
            highlights[key_index].clone_from(&found.positions);
        }
    }
    penalty += UNMATCHED_SEGMENT * count(segments.len() - query_segments.len());
    Some(KeyMatch {
        tier,
        penalty,
        highlights,
    })
}

/// A cell of [`cheapest_path`]'s table: the cost from here on, and the key
/// segment the next query segment matches.
type Step = Option<(u32, Option<usize>)>;

/// The in-order assignment of query segments to key segments using only
/// matches of `limit` or better, with the smallest penalty (segment penalties
/// plus skipped key segments between matched ones). Returns the key segment
/// index for each query segment and the penalty, or `None` if there is none.
/// Ties go to the earliest key segments.
fn cheapest_path(matches: &[Vec<Option<SegmentMatch>>], limit: Tier) -> Option<(Vec<usize>, u32)> {
    let query_count = matches.len();
    let key_count = matches.first().map_or(0, Vec::len);
    let usable = |q: usize, k: usize| {
        matches[q][k]
            .as_ref()
            .filter(|found| found.tier <= limit)
            .map(|found| found.penalty)
    };
    // best[q][k]: cheapest cost of query segments q.. when q matches key
    // segment k, and the key segment the next query segment then matches.
    let mut best: Vec<Vec<Step>> = vec![vec![None; key_count]; query_count];
    for q in (0..query_count).rev() {
        for k in 0..key_count {
            let Some(own) = usable(q, k) else {
                continue;
            };
            if q + 1 == query_count {
                best[q][k] = Some((own, None));
                continue;
            }
            let mut cheapest: Step = None;
            for (next, cell) in best[q + 1].iter().enumerate().skip(k + 1) {
                if let Some((rest, _)) = *cell {
                    let cost = own
                        .saturating_add(rest)
                        .saturating_add(SKIPPED_SEGMENT * count(next - k - 1));
                    if cheapest.is_none_or(|(c, _)| cost < c) {
                        cheapest = Some((cost, Some(next)));
                    }
                }
            }
            best[q][k] = cheapest;
        }
    }

    let mut start: Option<(u32, usize)> = None;
    for (k, cell) in best.first()?.iter().enumerate() {
        if let Some((cost, _)) = cell
            && start.is_none_or(|(c, _)| *cost < c)
        {
            start = Some((*cost, k));
        }
    }
    let (cost, mut k) = start?;
    let mut path = Vec::with_capacity(query_count);
    for row in &best {
        path.push(k);
        match row[k] {
            Some((_, Some(next))) => k = next,
            _ => break,
        }
    }
    Some((path, cost))
}

/// How one query segment matched one key segment.
struct SegmentMatch {
    tier: Tier,
    penalty: u32,
    positions: Vec<usize>,
}

fn match_segment(
    query: &str,
    segment: &str,
    abbreviations: &Abbreviations,
) -> Option<SegmentMatch> {
    if let Some(start) = word_prefix_start(query, segment) {
        let penalty = if start == 0 { 0 } else { NOT_AT_SEGMENT_START };
        return Some(SegmentMatch {
            tier: Tier::Prefix,
            penalty,
            positions: (start..start + query.chars().count()).collect(),
        });
    }
    let letters = subsequence_positions(query, segment);
    if let Some(range) = abbreviations.expansion_in(query, segment) {
        // Ranked as an abbreviation; highlighted by the typed letters when
        // they are also there, which reads more naturally.
        return Some(SegmentMatch {
            tier: Tier::Abbreviation,
            penalty: 0,
            positions: letters.unwrap_or_else(|| range.collect()),
        });
    }
    let positions = letters?;
    let spread = match (positions.first(), positions.last()) {
        (Some(first), Some(last)) => last - first + 1 - positions.len(),
        _ => 0,
    };
    Some(SegmentMatch {
        tier: Tier::Subsequence,
        penalty: LETTER_GAP * count(spread),
        positions,
    })
}

/// Where `query` starts as a prefix of `segment` or of one of its words
/// (separated by `_` or `-`), as a character index. An empty query (`stripe.`
/// while typing) matches at 0.
fn word_prefix_start(query: &str, segment: &str) -> Option<usize> {
    let chars: Vec<char> = segment.chars().collect();
    let query: Vec<char> = query.chars().collect();
    (0..chars.len().max(1))
        .filter(|&start| start == 0 || matches!(chars[start - 1], '_' | '-'))
        .find(|&start| {
            chars.len() >= start + query.len()
                && chars[start..start + query.len()]
                    .iter()
                    .zip(&query)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
}

/// Positions of the query's characters in order inside `segment`, taking the
/// first match for each.
fn subsequence_positions(query: &str, segment: &str) -> Option<Vec<usize>> {
    let mut chars = segment.chars().enumerate();
    query
        .chars()
        .map(|query_char| {
            chars
                .find(|(_, c)| c.eq_ignore_ascii_case(&query_char))
                .map(|(position, _)| position)
        })
        .collect()
}

fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    let needle = needle.as_bytes();
    needle.is_empty()
        || haystack
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}

/// A segment count as a penalty factor; keys never have billions of segments.
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::ValueKind;
    use crate::query::parse_query;
    use std::time::Duration;

    /// Whether `query` matches the key, with the default abbreviation table.
    fn found(query: &str, key: &str) -> bool {
        positions(query, key).is_some()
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
    fn the_best_segment_match_wins_over_the_first() {
        let table = Abbreviations::default();
        let key = Key::parse("postgres.pgpw_dir.password").unwrap();
        // `pw` is scattered letters in `pgpw_dir` but an abbreviation of
        // `password`, a better tier even though it skips a segment.
        let found = match_key("postgres.pw", &key, &table).unwrap();
        assert_eq!(found.tier, Tier::Abbreviation);
        assert_eq!(found.highlights[1], Vec::<usize>::new());
        assert_eq!(found.highlights[2], vec![0, 4]);
        assert_eq!(found.penalty, SKIPPED_SEGMENT + UNMATCHED_SEGMENT);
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
        assert!(match_key("docs.link", &key, &empty).is_none());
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
    fn more_query_segments_than_key_segments_do_not_match() {
        assert!(!found(
            "stripe.test.secret_key.extra",
            "stripe.test.secret_key"
        ));
    }

    fn positions(query: &str, key: &str) -> Option<Vec<Vec<usize>>> {
        match_key(query, &Key::parse(key).unwrap(), &Abbreviations::default())
            .map(|found| found.highlights)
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
    fn positions_mark_a_word_prefix() {
        assert_eq!(
            positions("key", "stripe.test.secret_key"),
            Some(vec![vec![], vec![], vec![7, 8, 9]])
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

    // Ranking

    fn entry(key: &str, value: &str, kind: ValueKind, secret: bool) -> Entry {
        Entry::new(Key::parse(key).unwrap(), value, kind, secret)
    }

    fn text(key: &str) -> Entry {
        entry(key, "fake-value", ValueKind::Text, false)
    }

    /// Keys of the results for `input`, best first.
    /// The clock for ranking tests: expiry times below 1 000 s are expired.
    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000)
    }

    fn ranked(input: &str, entries: &[Entry]) -> Vec<String> {
        let query = parse_query(input).unwrap();
        search(
            &query,
            entries,
            &Abbreviations::default(),
            &Picks::default(),
            now(),
        )
        .iter()
        .map(|hit| hit.entry.key.to_string())
        .collect()
    }

    fn tier(input: &str, item: &Entry) -> Option<Tier> {
        let query = parse_query(input).unwrap();
        search(
            &query,
            std::slice::from_ref(item),
            &Abbreviations::default(),
            &Picks::default(),
            now(),
        )
        .first()
        .map(|hit| hit.tier)
    }

    #[test]
    fn tiers_follow_the_spec_order() {
        let item = text("postgres.local.password");
        assert_eq!(tier("postgres.local.password", &item), Some(Tier::Exact));
        assert_eq!(tier("post.loc", &item), Some(Tier::Prefix));
        assert_eq!(tier("postgres.pw", &item), Some(Tier::Abbreviation));
        assert_eq!(tier("postgres.pswd", &item), Some(Tier::Subsequence));
        assert!(Tier::Exact < Tier::Prefix && Tier::Subsequence < Tier::AliasOrNote);
    }

    #[test]
    fn exact_key_ranks_first() {
        let entries = [
            text("stripe.test.secret_key_old"),
            text("stripe.test.secret_key"),
        ];
        assert_eq!(
            ranked("stripe.test.secret_key", &entries)[0],
            "stripe.test.secret_key"
        );
    }

    #[test]
    fn prefix_beats_subsequence() {
        // `st` is a prefix of `staging`, but only scattered letters in `sites`.
        let entries = [text("acme.sites.token"), text("acme.staging.token")];
        assert_eq!(
            ranked("acme.st", &entries),
            ["acme.staging.token", "acme.sites.token"]
        );
    }

    #[test]
    fn fewer_skipped_segments_rank_higher() {
        let entries = [
            text("aws.dev.extra.access_key_id"),
            text("aws.dev.access_key_id"),
        ];
        assert_eq!(ranked("aws.acc", &entries)[0], "aws.dev.access_key_id");
    }

    #[test]
    fn recency_breaks_ties() {
        let mut used = text("stripe.live.secret_key");
        used.last_used_at = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000));
        let entries = [text("stripe.test.secret_key"), used];
        assert_eq!(
            ranked("stripe.sec", &entries),
            ["stripe.live.secret_key", "stripe.test.secret_key"]
        );
    }

    #[test]
    fn words_match_in_any_order() {
        let entries = [text("stripe.test.secret_key"), text("github.work.token")];
        assert_eq!(ranked("stripe sec", &entries), ["stripe.test.secret_key"]);
        assert_eq!(ranked("sec stripe", &entries), ["stripe.test.secret_key"]);
        // Dots keep their order: the field cannot come before the topic.
        assert!(ranked("sec.stripe", &entries).is_empty());
    }

    #[test]
    fn words_rank_like_segments() {
        // Spaces are the way the popup teaches, so they must rank as dots do.
        let entries = [
            text("postgres.local.password"),
            text("postgres.password"),
            text("acme.postgres_pw_dir.notes"),
        ];
        // Both words inside one segment (`postgres_pw_dir`) still match with
        // spaces, but after every item where they fit the key together.
        assert_eq!(
            ranked("postgres pw", &entries),
            [
                "postgres.password",
                "postgres.local.password",
                "acme.postgres_pw_dir.notes"
            ]
        );
        assert_eq!(
            ranked("postgres.pw", &entries),
            ["postgres.password", "postgres.local.password"]
        );
        // Wherever the dotted form matches, the words match at the same tier.
        for (words, dotted) in [("stripe sec", "stripe.sec"), ("pw postgres", "postgres.pw")] {
            for item in &entries {
                if let Some(expected) = tier(dotted, item) {
                    assert_eq!(tier(words, item), Some(expected), "{words} on {}", item.key);
                }
            }
        }
    }

    #[test]
    fn close_environments_are_both_listed() {
        let entries = [
            text("stripe.test.secret_key"),
            text("stripe.live.secret_key"),
        ];
        assert_eq!(ranked("stripe.sec", &entries).len(), 2);
    }

    #[test]
    fn notes_aliases_type_names_and_values_match_in_lower_tiers() {
        let mut noted = text("acme.prod.client_id");
        noted.comment = Some(String::from("Billing service account"));
        let mut aliased = text("acme.prod.tax_id");
        aliased.aliases = vec![String::from("acme.vat")];
        let ip = entry(
            "postgres.local.host",
            "203.0.113.10:5432",
            ValueKind::Ip,
            false,
        );

        assert_eq!(tier("billing", &noted), Some(Tier::AliasOrNote));
        assert_eq!(tier("acme.vat", &aliased), Some(Tier::AliasOrNote));
        let mut free = text("acme.prod.db_url");
        free.aliases = vec![String::from("billing db")];
        assert_eq!(
            tier("billing", &free),
            Some(Tier::AliasOrNote),
            "alias text"
        );
        assert_eq!(tier("ip", &ip), Some(Tier::AliasOrNote));
        assert_eq!(tier("5432", &ip), Some(Tier::Value));
    }

    #[test]
    fn secret_values_are_never_searched() {
        let secret = entry("acme.prod.token", "fake-token-5432", ValueKind::Token, true);
        assert_eq!(tier("5432", &secret), None);
    }

    #[test]
    fn every_term_must_match() {
        let entries = [text("postgres.local.password"), text("postgres.local.host")];
        assert_eq!(ranked("postgres pw", &entries), ["postgres.local.password"]);
    }

    #[test]
    fn type_filters_keep_matching_kinds() {
        let entries = [
            entry("postgres.local.host", "203.0.113.10", ValueKind::Ip, false),
            entry(
                "postgres.local.url",
                "https://example.com",
                ValueKind::Url,
                false,
            ),
        ];
        assert_eq!(ranked("ip:", &entries), ["postgres.local.host"]);
        assert_eq!(ranked("ip:postgres", &entries), ["postgres.local.host"]);
        assert_eq!(ranked("ip: url:", &entries).len(), 2);
    }

    #[test]
    fn hash_keeps_items_with_a_matching_alias() {
        let mut billing = text("stripe.test.secret_key");
        billing.aliases = vec![String::from("Billing"), String::from("pay")];
        let mut payroll = text("acme.prod.payroll_id");
        payroll.aliases = vec![String::from("payroll")];
        let mut noted = text("postgres.billing.password");
        noted.comment = Some(String::from("billing"));
        let entries = [billing, payroll, noted];
        assert_eq!(ranked("#billing", &entries), ["stripe.test.secret_key"]);
        assert_eq!(ranked("#bil", &entries), ["stripe.test.secret_key"]);
        assert_eq!(ranked("#pay", &entries).len(), 2);
        assert_eq!(ranked("#pay acme", &entries), ["acme.prod.payroll_id"]);
        assert_eq!(
            ranked("#pay #billing", &entries),
            ["stripe.test.secret_key"]
        );
    }

    #[test]
    fn star_keeps_only_secrets() {
        let entries = [
            entry(
                "stripe.test.secret_key",
                "fake-secret",
                ValueKind::Token,
                true,
            ),
            text("stripe.test.publishable_key"),
        ];
        assert_eq!(ranked("*stripe", &entries), ["stripe.test.secret_key"]);
    }

    #[test]
    fn at_lists_upcoming_expiry_soonest_first_then_expired_ones() {
        let at = |seconds| Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
        let mut later = text("acme.staging.access_token");
        later.expires_at = at(3_000);
        let mut soon = text("acme.dev.access_token");
        soon.expires_at = at(2_000);
        let mut long_expired = text("acme.prod.cert");
        long_expired.expires_at = at(500);
        let mut just_expired = text("acme.test.cert");
        just_expired.expires_at = at(900);
        let entries = [
            later,
            long_expired,
            soon,
            just_expired,
            text("acme.prod.client_id"),
        ];
        assert_eq!(
            ranked("@", &entries),
            [
                "acme.dev.access_token",
                "acme.staging.access_token",
                "acme.test.cert",
                "acme.prod.cert",
            ]
        );
    }

    #[test]
    fn empty_query_lists_everything_by_recency_then_name() {
        let mut used = text("zeta.app.token");
        used.last_used_at = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(5));
        let entries = [text("beta.app.token"), text("alpha.app.token"), used];
        assert_eq!(
            ranked("", &entries),
            ["zeta.app.token", "alpha.app.token", "beta.app.token"]
        );
    }

    /// Entries as read from a vault, with ids, for the picks tests.
    fn with_ids(keys: &[&str]) -> Vec<Entry> {
        keys.iter()
            .map(|key| {
                let mut item = text(key);
                item.id = Some(format!("id-{key}"));
                item
            })
            .collect()
    }

    fn ranked_with(input: &str, entries: &[Entry], picks: &Picks) -> Vec<(String, Option<String>)> {
        let query = parse_query(input).unwrap();
        search(&query, entries, &Abbreviations::default(), picks, now())
            .iter()
            .map(|hit| (hit.entry.key.to_string(), hit.picked_for.clone()))
            .collect()
    }

    fn pick(picks: &mut Picks, input: &str, key: &str) {
        let query = parse_query(input).unwrap();
        picks.record(&query.terms, &format!("id-{key}"), now());
    }

    #[test]
    fn picked_items_come_first_with_a_marker() {
        let entries = with_ids(&["stripe.live.secret_key", "stripe.test.secret_key"]);
        let mut picks = Picks::default();
        pick(&mut picks, "str sec", "stripe.test.secret_key");
        let results = ranked_with("str sec", &entries, &picks);
        assert_eq!(
            results[0],
            ("stripe.test.secret_key".into(), Some("sec str".into()))
        );
        // Nothing is hidden: the other item still shows, without a marker.
        assert_eq!(results[1], ("stripe.live.secret_key".into(), None));
        // Typing the start of the words is enough.
        assert_eq!(
            ranked_with("st", &entries, &picks)[0].0,
            "stripe.test.secret_key"
        );
    }

    #[test]
    fn an_exact_key_beats_picks() {
        let entries = with_ids(&["stripe.live", "stripe.live.secret_key"]);
        let mut picks = Picks::default();
        pick(&mut picks, "stripe.live", "stripe.live.secret_key");
        assert_eq!(
            ranked_with("stripe.live", &entries, &picks)[0].0,
            "stripe.live"
        );
    }

    #[test]
    fn the_stronger_pick_wins() {
        let entries = with_ids(&["postgres.local.password", "postgres.prod.password"]);
        let mut picks = Picks::default();
        pick(&mut picks, "db", "postgres.local.password");
        pick(&mut picks, "db", "postgres.prod.password");
        pick(&mut picks, "db", "postgres.prod.password");
        let results = ranked_with("db", &entries, &picks);
        assert_eq!(results[0].0, "postgres.prod.password");
        assert_eq!(results[1].0, "postgres.local.password");
    }

    #[test]
    fn a_pick_brings_in_an_item_that_no_longer_matches() {
        let entries = with_ids(&["postgres.local.password", "home.router.ip"]);
        let mut picks = Picks::default();
        pick(&mut picks, "db", "postgres.local.password");
        assert_eq!(
            ranked_with("db", &entries, &picks),
            [(
                "postgres.local.password".to_string(),
                Some("db".to_string())
            )]
        );
        // Filters still apply.
        assert!(ranked_with("ip: db", &entries, &picks).is_empty());
    }

    #[test]
    fn frecency_breaks_ties_after_the_text_match() {
        let mut often = text("acme.prod.token");
        often.use_count = 20;
        often.last_used_at = Some(now() - Duration::from_secs(10));
        let mut lately = text("acme.stage.token");
        lately.use_count = 1;
        lately.last_used_at = Some(now());
        let entries = [lately, often];
        assert_eq!(ranked("acme tok", &entries)[0], "acme.prod.token");
        // With nothing typed, the most recent use comes first.
        assert_eq!(ranked("", &entries)[0], "acme.stage.token");
    }
}
