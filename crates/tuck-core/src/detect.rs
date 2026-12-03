//! Guess what kind of value was saved, so search can filter with `ip:`,
//! `url:` and so on, and so secrets can be flagged automatically later.
//!
//! Start simple (string checks, `std::net::IpAddr` parsing). Ask before
//! pulling in a crate such as `regex` or `url`.

/// The kinds of value the detector knows about. Extend as the spec grows.
///
/// `Copy` makes this behave like a Java/C# enum value: assigning it copies
/// it, nothing is moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueKind {
    Ip,
    Url,
    Email,
    Uuid,
    Text,
}

/// Detects the kind of `value`. Falls back to [`ValueKind::Text`].
pub fn detect(value: &str) -> ValueKind {
    todo!("detect the kind of {value:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "exercise: implement detect"]
    fn detects_ip_addresses() {
        // 192.0.2.0/24 and 2001:db8::/32 are reserved for documentation.
        assert_eq!(detect("192.0.2.10"), ValueKind::Ip);
        assert_eq!(detect("2001:db8::1"), ValueKind::Ip);
    }

    #[test]
    #[ignore = "exercise: implement detect"]
    fn detects_urls_and_emails() {
        assert_eq!(detect("https://example.com/login"), ValueKind::Url);
        assert_eq!(detect("user@example.com"), ValueKind::Email);
    }

    #[test]
    #[ignore = "exercise: implement detect"]
    fn falls_back_to_text() {
        assert_eq!(detect("hello world"), ValueKind::Text);
        assert_eq!(detect("not-a-real-api-key"), ValueKind::Text);
    }
}
