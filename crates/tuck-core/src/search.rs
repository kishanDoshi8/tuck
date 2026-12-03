//! Per-segment fuzzy search: `odoo.pw` finds `odoo.live.password`.
//!
//! How query segments map onto key segments (in order? may skip key
//! segments? prefix or subsequence match?), ranking, type filters like
//! `ip:` and the abbreviation table are spec decisions for docs/SPEC.md.
//! Start with a yes/no [`matches`]; add scoring once that works.

use crate::key::Key;

/// Returns `true` if `query` matches `key`.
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
    fn query_segments_can_skip_key_segments() {
        assert!(matches("odoo.pw", &key("odoo.live.password")));
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn full_key_matches_itself() {
        assert!(matches("tra.sandbox.ip", &key("tra.sandbox.ip")));
    }

    #[test]
    #[ignore = "exercise: implement matches (needs Key::parse)"]
    fn unrelated_key_does_not_match() {
        assert!(!matches("odoo.pw", &key("tra.sandbox.ip")));
    }
}
