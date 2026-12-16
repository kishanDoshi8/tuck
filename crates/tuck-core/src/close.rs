//! Close matches: never a dead end in search (docs/SPEC.md, "Searching", and
//! docs/decisions/0010-close-matches.md).
//!
//! When the main results ([`crate::search::search`]) are fewer than
//! [`MIN_MAIN`], items found by looser rules are listed in a separate section.
//! Every word must match under the main rules or one of these, and at least
//! one word needs one:
//!
//! 1. **Dots in any order:** a dotted term that does not match as a whole is
//!    tried as separate words (`pw.postgres`).
//! 2. **The key's word is shorter:** the query word starts with a key word of
//!    at least three letters (`production` finds `prod`), or both are in one
//!    abbreviation-table row (`password` finds `pass`).
//! 3. **One typo per word:** within one edit of a key word or its start (two
//!    for words longer than five letters): `postgers` finds `postgres`.
//! 4. **One word left over:** with three or more words, all but one match.
//!
//! Loose rules look only at keys and aliases; words under three letters are
//! never loosened. Filters apply as for the main results, and secret values
//! are never searched.

use std::cmp::Ordering;
use std::ops::Range;
use std::ptr;
use std::time::SystemTime;

use crate::abbrev::Abbreviations;
use crate::query::Query;
use crate::search::{Hit, frecency, passes_filters, rank_term};
use crate::store::Entry;
use crate::suggest::edit_distance;

/// The section shows only while the main results are fewer than this.
pub const MIN_MAIN: usize = 3;

/// Letters of text a query needs before close matches are looked for:
/// fewer loosely match almost anything.
pub const MIN_TYPED: usize = 3;

/// The most close matches listed.
pub const MAX_CLOSE: usize = 5;

/// Query words shorter than this are never loosened (`qa` is not `ca`).
const MIN_LOOSE: usize = 3;

/// The looser rule a word needed, mildest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Loosened {
    /// A dotted term matched only as separate words.
    DotsInAnyOrder,
    /// The query word starts with the key's word, or both are in one
    /// abbreviation-table row.
    ShorterKeyWord,
    /// One typo (two in words longer than five letters).
    Typo,
    /// One word of three or more matched nothing.
    LeftOver,
}

/// One close match.
#[derive(Debug, Clone)]
pub struct CloseMatch<'a> {
    /// The matched item.
    pub entry: &'a Entry,
    /// Per key segment, the character positions that matched (bolded).
    pub highlights: Vec<Vec<usize>>,
    /// Per key segment, the positions a looser rule matched (underlined),
    /// so the reason is visible.
    pub loose: Vec<Vec<usize>>,
    /// The word that matched nothing, for "no match for …".
    pub left_over: Option<String>,
    /// The strongest rule any word needed.
    pub worst: Loosened,
    /// How many words needed a looser rule.
    loosened: usize,
}

/// Where in the key a word loosely matched: the segment and the byte range,
/// or `None` for an alias.
type KeyPlace = Option<(usize, Range<usize>)>;

/// How one query word matched an item.
enum WordMatch {
    /// Under the main rules, with its key highlights (empty outside the key).
    Strict(Vec<Vec<usize>>),
    /// Under a looser rule; the segment and range it matched in the key, or
    /// `None` for an alias.
    Loose(Loosened, KeyPlace),
    Missing,
}

/// Close matches for `query`, best first, leaving out the `main` results.
/// Empty when the main results are enough or too little is typed.
pub fn close_matches<'a>(
    query: &Query,
    entries: &'a [Entry],
    abbreviations: &Abbreviations,
    main: &[Hit<'_>],
    now: SystemTime,
) -> Vec<CloseMatch<'a>> {
    let typed: usize = query.terms.iter().map(|t| t.replace('.', "").len()).sum();
    if main.len() >= MIN_MAIN || typed < MIN_TYPED {
        return Vec::new();
    }
    let mut found: Vec<CloseMatch<'a>> = entries
        .iter()
        .filter(|entry| passes_filters(query, entry))
        .filter(|entry| !main.iter().any(|hit| ptr::eq(hit.entry, *entry)))
        .filter_map(|entry| close_match(&query.terms, entry, abbreviations))
        .collect();
    found.sort_by(|a, b| {
        a.loosened
            .cmp(&b.loosened)
            .then(a.worst.cmp(&b.worst))
            .then_with(|| frecency(b.entry, now).total_cmp(&frecency(a.entry, now)))
            .then_with(|| {
                let a_key = a.entry.key.to_string().to_ascii_lowercase();
                let b_key = b.entry.key.to_string().to_ascii_lowercase();
                a_key.cmp(&b_key)
            })
    });
    found.truncate(MAX_CLOSE);
    found
}

/// The item as a close match, or `None` when it does not match even loosely,
/// or matches without any looser rule (then it is a main result).
fn close_match<'a>(
    terms: &[String],
    entry: &'a Entry,
    abbreviations: &Abbreviations,
) -> Option<CloseMatch<'a>> {
    let segments = entry.key.segments().len();
    let mut hit = CloseMatch {
        entry,
        highlights: vec![Vec::new(); segments],
        loose: vec![Vec::new(); segments],
        left_over: None,
        worst: Loosened::DotsInAnyOrder,
        loosened: 0,
    };
    let mut any_loose = false;
    let mut missing: Vec<&str> = Vec::new();
    for term in terms {
        // A dotted term keeps its order when it can; only otherwise are its
        // parts tried as separate words.
        let words: Vec<(&str, bool)> =
            if term.contains('.') && rank_term(term, entry, abbreviations).is_none() {
                term.split('.')
                    .filter(|part| !part.is_empty())
                    .map(|part| (part, true))
                    .collect()
            } else {
                vec![(term.as_str(), false)]
            };
        let mut term_rule: Option<Loosened> = None;
        for (word, split) in words {
            match match_word(word, entry, abbreviations) {
                WordMatch::Strict(highlights) => {
                    merge(&mut hit.highlights, &highlights);
                    if split {
                        term_rule = term_rule.max(Some(Loosened::DotsInAnyOrder));
                    }
                }
                WordMatch::Loose(rule, place) => {
                    if let Some((segment, range)) = place {
                        hit.highlights[segment].extend(range.clone());
                        hit.loose[segment].extend(range);
                    }
                    term_rule = term_rule.max(Some(rule));
                }
                WordMatch::Missing => missing.push(word),
            }
        }
        if let Some(rule) = term_rule {
            any_loose = true;
            hit.loosened += 1;
            hit.worst = hit.worst.max(rule);
        }
    }
    let word_count: usize = terms
        .iter()
        .map(|t| t.split('.').filter(|p| !p.is_empty()).count())
        .sum();
    match missing.as_slice() {
        [] => {}
        // One word left over, but only among three or more: two words with
        // one missing is a single word, too weak to go on.
        [word] if word_count >= 3 && word.len() >= MIN_LOOSE => {
            hit.left_over = Some((*word).to_string());
            hit.loosened += 1;
            hit.worst = Loosened::LeftOver;
            any_loose = true;
        }
        _ => return None,
    }
    if !any_loose {
        return None;
    }
    for list in hit.highlights.iter_mut().chain(hit.loose.iter_mut()) {
        list.sort_unstable();
        list.dedup();
    }
    Some(hit)
}

/// How one word matches the item: under the main rules first, then by the
/// mildest looser rule in the key, then in an alias.
fn match_word(word: &str, entry: &Entry, abbreviations: &Abbreviations) -> WordMatch {
    if let Some(found) = rank_term(word, entry, abbreviations) {
        return WordMatch::Strict(found.highlights);
    }
    let word = word.to_ascii_lowercase();
    if word.len() < MIN_LOOSE {
        return WordMatch::Missing;
    }
    let mut best: Option<(Loosened, u32, KeyPlace)> = None;
    let mut consider = |rule: Loosened, distance: u32, place: KeyPlace| {
        let better = best
            .as_ref()
            .is_none_or(|(r, d, _)| (rule, distance).cmp(&(*r, *d)) == Ordering::Less);
        if better {
            best = Some((rule, distance, place));
        }
    };
    for (index, segment) in entry.key.segments().iter().enumerate() {
        for range in words_of(segment) {
            let key_word = segment[range.clone()].to_ascii_lowercase();
            if let Some((rule, distance, length)) = loosely(&word, &key_word, abbreviations) {
                consider(
                    rule,
                    distance,
                    Some((index, range.start..range.start + length)),
                );
            }
        }
    }
    for alias in &entry.aliases {
        for range in words_of(alias) {
            let alias_word = alias[range].to_ascii_lowercase();
            if let Some((rule, distance, _)) = loosely(&word, &alias_word, abbreviations) {
                consider(rule, distance, None);
            }
        }
    }
    match best {
        Some((rule, _, place)) => WordMatch::Loose(rule, place),
        None => WordMatch::Missing,
    }
}

/// Whether the lowercase query `word` loosely matches the lowercase
/// `key_word`: the rule, the edit distance (to prefer fewer typos), and how
/// many letters of the key word matched.
fn loosely(
    word: &str,
    key_word: &str,
    abbreviations: &Abbreviations,
) -> Option<(Loosened, u32, usize)> {
    if key_word.len() >= MIN_LOOSE && word.len() > key_word.len() && word.starts_with(key_word) {
        return Some((Loosened::ShorterKeyWord, 0, key_word.len()));
    }
    let same_row = abbreviations.rows().iter().any(|row| {
        let names = || row.shorts.iter().chain(&row.expansions);
        names().any(|n| n.eq_ignore_ascii_case(word))
            && names().any(|n| n.eq_ignore_ascii_case(key_word))
    });
    if same_row && word != key_word {
        return Some((Loosened::ShorterKeyWord, 0, key_word.len()));
    }
    let limit = if word.len() <= 5 { 1 } else { 2 };
    // The whole word or its start, give or take a letter: `postgers` against
    // `postgres`, `postgrs` against the start of `postgresql`.
    let mut best: Option<(u32, usize)> = None;
    for length in word.len().saturating_sub(1)..=word.len() + 1 {
        if length == 0 || length > key_word.len() {
            continue;
        }
        let distance = edit_distance(word, &key_word[..length]);
        // On a tie the longer start wins, so the underline covers more.
        if distance <= limit && best.is_none_or(|(d, _)| distance <= d) {
            best = Some((distance, length));
        }
    }
    best.map(|(distance, length)| (Loosened::Typo, distance, length))
}

/// Byte ranges of the words in a key segment or alias: runs of letters and
/// digits.
fn words_of(text: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, byte) in text.bytes().enumerate() {
        match (byte.is_ascii_alphanumeric(), start) {
            (true, None) => start = Some(index),
            (false, Some(from)) => {
                words.push(from..index);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        words.push(from..text.len());
    }
    words
}

fn merge(into: &mut [Vec<usize>], from: &[Vec<usize>]) {
    for (all, new) in into.iter_mut().zip(from) {
        all.extend(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::ValueKind;
    use crate::key::Key;
    use crate::picks::Picks;
    use crate::query::parse_query;
    use crate::search::search;
    use std::time::Duration;

    fn item(key: &str) -> Entry {
        Entry::new(
            Key::parse(key).unwrap(),
            "fake-value",
            ValueKind::Text,
            false,
        )
    }

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000)
    }

    /// (main keys, close keys) for `input`.
    fn run(input: &str, entries: &[Entry]) -> (Vec<String>, Vec<String>) {
        let query = parse_query(input).unwrap();
        let abbreviations = Abbreviations::default();
        let main = search(&query, entries, &abbreviations, &Picks::default(), now());
        let close = close_matches(&query, entries, &abbreviations, &main, now());
        (
            main.iter().map(|h| h.entry.key.to_string()).collect(),
            close.iter().map(|c| c.entry.key.to_string()).collect(),
        )
    }

    fn close_of(input: &str, entries: &[Entry]) -> Vec<CloseMatch<'static>> {
        let entries: &'static [Entry] = Box::leak(entries.to_vec().into_boxed_slice());
        let query = parse_query(input).unwrap();
        let abbreviations = Abbreviations::default();
        let main = search(&query, entries, &abbreviations, &Picks::default(), now());
        close_matches(&query, entries, &abbreviations, &main, now())
    }

    #[test]
    fn a_typo_finds_the_item() {
        let entries = [item("postgres.local.password"), item("home.router.ip")];
        assert_eq!(
            run("postgers pw", &entries),
            (vec![], vec!["postgres.local.password".into()])
        );
        let found = &close_of("postgers pw", &entries)[0];
        assert_eq!(found.worst, Loosened::Typo);
        // The loosened word is underlined where it matched.
        assert_eq!(found.loose[0], (0..8).collect::<Vec<_>>());
        assert!(found.loose[2].is_empty());
    }

    #[test]
    fn a_longer_word_finds_the_shorter_key_word() {
        let entries = [
            item("stripe.prod.secret_key"),
            item("stripe.test.secret_key"),
        ];
        let (main, close) = run("stripe production", &entries);
        assert!(main.is_empty());
        assert_eq!(close, ["stripe.prod.secret_key"]);
        // Through the abbreviation table, in the other direction too.
        let entries = [item("mysql.local.pass")];
        assert_eq!(run("mysql password", &entries).1, ["mysql.local.pass"]);
        assert_eq!(
            close_of("mysql password", &entries)[0].worst,
            Loosened::ShorterKeyWord
        );
    }

    #[test]
    fn one_word_left_over_among_three() {
        let entries = [
            item("stripe.test.secret_key"),
            item("stripe.live.secret_key"),
            item("home.router.ip"),
        ];
        let (main, close) = run("stripe sec prod", &entries);
        assert!(main.is_empty());
        assert_eq!(close.len(), 2);
        assert_eq!(
            close_of("stripe sec prod", &entries)[0]
                .left_over
                .as_deref(),
            Some("prod")
        );
        // With two words, one alone is too weak.
        assert!(run("stripe prodx", &entries).1.is_empty());
    }

    #[test]
    fn dots_in_any_order() {
        let entries = [item("postgres.local.password")];
        assert_eq!(
            run("pw.postgres", &entries),
            (vec![], vec!["postgres.local.password".into()])
        );
        assert_eq!(
            close_of("pw.postgres", &entries)[0].worst,
            Loosened::DotsInAnyOrder
        );
    }

    #[test]
    fn milder_rules_and_fewer_loosened_words_rank_first() {
        let entries = [item("acme.prod.token"), item("acme.prid.token")];
        // `production` is a shorter-word match for prod, a typo-less miss for prid.
        assert_eq!(run("acme production", &entries).1[0], "acme.prod.token");
        let entries = [
            item("postgres.local.password"),
            item("postgres.locale.notes"),
        ];
        // One loosened word beats two.
        assert_eq!(
            run("postgers locl", &entries).1[0],
            "postgres.local.password"
        );
    }

    #[test]
    fn aliases_count_but_values_and_secrets_do_not_loosen() {
        let mut aliased = item("acme.billing.api_key");
        aliased.aliases = vec!["invoices".into()];
        let mut valued = item("acme.notes.hint");
        valued.value = zeroize::Zeroizing::new("invoicez".into());
        // `invoices` with two letters swapped: not a subsequence, so not a main result.
        assert_eq!(
            run("invoicse", &[aliased, valued]).1,
            ["acme.billing.api_key"]
        );
    }

    #[test]
    fn enough_main_results_or_too_little_typed_show_nothing() {
        let entries = [
            item("stripe.test.key"),
            item("stripe.live.key"),
            item("stripe.dev.key"),
            item("striep.old.key"),
        ];
        assert_eq!(run("stripe", &entries).0.len(), 3);
        assert!(run("stripe", &entries).1.is_empty());
        assert!(run("po", &[item("pq.local.password")]).1.is_empty());
    }

    #[test]
    fn filters_still_apply_and_short_words_are_never_loosened() {
        let entries = [item("postgres.local.password")];
        assert!(run("ip: postgers", &entries).1.is_empty());
        assert!(run("postgres qx", &entries).1.is_empty());
    }

    #[test]
    fn words_split_on_separators() {
        assert_eq!(words_of("secret_key-v2"), [0..6, 7..10, 11..13]);
        assert_eq!(words_of("billing db"), [0..7, 8..10]);
    }
}
