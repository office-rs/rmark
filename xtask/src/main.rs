//! `cargo xtask <command>` — workspace rule enforcement for rmark (spec
//! docs/superpowers/specs/2026-12-29-rmark-architecture-design.md §7).
//!
//! - `layers`  — every intra-workspace dependency must point strictly upward
//!   in the layer table (`src/layers.rs`).
//! - `ratchet` — file size, in-file test size and clippy-deny-stock counts may
//!   only shrink against the committed baseline (`src/ratchet.rs`).

mod layers;
mod ratchet;
mod wasm_size;

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("layers") => layers::command(),
        Some("ratchet") => ratchet::command(&args[1..]),
        Some("wasm-size") => wasm_size::command(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask <layers|ratchet|wasm-size>");
            2
        }
    }
}
