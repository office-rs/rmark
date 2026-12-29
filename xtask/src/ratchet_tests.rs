//! Tests of `ratchet.rs`, kept beside it: `*_tests.rs` is outside the
//! ratchet's own scan, as the layout crate's out-of-line tests are.

use super::*;

fn entry(path: &str, lines: usize, inline_test_lines: usize) -> FileEntry {
    FileEntry {
        path: PathBuf::from(path),
        lines,
        inline_test_lines,
    }
}

fn baseline(
    lines: &[(&str, usize)],
    inline_tests: &[(&str, usize)],
) -> Baseline {
    Baseline {
        lines: lines
            .iter()
            .map(|(path, n)| (path.to_string(), *n))
            .collect(),
        inline_tests: inline_tests
            .iter()
            .map(|(path, n)| (path.to_string(), *n))
            .collect(),
        ..Default::default()
    }
}

fn allowance(path: &str, reason: &str) -> (String, String) {
    (path.to_string(), reason.to_string())
}

#[test]
fn new_file_over_800_is_reported() {
    let empty = Baseline::default();
    assert!(
        check_sizes(&[entry("crates/a/src/new.rs", 800, 0)], &empty).is_empty(),
        "exactly 800 is the limit"
    );
    let messages = check_sizes(&[entry("crates/a/src/new.rs", 801, 0)], &empty);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("crates/a/src/new.rs") && messages[0].contains("801"));
}

#[test]
fn baseline_file_may_only_shrink() {
    let base = baseline(&[("crates/layout/src/block.rs", 4335)], &[]);
    let block = |lines| entry("crates/layout/src/block.rs", lines, 0);
    assert!(check_sizes(&[block(4335)], &base).is_empty(), "at the baseline");
    assert!(check_sizes(&[block(4334)], &base).is_empty(), "one line less");
    let messages = check_sizes(&[block(4336)], &base);
    assert_eq!(messages.len(), 1, "one line more is a ratchet violation");
    assert!(messages[0].contains("4335") && messages[0].contains("4336"));
}

#[test]
fn inline_test_module_over_300_is_reported() {
    let base = baseline(&[], &[("crates/a/src/lib.rs", 320)]);
    assert!(check_sizes(&[entry("crates/a/src/lib.rs", 600, 320)], &base).is_empty());
    assert_eq!(
        check_sizes(&[entry("crates/a/src/lib.rs", 600, 321)], &base).len(),
        1
    );
    // No baseline entry: an in-file test module over 300 is new stock.
    let empty = Baseline::default();
    assert!(check_sizes(&[entry("crates/a/src/other.rs", 600, 300)], &empty).is_empty());
    let messages = check_sizes(&[entry("crates/a/src/other.rs", 600, 301)], &empty);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("301"));
}

#[test]
fn merge_refuses_growth_without_allow() {
    let current = baseline(&[("crates/a/big.rs", 4335)], &[]);
    let observed = baseline(&[("crates/a/big.rs", 4336), ("crates/a/small.rs", 120)], &[]);
    let (merged, refusals) = merge_baseline(&current, &observed, &[]);
    assert_eq!(refusals.len(), 1, "only the growing file is refused");
    assert!(refusals[0].contains("crates/a/big.rs"));
    assert!(merged.notes.is_empty(), "no allowance, no note");
    // A file with no baseline entry that crosses 800 is growth too.
    let observed = baseline(&[("crates/a/big.rs", 4335), ("crates/a/mid.rs", 801)], &[]);
    let (_, refusals) = merge_baseline(&current, &observed, &[]);
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].contains("crates/a/mid.rs"));
}

#[test]
fn merge_accepts_growth_with_allow_and_writes_note() {
    let current = baseline(&[("crates/a/big.rs", 4335)], &[("crates/a/big.rs", 400)]);
    let observed = baseline(&[("crates/a/big.rs", 4336)], &[("crates/a/big.rs", 410)]);
    let (merged, refusals) = merge_baseline(
        &current,
        &observed,
        &[
            allowance("crates/a/big.rs", "phase 1 moves the rows module here"),
            allowance("rmark-doc", "stock recorded by hand"),
        ],
    );
    assert!(refusals.is_empty());
    assert_eq!(merged.lines["crates/a/big.rs"], 4336);
    assert_eq!(merged.inline_tests["crates/a/big.rs"], 410);
    // One note per path, naming every count that moved and the reason.
    assert_eq!(merged.notes.len(), 1);
    let note = &merged.notes[0];
    assert!(note.contains("crates/a/big.rs") && note.contains("phase 1 moves the rows module here"));
    assert!(note.contains("lines 4335 -> 4336") && note.contains("in-file test lines 400 -> 410"));
}

#[test]
fn merge_keeps_decreases_and_drops_what_left_the_table() {
    let current = baseline(
        &[
            ("crates/a/big.rs", 4335),
            ("crates/a/gone.rs", 2000),
            ("crates/a/mid.rs", 900),
        ],
        &[],
    );
    let observed = baseline(&[("crates/a/big.rs", 4300), ("crates/a/mid.rs", 700)], &[]);
    let (merged, refusals) = merge_baseline(&current, &observed, &[]);
    assert!(refusals.is_empty());
    assert_eq!(
        merged.lines.into_iter().collect::<Vec<_>>(),
        [("crates/a/big.rs".to_string(), 4300)],
        "a vanished file leaves, a file back under 800 is free again, a decrease is kept"
    );
}

fn clippy_counts_of(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs
        .iter()
        .map(|(krate, hits)| (krate.to_string(), *hits))
        .collect()
}

#[test]
fn merge_adopts_clippy_counts_once_then_ratchets_them() {
    // An empty clippy section — a baseline seeded with --skip-clippy —
    // takes every count, as a first record.
    let first = Baseline {
        clippy: clippy_counts_of(&[("rmark-doc", 40), ("rmark-parser", 5), ("rmark-renderer", 0)]),
        ..Default::default()
    };
    let (merged, refusals) = merge_baseline(&Baseline::default(), &first, &[]);
    assert!(refusals.is_empty());
    assert_eq!(merged.clippy, first.clippy);
    assert_eq!(merged.clippy["rmark-renderer"], 0, "a clean crate is recorded as zero");
    // Once the section has entries, a crate with none is growth like any
    // other: adopted silently, it would be one free hit per new crate.
    let current = Baseline {
        clippy: clippy_counts_of(&[("rmark-doc", 40)]),
        ..Default::default()
    };
    let mut observed = first.clone();
    observed.clippy.insert("rmark-doc".to_string(), 41);
    let (_, refusals) = merge_baseline(&current, &observed, &[]);
    assert_eq!(refusals.len(), 2, "the growing crate and the unrecorded one are both refused");
    assert!(refusals.iter().any(|refusal| refusal.contains("rmark-doc")));
    assert!(refusals.iter().any(|refusal| refusal.contains("rmark-parser")));
    // … and it is argued the same way.
    let (merged, refusals) = merge_baseline(
        &current,
        &observed,
        &[
            allowance("rmark-doc", "checked"),
            allowance("rmark-parser", "a new crate joins the lint set"),
        ],
    );
    assert!(refusals.is_empty());
    assert!(merged.clippy["rmark-doc"] == 41 && merged.clippy["rmark-parser"] == 5);
    assert_eq!(merged.clippy["rmark-renderer"], 0);
}

#[test]
fn merge_skipping_clippy_keeps_the_recorded_counts() {
    // `--update --skip-clippy` observes sizes only. Emptying the clippy
    // section would make the next `--update` re-record the stock as first
    // records — growth accepted with no refusal and no note.
    let current = Baseline {
        clippy: clippy_counts_of(&[
            ("rmark-doc", 1),
            ("rmark-parser", 7),
            ("rmark-layout", 11),
            ("rmark-renderer", 0),
        ]),
        ..Default::default()
    };
    let sizes_only = baseline(&[("crates/a/src/lib.rs", 100)], &[]);
    let (merged, refusals) = merge_baseline(&current, &sizes_only, &[]);
    assert!(refusals.is_empty());
    assert_eq!(merged.clippy, current.clippy, "an update that skipped clippy leaves the lint ratchet as it was");
}

#[test]
fn check_reports_clippy_growth_but_not_a_clean_first_sight() {
    let mut baseline = baseline(&[], &[]);
    baseline.clippy.insert("rmark-doc".to_string(), 40);
    let counts = |doc: usize, parser: usize| {
        let mut observed = BTreeMap::new();
        observed.insert("rmark-doc".to_string(), doc);
        observed.insert("rmark-parser".to_string(), parser);
        observed
    };
    assert!(
        check_clippy(&counts(40, 0), &baseline.clippy).is_empty(),
        "at the baseline, and a crate with no hits"
    );
    let messages = check_clippy(&counts(41, 0), &baseline.clippy);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("rmark-doc") && messages[0].contains("41"));
    assert_eq!(
        check_clippy(&counts(40, 3), &baseline.clippy).len(),
        1,
        "hits in a crate with no entry"
    );
}

#[test]
fn clippy_stream_counts_only_the_linted_crate() {
    use serde_json::json;

    // Cargo replays the cached warnings of the path dependencies it did not
    // rebuild, so doc's hit shows up in parser's stream — and is doc's.
    let line = |package: &str, code: &str| {
        json!({"reason": "compiler-message", "package_id": package, "message": {"code": {"code": code}}})
            .to_string()
    };
    let parser = "path+file:///w/crates/parser#rmark-parser@0.1.0";
    let doc = "path+file:///w/crates/doc#rmark-doc@0.1.0";
    let stream = [
        line(parser, "clippy::unwrap_used"),
        line(doc, "clippy::unwrap_used"),
        line(parser, "clippy::clone_on_copy"),
        // An older toolchain's spelling of both the code and the package id.
        json!({
            "reason": "compiler-message",
            "package_id": "rmark-parser 0.1.0 (path+file:///w/crates/parser)",
            "message": {"code": {"code": "clippy/expect_used"}},
        })
        .to_string(),
        json!({"reason": "build-finished", "package_id": parser}).to_string(),
        "not json".to_string(),
    ]
    .join("\n");
    assert_eq!(count_lints(&stream, "rmark-parser"), 2, "two own hits, one replayed, one other lint");
}

#[test]
fn check_refuses_a_clippy_run_that_reported_nothing() {
    // Every recorded crate at zero at once is what a toolchain that stopped
    // emitting these codes looks like, not a clean-up. A real clean-up goes
    // through `--update`, which records the zeros.
    let baseline = clippy_counts_of(&[("rmark-doc", 1), ("rmark-parser", 7)]);
    let messages = check_clippy(&clippy_counts_of(&[("rmark-doc", 0), ("rmark-parser", 0)]), &baseline);
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("no deny-set hits"), "{}", messages[0]);
    assert!(
        check_clippy(&clippy_counts_of(&[("rmark-doc", 0), ("rmark-parser", 7)]), &baseline).is_empty(),
        "one crate cleaned up is a decrease"
    );
    let zeros = clippy_counts_of(&[("rmark-doc", 0), ("rmark-parser", 0)]);
    assert!(
        check_clippy(&zeros, &zeros).is_empty(),
        "a baseline that records zeros agrees with a zero run"
    );
}

#[test]
fn parse_then_render_roundtrips() {
    let text = "# a leading comment\n\n# lines\ncrates/a.rs 10\n\n# inline-tests\ncrates/b.rs 5\n\n# clippy\nrmark-doc 3\n\n# notes\nfree text\n";
    let parsed = parse_baseline(text);
    assert_eq!(parsed.lines["crates/a.rs"], 10);
    assert_eq!(parsed.inline_tests["crates/b.rs"], 5);
    assert_eq!(parsed.clippy["rmark-doc"], 3);
    assert_eq!(parsed.notes, ["free text"]);
    let rendered = render_baseline(&parsed);
    assert_eq!(parse_baseline(&rendered), parsed, "render is lossless");
}

/// A scratch workspace on disk: `scan` is the only function that reads
/// the tree, so it is the only one tested against one.
fn scratch(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("xtask-ratchet-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn put(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn scan_refuses_to_pass_on_nothing() {
    // A scan that finds nothing is a wrong root, not a clean tree.
    let root = scratch("empty");
    put(&root, "xtask/src/main.rs", "fn main() {}\n");
    std::fs::create_dir_all(root.join("crates")).unwrap();
    let Err(message) = scan(&root) else {
        panic!("an empty crates tree must not scan clean");
    };
    assert!(message.contains("no .rs files"), "{message}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scan_refuses_what_it_cannot_read() {
    // A file skipped silently is a file outside the ratchet.
    let root = scratch("unreadable");
    put(&root, "crates/a/src/lib.rs", "fn a() {}\n");
    let odd = root.join("crates/a/src/odd.rs");
    std::fs::write(&odd, [0xff, b'a', b'\n']).unwrap();
    let Err(message) = scan(&root) else {
        panic!("a file that cannot be read must not be skipped");
    };
    assert!(message.contains("odd.rs"), "{message}");
    // A `crates` that cannot be listed is reported, not treated as empty.
    let root = scratch("unlistable");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("crates"), "not a directory\n").unwrap();
    let Err(message) = scan(&root) else {
        panic!("an unlistable crates tree must not scan clean");
    };
    assert!(message.contains("crates"), "{message}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scan_measures_lines_and_inline_tests_and_skips_test_files() {
    let root = scratch("scan");
    put(
        &root,
        "crates/a/src/lib.rs",
        "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n",
    );
    // An out-of-line test module declaration marks nothing.
    put(&root, "crates/a/src/decl.rs", "fn b() {}\n#[cfg(test)]\nmod more_tests;\n");
    put(&root, "crates/a/src/plain.rs", "x\n");
    put(&root, "crates/a/tests/integration.rs", "fn c() {}\n");
    put(&root, "crates/a/src/thing_tests.rs", "fn d() {}\n");
    put(&root, "crates/a/target/build/x.rs", "fn e() {}\n");
    // Host production code is ratcheted too: rmark's SKIPPED_DIRS has no
    // host entries (rword skipped web-app; rmark does not).
    put(&root, "crates/web-app/src/main.rs", "fn f() {}\n");
    put(&root, "xtask/src/main.rs", "fn g() {}\n");

    let files = scan(&root).unwrap();
    let got: Vec<(String, usize, usize)> = files
        .iter()
        .map(|f| (path_key(&f.path), f.lines, f.inline_test_lines))
        .collect();
    assert_eq!(
        got,
        [
            ("crates/a/src/decl.rs".to_string(), 3, 0),
            ("crates/a/src/lib.rs".to_string(), 7, 5),
            ("crates/a/src/plain.rs".to_string(), 1, 0),
            ("crates/web-app/src/main.rs".to_string(), 1, 0),
        ]
    );
    let _ = std::fs::remove_dir_all(&root);
}
