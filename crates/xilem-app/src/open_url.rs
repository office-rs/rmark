//! Hand an external URL to the OS (spec §5.6: the library never opens
//! URLs; hosts do).

/// Whether a link destination is safe to hand to the platform opener:
/// only http/https (scheme compared case-insensitively, as browsers do).
/// Anything else — `file:`, `javascript:`, or a bare string with cmd
/// metacharacters — is refused: markdown documents are untrusted input,
/// and `cmd /C start` would otherwise split destinations on `&`/quotes
/// into arbitrary commands.
pub(crate) fn is_browser_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub(crate) fn open_url(url: &str) {
    if !is_browser_url(url) {
        eprintln!("[rmark] refused to open non-http(s) link: {url}");
        return;
    }
    #[cfg(target_os = "windows")]
    {
        // `explorer.exe <url>` (not `cmd /C start`): a single argv entry
        // handed to the shell's default browser handler — no command
        // interpreter in between, so `&`/quotes inside the destination
        // stay inert.
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
#[path = "open_url_tests.rs"]
mod open_url_tests;
