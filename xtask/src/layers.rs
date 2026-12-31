//! `cargo xtask layers` — the layer rule as a machine check (AGENTS.md rule
//! 1; rmark spec 2026-12-29 §5.1/§7).
//!
//! Every intra-workspace dependency edge read from `cargo metadata` must
//! point strictly upward in [`LAYERS`]: `layer(dependency) < layer(dependent)`.
//! Build dependencies follow the same rule. Dev dependencies are listed for
//! review (`dev_only`) instead of failing — tests may reach anywhere — so a
//! reviewer sees a production dependency that was smuggled in as a dev one.
//! A workspace member missing from the table fails the check rather than
//! passing unnoticed.
//!
//! The table refines AGENTS.md's six layers wherever direction inside a
//! layer matters (layout below renderer, the two facades as peers).

use std::path::{Path, PathBuf};

/// `(package name, layer)`. A dependency must sit on a strictly lower layer
/// than its dependent.
pub const LAYERS: &[(&str, u8)] = &[
    // 0 — workspace automation; depends on nothing in the workspace.
    ("xtask", 0),
    // 1 — the data layer: source of truth, derived tree, and pure theme
    // tokens (spec §5.1). doc and theme do not see each other.
    ("rmark-corpus", 1),
    ("rmark-doc", 1),
    ("rmark-theme", 1),
    // 2 — parsing, semantic highlighting, and the HTML-paste converter;
    // heavy deps live here (syntect only behind the highlight crate's
    // feature, html5ever behind the html crate).
    ("rmark-parser", 2),
    ("rmark-html", 2),
    ("rmark-highlight", 2),
    // 3 — layout: breaking, block layout, geometry, golden digest. The
    // Parley/Vello/imaging boundary (spec §3): shaping touches Parley only
    // inside office-rs-fonts, so this crate names none of them.
    ("rmark-layout", 3),
    // 4 — rendering: layout → imaging Scene, plus chrome.
    ("rmark-renderer", 4),
    // 5 — editing (phase 2, reserved).
    ("rmark-editor", 5),
    // 6 — peer facades; neither sees the other.
    ("rmark-component", 6),
    ("rmark-export", 6),
    // 7 — platform adapters; nothing in the workspace imports them (later
    // plans).
    ("rmark-xilem-view", 7),
    ("rmark-gpui-view", 7),
    ("rmark-web-view", 7),
    ("rmark-wasm-digest", 7),
    ("rmark-file", 7),
    // 8 — hosts.
    ("rmark-xilem-app", 8),
    ("rmark-gpui-app", 8),
    ("rmark-web-app", 8),
    ("rmark-tauri-app", 8),
];

/// `(dependent, dependency)` pairs that violate the table on purpose. Empty:
/// the list stays as the mechanism, and any entry here MUST match a live
/// violation — `layers` fails `STALE` on an allowance whose hole has closed,
/// so this list can never rot into a silent allowance.
pub const KNOWN_VIOLATIONS: &[(&str, &str)] = &[];

/// Dependencies a member must not carry AT ALL — external crates included,
/// which the workspace-edge rule above cannot see. The Parley boundary
/// (spec §3/§4.6): shaping touches Parley only inside `office-rs-fonts`, so
/// layout names it in no Cargo.toml; layout also stays free of the renderer's
/// Scene stack (vello/imaging) and of parsing/highlighting concerns. The
/// renderer draws but never shapes or parses; the component facade never
/// reaches past layout into shaping, Scene, syntax or parsing; the export
/// facade assembles but never shapes or draws. Dev-dependencies are exempt
/// (reported, not fatal): tests may reach anywhere.
pub const FORBIDDEN_DEPS: &[(&str, &str)] = &[
    ("rmark-doc", "pulldown-cmark"),
    // HTML conversion must not reach the markdown parser (appendix G-7).
    ("rmark-html", "pulldown-cmark"),
    ("rmark-theme", "syntect"),
    ("rmark-layout", "parley"),
    ("rmark-layout", "vello"),
    ("rmark-layout", "imaging"),
    ("rmark-layout", "syntect"),
    ("rmark-layout", "pulldown-cmark"),
    ("rmark-renderer", "parley"),
    ("rmark-renderer", "syntect"),
    ("rmark-renderer", "pulldown-cmark"),
    ("rmark-component", "parley"),
    ("rmark-component", "vello"),
    ("rmark-component", "syntect"),
    ("rmark-component", "pulldown-cmark"),
    ("rmark-export", "parley"),
    ("rmark-export", "vello"),
    // Web line (spec §5.13, appendix C): web-view may carry the vello /
    // imaging replay stack for GPU presentation, but never the parser;
    // wasm-digest only folds layout digests and must stay clear of the
    // presentation stack entirely.
    ("rmark-web-view", "pulldown-cmark"),
    ("rmark-wasm-digest", "imaging"),
    ("rmark-wasm-digest", "vello"),
    // Native adapter line (spec §5.13, appendix D): both adapters replay
    // Scenes but never parse or shape — masonry/vello/imaging types arrive
    // through xilem's re-exports, and the hosts stay above the adapters
    // (no direct rmark-layout reach-around).
    ("rmark-xilem-view", "pulldown-cmark"),
    ("rmark-xilem-view", "vello"),
    ("rmark-xilem-view", "parley"),
    ("rmark-gpui-view", "vello"),
    ("rmark-gpui-view", "parley"),
    ("rmark-gpui-view", "pulldown-cmark"),
    ("rmark-xilem-app", "rmark-layout"),
    ("rmark-gpui-app", "rmark-layout"),
    // File policy (appendix G-7): file IO and watch policy never reach the
    // layout stack.
    ("rmark-file", "rmark-layout"),
];

/// One workspace member and its edges to other workspace members.
#[derive(Debug)]
pub struct Member {
    pub name: String,
    pub deps: Vec<Dep>,
}

#[derive(Debug, PartialEq)]
pub struct Dep {
    pub name: String,
    pub kind: DepKind,
}

/// Ordered by strictness: an edge listed under several kinds in the manifest
/// (a dev-dependency repeated as a normal one) keeps the strictest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DepKind {
    Dev,
    Build,
    Normal,
}

#[derive(Debug)]
pub struct Violation {
    pub krate: String,
    pub dep: String,
    pub kind: DepKind,
}

#[derive(Debug, Default)]
pub struct Report {
    /// Edges that break the rule and carry no allowance.
    pub violations: Vec<Violation>,
    /// Edges that break the rule and are listed in `KNOWN_VIOLATIONS`.
    pub allowed: Vec<Violation>,
    /// Dev-only edges: legal, printed so they stay reviewable.
    pub dev_only: Vec<Violation>,
    /// Workspace members missing from `LAYERS`.
    pub unclassified: Vec<String>,
    /// Allowances that match no violation — a closed hole must drop its entry.
    pub stale: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.violations.is_empty() && self.unclassified.is_empty() && self.stale.is_empty()
    }
}

pub fn layer_of(name: &str) -> Option<u8> {
    LAYERS
        .iter()
        .find(|(listed, _)| *listed == name)
        .map(|(_, layer)| *layer)
}

/// Workspace members in metadata order, each with its edges to other
/// workspace members AND its external dependency names (the forbidden-deps
/// table checks externals too — full `cargo metadata` output, whose
/// `packages[].dependencies[]` carries every dependency with its kind).
pub fn load_members(metadata_json: &str) -> Vec<Member> {
    let meta: serde_json::Value = serde_json::from_str(metadata_json)
        .unwrap_or_else(|e| panic!("cargo metadata produced invalid JSON: {e}"));
    let member_ids: Vec<&str> = meta["workspace_members"]
        .as_array()
        .map(|ids| ids.iter().filter_map(|id| id.as_str()).collect())
        .unwrap_or_default();
    let packages: Vec<&serde_json::Value> = meta["packages"]
        .as_array()
        .map(|packages| {
            packages
                .iter()
                .filter(|package| {
                    package["id"].as_str().is_some_and(|id| member_ids.contains(&id))
                })
                .collect()
        })
        .unwrap_or_default();

    packages
        .iter()
        .map(|package| {
            let name = package["name"].as_str().unwrap_or_default().to_string();
            let mut deps: Vec<Dep> = Vec::new();
            for dependency in package["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let kind = match dependency["kind"].as_str() {
                    Some("dev") => DepKind::Dev,
                    Some("build") => DepKind::Build,
                    _ => DepKind::Normal,
                };
                let dep_name = dependency["name"].as_str().unwrap_or_default().to_string();
                match deps.iter_mut().find(|dep| dep.name == dep_name) {
                    Some(dep) => dep.kind = dep.kind.max(kind),
                    None => deps.push(Dep {
                        name: dep_name,
                        kind,
                    }),
                }
            }
            Member { name, deps }
        })
        .collect()
}

/// Apply the layer rule to every edge.
pub fn check(members: &[Member], allow: &[(&str, &str)]) -> Report {
    let mut report = Report::default();
    let mut used: Vec<bool> = vec![false; allow.len()];
    for member in members {
        let Some(member_layer) = layer_of(&member.name) else {
            report.unclassified.push(member.name.clone());
            continue;
        };
        for dep in &member.deps {
            // Forbidden dependencies: every kind but Dev (dev-only edges
            // stay visible in `dev_only`, never fatal).
            if FORBIDDEN_DEPS
                .iter()
                .any(|(krate, name)| *krate == member.name && *name == dep.name)
            {
                let violation = Violation {
                    krate: member.name.clone(),
                    dep: dep.name.clone(),
                    kind: dep.kind,
                };
                if dep.kind == DepKind::Dev {
                    report.dev_only.push(violation);
                } else {
                    report.violations.push(violation);
                }
                continue;
            }
            // A dependency that is itself unlisted is reported through that
            // member; the edge needs no second finding.
            let Some(dep_layer) = layer_of(&dep.name) else {
                continue;
            };
            let violation = Violation {
                krate: member.name.clone(),
                dep: dep.name.clone(),
                kind: dep.kind,
            };
            if dep.kind == DepKind::Dev {
                report.dev_only.push(violation);
            } else if dep_layer >= member_layer {
                match allow
                    .iter()
                    .position(|(krate, name)| *krate == member.name && *name == dep.name)
                {
                    Some(i) => {
                        used[i] = true;
                        report.allowed.push(violation);
                    }
                    None => report.violations.push(violation),
                }
            }
        }
    }
    report.stale = allow
        .iter()
        .zip(used)
        .filter(|(_, used)| !used)
        .map(|((krate, name), _)| format!("{krate} -> {name}"))
        .collect();
    report
}

/// The `layers` command: read the workspace, print the report, exit 0 only
/// when it is clean. Returns the process exit code.
pub fn command() -> i32 {
    let root = match repo_root() {
        Ok(root) => root,
        Err(e) => {
            eprintln!("layers: {e}");
            return 1;
        }
    };
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = std::process::Command::new(cargo)
        .args(["metadata", "--format-version", "1"])
        .current_dir(&root)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(e) => {
            eprintln!("layers: cannot run cargo metadata: {e}");
            return 1;
        }
    };
    if !output.status.success() {
        eprintln!(
            "layers: cargo metadata failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return 1;
    }
    let members = load_members(&String::from_utf8_lossy(&output.stdout));
    let report = check(&members, KNOWN_VIOLATIONS);

    let edge = |v: &Violation| format!("{} -> {}", v.krate, v.dep);
    for name in &report.unclassified {
        println!("  UNLISTED   {name}: add it to LAYERS in xtask/src/layers.rs");
    }
    for v in &report.violations {
        let (dep_layer, member_layer) = (
            layer_of(&v.dep).unwrap_or_default(),
            layer_of(&v.krate).unwrap_or_default(),
        );
        println!(
            "  VIOLATION  {} ({:?}): layer {dep_layer} is not below layer {member_layer}",
            edge(v),
            v.kind
        );
    }
    for v in &report.dev_only {
        println!("  dev-only   {}", edge(v));
    }
    for stale in &report.stale {
        println!("  STALE      allowance {stale} matches no violation; remove it from KNOWN_VIOLATIONS");
    }

    let listed = members.len() - report.unclassified.len();
    let known: Vec<String> = report.allowed.iter().map(&edge).collect();
    if report.ok() {
        match known.as_slice() {
            [] => println!("layers: ok ({listed} members, 0 known violations)"),
            [one] => println!("layers: ok ({listed} members, 1 known violation allowed ({one}))"),
            many => println!(
                "layers: ok ({listed} members, {} known violations allowed ({}))",
                many.len(),
                many.join(", ")
            ),
        }
        0
    } else {
        println!(
            "layers: FAILED ({} violation{}, {} unlisted, {} stale)",
            report.violations.len(),
            if report.violations.len() == 1 { "" } else { "s" },
            report.unclassified.len(),
            report.stale.len()
        );
        1
    }
}

/// The workspace root: the nearest ancestor of this crate whose manifest
/// opens a `[workspace]` table.
pub(crate) fn repo_root() -> Result<PathBuf, String> {
    let start = Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in start.ancestors() {
        let manifest = dir.join("Cargo.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        if text.lines().any(|line| line.trim() == "[workspace]") {
            return Ok(dir.to_path_buf());
        }
    }
    Err(format!(
        "no workspace root above {}",
        start.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(name: &str, deps: &[(&str, DepKind)]) -> Member {
        Member {
            name: name.to_string(),
            deps: deps
                .iter()
                .map(|(name, kind)| Dep {
                    name: name.to_string(),
                    kind: *kind,
                })
                .collect(),
        }
    }

    fn edges(violations: &[Violation]) -> Vec<(&str, &str)> {
        violations
            .iter()
            .map(|v| (v.krate.as_str(), v.dep.as_str()))
            .collect()
    }

    #[test]
    fn lower_dependency_is_fine() {
        let members = vec![
            member("rmark-layout", &[("rmark-doc", DepKind::Normal)]),
            member(
                "rmark-renderer",
                &[
                    ("rmark-layout", DepKind::Normal),
                    ("rmark-doc", DepKind::Build),
                ],
            ),
        ];
        let report = check(&members, &[]);
        assert!(report.ok());
        assert!(report.violations.is_empty());
        assert!(report.allowed.is_empty());
        assert!(report.dev_only.is_empty());
        assert!(report.unclassified.is_empty());
        assert!(report.stale.is_empty());
    }

    #[test]
    fn same_layer_and_upward_are_violations() {
        let members = vec![
            member(
                "rmark-layout",
                &[
                    ("rmark-editor", DepKind::Normal),
                    ("rmark-component", DepKind::Normal),
                    ("rmark-renderer", DepKind::Normal),
                ],
            ),
            // Peer facades share a layer and must not see each other.
            member("rmark-component", &[("rmark-export", DepKind::Normal)]),
        ];
        let report = check(&members, &[]);
        assert!(!report.ok());
        assert_eq!(
            edges(&report.violations),
            [
                ("rmark-layout", "rmark-editor"),
                ("rmark-layout", "rmark-component"),
                ("rmark-layout", "rmark-renderer"),
                ("rmark-component", "rmark-export"),
            ]
        );
    }

    #[test]
    fn dev_deps_are_reported_not_violations() {
        let members = vec![member(
            "rmark-parser",
            &[
                ("rmark-doc", DepKind::Normal),
                ("rmark-layout", DepKind::Dev),
            ],
        )];
        let report = check(&members, &[]);
        assert!(report.ok(), "a dev-dependency is visible, not fatal");
        assert_eq!(edges(&report.dev_only), [("rmark-parser", "rmark-layout")]);
        assert!(report.violations.is_empty());
    }

    #[test]
    fn forbidden_external_dep_is_a_violation() {
        // The Parley boundary (spec §3/§4.6): `rmark-layout` must not carry
        // `parley` — an EXTERNAL dependency, invisible to the workspace-edge
        // rule.
        let members = vec![member(
            "rmark-layout",
            &[("rmark-doc", DepKind::Normal), ("parley", DepKind::Normal)],
        )];
        let report = check(&members, &[]);
        assert!(!report.ok());
        assert_eq!(edges(&report.violations), [("rmark-layout", "parley")]);
    }

    #[test]
    fn forbidden_table_ignores_dev_deps() {
        // A dev-dependency on a forbidden crate stays visible (dev_only),
        // never fatal — tests may reach anywhere.
        let members = vec![member(
            "rmark-layout",
            &[("parley", DepKind::Dev)],
        )];
        let report = check(&members, &[]);
        assert!(report.ok());
        assert_eq!(edges(&report.dev_only), [("rmark-layout", "parley")]);
        assert!(report.violations.is_empty());
    }

    #[test]
    fn renderer_may_depend_on_vello() {
        // The table forbids layout→vello; the renderer's own vello edge is
        // its business (not listed).
        let members = vec![member(
            "rmark-renderer",
            &[("vello", DepKind::Normal)],
        )];
        let report = check(&members, &[]);
        assert!(report.ok());
        assert!(report.violations.is_empty());
    }

    #[test]
    fn unclassified_crate_fails() {
        let members = vec![
            member("rmark-mystery", &[]),
            member("rmark-doc", &[("rmark-mystery", DepKind::Normal)]),
        ];
        let report = check(&members, &[]);
        assert!(!report.ok());
        assert_eq!(report.unclassified, ["rmark-mystery"]);
        // The edge to the unknown crate must not panic: the member itself
        // is the finding.
        assert!(report.violations.is_empty());
    }

    #[test]
    fn known_violation_is_allowed() {
        // The allowance MECHANISM stays tested with a local list; the real
        // `KNOWN_VIOLATIONS` is empty, which this assertion pins (a stale
        // entry would fail `layers` as STALE).
        assert!(KNOWN_VIOLATIONS.is_empty());
        let members = vec![member(
            "rmark-doc",
            &[("rmark-layout", DepKind::Normal)],
        )];
        let without = check(&members, &[]);
        assert!(!without.ok());
        let allow = &[("rmark-doc", "rmark-layout")];
        let with = check(&members, allow);
        assert!(with.ok());
        assert_eq!(edges(&with.allowed), [("rmark-doc", "rmark-layout")]);
        assert!(with.stale.is_empty());
    }

    #[test]
    fn an_allowance_without_a_violation_is_stale() {
        let members = vec![member("rmark-layout", &[("rmark-doc", DepKind::Normal)])];
        let report = check(&members, &[("rmark-layout", "rmark-editor")]);
        assert!(!report.ok(), "a hole that closed must also close its allowance");
        assert_eq!(report.stale, ["rmark-layout -> rmark-editor"]);
    }

    #[test]
    fn load_members_parses_metadata() {
        let json = r#"{
          "workspace_members": ["doc#1.0.0", "layout#1.0.0"],
          "packages": [
            {"id": "doc#1.0.0", "name": "doc", "dependencies": []},
            {"id": "layout#1.0.0", "name": "layout", "dependencies": [
              {"name": "doc", "kind": null, "target": null},
              {"name": "serde", "kind": null, "target": null},
              {"name": "doc", "kind": "dev", "target": null}
            ]}
          ]
        }"#;
        let members = load_members(json);
        let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["doc", "layout"], "members only, in metadata order");
        assert!(members[0].deps.is_empty());
        assert_eq!(
            members[1].deps,
            [
                Dep {
                    name: "doc".to_string(),
                    kind: DepKind::Normal
                },
                // Externals ride along for the forbidden-deps table.
                Dep {
                    name: "serde".to_string(),
                    kind: DepKind::Normal
                },
            ],
            "an edge listed as both normal and dev is one production edge"
        );
    }

    #[test]
    fn the_layer_table_matches_the_workspace() {
        // The table is the rule; a crate that joins the workspace unlisted
        // fails `cargo xtask layers` — this pins the known fixture of that
        // failure mode without needing cargo in a unit test.
        assert_eq!(layer_of("rmark-doc"), Some(1));
        assert_eq!(layer_of("rmark-layout"), Some(3));
        assert_eq!(layer_of("rmark-renderer"), Some(4));
        assert_eq!(layer_of("rmark-editor"), Some(5));
        assert_eq!(layer_of("rmark-web-view"), Some(7));
        assert_eq!(layer_of("not-a-crate"), None);
        // The editor sits above pagination and its backends, below the
        // facades that read and write documents.
        assert!(layer_of("rmark-layout").unwrap() < layer_of("rmark-editor").unwrap());
        assert!(layer_of("rmark-renderer").unwrap() < layer_of("rmark-editor").unwrap());
        assert!(layer_of("rmark-editor").unwrap() < layer_of("rmark-export").unwrap());
        // Adapters sit above the facades they bind.
        assert!(layer_of("rmark-component").unwrap() < layer_of("rmark-xilem-view").unwrap());
    }
}
