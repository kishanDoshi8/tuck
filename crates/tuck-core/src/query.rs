//! Search box input -> free-text terms and filters (docs/SPEC.md,
//! "Searching").
//!
//! Terms and filters are separated by spaces and may come in any order:
//!
//! - `type:` filters such as `ip:` or `url:`. Text glued to the filter is a
//!   term, so `ip:10.` and `ip: 10.` mean the same thing.
//! - `*` before or after a term (or alone) keeps only secrets. It is never a
//!   wildcard.
//! - `@` before a term (or alone) keeps only items that expire.
//! - `#name` keeps only items with an alias that starts with `name`, so the
//!   list narrows while it is typed. A `#` alone does nothing yet; `#` before
//!   text that cannot be an alias (`#a,b`) is an ordinary term.
//!
//! `:` cannot appear in keys, so a word followed by `:` that is not a known
//! filter is reported instead of matching nothing. Text with `:` that is not
//! a word, such as `203.0.113.10:5432`, is an ordinary term.

use thiserror::Error;

use crate::detect::ValueKind;
use crate::key::Key;

/// A parsed search query.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// Free-text terms; every one must match.
    pub terms: Vec<String>,
    /// Type filters; an item must be of one of these kinds. Empty means any.
    pub kinds: Vec<ValueKind>,
    /// `*`: only secrets.
    pub secret_only: bool,
    /// `@`: only items that expire.
    pub expiring: bool,
    /// `#name` filters; an item needs an alias starting with each of them,
    /// ignoring case.
    pub aliases: Vec<String>,
}

impl Query {
    /// Whether the query has no terms and no filters.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Why a query cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum QueryError {
    /// A `name:` filter tuck does not have.
    #[error("unknown filter {0}: (try ip:, url:, email:, cmd:, * or @)")]
    UnknownFilter(String),
}

/// Parses search box input.
///
/// # Errors
///
/// [`QueryError::UnknownFilter`] for a word followed by `:` that is not a
/// type filter, such as `foo:`.
pub fn parse_query(input: &str) -> Result<Query, QueryError> {
    let mut query = Query::default();
    for token in input.split_whitespace() {
        parse_token(token, &mut query)?;
    }
    Ok(query)
}

fn parse_token(token: &str, query: &mut Query) -> Result<(), QueryError> {
    if let Some(rest) = token.strip_prefix('*') {
        query.secret_only = true;
        return parse_token(rest, query);
    }
    if let Some(rest) = token.strip_suffix('*') {
        query.secret_only = true;
        return parse_token(rest, query);
    }
    if let Some(rest) = token.strip_prefix('@') {
        query.expiring = true;
        return parse_token(rest, query);
    }
    if token.is_empty() || token == "#" {
        return Ok(());
    }
    if let Some(alias) = token.strip_prefix('#')
        && Key::parse(alias).is_ok()
    {
        if !query.aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
            query.aliases.push(alias.to_string());
        }
        return Ok(());
    }
    if let Some((name, rest)) = token.split_once(':') {
        if let Some(kind) = ValueKind::from_filter_name(name) {
            if !query.kinds.contains(&kind) {
                query.kinds.push(kind);
            }
            return parse_token(rest, query);
        }
        // `https://example.com` is a pasted URL, not an `https:` filter.
        if is_filter_like(name) && !rest.starts_with("//") {
            return Err(QueryError::UnknownFilter(name.to_string()));
        }
    }
    query.terms.push(token.to_string());
    Ok(())
}

/// Whether `name` looks like an attempt at a filter: a plain word.
fn is_filter_like(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(input: &str) -> Query {
        parse_query(input).unwrap()
    }

    fn terms(list: &[&str]) -> Vec<String> {
        list.iter().map(|term| (*term).to_string()).collect()
    }

    #[test]
    fn plain_terms() {
        assert_eq!(parsed("stripe.sec").terms, terms(&["stripe.sec"]));
        assert_eq!(
            parsed("  postgres   billing ").terms,
            terms(&["postgres", "billing"])
        );
        assert!(parsed("").is_empty());
        assert!(parsed("   ").is_empty());
    }

    #[test]
    fn type_filters_go_anywhere_and_may_carry_a_term() {
        for input in ["ip:postgres", "postgres ip:", "ip: postgres"] {
            let query = parsed(input);
            assert_eq!(query.kinds, vec![ValueKind::Ip], "{input}");
            assert_eq!(query.terms, terms(&["postgres"]), "{input}");
        }
        assert_eq!(parsed("ip:10.").terms, terms(&["10."]));
        assert_eq!(parsed("ip:").terms, Vec::<String>::new());
    }

    #[test]
    fn filters_ignore_case_and_repeat_once() {
        assert_eq!(parsed("IP: ip:").kinds, vec![ValueKind::Ip]);
        assert_eq!(
            parsed("ip: url:").kinds,
            vec![ValueKind::Ip, ValueKind::Url]
        );
        assert_eq!(parsed("dotenv:").kinds, vec![ValueKind::EnvLines]);
    }

    #[test]
    fn star_keeps_secrets_before_or_after_a_term() {
        for input in ["*stripe", "stripe*", "* stripe", "stripe *"] {
            let query = parsed(input);
            assert!(query.secret_only, "{input}");
            assert_eq!(query.terms, terms(&["stripe"]), "{input}");
        }
        assert!(parsed("*").secret_only);
    }

    #[test]
    fn at_keeps_expiring_items() {
        assert!(parsed("@").expiring);
        let query = parsed("@stripe");
        assert!(query.expiring);
        assert_eq!(query.terms, terms(&["stripe"]));
    }

    #[test]
    fn hash_filters_by_alias() {
        let query = parsed("#billing stripe #Pay #pay");
        assert_eq!(query.aliases, terms(&["billing", "Pay"]));
        assert_eq!(query.terms, terms(&["stripe"]));
        assert_eq!(parsed("*#acme.vat").aliases, terms(&["acme.vat"]));
        assert!(parsed("#").is_empty());
        assert_eq!(parsed("#a,b").terms, terms(&["#a,b"]));
    }

    #[test]
    fn filters_combine() {
        let query = parsed("*ip:10. @");
        assert!(query.secret_only && query.expiring);
        assert_eq!(query.kinds, vec![ValueKind::Ip]);
        assert_eq!(query.terms, terms(&["10."]));
    }

    #[test]
    fn unknown_word_filters_are_reported() {
        assert_eq!(
            parse_query("foo:bar"),
            Err(QueryError::UnknownFilter(String::from("foo")))
        );
        assert_eq!(
            parse_query("env:prod"),
            Err(QueryError::UnknownFilter(String::from("env")))
        );
    }

    #[test]
    fn urls_are_terms_not_filters() {
        let query = parsed("https://example.com/login");
        assert_eq!(query.terms, terms(&["https://example.com/login"]));
        let query = parsed("url:https://example.com");
        assert_eq!(query.kinds, [ValueKind::Url]);
        assert_eq!(query.terms, terms(&["https://example.com"]));
        assert_eq!(
            parsed("smtp://mail.example.com").terms,
            terms(&["smtp://mail.example.com"])
        );
    }

    #[test]
    fn colons_in_values_are_plain_terms() {
        assert_eq!(
            parsed("203.0.113.10:5432").terms,
            terms(&["203.0.113.10:5432"])
        );
        assert_eq!(
            parsed("ip:203.0.113.10:5432").terms,
            terms(&["203.0.113.10:5432"])
        );
    }
}
