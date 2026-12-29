//! The minimal first-fit line breaker over `ShapedText` (spec §4.6): fill
//! greedily, break at UAX #14 opportunities when the width would overflow,
//! honor hard breaks. No kinsoku, tabs, grid or justification — markdown
//! needs none of it.

use crate::types::LinePlan;

/// Break a shaped line at `width`. Every cluster lands on exactly one
/// line; the last line carries `hard_break = false`.
///
/// The decision at a break opportunity measures the whole next atom (the
/// run of clusters up to the next opportunity): the atom either fits and
/// moves in whole, or the line breaks first — so no placed line ever
/// exceeds `width` by more than one unbreakable atom.
pub fn break_lines(shaped: &office_rs_fonts::ShapedText, width: f32) -> Vec<LinePlan> {
    let mut lines = Vec::new();
    let mut cur = LinePlan::default();
    for (r, run) in shaped.runs.iter().enumerate() {
        for (c, cl) in run.clusters.iter().enumerate() {
            if !cur.cells.is_empty() {
                if shaped.is_mandatory_break_before(r, c) {
                    let mut done = cur;
                    done.hard_break = true;
                    lines.push(done);
                    cur = LinePlan::default();
                } else if shaped.is_break_before(r, c) {
                    // The current width including pending trailing spaces
                    // (they fold into the line the moment this atom starts).
                    let now = cur.advance + cur.trailing_ws;
                    if now + atom_advance(shaped, r, c) > width {
                        lines.push(std::mem::take(&mut cur));
                    }
                }
            }
            cur.cells.push((r, c));
            if cl.is_space_or_nbsp {
                cur.trailing_ws += cl.advance;
            } else {
                cur.advance += cur.trailing_ws + cl.advance;
                cur.trailing_ws = 0.0;
            }
        }
    }
    lines.push(cur);
    lines
}

/// The advance of the atom starting at `(run, cluster)`: everything up to
/// (not including) the next break opportunity, mandatory break, or end.
fn atom_advance(shaped: &office_rs_fonts::ShapedText, run: usize, cluster: usize) -> f32 {
    let mut total = 0.0f32;
    let mut r = run;
    let mut c = cluster;
    while let Some(current) = shaped.runs.get(r).and_then(|run| run.clusters.get(c)) {
        if total > 0.0
            && (shaped.is_break_before(r, c) || shaped.is_mandatory_break_before(r, c))
        {
            break;
        }
        total += current.advance;
        c += 1;
        if c >= shaped.runs[r].clusters.len() {
            r += 1;
            c = 0;
            if r >= shaped.runs.len() {
                break;
            }
        }
    }
    total
}
