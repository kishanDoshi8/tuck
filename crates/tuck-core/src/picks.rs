//! Learning from picks (docs/SPEC.md, "Searching", and
//! docs/decisions/0009-learn-from-picks-and-consistent-keys.md).
//!
//! Using an item from the search results records a *pick*: the query's text
//! terms and the item. Later queries that start the same words bring the
//! items picked for them to the top, strongest first.
//!
//! - **Normalized query:** terms lowercased and sorted, joined by one space,
//!   so `Stripe sec` and `sec stripe` are one query. Dots stay inside terms.
//! - **Applies** when every term typed now is a prefix of a different term of
//!   the pick's query, and at least two characters are typed: `pg` uses the
//!   picks for `pg` and `pgpw`, not those for `p`. A longer stored query
//!   counts for less, by the share of it typed so far.
//! - **Fades:** a pick's weight halves every [`HALF_LIFE`] without a new pick.
//! - **Bounded:** at most [`MAX_PICKS`]; the least recently picked go first.
//! - **Forgetting** keeps the time it was done, so merging with another PC's
//!   vault does not bring the forgotten picks back (docs/decisions/0013).
//!
//! Items are named by their KDBX entry UUID, so a rename keeps its picks.
//! This module only computes; the vault stores the JSON
//! ([`crate::store::Vault::picks`]).

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// The most picks kept. About 100 bytes each in the vault.
pub const MAX_PICKS: usize = 500;

/// A pick's weight halves after this long without being picked again.
pub const HALF_LIFE: Duration = Duration::from_secs(30 * 24 * 3600);

/// Characters a query needs before picks apply: one letter matches too much.
const MIN_TYPED: usize = 2;

/// Weights below this are dropped when a pick is recorded: about four months
/// after a single pick, so the list does not fill with old habits.
const FORGOTTEN: f64 = 0.05;

/// One query and the item picked for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    /// The normalized query (see [`normalize`]).
    pub query: String,
    /// The item's KDBX entry UUID.
    pub item: String,
    /// How often it was picked, faded by time: the weight at `last`.
    pub weight: f64,
    /// When it was last picked, in seconds since 1970.
    pub last: u64,
}

/// Every pick, as stored in the vault.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Picks {
    picks: Vec<Pick>,
    /// When the history was last forgotten, in seconds since 1970. Picks up
    /// to this time are dropped when joining.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    forgotten: Option<u64>,
}

/// An item that picks bring to the top for the current query.
#[derive(Debug, Clone, PartialEq)]
pub struct Learned {
    /// The sum of the weights of the picks that apply, faded to now.
    pub weight: f64,
    /// The stored query of the strongest of them, for "picked for … before".
    pub query: String,
}

/// `terms` lowercased, sorted and joined by one space; `None` when there are
/// none (an empty query records nothing).
pub fn normalize(terms: &[String]) -> Option<String> {
    let mut words: Vec<String> = terms
        .iter()
        .flat_map(|term| term.split_whitespace())
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() {
        return None;
    }
    words.sort();
    Some(words.join(" "))
}

impl Picks {
    /// Picks from the JSON the vault stores.
    ///
    /// # Errors
    ///
    /// When `json` is not a list of picks.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// The JSON the vault stores.
    ///
    /// # Errors
    ///
    /// Never in practice: the picks are plain data.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// How many picks are kept.
    pub fn len(&self) -> usize {
        self.picks.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.picks.is_empty()
    }

    /// Records that `item` was picked for `terms` at `now`. Does nothing for
    /// an empty query.
    pub fn record(&mut self, terms: &[String], item: &str, now: SystemTime) {
        let Some(query) = normalize(terms) else {
            return;
        };
        // Always after the last forgetting (which a PC with a fast clock can
        // date ahead of now), or the next join would drop the pick.
        let now = seconds(now).max(self.forgotten.map_or(0, |at| at.saturating_add(1)));
        match self
            .picks
            .iter_mut()
            .find(|pick| pick.query == query && pick.item == item)
        {
            Some(pick) => {
                pick.weight = faded(pick.weight, pick.last, now) + 1.0;
                pick.last = now;
            }
            None => self.picks.push(Pick {
                query,
                item: item.to_string(),
                weight: 1.0,
                last: now,
            }),
        }
        self.picks
            .retain(|pick| faded(pick.weight, pick.last, now) >= FORGOTTEN);
        self.keep_most_recent();
    }

    fn keep_most_recent(&mut self) {
        if self.picks.len() > MAX_PICKS {
            // The query and item only settle ties, the same way on every PC.
            self.picks.sort_by(|a, b| {
                b.last
                    .cmp(&a.last)
                    .then_with(|| (&a.query, &a.item).cmp(&(&b.query, &b.item)))
            });
            self.picks.truncate(MAX_PICKS);
        }
    }

    /// Drops the picks of an item, when it is deleted.
    pub fn forget_item(&mut self, item: &str) {
        self.picks.retain(|pick| pick.item != item);
    }

    /// Keeps only the picks of items for which `keep` is true.
    pub fn retain_items(&mut self, keep: impl Fn(&str) -> bool) {
        self.picks.retain(|pick| keep(&pick.item));
    }

    /// Drops every pick and remembers when. Dated no earlier than the latest
    /// pick dropped, which a PC with a fast clock can have made: otherwise
    /// that pick would return from the other PC.
    pub fn forget_all(&mut self, now: SystemTime) {
        let latest = self.picks.iter().map(|pick| pick.last).max();
        self.forgotten = self.forgotten.max(latest).max(Some(seconds(now)));
        self.picks.clear();
    }

    /// When the history was last forgotten, in seconds since 1970.
    pub fn forgotten(&self) -> Option<u64> {
        self.forgotten
    }

    /// These picks and those of another version of the vault. Of a pick both
    /// have, the one used last stays: adding the weights would count what
    /// they share twice. Picks from before either side's last forgetting are
    /// dropped.
    pub fn join(&mut self, other: Self) {
        for theirs in other.picks {
            match self
                .picks
                .iter_mut()
                .find(|pick| pick.query == theirs.query && pick.item == theirs.item)
            {
                Some(ours) => {
                    let later = theirs
                        .last
                        .cmp(&ours.last)
                        .then(theirs.weight.total_cmp(&ours.weight));
                    if later.is_gt() {
                        *ours = theirs;
                    }
                }
                None => self.picks.push(theirs),
            }
        }
        self.forgotten = self.forgotten.max(other.forgotten);
        if let Some(forgotten) = self.forgotten {
            self.picks.retain(|pick| pick.last > forgotten);
        }
        self.keep_most_recent();
    }

    /// The items whose picks apply to `terms`, by item UUID.
    pub fn learned(&self, terms: &[String], now: SystemTime) -> HashMap<String, Learned> {
        let typed: Vec<String> = terms
            .iter()
            .flat_map(|term| term.split_whitespace())
            .map(str::to_ascii_lowercase)
            .collect();
        let typed_chars: usize = typed.iter().map(String::len).sum();
        let mut learned: HashMap<String, Learned> = HashMap::new();
        if typed_chars < MIN_TYPED {
            return learned;
        }
        let now = seconds(now);
        // The strongest pick per item names the query in the marker.
        let mut strongest: HashMap<&str, f64> = HashMap::new();
        for pick in &self.picks {
            let stored: Vec<&str> = pick.query.split(' ').collect();
            if !fits(&typed, &stored, &mut vec![false; stored.len()]) {
                continue;
            }
            let stored_chars: usize = stored.iter().map(|word| word.len()).sum();
            let share = (typed_chars as f64 / stored_chars.max(1) as f64).min(1.0);
            let weight = faded(pick.weight, pick.last, now) * share;
            if weight < FORGOTTEN {
                continue;
            }
            let entry = learned.entry(pick.item.clone()).or_insert(Learned {
                weight: 0.0,
                query: pick.query.clone(),
            });
            entry.weight += weight;
            let best = strongest.entry(pick.item.as_str()).or_insert(0.0);
            if weight > *best {
                *best = weight;
                entry.query = pick.query.clone();
            }
        }
        learned
    }
}

/// Whether each typed word is a prefix of a different stored word. Queries
/// have a few words, so trying each assignment is cheap.
fn fits(typed: &[String], stored: &[&str], used: &mut Vec<bool>) -> bool {
    let Some((first, rest)) = typed.split_first() else {
        return true;
    };
    for (index, word) in stored.iter().enumerate() {
        if !used[index] && word.starts_with(first.as_str()) {
            used[index] = true;
            if fits(rest, stored, used) {
                return true;
            }
            used[index] = false;
        }
    }
    false
}

/// `weight` recorded at `last`, halved for every [`HALF_LIFE`] since.
fn faded(weight: f64, last: u64, now: u64) -> f64 {
    let age = now.saturating_sub(last) as f64;
    weight * 0.5_f64.powf(age / HALF_LIFE.as_secs() as f64)
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3600;

    fn at(days: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + days * DAY)
    }

    fn terms(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    fn weight(picks: &Picks, query: &str, item: &str, now: SystemTime) -> f64 {
        picks
            .learned(&terms(query), now)
            .get(item)
            .map_or(0.0, |learned| learned.weight)
    }

    #[test]
    fn queries_are_normalized() {
        assert_eq!(
            normalize(&terms("Stripe sec")),
            normalize(&terms("sec stripe"))
        );
        assert_eq!(
            normalize(&terms("Stripe sec")).as_deref(),
            Some("sec stripe")
        );
        assert_eq!(
            normalize(&terms("stripe.Sec")).as_deref(),
            Some("stripe.sec")
        );
        assert_eq!(normalize(&[]), None);
    }

    #[test]
    fn a_pick_applies_to_prefixes_of_its_words_in_any_order() {
        let mut picks = Picks::default();
        picks.record(&terms("pg pw"), "item-1", at(0));
        assert!(weight(&picks, "pg pw", "item-1", at(0)) > 0.0);
        assert!(weight(&picks, "pw pg", "item-1", at(0)) > 0.0);
        assert!(weight(&picks, "pg", "item-1", at(0)) > 0.0);
        // Each typed word needs its own stored word.
        assert_eq!(weight(&picks, "pg pg", "item-1", at(0)), 0.0);
        // Not a prefix, or too short to mean anything.
        assert_eq!(weight(&picks, "gp", "item-1", at(0)), 0.0);
        assert_eq!(weight(&picks, "p", "item-1", at(0)), 0.0);
        assert_eq!(weight(&picks, "", "item-1", at(0)), 0.0);
    }

    #[test]
    fn a_longer_stored_query_counts_for_less() {
        let mut picks = Picks::default();
        picks.record(&terms("pg"), "short", at(0));
        picks.record(&terms("pgpass"), "long", at(0));
        let short = weight(&picks, "pg", "short", at(0));
        let long = weight(&picks, "pg", "long", at(0));
        assert!((short - 1.0).abs() < 1e-9);
        assert!((long - 2.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn picks_add_up_and_fade() {
        let mut picks = Picks::default();
        picks.record(&terms("db"), "item-1", at(0));
        picks.record(&terms("db"), "item-1", at(0));
        assert!((weight(&picks, "db", "item-1", at(0)) - 2.0).abs() < 1e-9);
        assert!((weight(&picks, "db", "item-1", at(30)) - 1.0).abs() < 1e-9);
        // A new pick adds to what is left.
        picks.record(&terms("db"), "item-1", at(30));
        assert!((weight(&picks, "db", "item-1", at(30)) - 2.0).abs() < 1e-9);
        assert_eq!(picks.len(), 1);
    }

    #[test]
    fn the_marker_names_the_strongest_query() {
        let mut picks = Picks::default();
        picks.record(&terms("db"), "item-1", at(0));
        picks.record(&terms("dbpass"), "item-1", at(0));
        let learned = picks.learned(&terms("db"), at(0));
        assert_eq!(learned["item-1"].query, "db");
    }

    #[test]
    fn old_picks_are_forgotten_and_the_list_is_bounded() {
        let mut picks = Picks::default();
        picks.record(&terms("old"), "item-1", at(0));
        picks.record(&terms("new"), "item-2", at(200));
        assert_eq!(picks.len(), 1);

        let mut picks = Picks::default();
        for n in 0..=MAX_PICKS as u64 {
            picks.record(
                &terms(&format!("q{n}")),
                "item",
                at(0) + Duration::from_secs(n),
            );
        }
        assert_eq!(picks.len(), MAX_PICKS);
        assert_eq!(weight(&picks, "q0", "item", at(1)), 0.0);
        assert!(weight(&picks, &format!("q{MAX_PICKS}"), "item", at(1)) > 0.0);
    }

    #[test]
    fn deleted_items_lose_their_picks() {
        let mut picks = Picks::default();
        picks.record(&terms("db"), "item-1", at(0));
        picks.record(&terms("db"), "item-2", at(0));
        picks.forget_item("item-1");
        assert_eq!(picks.len(), 1);
        assert!(weight(&picks, "db", "item-2", at(0)) > 0.0);
    }

    #[test]
    fn joining_keeps_the_pick_used_last() {
        let mut desktop = Picks::default();
        desktop.record(&terms("db"), "item-1", at(0));
        let mut laptop = desktop.clone();
        desktop.record(&terms("db"), "item-1", at(1));
        laptop.record(&terms("pg"), "item-1", at(0));

        let mut joined = desktop.clone();
        joined.join(laptop.clone());
        assert_eq!(joined.len(), 2);
        assert_eq!(
            weight(&joined, "db", "item-1", at(1)),
            weight(&desktop, "db", "item-1", at(1))
        );
        // The other way round holds the same, and again changes nothing.
        laptop.join(desktop.clone());
        for query in ["db", "pg"] {
            assert_eq!(
                weight(&laptop, query, "item-1", at(1)),
                weight(&joined, query, "item-1", at(1))
            );
        }
        let once = joined.clone();
        joined.join(desktop);
        assert_eq!(joined, once);
    }

    #[test]
    fn joining_stays_bounded() {
        let mut many = Picks::default();
        for n in 0..MAX_PICKS as u64 {
            let time = at(0) + Duration::from_secs(n + 1);
            many.record(&terms(&format!("q{n}")), "item", time);
        }
        let mut old = Picks::default();
        old.record(&terms("oldest"), "item", at(0));
        many.join(old);
        assert_eq!(many.len(), MAX_PICKS);
        assert_eq!(weight(&many, "oldest", "item", at(0)), 0.0);
    }

    #[test]
    fn forgotten_picks_do_not_return_when_joining() {
        let mut desktop = Picks::default();
        // Made on a PC whose clock is ahead of the one that forgets.
        desktop.record(&terms("old"), "item-1", at(9));
        let laptop = desktop.clone();
        desktop.forget_all(at(1));
        assert!(desktop.is_empty());
        // Learning goes on at once, whatever the clocks say.
        desktop.record(&terms("new"), "item-1", at(1));
        desktop.join(laptop);
        assert_eq!(desktop.len(), 1);
        assert!(weight(&desktop, "new", "item-1", at(1)) > 0.0);
    }

    #[test]
    fn picks_stored_before_forgetting_was_dated_can_be_read() {
        let json = r#"{"picks":[{"query":"pg","item":"item-1","weight":1.0,"last":1800000000}]}"#;
        let picks = Picks::from_json(json).unwrap();
        assert_eq!(picks.len(), 1);
        assert_eq!(picks.forgotten(), None);
        assert_eq!(picks.to_json().unwrap(), json);
    }

    #[test]
    fn picks_round_trip_through_json() {
        let mut picks = Picks::default();
        picks.record(&terms("pg pw"), "item-1", at(0));
        let json = picks.to_json().unwrap();
        assert_eq!(Picks::from_json(&json).unwrap(), picks);
        assert!(Picks::from_json("not json").is_err());
    }
}
