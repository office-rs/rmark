//! The Windows "HTML Format" clipboard read port (appendix G-5): a
//! paste-time read of the CFHTML flavor, stripped via
//! [`crate::cfhtml::strip_cfhtml`]. Adapters call this when forwarding a
//! paste, on the calling thread — no caching, no background reads. The
//! windows-only target gate keeps clipboard-win out of every other target
//! graph (wasm included); non-Windows pastes carry plain text only.

/// Windows: open the clipboard with up to 10 attempts (foreign apps may
/// hold it briefly; exhaustion returns `None`, never a panic), require the
/// registered "HTML Format" flavor, read the raw CFHTML bytes and strip the
/// envelope. `None` when the flavor is absent, the read fails, or the
/// payload carries no HTML (per `strip_cfhtml`).
#[cfg(target_os = "windows")]
pub fn read_html_format() -> Option<String> {
    use clipboard_win::{raw, Clipboard};

    /// The conventional Windows clipboard format name carrying CFHTML.
    const HTML_FORMAT: &str = "HTML Format";
    /// Open-retry count for `Clipboard::new_attempts` — clipboard contention
    /// must degrade to `None`, not fail or hang.
    const OPEN_ATTEMPTS: usize = 10;

    let Ok(_clip) = Clipboard::new_attempts(OPEN_ATTEMPTS) else {
        return None;
    };
    let cf_html = clipboard_win::register_format(HTML_FORMAT)?;
    if !raw::is_format_avail(cf_html.get()) {
        return None;
    }
    let mut bytes = Vec::new();
    if raw::get_vec(cf_html.get(), &mut bytes).is_err() {
        return None;
    }
    crate::cfhtml::strip_cfhtml(&bytes)
}

/// Non-Windows: no native HTML flavor read (plain-text paste only, G-5).
#[cfg(not(target_os = "windows"))]
pub fn read_html_format() -> Option<String> {
    None
}
