//! PDF export (Phase 3, Plan G): the krilla scene→PDF encoder lands here in
//! later tasks. Task 1 is the spike — the dependency wiring (krilla behind
//! the `pdf-export` feature, default on) plus a byte-determinism probe
//! ([`spike_tests`], `#[ignore]`, run manually). If the feature is off, this
//! module does not exist and rmark-export stays krilla-free.

/// The krilla minor pin this crate is compiled against (spike affordance;
/// later Plan G tasks replace this with the real export surface).
pub fn krilla_version() -> &'static str {
    "0.8"
}

#[cfg(test)]
#[path = "spike_tests.rs"]
mod spike_tests;
