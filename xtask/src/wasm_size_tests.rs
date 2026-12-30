//! Tests for the wasm-size ratchet (`cargo xtask wasm-size`).

use super::*;
use std::path::Path;

#[test]
fn parses_and_roundtrips_baseline() {
    let b = parse_baseline("full 100\nview 90\n").expect("plain two-line baseline parses");
    assert_eq!(b, Baseline { full: 100, view: 90 });
    assert_eq!(render_baseline(&b), "full 100\nview 90\n");

    // `#` comments and blank lines are ignored wherever they appear.
    let c = parse_baseline("# header\n\nfull 5\n# mid comment\nview 4\n")
        .expect("baseline with comments parses");
    assert_eq!(c, Baseline { full: 5, view: 4 });

    // Missing or malformed lines are a parse failure, not a default.
    assert!(parse_baseline("full 5\n").is_none(), "missing view line");
    assert!(parse_baseline("view 4\n").is_none(), "missing full line");
    assert!(parse_baseline("full x\nview 1\n").is_none(), "non-numeric size");
}

#[test]
fn over_limit_is_ratchet_and_over_budget_is_budget() {
    // full over its recorded limit: exactly one RATCHET (view is fine).
    let sizes = Baseline { full: 101, view: 90 };
    let limit = Baseline { full: 100, view: 90 };
    let report = check(&sizes, &limit);
    assert_eq!(report.violations.len(), 1, "exactly one violation");
    assert!(
        matches!(
            report.violations[0],
            Violation::Ratchet { name: "full", size: 101, limit: 100 }
        ),
        "expected full RATCHET, got {:?}",
        report.violations
    );

    // Over the rword budget even under a permissive limit: BUDGET, no RATCHET.
    let sizes = Baseline { full: RWORD_WASM_BUDGET + 1, view: RWORD_WASM_BUDGET };
    let limit = Baseline { full: u64::MAX, view: u64::MAX };
    let report = check(&sizes, &limit);
    assert!(
        report.violations.iter().all(|v| matches!(v, Violation::Budget { .. })),
        "only the budget check may fire, got {:?}",
        report.violations
    );
    assert_eq!(report.violations.len(), 1, "exactly one BUDGET violation");

    // The /view build must never exceed the full build.
    let sizes = Baseline { full: 100, view: 101 };
    let limit = Baseline { full: 100, view: 200 };
    let report = check(&sizes, &limit);
    assert_eq!(report.violations.len(), 1, "view > full is one violation");
    assert!(matches!(report.violations[0], Violation::Ratchet { .. }));
}

#[test]
fn missing_wasm_fails_the_check() {
    let dir = std::env::temp_dir().join("rmark-wasm-size-missing-test");
    let code = run(
        &dir.join("no-such-full.wasm"),
        &dir.join("no-such-view.wasm"),
        &dir.join("no-such-baseline.txt"),
        false,
    );
    assert_ne!(code, 0, "missing wasm artifacts must fail the check");
}

#[test]
fn usage_error_is_nonzero() {
    let args = vec!["--bogus".to_string()];
    assert_ne!(command(&args), 0);
}
