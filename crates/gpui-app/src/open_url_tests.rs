//! Unit tests for the link-opener safety gate (review Critical: a
//! markdown document is untrusted input — only http/https destinations
//! may reach the platform opener, and the opener must not run a command
//! interpreter on them).

use super::is_browser_url;

#[test]
fn http_and_https_pass_case_insensitively() {
    assert!(is_browser_url("http://example.com"));
    assert!(is_browser_url("https://example.com/a?b=1&c=2"));
    assert!(is_browser_url("HTTPS://EXAMPLE.COM"));
    assert!(is_browser_url("Http://Example.COM/path"));
}

#[test]
fn non_http_schemes_are_refused() {
    assert!(!is_browser_url("file:///C:/Windows/System32/calc.exe"));
    assert!(!is_browser_url("javascript:alert(1)"));
    assert!(!is_browser_url("ftp://example.com"));
    assert!(!is_browser_url("mailto:a@b.c"));
}

#[test]
fn shell_metacharacter_lookalikes_are_refused() {
    // A cmd command separator smuggled into a destination must never
    // reach the opener unvalidated.
    assert!(!is_browser_url("&calc"));
    assert!(!is_browser_url("httpa&calc"));
    assert!(!is_browser_url(""));
}
