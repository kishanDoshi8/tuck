//! Type detection (docs/SPEC.md, "Type detection (v1)").
//!
//! Deterministic and local: parsers first, heuristics second. Detectors run
//! in the order of [`ValueKind`]'s variants and the first match wins, so a
//! JWT is never reported as a secret or text.
//!
//! Start simple (string checks, `std::net::IpAddr` / `SocketAddr` parsing).
//! Ask before pulling in a crate such as `regex`, `url` or `base64`.
//!
//! Test data must look plausible but be obviously fake, and must not match
//! real token formats (`ghp_…`, `sk_live_…`, `AKIA…` followed by realistic
//! characters): GitHub push protection and secret scanners would flag them.

/// The kinds of value the detector knows. The spec calls this the item's
/// "type"; `type` is a Rust keyword, hence "kind".
///
/// Variant order = detection priority. `Copy` makes this behave like a
/// Java/C# enum value: assigning copies it, nothing is moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// `jwt:` three base64url parts, header has `alg`. Secret by default.
    Jwt,
    /// `key:` a `-----BEGIN ... KEY-----` block. Secret by default.
    PemKey,
    /// `conn:` `postgres://...` or `Server=...;Password=...`. Secret by default.
    ConnectionString,
    /// `url:` an http(s) URL.
    Url,
    /// `ip:` IPv4 or IPv6, optionally with a port.
    Ip,
    /// `email:` address syntax.
    Email,
    /// `uuid:` 8-4-4-4-12 hex.
    Uuid,
    /// `json:` a JSON object or array.
    Json,
    /// `env:` every line is `KEY=value`.
    EnvLines,
    /// `cmd:` starts with a known binary (`ssh`, `curl`, `docker`, ...) or has flags.
    Command,
    /// `secret:` high-entropy string or a known token prefix. Secret by default.
    Secret,
    /// `text:` the fallback.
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
    fn detects_ip_addresses_with_and_without_port() {
        // 203.0.113.0/24 and 2001:db8::/32 are reserved for documentation.
        assert_eq!(detect("203.0.113.10"), ValueKind::Ip);
        assert_eq!(detect("203.0.113.10:5432"), ValueKind::Ip);
        assert_eq!(detect("[2001:db8::1]:8080"), ValueKind::Ip);
        assert_eq!(detect("127.0.0.1:5432"), ValueKind::Ip);
    }

    #[test]
    #[ignore = "exercise: implement detect"]
    fn detects_urls_emails_and_uuids() {
        assert_eq!(detect("https://example.com/login"), ValueKind::Url);
        assert_eq!(detect("dev@example.com"), ValueKind::Email);
        assert_eq!(
            detect("123e4567-e89b-12d3-a456-426614174000"),
            ValueKind::Uuid
        );
    }

    #[test]
    #[ignore = "exercise: implement detect"]
    fn connection_string_wins_over_url() {
        assert_eq!(
            detect("postgres://app:fake-password@localhost:5432/app"),
            ValueKind::ConnectionString
        );
    }

    #[test]
    #[ignore = "exercise: implement detect"]
    fn detects_commands() {
        assert_eq!(detect("ssh deploy@203.0.113.10"), ValueKind::Command);
        assert_eq!(detect("docker compose up -d"), ValueKind::Command);
    }

    #[test]
    #[ignore = "exercise: implement detect"]
    fn falls_back_to_text() {
        assert_eq!(detect("hello world"), ValueKind::Text);
        assert_eq!(detect("order 1234"), ValueKind::Text);
    }
}
