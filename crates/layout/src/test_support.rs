// One mount of the shared golden support — `tests/golden.rs` and sibling
// crates' integration tests mount the same file (the definitions stay
// there, exactly once).
#[cfg(test)]
#[path = "../tests/golden/support/mod.rs"]
mod support;

#[cfg(test)]
pub(crate) use support::{golden_engine, golden_fonts};
