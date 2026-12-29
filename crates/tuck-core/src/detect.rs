//! Type detection (docs/SPEC.md, "Type detection (v1)").
//!
//! Deterministic and local: parsers first, heuristics second. Detectors run
//! in the order of the [`DETECTORS`] table, which follows the spec's table,
//! and the first match wins. So a JWT is never reported as a secret, and
//! `postgres://...` is a connection string, not a URL.
//!
//! Uses only `std` plus `serde_json` (for `json:` and the JWT header and
//! `exp` claim). The
//! small base64url decoder below avoids a `base64` dependency; it decodes,
//! it does not encrypt anything.
//!
//! Test data must look plausible but be obviously fake, and must not match
//! real token formats (`ghp_…`, `sk_live_…`, `AKIA…` followed by realistic
//! characters): GitHub push protection and secret scanners would flag them.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, SystemTime};

use crate::parse::LATEST_TIME_SECONDS;
use crate::tables;

/// The kinds of value the detector knows. The spec calls this the item's
/// "type"; `type` is a Rust keyword, hence "kind".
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
    /// `dotenv:` every line is `KEY=value`.
    EnvLines,
    /// `cmd:` starts with a known binary (`ssh`, `curl`, `docker`, ...) or has flags.
    Command,
    /// `token:` high-entropy string or a known token prefix. Secret by default.
    /// Called `Secret` before 1.0; renamed so the type is not confused with the
    /// secret flag, which any type can have.
    Token,
    /// `text:` the fallback.
    Text,
}

impl ValueKind {
    /// The search filter for this kind, without the colon: `ip` for `ip:`.
    pub fn filter_name(self) -> &'static str {
        match self {
            Self::Jwt => "jwt",
            Self::PemKey => "key",
            Self::ConnectionString => "conn",
            Self::Url => "url",
            Self::Ip => "ip",
            Self::Email => "email",
            Self::Uuid => "uuid",
            Self::Json => "json",
            Self::EnvLines => "dotenv",
            Self::Command => "cmd",
            Self::Token => "token",
            Self::Text => "text",
        }
    }

    /// The name saved in the vault file. Unlike [`ValueKind::filter_name`],
    /// these never change, so vaults written by older versions still read
    /// back: `.env` lines were saved as `env` before the filter became
    /// `dotenv:`, and tokens as `secret` before it became `token:`.
    pub fn stored_name(self) -> &'static str {
        match self {
            Self::EnvLines => "env",
            Self::Token => "secret",
            other => other.filter_name(),
        }
    }

    /// The kind saved under `name` in the vault file, or `None` if unknown.
    pub fn from_stored_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|kind| kind.stored_name().eq_ignore_ascii_case(name))
            .copied()
    }

    /// Every kind, in detection priority order.
    pub const ALL: [ValueKind; 12] = [
        Self::Jwt,
        Self::PemKey,
        Self::ConnectionString,
        Self::Url,
        Self::Ip,
        Self::Email,
        Self::Uuid,
        Self::Json,
        Self::EnvLines,
        Self::Command,
        Self::Token,
        Self::Text,
    ];

    /// The kind for a search filter name, ignoring case: `"ip"` or `"IP"` gives
    /// `Some(ValueKind::Ip)`, an unknown name gives `None`. The reverse of
    /// [`ValueKind::filter_name`], built on it so the two can't drift apart.
    pub fn from_filter_name(filter: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|kind| kind.filter_name().eq_ignore_ascii_case(filter))
            .copied()
    }

    /// Whether a value of this kind is masked unless the user says otherwise
    /// (`!`). The key-name rule (`pw`, `token`, ...) lives with the abbreviation
    /// table, not here.
    pub fn is_secret_by_default(self) -> bool {
        matches!(
            self,
            Self::Jwt | Self::PemKey | Self::ConnectionString | Self::Token
        )
    }
}

/// Returns `true` if the value is of the detector's kind.
type Detector = fn(&str) -> bool;

/// Detectors in priority order (the spec's table). The first match wins.
const DETECTORS: [(ValueKind, Detector); 11] = [
    (ValueKind::Jwt, is_jwt),
    (ValueKind::PemKey, is_pem_key),
    (ValueKind::ConnectionString, is_connection_string),
    (ValueKind::Url, is_url),
    (ValueKind::Ip, is_ip),
    (ValueKind::Email, is_email),
    (ValueKind::Uuid, is_uuid),
    (ValueKind::Json, is_json),
    (ValueKind::EnvLines, is_env_lines),
    (ValueKind::Command, is_command),
    (ValueKind::Token, is_token),
];

/// Detects the kind of `value`. Falls back to [`ValueKind::Text`].
///
/// Surrounding whitespace is ignored for detection (a copied value often
/// ends with a newline); the stored value is never changed.
pub fn detect(value: &str) -> ValueKind {
    let value = value.trim();
    if value.is_empty() {
        return ValueKind::Text;
    }
    DETECTORS
        .iter()
        .find(|(_, matches)| matches(value))
        .map_or(ValueKind::Text, |(kind, _)| *kind)
}

/// When a JWT expires, from its `exp` claim (seconds since 1970, UTC).
/// `None` if `value` is not a JWT or has no usable `exp`. The signature is not
/// checked: the expiry only decides when the item shows as expired.
pub fn jwt_expiry(value: &str) -> Option<SystemTime> {
    let value = value.trim();
    if !is_jwt(value) {
        return None;
    }
    let payload = value.split('.').nth(1)?;
    let claims: serde_json::Value = serde_json::from_slice(&base64url_decode(payload)?).ok()?;
    // Some issuers write `exp` as a float; whole seconds are enough here.
    let exp = claims.get("exp")?;
    let seconds = exp.as_u64().or_else(|| {
        exp.as_f64()
            .filter(|s| s.is_finite() && *s >= 0.0)
            .map(seconds_from_float)
    })?;
    // A pasted token is outside data: an `exp` past what a vault can store
    // is ignored rather than clamped, since it is not a real expiry.
    (seconds <= LATEST_TIME_SECONDS).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn seconds_from_float(seconds: f64) -> u64 {
    // Non-negative and finite (checked by the caller); `as` saturates at
    // u64::MAX, which `checked_add` then rejects.
    seconds as u64
}

// ---- Detectors, in table order -------------------------------------------

/// Three base64url parts; the first decodes to a JSON object with `alg`.
fn is_jwt(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    let [header, payload, _signature] = parts.as_slice() else {
        return false;
    };
    if payload.is_empty() {
        return false;
    }
    let Some(header_bytes) = base64url_decode(header) else {
        return false;
    };
    serde_json::from_slice::<serde_json::Value>(&header_bytes)
        .is_ok_and(|json| json.get("alg").is_some())
}

/// `-----BEGIN ... KEY-----` ... `-----END ...`. Certificates are not keys.
fn is_pem_key(value: &str) -> bool {
    let first_line = value.lines().next().unwrap_or_default();
    first_line.starts_with("-----BEGIN ")
        && first_line.ends_with("KEY-----")
        && value.contains("-----END ")
}

/// A database/broker URI (`postgres://...`, `jdbc:...`), any URI with a
/// password in it (`smtp://user:pw@host`, `https://user:pw@host`), or
/// `Server=...;Password=...` style pairs.
fn is_connection_string(value: &str) -> bool {
    if has_whitespace(value) {
        // Key=value pairs may contain spaces ("Data Source"), URIs may not.
        let pairs: Vec<&str> = value.split(';').filter(|p| !p.trim().is_empty()).collect();
        return looks_like_pairs(&pairs, tables::CONNECTION_HOST_KEYS);
    }
    if value.to_ascii_lowercase().starts_with("jdbc:") {
        return true;
    }
    if let Some((scheme, rest)) = value.split_once("://") {
        return tables::CONNECTION_SCHEMES.contains(&scheme.to_ascii_lowercase().as_str())
            || has_password(rest);
    }
    let pairs: Vec<&str> = value.split(';').filter(|p| !p.is_empty()).collect();
    looks_like_pairs(&pairs, tables::CONNECTION_HOST_KEYS)
}

/// The part of a URI after `scheme://` starts with `user:password@`. Only the
/// authority counts: an `@` later in the path or query is not a login.
fn has_password(after_scheme: &str) -> bool {
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    authority.rsplit_once('@').is_some_and(|(userinfo, _host)| {
        userinfo
            .split_once(':')
            .is_some_and(|(_, password)| !password.is_empty())
    })
}

/// At least two `key=value` pairs, one of them naming a host.
fn looks_like_pairs(pairs: &[&str], host_keys: &[&str]) -> bool {
    pairs.len() >= 2
        && pairs.iter().all(|p| p.contains('='))
        && pairs.iter().any(|p| {
            let key = p.split('=').next().unwrap_or_default();
            host_keys.contains(&key.trim().to_ascii_lowercase().as_str())
        })
}

fn is_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !has_whitespace(rest))
}

/// IPv4 or IPv6, with or without a port (`[2001:db8::1]:8080`).
fn is_ip(value: &str) -> bool {
    value.parse::<IpAddr>().is_ok() || value.parse::<SocketAddr>().is_ok()
}

/// Simple address syntax: one `@`, no spaces, and a dot in the domain.
/// Deliberately loose: the goal is a type badge, not RFC 5322 validation.
/// `:` and `/` are refused so a `user:pw@host` login is never shown as an
/// address (with a scheme it is a connection string, checked first).
fn is_email(value: &str) -> bool {
    if has_whitespace(value) || value.contains([':', '/']) {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
}

/// 8-4-4-4-12 hex digits.
fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// A JSON object or array (not a bare `"string"` or `42`).
fn is_json(value: &str) -> bool {
    (value.starts_with('{') || value.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(value).is_ok()
}

/// Every non-empty, non-comment line is `NAME=value` (optionally `export NAME=value`).
fn is_env_lines(value: &str) -> bool {
    let mut lines = value
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .peekable();
    lines.peek().is_some() && lines.all(is_env_line)
}

fn is_env_line(line: &str) -> bool {
    let line = line.strip_prefix("export ").unwrap_or(line);
    let Some((name, _value)) = line.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Starts with a known binary, or has at least two words and a `-flag`.
fn is_command(value: &str) -> bool {
    let words: Vec<&str> = value.split_whitespace().collect();
    let Some(first) = words.first() else {
        return false;
    };
    if tables::COMMAND_BINARIES.contains(first) {
        return true;
    }
    words.len() >= 2 && words.iter().skip(1).any(|w| is_flag(w))
}

/// `-d`, `--force`, `--name=x`; not `-5`.
fn is_flag(word: &str) -> bool {
    let name = word.strip_prefix("--").or_else(|| word.strip_prefix('-'));
    name.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_alphabetic()))
}

/// A known token prefix, or a long, random-looking string that is not a host
/// name.
fn is_token(value: &str) -> bool {
    if has_whitespace(value) {
        return false;
    }
    if tables::TOKEN_PREFIXES
        .iter()
        .any(|p| value.starts_with(p) && value.len() >= p.len() + 8)
    {
        return true;
    }
    looks_random(value) && !is_host_name(value)
}

// ---- Helpers ---------------------------------------------------------------

/// Long, with mixed character classes and high entropy.
fn looks_random(s: &str) -> bool {
    s.chars().count() >= 20 && has_mixed_classes(s) && shannon_entropy(s) >= 3.5
}

/// A dotted host name with an optional port: `smtp.example.com:587`. A port or
/// a numbered server is enough to make one look random.
///
/// Stricter than DNS, because a token taken for a host name would be shown
/// unmasked: a name without a dot, a last label that is not all letters, a
/// label mixing upper and lower case, and a label with a long random part are
/// all refused.
fn is_host_name(value: &str) -> bool {
    let host = match value.split_once(':') {
        Some((host, port)) if is_port(port) => host,
        Some(_) => return false,
        None => value,
    };
    let Some((_, last)) = host.rsplit_once('.') else {
        return false;
    };
    last.len() >= 2
        && last.chars().all(|c| c.is_ascii_alphabetic())
        && host.split('.').all(is_host_label)
}

/// 1 to 65535. Digits are checked first because `parse` accepts `+587`.
fn is_port(port: &str) -> bool {
    port.chars().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|n| n > 0)
}

/// One part of a host name between dots. Randomness is checked per hyphenated
/// word, so generated names like `my-load-balancer-1234567890` still count.
fn is_host_label(label: &str) -> bool {
    let mixed_case = label.chars().any(|c| c.is_ascii_lowercase())
        && label.chars().any(|c| c.is_ascii_uppercase());
    (1..=63).contains(&label.len())
        && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !label.starts_with('-')
        && !label.ends_with('-')
        && !mixed_case
        && !label.split('-').any(looks_random)
}

fn has_whitespace(s: &str) -> bool {
    s.chars().any(char::is_whitespace)
}

/// At least two of: lowercase, uppercase, digit. Rules out long plain words.
fn has_mixed_classes(s: &str) -> bool {
    let lower = s.chars().any(|c| c.is_ascii_lowercase());
    let upper = s.chars().any(|c| c.is_ascii_uppercase());
    let digit = s.chars().any(|c| c.is_ascii_digit());
    [lower, upper, digit]
        .iter()
        .filter(|&&present| present)
        .count()
        >= 2
}

/// Shannon entropy in bits per character: how unpredictable the characters are.
/// English words score about 2.5-3.3; random tokens about 4-6.
fn shannon_entropy(s: &str) -> f64 {
    let mut counts: HashMap<char, u32> = HashMap::new();
    for c in s.chars() {
        *counts.entry(c).or_insert(0) += 1;
    }
    let len = f64::from(u32::try_from(s.chars().count()).unwrap_or(u32::MAX));
    counts
        .values()
        .map(|&n| {
            let p = f64::from(n) / len;
            -p * p.log2()
        })
        .sum()
}

/// Decodes base64url (`A-Z a-z 0-9 - _`, padding optional). `None` if any
/// other character appears.
fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let input = input.trim_end_matches('=');
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for byte in input.bytes() {
        let sextet = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        // Each character carries 6 bits; emit a byte whenever 8 are collected.
        buffer = (buffer << 6) | u32::from(sextet);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((buffer >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake JWT assembled at runtime so no complete token literal sits in
    /// the source for scanners to flag. Header: {"alg":"HS256","typ":"JWT"},
    /// payload: {"sub":"fake-user"}, signature: not real.
    fn fake_jwt() -> String {
        [
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            "eyJzdWIiOiJmYWtlLXVzZXIifQ",
            "fake-signature",
        ]
        .join(".")
    }

    #[test]
    fn detects_ip_addresses_with_and_without_port() {
        // 203.0.113.0/24 and 2001:db8::/32 are reserved for documentation.
        assert_eq!(detect("203.0.113.10"), ValueKind::Ip);
        assert_eq!(detect("203.0.113.10:5432"), ValueKind::Ip);
        assert_eq!(detect("[2001:db8::1]:8080"), ValueKind::Ip);
        assert_eq!(detect("127.0.0.1:5432"), ValueKind::Ip);
        assert_eq!(detect("2001:db8::1"), ValueKind::Ip);
    }

    #[test]
    fn detects_urls_emails_and_uuids() {
        assert_eq!(detect("https://example.com/login"), ValueKind::Url);
        assert_eq!(detect("dev@example.com"), ValueKind::Email);
        assert_eq!(
            detect("123e4567-e89b-12d3-a456-426614174000"),
            ValueKind::Uuid
        );
    }

    #[test]
    fn connection_string_wins_over_url() {
        assert_eq!(
            detect("postgres://app:fake-password@localhost:5432/app"),
            ValueKind::ConnectionString
        );
        assert_eq!(
            detect("Server=localhost;Database=app;User Id=app;Password=fake-password;"),
            ValueKind::ConnectionString
        );
        assert_eq!(
            detect("jdbc:postgresql://localhost:5432/app"),
            ValueKind::ConnectionString
        );
    }

    #[test]
    fn any_uri_with_a_password_is_a_connection_string() {
        for login in [
            "smtp://mailer:fake-password-123@mail.example.com:587",
            "https://deploy:fake-password-123@example.com/repo.git",
            "ftp://user:fake-pw@192.0.2.10/",
        ] {
            assert_eq!(detect(login), ValueKind::ConnectionString, "{login}");
            assert!(ValueKind::ConnectionString.is_secret_by_default());
        }
        // A user without a password, or an @ outside the host part, is not a login.
        assert_eq!(detect("https://user@example.com/"), ValueKind::Url);
        assert_eq!(detect("https://example.com/@team:docs"), ValueKind::Url);
    }

    #[test]
    fn logins_without_a_scheme_are_not_emails() {
        assert_ne!(
            detect("user:fake-password-123@example.com"),
            ValueKind::Email
        );
        assert_ne!(detect("example.com/dev@example.com"), ValueKind::Email);
    }

    #[test]
    fn detects_commands() {
        assert_eq!(detect("ssh deploy@203.0.113.10"), ValueKind::Command);
        assert_eq!(detect("docker compose up -d"), ValueKind::Command);
        assert_eq!(detect("mytool --verbose run"), ValueKind::Command);
    }

    /// A fake JWT with the given base64url payload.
    fn fake_jwt_with(payload: &str) -> String {
        [
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            payload,
            "fake-signature",
        ]
        .join(".")
    }

    #[test]
    fn jwt_expiry_reads_the_exp_claim() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_900_000_000);
        // {"sub":"fake-user","exp":1900000000}
        assert_eq!(
            jwt_expiry(&fake_jwt_with(
                "eyJzdWIiOiJmYWtlLXVzZXIiLCJleHAiOjE5MDAwMDAwMDB9"
            )),
            Some(at)
        );
        // {"exp":1900000000.5}
        assert_eq!(
            jwt_expiry(&fake_jwt_with("eyJleHAiOjE5MDAwMDAwMDAuNX0")),
            Some(at)
        );
    }

    #[test]
    fn jwt_expiry_is_none_without_a_usable_exp() {
        assert_eq!(jwt_expiry(&fake_jwt()), None); // no exp claim
        // {"exp":"soon"}
        assert_eq!(jwt_expiry(&fake_jwt_with("eyJleHAiOiJzb29uIn0")), None);
        assert_eq!(jwt_expiry("not a token"), None);
        assert_eq!(jwt_expiry(&fake_jwt_with("not-base64!")), None);
        // {"exp":99999999999999}: past year 9999, so not a real expiry
        assert_eq!(
            jwt_expiry(&fake_jwt_with("eyJleHAiOjk5OTk5OTk5OTk5OTk5fQ")),
            None
        );
    }

    #[test]
    fn detects_jwt_before_anything_else() {
        assert_eq!(detect(&fake_jwt()), ValueKind::Jwt);
    }

    #[test]
    fn detects_pem_keys_but_not_certificates() {
        let key = "-----BEGIN PRIVATE KEY-----\nFAKE\n-----END PRIVATE KEY-----";
        assert_eq!(detect(key), ValueKind::PemKey);

        let cert = "-----BEGIN CERTIFICATE-----\nFAKE\n-----END CERTIFICATE-----";
        assert_ne!(detect(cert), ValueKind::PemKey);
    }

    #[test]
    fn detects_json_and_env_lines() {
        assert_eq!(
            detect(r#"{"client_id": "fake-id", "client_secret": "fake-secret"}"#),
            ValueKind::Json
        );
        assert_eq!(detect("[1, 2, 3]"), ValueKind::Json);
        assert_eq!(
            detect("# local\nCLIENT_ID=fake-id\nexport CLIENT_SECRET=fake-secret\n"),
            ValueKind::EnvLines
        );
    }

    #[test]
    fn detects_secrets_by_prefix_and_entropy() {
        // Underscores keep these from matching real token formats.
        assert_eq!(detect("ghp_fake_token_for_tests"), ValueKind::Token);
        assert_eq!(detect("sk_test_fake_value_for_tests"), ValueKind::Token);
        // Random characters typed for this test; not a credential.
        assert_eq!(detect("q8Zr2LmX9vTn4KpW7sYb3HcJ6dFg"), ValueKind::Token);
    }

    #[test]
    fn host_names_are_not_tokens() {
        for host in [
            "smtp.example.com:587",
            "db01.staging.internal.example.com",
            "DB01.corp.example.com:1433",
            "ec2-203-0-113-25.compute-1.example.com:22",
            "my-load-balancer-1234567890.us-east-1.elb.example.com:443",
        ] {
            // Guards the test itself: without the host rule these are tokens.
            assert!(looks_random(host), "{host}");
            assert_eq!(detect(host), ValueKind::Text, "{host}");
        }
    }

    #[test]
    fn tokens_that_resemble_host_names_stay_tokens() {
        // Random characters typed for this test; not credentials.
        for token in [
            "q8zr2lmx9vtn4kpw7syb3hcj6dfg.example.com", // long random label
            "q8Zr2LmX9v.Tn4KpW.sYbHcJdFg",              // mixed case
            "q8zr2lmx9v.tn4kpw.7syb3hcj6",              // last label has digits
            "q8zr2lmx9vtn4kpw7syb:587",                 // no dot
            "smtp.example.com:fake-password-123",       // not a port
            "smtp.internal.example.com:99999",          // port out of range
            "smtp.internal.example.com:+587",
            "sk_test_fake.example.com:587", // known prefix wins
        ] {
            assert_eq!(detect(token), ValueKind::Token, "{token}");
        }
    }

    #[test]
    fn near_misses_are_not_misdetected() {
        assert_eq!(detect("example.com"), ValueKind::Text); // URL without scheme
        assert_eq!(detect("not-an-email@"), ValueKind::Text);
        assert_eq!(detect("dev@localhost"), ValueKind::Text); // no dot in domain
        // Too short for a UUID. (Random-looking hex, so it may well be a secret.)
        assert_ne!(detect("123e4567-e89b-12d3-a456"), ValueKind::Uuid);
        assert_eq!(detect("{not json"), ValueKind::Text);
        assert_eq!(detect("internationalization"), ValueKind::Text); // long but a word
        assert_eq!(detect("ghp_"), ValueKind::Text); // prefix alone
        assert_eq!(detect("a.b.c"), ValueKind::Text); // three parts, not a JWT
        assert_eq!(detect("price -5 today"), ValueKind::Text); // -5 is not a flag
    }

    #[test]
    fn falls_back_to_text() {
        assert_eq!(detect("hello world"), ValueKind::Text);
        assert_eq!(detect("order 1234"), ValueKind::Text);
        assert_eq!(detect("   "), ValueKind::Text);
    }

    #[test]
    fn ignores_surrounding_whitespace() {
        assert_eq!(detect("  203.0.113.10\n"), ValueKind::Ip);
    }

    #[test]
    fn filter_names_and_secret_defaults_follow_the_spec() {
        assert_eq!(ValueKind::PemKey.filter_name(), "key");
        assert_eq!(ValueKind::Command.filter_name(), "cmd");
        assert!(ValueKind::Jwt.is_secret_by_default());
        assert!(ValueKind::ConnectionString.is_secret_by_default());
        assert!(!ValueKind::Url.is_secret_by_default());
        assert!(!ValueKind::Json.is_secret_by_default());
    }

    #[test]
    fn from_filter_name_finds_the_kind() {
        assert_eq!(ValueKind::from_filter_name("ip"), Some(ValueKind::Ip));
        // The filter name differs from the variant name here.
        assert_eq!(ValueKind::from_filter_name("key"), Some(ValueKind::PemKey));
        assert_eq!(
            ValueKind::from_filter_name("conn"),
            Some(ValueKind::ConnectionString)
        );
    }

    #[test]
    fn from_filter_name_ignores_case_and_rejects_unknown_names() {
        assert_eq!(ValueKind::from_filter_name("IP"), Some(ValueKind::Ip));
        assert_eq!(ValueKind::from_filter_name("Cmd"), Some(ValueKind::Command));
        assert_eq!(ValueKind::from_filter_name("nope"), None);
        assert_eq!(ValueKind::from_filter_name(""), None);
    }

    #[test]
    fn stored_names_stay_stable_when_filter_names_change() {
        assert_eq!(ValueKind::EnvLines.filter_name(), "dotenv");
        assert_eq!(ValueKind::EnvLines.stored_name(), "env");
        assert_eq!(ValueKind::Token.filter_name(), "token");
        assert_eq!(ValueKind::Token.stored_name(), "secret");
        assert_eq!(
            ValueKind::from_stored_name("env"),
            Some(ValueKind::EnvLines)
        );
        for kind in ValueKind::ALL {
            assert_eq!(ValueKind::from_stored_name(kind.stored_name()), Some(kind));
        }
    }

    #[test]
    fn every_kind_round_trips_through_its_filter_name() {
        for kind in ValueKind::ALL {
            assert_eq!(ValueKind::from_filter_name(kind.filter_name()), Some(kind));
        }
    }
}
