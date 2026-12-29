//! `cargo xtask ratchet` — the size and lint ratchets of rmark (spec
//! 2026-12-29 §7) against the committed `xtask/ratchet-baseline.txt`.
//!
//! Three counts may only shrink, each per baseline entry:
//!
//! - a source file over [`MAX_NEW_FILE_LINES`] lines (`# lines`);
//! - a file's in-file `#[cfg(test)] mod … { … }` block over
//!   [`MAX_INLINE_TEST_LINES`] lines (`# inline-tests`);
//! - the hits of the deny-set clippy lints in the ratcheted crates
//!   (`# clippy`).
//!
//! A file with no baseline entry is new and must stay under the limits.
//! `--update` keeps decreases and refuses any increase unless it is argued
//! with `--allow-grow <path=reason>`, which records the reason under
//! `# notes`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub const MAX_NEW_FILE_LINES: usize = 800;
pub const MAX_INLINE_TEST_LINES: usize = 300;
pub const CLIPPY_LINTS: &[&str] = &[
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
    "clippy::unimplemented",
    "clippy::todo",
    "clippy::unreachable",
];
pub const CLIPPY_CRATES: &[&str] = &[
    "rmark-doc",
    "rmark-parser",
    "rmark-theme",
    "rmark-highlight",
    "rmark-layout",
    "rmark-renderer",
    "rmark-component",
    "rmark-export",
];

/// Directories that hold no production Rust: build output, integration
/// tests, and the JS hosts.
const SKIPPED_DIRS: &[&str] = &["target", "tests", "node_modules"];

const BASELINE_FILE: &str = "xtask/ratchet-baseline.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub lines: usize,
    pub inline_test_lines: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Baseline {
    pub lines: BTreeMap<String, usize>,
    pub inline_tests: BTreeMap<String, usize>,
    pub clippy: BTreeMap<String, usize>,
    pub notes: Vec<String>,
}

/// The baseline's spelling of a path: repo-relative, forward slashes.
pub fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Every production `.rs` file under `<root>/crates`, sorted by path. Paths
/// are relative to `root`, so they spell the same on every machine. A file
/// or directory that cannot be read is an error, and so is a scan that
/// found nothing: either would pass the ratchets by measuring less.
pub fn scan(root: &Path) -> Result<Vec<FileEntry>, String> {
    let crates = root.join("crates");
    let mut files = Vec::new();
    walk(&crates, &mut files)?;
    for file in &mut files {
        if let Ok(relative) = file.path.strip_prefix(root) {
            file.path = relative.to_path_buf();
        }
    }
    files.sort_by_key(|file| path_key(&file.path));
    if files.is_empty() {
        return Err(format!(
            "no .rs files under {} — an empty scan would pass every ratchet",
            crates.display()
        ));
    }
    Ok(files)
}

fn walk(dir: &Path, files: &mut Vec<FileEntry>) -> Result<(), String> {
    let unlistable = |e: std::io::Error| format!("{}: {e}", dir.display());
    let entries = std::fs::read_dir(dir).map_err(unlistable)?;
    let mut entries: Vec<_> = entries.collect::<Result<_, _>>().map_err(unlistable)?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // `file_type` does not follow links: a link to a directory elsewhere
        // is not walked.
        let is_dir = entry
            .file_type()
            .map(|kind| kind.is_dir())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if is_dir {
            if SKIPPED_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            walk(&path, files)?;
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            files.push(measure(path, &text));
        }
    }
    Ok(())
}

fn measure(path: PathBuf, text: &str) -> FileEntry {
    FileEntry {
        path,
        lines: text.lines().count(),
        inline_test_lines: inline_test_lines(text),
    }
}

/// Lines from the first column-0 `#[cfg(test)]` that opens a `mod … {` block
/// to the end of the file; 0 when the file keeps its tests elsewhere.
fn inline_test_lines(text: &str) -> usize {
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if line.starts_with("#[cfg(test)]") && line.trim_end() == "#[cfg(test)]" {
            let opens = lines
                .iter()
                .skip(index + 1)
                .find(|line| !line.trim().is_empty())
                .is_some_and(|line| {
                    line.starts_with("mod ") && line.trim_end().ends_with('{')
                });
            if opens {
                return lines.len() - index;
            }
        }
    }
    0
}

/// What the tree holds right now: every scanned file's two counts.
fn observe(files: &[FileEntry]) -> Baseline {
    let mut observed = Baseline::default();
    for file in files {
        let key = path_key(&file.path);
        observed.lines.insert(key.clone(), file.lines);
        if file.inline_test_lines > 0 {
            observed.inline_tests.insert(key, file.inline_test_lines);
        }
    }
    observed
}

pub fn parse_baseline(text: &str) -> Baseline {
    let mut baseline = Baseline::default();
    let mut section = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            section = match trimmed {
                "# lines" => Some(0),
                "# inline-tests" => Some(1),
                "# clippy" => Some(2),
                "# notes" => Some(3),
                _ => section,
            };
            continue;
        }
        match section {
            Some(0) | Some(1) | Some(2) => {
                let (key, count) = trimmed
                    .split_once(char::is_whitespace)
                    .unwrap_or_else(|| panic!("malformed baseline entry: {trimmed:?}"));
                let count: usize = count
                    .trim()
                    .parse()
                    .unwrap_or_else(|e| panic!("malformed baseline count in {trimmed:?}: {e}"));
                match section {
                    Some(0) => {
                        baseline.lines.insert(key.to_string(), count);
                    }
                    Some(1) => {
                        baseline.inline_tests.insert(key.to_string(), count);
                    }
                    _ => {
                        baseline.clippy.insert(key.to_string(), count);
                    }
                }
            }
            Some(_) => baseline.notes.push(trimmed.to_string()),
            None => {}
        }
    }
    baseline
}

pub fn render_baseline(baseline: &Baseline) -> String {
    let mut out = String::from(
        "# rmark xtask ratchet baseline — these counts only shrink.\n\
         # `cargo xtask ratchet --update` after a change that shrinks or re-homes a file;\n\
         # growth needs `--allow-grow <path=reason>`, recorded under `# notes`.\n",
    );
    let section = |out: &mut String, title: &str, entries: &BTreeMap<String, usize>| {
        out.push_str(&format!("\n# {title}\n"));
        for (key, count) in entries {
            out.push_str(&format!("{key} {count}\n"));
        }
    };
    section(&mut out, "lines", &baseline.lines);
    section(&mut out, "inline-tests", &baseline.inline_tests);
    section(&mut out, "clippy", &baseline.clippy);
    out.push_str("\n# notes\n");
    for note in &baseline.notes {
        out.push_str(&format!("{note}\n"));
    }
    out
}

/// Size findings against the baseline: every scanned file over a limit that
/// either has no baseline entry or exceeds it. Empty means clean.
pub fn check_sizes(files: &[FileEntry], baseline: &Baseline) -> Vec<String> {
    let mut messages = Vec::new();
    for file in files {
        let key = path_key(&file.path);
        for (label, count, limit, table) in [
            ("lines", file.lines, MAX_NEW_FILE_LINES, &baseline.lines),
            (
                "in-file test lines",
                file.inline_test_lines,
                MAX_INLINE_TEST_LINES,
                &baseline.inline_tests,
            ),
        ] {
            if count <= limit {
                continue;
            }
            match table.get(&key) {
                Some(allowed) if count <= *allowed => {}
                Some(allowed) => messages.push(format!(
                    "{key}: {count} {label}, baseline {allowed} — may only shrink (argue growth with --allow-grow {key}=reason)"
                )),
                None => messages.push(format!(
                    "{key}: {count} {label}, over the {limit} limit for a file with no baseline entry"
                )),
            }
        }
    }
    messages
}

/// The ratchet over the three tables of a baseline: what was refused, and
/// what grew with an allowance (per path: every count that moved, and the
/// reason that argued it).
struct Ratchet<'a> {
    allow_grow: &'a [(String, String)],
    refusals: Vec<String>,
    growth: BTreeMap<String, (Vec<String>, String)>,
}

impl Ratchet<'_> {
    /// One table: a decrease is kept and an increase refused, unless
    /// `allow_grow` argues it. A count with no baseline entry is adopted only
    /// when `adopt_missing` is set; otherwise it is growth like any other.
    fn table(
        &mut self,
        merged: &mut BTreeMap<String, usize>,
        observed: &BTreeMap<String, usize>,
        current: &BTreeMap<String, usize>,
        label: &str,
        limit: usize,
        adopt_missing: bool,
    ) {
        for (key, count) in observed {
            if *count <= limit {
                continue;
            }
            let before = current.get(key).copied();
            let from = before.map_or("no entry".to_string(), |before| before.to_string());
            let kept = before.is_some_and(|before| *count <= before) || (before.is_none() && adopt_missing);
            if kept {
                merged.insert(key.clone(), *count);
                continue;
            }
            match self.allow_grow.iter().find(|(path, _)| path == key) {
                Some((_, reason)) => {
                    self.growth.entry(key.clone()).or_default().0.push(format!("{label} {from} -> {count}"));
                    self.growth.get_mut(key).unwrap().1.clone_from(reason);
                    merged.insert(key.clone(), *count);
                }
                None => self.refusals.push(format!(
                    "{key}: {label} {from} -> {count} — may only shrink (argue growth with --allow-grow {key}=reason)"
                )),
            }
        }
    }
}

/// Fold the observed counts into the baseline: decreases are kept, a
/// baseline entry whose file left the table is dropped, a file back under a
/// limit is free again, and every increase is refused unless `allow_grow`
/// argues it — in which case the reason becomes (or replaces) that path's
/// note. A clippy count with no entry is a first record only while the
/// baseline's clippy section is empty (it may be seeded before the counts
/// exist); an oversized file with no entry is new and is refused. A crate
/// whose count was not observed (`--skip-clippy`) keeps its entry. Returns
/// the merged baseline and the refusals; empty refusals mean the baseline
/// may be written.
pub fn merge_baseline(
    current: &Baseline,
    observed: &Baseline,
    allow_grow: &[(String, String)],
) -> (Baseline, Vec<String>) {
    let mut merged = Baseline::default();
    merged.notes.clone_from(&current.notes);
    let mut ratchet = Ratchet {
        allow_grow,
        refusals: Vec::new(),
        growth: BTreeMap::new(),
    };

    ratchet.table(&mut merged.lines, &observed.lines, &current.lines, "lines", MAX_NEW_FILE_LINES, false);
    ratchet.table(
        &mut merged.inline_tests,
        &observed.inline_tests,
        &current.inline_tests,
        "in-file test lines",
        MAX_INLINE_TEST_LINES,
        false,
    );
    ratchet.table(&mut merged.clippy, &observed.clippy, &current.clippy, "clippy hits", 0, current.clippy.is_empty());
    for (key, (moved, reason)) in ratchet.growth {
        merged.notes.retain(|kept| !kept.starts_with(&format!("{key}: ")));
        merged.notes.push(format!("{key}: {} — {reason}", moved.join("; ")));
    }
    // A recorded crate that was not measured keeps its count: `--update
    // --skip-clippy` rewrites the sizes and must leave the lint ratchet as it
    // was. A crate that left CLIPPY_CRATES keeps its line until the section
    // is edited by hand.
    for (krate, hits) in &current.clippy {
        merged.clippy.entry(krate.clone()).or_insert(*hits);
    }
    // Every ratcheted crate has a clippy line, a clean one included: the
    // baseline then states "zero" instead of leaving the reader to guess.
    for (krate, hits) in &observed.clippy {
        merged.clippy.entry(krate.clone()).or_insert(*hits);
    }
    (merged, ratchet.refusals)
}

/// Clippy findings against the baseline: a recorded crate over its count,
/// hits in a crate with no entry, or a run that reported no hit in any crate
/// the baseline records. A crate with no hits has nothing to ratchet. Empty
/// means clean.
pub fn check_clippy(
    observed: &BTreeMap<String, usize>,
    baseline: &BTreeMap<String, usize>,
) -> Vec<String> {
    let mut messages = Vec::new();
    for (krate, hits) in observed {
        if *hits == 0 {
            continue;
        }
        match baseline.get(krate) {
            Some(allowed) if hits <= allowed => {}
            Some(allowed) => {
                messages.push(format!("{krate}: {hits} clippy hits, baseline {allowed} — may only shrink"));
            }
            None => messages.push(format!("{krate}: {hits} clippy hits with no baseline entry")),
        }
    }
    // Every recorded crate at zero at once is what a toolchain that stopped
    // emitting these codes looks like. Ratcheting on nothing would pass
    // forever; a real clean-up is accepted by `--update`, which then records
    // the zeros and this check no longer applies.
    let recorded: Vec<&String> = baseline
        .iter()
        .filter(|(_, allowed)| **allowed > 0)
        .map(|(krate, _)| krate)
        .collect();
    if !recorded.is_empty() && recorded.iter().all(|krate| observed.get(*krate) == Some(&0)) {
        messages.push(
            "clippy: no deny-set hits in any recorded crate — verify the toolchain still emits these lint codes before `--update` accepts it"
                .to_string(),
        );
    }
    messages
}

/// The first baseline: today's stock becomes the ceiling, no questions
/// asked — later updates are what the ratchet bites on.
fn seed(observed: &Baseline) -> Baseline {
    let over = |table: &BTreeMap<String, usize>, limit: usize| {
        table
            .iter()
            .filter(|(_, count)| **count > limit)
            .map(|(key, count)| (key.clone(), *count))
            .collect()
    };
    Baseline {
        lines: over(&observed.lines, MAX_NEW_FILE_LINES),
        inline_tests: over(&observed.inline_tests, MAX_INLINE_TEST_LINES),
        clippy: observed.clippy.clone(),
        notes: Vec::new(),
    }
}

/// Hits of [`CLIPPY_LINTS`] per crate in [`CLIPPY_CRATES`], from
/// `cargo clippy --no-deps -p <crate> --message-format=json -- -W <lints>…`.
/// Only the crate itself is linted, and only its library and binary targets —
/// test code is allowed its `unwrap`s.
pub fn clippy_counts(root: &Path) -> io::Result<BTreeMap<String, usize>> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut counts = BTreeMap::new();
    for krate in CLIPPY_CRATES {
        let mut command = std::process::Command::new(&cargo);
        command.args(["clippy", "--no-deps", "-p", krate, "--message-format=json", "--"]);
        for lint in CLIPPY_LINTS {
            command.arg("-W").arg(lint);
        }
        let output = command.current_dir(root).output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "cargo clippy -p {krate} failed:\n{}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        counts.insert(krate.to_string(), count_lints(&String::from_utf8_lossy(&output.stdout), krate));
    }
    Ok(counts)
}

/// Hits of [`CLIPPY_LINTS`] in one `cargo clippy --message-format=json`
/// stream that belong to `krate` itself. Cargo replays the cached warnings
/// of the path dependencies it did not rebuild, so a hit is told apart by
/// its `package_id`: counted as the linted crate's, a dependency's would be
/// one free hit in every crate built after it.
pub fn count_lints(json_lines: &str, krate: &str) -> usize {
    json_lines
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-message")
        .filter(|message| {
            message["package_id"]
                .as_str()
                .is_some_and(|package| is_package(package, krate))
        })
        .filter(|message| {
            message["message"]["code"]["code"]
                .as_str()
                .is_some_and(is_deny_set_lint)
        })
        .count()
}

/// Whether a cargo `package_id` names `krate`. Cargo spells it
/// `<source>#<name>@<version>` today and `<name> <version> (<source>)` on
/// older releases; the source is a URL or a path and is never parsed.
fn is_package(package_id: &str, krate: &str) -> bool {
    let id = package_id.rsplit('#').next().unwrap_or_default();
    id.split(['@', ' ']).next() == Some(krate)
}

/// Whether a lint code is one of [`CLIPPY_LINTS`], under either spelling the
/// toolchain has used: `clippy::unwrap_used` today, `clippy/unwrap_used`
/// before it. Unrecognized, a renamed code would silence the count.
fn is_deny_set_lint(code: &str) -> bool {
    code.strip_prefix("clippy::")
        .or_else(|| code.strip_prefix("clippy/"))
        .is_some_and(|lint| {
            CLIPPY_LINTS
                .iter()
                .any(|known| known.strip_prefix("clippy::") == Some(lint))
        })
}

fn split_allowance(argument: &str) -> Option<(String, String)> {
    let (path, reason) = argument.split_once('=')?;
    (!path.is_empty() && !reason.is_empty()).then(|| (path.to_string(), reason.to_string()))
}

/// The `ratchet` command:
/// `[--update] [--allow-grow <path=reason>]… [--skip-clippy]`. Returns the
/// process exit code.
pub fn command(args: &[String]) -> i32 {
    let mut update = false;
    let mut skip_clippy = false;
    let mut allow_grow: Vec<(String, String)> = Vec::new();
    let mut args = args.iter();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--update" => update = true,
            "--skip-clippy" => skip_clippy = true,
            "--allow-grow" => match args.next().and_then(|next| split_allowance(next)) {
                Some(allowance) => allow_grow.push(allowance),
                None => {
                    eprintln!("ratchet: --allow-grow needs <path=reason>");
                    return 2;
                }
            },
            other => {
                eprintln!("ratchet: unknown argument {other:?}");
                return 2;
            }
        }
    }

    let root = match crate::layers::repo_root() {
        Ok(root) => root,
        Err(e) => {
            eprintln!("ratchet: {e}");
            return 1;
        }
    };
    let files = match scan(&root) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("ratchet: {e}");
            return 1;
        }
    };
    let mut observed = observe(&files);
    if !skip_clippy {
        match clippy_counts(&root) {
            Ok(counts) => observed.clippy = counts,
            Err(e) => {
                eprintln!("ratchet: {e}");
                return 1;
            }
        }
    }
    let baseline_path = root.join(BASELINE_FILE);
    let existing = std::fs::read_to_string(&baseline_path).ok();

    if update {
        let current = existing.as_deref().map(parse_baseline).unwrap_or_default();
        let (merged, refusals) = if existing.is_some() {
            merge_baseline(&current, &observed, &allow_grow)
        } else {
            (seed(&observed), Vec::new())
        };
        if !refusals.is_empty() {
            for refusal in &refusals {
                println!("  REFUSED  {refusal}");
            }
            println!(
                "ratchet: baseline NOT written ({} increase{} refused)",
                refusals.len(),
                if refusals.len() == 1 { "" } else { "s" }
            );
            return 1;
        }
        for (path, reason) in &allow_grow {
            if !merged.notes.iter().any(|note| note.starts_with(&format!("{path}: "))) {
                println!("  note     allowance unused: {path}={reason}");
            }
        }
        // `--update` is how a real clean-up is accepted; say so when every
        // recorded crate went to zero in one step, which is also what a
        // toolchain that stopped emitting these lint codes looks like.
        let had_hits = current.clippy.values().any(|hits| *hits > 0);
        if had_hits && merged.clippy.values().all(|hits| *hits == 0) {
            println!("  note     every recorded crate is at zero — if that is not a clean-up, the toolchain stopped emitting these lint codes");
        }
        if let Err(e) = std::fs::write(&baseline_path, render_baseline(&merged)) {
            eprintln!("ratchet: cannot write {}: {e}", baseline_path.display());
            return 1;
        }
        println!(
            "ratchet: baseline written — {} file sizes, {} in-file test sizes, {} clippy counts{}",
            merged.lines.len(),
            merged.inline_tests.len(),
            merged.clippy.len(),
            if skip_clippy { " (clippy skipped, its counts kept)" } else { "" }
        );
        return 0;
    }

    let Some(text) = existing else {
        eprintln!(
            "ratchet: no baseline at {} — record it once with `cargo xtask ratchet --update`",
            baseline_path.display()
        );
        return 1;
    };
    let baseline = parse_baseline(&text);
    let mut messages = check_sizes(&files, &baseline);
    messages.extend(check_clippy(&observed.clippy, &baseline.clippy));
    if messages.is_empty() {
        println!(
            "ratchet: ok ({} files under baseline, {} scanned{}{})",
            baseline.lines.len(),
            files.len(),
            if skip_clippy {
                ""
            } else {
                ", clippy "
            },
            if skip_clippy {
                String::new()
            } else {
                format!(
                    "{} hits in {} crates",
                    observed.clippy.values().sum::<usize>(),
                    observed.clippy.len()
                )
            }
        );
        return 0;
    }
    for message in &messages {
        println!("  RATCHET  {message}");
    }
    println!(
        "ratchet: FAILED ({} finding{})",
        messages.len(),
        if messages.len() == 1 { "" } else { "s" }
    );
    1
}

#[cfg(test)]
#[path = "ratchet_tests.rs"]
mod tests;
