//! Key suggestions while saving (docs/SPEC.md, "Saving", and
//! docs/decisions/0009-learn-from-picks-and-consistent-keys.md, part 2).
//!
//! Steers new keys towards the words the vault already uses, so later
//! searches find them. Suggestions never change a key on their own: Enter
//! saves what was typed. Four kinds, in this order:
//!
//! 1. **Close segments.** A finished segment (followed by `.`) that the vault
//!    does not use in that place, with a close one it does use:
//!    `stripe.production.` suggests `stripe.prod.` when other keys use `prod`
//!    there. "That place" is the first segment (the topic), a middle segment
//!    (children of the same parent first, then the same depth elsewhere), or
//!    the field (last segments of other keys and the abbreviation table).
//! 2. **Parents** that continue the typed text: `str` suggests `stripe.`.
//! 3. **Fields** after a parent and `.`: fields that sibling parents have and
//!    this one lacks, then fields typical for the value's type
//!    ([`crate::tables::TYPE_FIELDS`]).
//! 4. **A close field** for a last segment of three or more characters that
//!    nothing else completes: `acme.prod.pasword` suggests `password`.
//!
//! "Close" means: the same abbreviation-table row (`pass` and `password`),
//! the same words in another order (`key_secret` and `secret_key`), one a
//! prefix of the other with at least three characters (`prod` and
//! `production`), or an edit distance of 1 (2 for segments longer than five
//! characters). Matching ignores case.

use std::collections::HashMap;

use crate::abbrev::Abbreviations;
use crate::detect::ValueKind;
use crate::key::Key;
use crate::tables::TYPE_FIELDS;

/// The most suggestions shown at once.
pub const MAX_SUGGESTIONS: usize = 6;

/// Segments shorter than this are only matched exactly or through the
/// abbreviation table: `qa` and `ca` are one letter apart, but different.
const MIN_FUZZY: usize = 3;

/// Why a key is suggested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// A segment the vault uses in this place, close to the `typed` one.
    /// `items` is how many keys use it there; `new_topic` when the typed
    /// segment is the first one.
    Close {
        /// The segment as typed.
        typed: String,
        /// How many keys use the suggested segment in this place.
        items: usize,
        /// The typed segment is the topic (first segment).
        new_topic: bool,
    },
    /// An existing parent that continues the typed text.
    Parent {
        /// How many keys are under it.
        items: usize,
    },
    /// A field that a sibling parent has and this parent lacks.
    SiblingField {
        /// The first sibling parent that has it, e.g. `acme.prod`.
        sibling: String,
    },
    /// A field name typical for the value's type.
    TypeField,
}

/// One suggestion: the key text to put in the key box, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The typed key with the suggestion applied: a finished parent ending in
    /// `.`, or a whole key.
    pub key: String,
    /// Why it is suggested.
    pub reason: Reason,
}

/// Suggestions for `typed`, the key as typed so far (without modifiers),
/// against the existing `keys`. `kind` and `secret` describe the value being
/// saved, for field suggestions.
pub fn suggest(
    typed: &str,
    keys: &[Key],
    abbreviations: &Abbreviations,
    kind: ValueKind,
    secret: bool,
) -> Vec<Suggestion> {
    let mut found: Vec<Suggestion> = Vec::new();
    let typed = typed.trim();
    if typed.is_empty() {
        return found;
    }
    let parts: Vec<&str> = typed.split('.').collect();
    let Some((partial, complete)) = parts.split_last() else {
        return found;
    };
    let keys: Vec<Vec<String>> = keys
        .iter()
        .map(|key| {
            key.segments()
                .iter()
                .map(|s| s.to_ascii_lowercase())
                .collect()
        })
        .collect();
    let finished = complete.iter().all(|segment| !segment.is_empty());

    if finished {
        for (index, segment) in complete.iter().enumerate() {
            let place = middle_place(index, complete, &keys);
            if let Some((better, items)) = closest(segment, &place, abbreviations) {
                let mut changed: Vec<&str> = parts.clone();
                changed[index] = &better;
                found.push(Suggestion {
                    key: changed.join("."),
                    reason: Reason::Close {
                        typed: (*segment).to_string(),
                        items,
                        new_topic: index == 0,
                    },
                });
            }
        }
    }

    found.extend(parents(typed, &keys));

    if finished && !complete.is_empty() {
        let before = found.len();
        found.extend(fields(
            complete,
            partial,
            &keys,
            abbreviations,
            kind,
            secret,
        ));
        let completed = found.len() > before
            || found
                .iter()
                .any(|s| matches!(s.reason, Reason::Parent { .. }));
        if !completed && partial.len() >= MIN_FUZZY {
            let place = field_place(&keys, abbreviations);
            if let Some((better, items)) = closest(partial, &place, abbreviations) {
                found.push(Suggestion {
                    key: format!("{}.{better}", complete.join(".")),
                    reason: Reason::Close {
                        typed: (*partial).to_string(),
                        items,
                        new_topic: false,
                    },
                });
            }
        }
    }

    let mut seen: Vec<String> = Vec::new();
    found.retain(|suggestion| {
        let lower = suggestion.key.to_ascii_lowercase();
        let new = lower != typed.to_ascii_lowercase() && !seen.contains(&lower);
        seen.push(lower);
        new
    });
    found.truncate(MAX_SUGGESTIONS);
    found
}

/// Segments used in one place, with how many keys use each there: the
/// closest group first (children of the same parent), then the rest.
struct Place {
    groups: Vec<HashMap<String, usize>>,
}

impl Place {
    fn uses(&self, segment: &str) -> bool {
        self.groups.iter().any(|group| group.contains_key(segment))
    }
}

/// The place of the finished segment at `index`: the topic for 0, else
/// children of the same parent first, then the same depth under any parent.
/// Only segments that have something after them count, since a finished
/// segment is a parent.
fn middle_place(index: usize, complete: &[&str], keys: &[Vec<String>]) -> Place {
    let mut same_parent: HashMap<String, usize> = HashMap::new();
    let mut elsewhere: HashMap<String, usize> = HashMap::new();
    for key in keys {
        if key.len() <= index + 1 {
            continue;
        }
        let parent_matches = key[..index]
            .iter()
            .zip(complete)
            .all(|(a, b)| a.eq_ignore_ascii_case(b));
        let group = if index > 0 && parent_matches {
            &mut same_parent
        } else {
            &mut elsewhere
        };
        *group.entry(key[index].clone()).or_insert(0) += 1;
    }
    Place {
        groups: vec![same_parent, elsewhere],
    }
}

/// Last segments of keys with a parent, and the abbreviation table's names.
fn field_place(keys: &[Vec<String>], abbreviations: &Abbreviations) -> Place {
    let mut fields: HashMap<String, usize> = HashMap::new();
    for key in keys {
        if let [_, .., last] = key.as_slice() {
            *fields.entry(last.clone()).or_insert(0) += 1;
        }
    }
    for row in abbreviations.rows() {
        for name in &row.expansions {
            fields.entry(name.to_ascii_lowercase()).or_insert(0);
        }
    }
    Place {
        groups: vec![fields],
    }
}

/// The closest segment used in `place`, with its count; `None` when the typed
/// segment is used there already or nothing is close. Earlier groups win;
/// within one, the closest, then the most used, then alphabetical.
fn closest(typed: &str, place: &Place, abbreviations: &Abbreviations) -> Option<(String, usize)> {
    let typed = typed.to_ascii_lowercase();
    if place.uses(&typed) {
        return None;
    }
    for group in &place.groups {
        let best = group
            .iter()
            .filter_map(|(segment, &items)| {
                closeness(&typed, segment, abbreviations).map(|score| (score, items, segment))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
        if let Some((_, items, segment)) = best {
            return Some((segment.clone(), items));
        }
    }
    None
}

/// How close two different lowercase segments are, lower is closer; `None`
/// when they are not close (see the module docs).
fn closeness(typed: &str, other: &str, abbreviations: &Abbreviations) -> Option<u32> {
    if typed == other {
        return None;
    }
    let same_row = abbreviations.rows().iter().any(|row| {
        let names = || row.shorts.iter().chain(&row.expansions);
        names().any(|n| n.eq_ignore_ascii_case(typed))
            && names().any(|n| n.eq_ignore_ascii_case(other))
    });
    if same_row || reordered(typed, other) {
        return Some(0);
    }
    let (short, long) = if typed.len() <= other.len() {
        (typed, other)
    } else {
        (other, typed)
    };
    if short.len() >= MIN_FUZZY && long.starts_with(short) {
        return Some(1);
    }
    if typed.len() < MIN_FUZZY {
        return None;
    }
    let limit = if typed.len() <= 5 { 1 } else { 2 };
    let distance = edit_distance(typed, other);
    (distance <= limit).then_some(1 + distance)
}

/// The same words (split on `_` and `-`) in another order.
fn reordered(a: &str, b: &str) -> bool {
    a.contains(['_', '-']) && sorted_words(a) == sorted_words(b)
}

fn sorted_words(text: &str) -> Vec<&str> {
    let mut words: Vec<&str> = text.split(['_', '-']).collect();
    words.sort_unstable();
    words
}

/// Levenshtein distance over bytes (keys are ASCII).
pub(crate) fn edit_distance(a: &str, b: &str) -> u32 {
    let b = b.as_bytes();
    let mut previous: Vec<u32> = (0..=b.len() as u32).collect();
    for (i, &ca) in a.as_bytes().iter().enumerate() {
        let mut current = vec![i as u32 + 1];
        for (j, &cb) in b.iter().enumerate() {
            let substitute = previous[j] + u32::from(ca != cb);
            current.push(substitute.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// Parents (`stripe.`, `stripe.test.`) of existing keys that continue
/// `typed`, shortest first, with how many keys are under each.
fn parents(typed: &str, keys: &[Vec<String>]) -> Vec<Suggestion> {
    let typed = typed.to_ascii_lowercase();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for key in keys {
        for depth in 1..key.len() {
            let parent = format!("{}.", key[..depth].join("."));
            if parent.len() > typed.len() && parent.starts_with(&typed) {
                *counts.entry(parent).or_insert(0) += 1;
            }
        }
    }
    let mut parents: Vec<(String, usize)> = counts.into_iter().collect();
    parents.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
    parents
        .into_iter()
        .map(|(key, items)| Suggestion {
            key,
            reason: Reason::Parent { items },
        })
        .collect()
}

/// Fields for the parent `complete` that start with `partial`: those sibling
/// parents have and this one lacks (most siblings first; secret-sounding
/// first for a secret value), then those typical for the value's type.
fn fields(
    complete: &[&str],
    partial: &str,
    keys: &[Vec<String>],
    abbreviations: &Abbreviations,
    kind: ValueKind,
    secret: bool,
) -> Vec<Suggestion> {
    let depth = complete.len();
    let partial = partial.to_ascii_lowercase();
    let parent = complete.join(".");
    let under = |key: &[String], parent: &[&str]| {
        key.iter()
            .zip(parent)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    };
    let has: Vec<&String> = keys
        .iter()
        .filter(|key| key.len() == depth + 1 && under(key, complete))
        .map(|key| &key[depth])
        .collect();
    let wanted = |field: &str| {
        field.starts_with(&partial) && field != partial && !has.iter().any(|h| *h == field)
    };

    // Siblings share the grandparent; a lone topic has none worth asking.
    let mut siblings: HashMap<&String, (usize, String)> = HashMap::new();
    if depth >= 2 {
        let grandparent = &complete[..depth - 1];
        for key in keys {
            if key.len() == depth + 1
                && under(key, grandparent)
                && !key[depth - 1].eq_ignore_ascii_case(complete[depth - 1])
                && wanted(&key[depth])
            {
                let entry = siblings
                    .entry(&key[depth])
                    .or_insert_with(|| (0, key[..depth].join(".")));
                entry.0 += 1;
            }
        }
    }
    let is_secret_name =
        |field: &str| Key::parse(field).is_ok_and(|key| abbreviations.is_secret_name(&key));
    let mut from_siblings: Vec<(&String, (usize, String))> = siblings.into_iter().collect();
    from_siblings.sort_by(|a, b| {
        (secret && !is_secret_name(a.0))
            .cmp(&(secret && !is_secret_name(b.0)))
            .then(b.1.0.cmp(&a.1.0))
            .then(a.0.cmp(b.0))
    });
    let mut found: Vec<Suggestion> = from_siblings
        .into_iter()
        .map(|(field, (_, sibling))| Suggestion {
            key: format!("{parent}.{field}"),
            reason: Reason::SiblingField { sibling },
        })
        .collect();

    for row in TYPE_FIELDS {
        if row.kind != kind.filter_name() || (row.secret_only && !secret) {
            continue;
        }
        for field in row.fields {
            if wanted(field) {
                found.push(Suggestion {
                    key: format!("{parent}.{field}"),
                    reason: Reason::TypeField,
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(typed: &str, existing: &[&str]) -> Vec<Suggestion> {
        run_for(typed, existing, ValueKind::Text, false)
    }

    fn run_for(typed: &str, existing: &[&str], kind: ValueKind, secret: bool) -> Vec<Suggestion> {
        let keys: Vec<Key> = existing.iter().map(|k| Key::parse(k).unwrap()).collect();
        suggest(typed, &keys, &Abbreviations::default(), kind, secret)
    }

    fn keys_of(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions.iter().map(|s| s.key.as_str()).collect()
    }

    #[test]
    fn parents_continue_the_typed_text() {
        let existing = [
            "stripe.test.secret_key",
            "stripe.live.secret_key",
            "github.work.token",
        ];
        assert_eq!(
            keys_of(&run("str", &existing)),
            ["stripe.", "stripe.live.", "stripe.test."]
        );
        assert_eq!(run("str", &existing)[0].reason, Reason::Parent { items: 2 });
        assert_eq!(keys_of(&run("Stripe.T", &existing)), ["stripe.test."]);
        assert!(run("", &existing).is_empty());
    }

    #[test]
    fn a_new_middle_segment_gets_the_one_used_there() {
        let existing = [
            "stripe.prod.secret_key",
            "stripe.prod.webhook",
            "aws.staging.token",
        ];
        let found = run("stripe.production.", &existing);
        assert_eq!(found[0].key, "stripe.prod.");
        assert_eq!(
            found[0].reason,
            Reason::Close {
                typed: "production".into(),
                items: 2,
                new_topic: false
            }
        );
        // The same depth under another topic counts too.
        assert_eq!(run("stripe.stagin.", &existing)[0].key, "stripe.staging.");
        // A segment used there already gets nothing.
        assert!(
            run("stripe.prod.", &existing)
                .iter()
                .all(|s| !matches!(s.reason, Reason::Close { .. }))
        );
    }

    #[test]
    fn a_new_topic_close_to_one_in_use_is_flagged() {
        let existing = ["postgres.local.password", "postgres.prod.password"];
        let found = run("postgre.dev.", &existing);
        assert_eq!(found[0].key, "postgres.dev.");
        assert_eq!(
            found[0].reason,
            Reason::Close {
                typed: "postgre".into(),
                items: 2,
                new_topic: true
            }
        );
    }

    #[test]
    fn what_counts_as_close() {
        let rows = Abbreviations::default();
        assert!(closeness("pass", "password", &rows).is_some()); // abbreviation row
        assert!(closeness("key_secret", "secret_key", &rows).is_some()); // reordered
        assert!(closeness("prod", "production", &rows).is_some()); // prefix
        assert!(closeness("pasword", "password", &rows).is_some()); // one edit
        assert!(closeness("tokn", "token", &rows).is_some());
        assert!(closeness("qa", "ca", &rows).is_none()); // too short to guess
        assert!(closeness("prod", "dev", &rows).is_none());
        assert!(closeness("stage", "stash", &rows).is_none()); // 2 edits on 5 letters
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }

    #[test]
    fn fields_siblings_have_come_first() {
        let existing = [
            "acme.prod.client_id",
            "acme.prod.client_secret",
            "acme.prod.token_url",
            "acme.staging.client_id",
        ];
        let found = run("acme.staging.", &existing);
        assert_eq!(
            keys_of(&found),
            ["acme.staging.client_secret", "acme.staging.token_url"]
        );
        assert_eq!(
            found[0].reason,
            Reason::SiblingField {
                sibling: "acme.prod".into()
            }
        );
        // Narrowed by what is typed of the field.
        assert_eq!(
            keys_of(&run("acme.staging.tok", &existing)),
            ["acme.staging.token_url"]
        );
        // A secret value puts secret-sounding names first.
        let secret = run_for("acme.staging.", &existing, ValueKind::Text, true);
        assert_eq!(secret[0].key, "acme.staging.client_secret");
    }

    #[test]
    fn fields_follow_the_value_type() {
        let found = run_for("acme.staging.", &[], ValueKind::Url, false);
        assert_eq!(keys_of(&found), ["acme.staging.url"]);
        assert_eq!(found[0].reason, Reason::TypeField);
        let found = run_for("home.router.", &[], ValueKind::Text, true);
        assert_eq!(
            keys_of(&found),
            ["home.router.password", "home.router.secret"]
        );
        assert!(run_for("home.router.", &[], ValueKind::Text, false).is_empty());
    }

    #[test]
    fn a_misspelled_field_gets_the_usual_one() {
        let existing = ["postgres.local.password"];
        let found = run("mysql.local.pasword", &existing);
        assert_eq!(found[0].key, "mysql.local.password");
        assert_eq!(
            found[0].reason,
            Reason::Close {
                typed: "pasword".into(),
                items: 1,
                new_topic: false
            }
        );
        // The abbreviation table's names count even when no key uses them.
        assert_eq!(run("mysql.local.pwd", &[])[0].key, "mysql.local.password");
        // A field in use, or too short to guess, gets nothing.
        assert!(run("mysql.local.password", &existing).is_empty());
        assert!(run("mysql.local.pa", &[]).is_empty());
    }

    #[test]
    fn suggestions_are_capped_and_never_repeat_the_input() {
        let existing: Vec<String> = (0..10).map(|n| format!("stripe{n}.test.key")).collect();
        let existing: Vec<&str> = existing.iter().map(String::as_str).collect();
        assert_eq!(run("str", &existing).len(), MAX_SUGGESTIONS);
        assert!(
            run("stripe0.", &["stripe0.key"])
                .iter()
                .all(|s| s.key != "stripe0.")
        );
    }
}
