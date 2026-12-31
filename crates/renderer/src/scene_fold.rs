//! Scene reconciliation folding (Plan G, `test-support`): folds a recorded
//! [`imaging::record::Scene`] into a flat, clip-free list of final
//! coordinates so tests can compare a paginated document's per-page scenes
//! against the one full-document scene — Task 3's reconciliation predicate
//! here, Task 4's PDF content tests reusing [`FoldedCmd`]. Test surface
//! only: no renderer behavior depends on it.
//!
//! # `fold` semantics
//!
//! - Clip / context / group wrapping is stripped: the result carries the
//!   paints in draw order, independent of clip state.
//! - Each draw folds by its OWN transform ([`imaging::record::Draw::Fill`]
//!   / `Stroke` geometry transforms, `GlyphRun.transform` applied to every
//!   glyph position) into final coordinates; `dy` then shifts every folded
//!   y — the page scenes fold with `dy = pages[page].top − margins.top`,
//!   which maps page-local coordinates to document coordinates.
//! - Brushes collapse to a color: solid → its rgba8 bytes, gradient → its
//!   FIRST stop (the same degradation the PDF sink applies), image →
//!   `[0, 0, 0, 0]` (the reconciliation runs with empty image stores, so
//!   image brushes only appear as identically-empty placeholders on both
//!   sides). `BlurredRoundedRect` draws fold to nothing — the renderer
//!   never emits them and the PDF sink drops them.
//! - `font_hash` is FNV-1a 64 over the `FontData` bytes (the rword
//!   `sink_counts` parity hash constants), so glyph commands identify
//!   their face without carrying the bytes.
//!
//! # The reconciliation predicate (finalized fill rule, ruling P19)
//!
//! Per page `k`, fold the page scene with `dy = pages[k].top −
//! margins.top`; both sides drop their FIRST fill (the viewport/paper
//! background — its bbox differs between the page scene and the
//! full-document scene by design, and the background itself is pinned by
//! `page_tests`). Then compare, per kind, as strict order-sensitive
//! sequences against `filter_y` of the reference stream over the page's
//! content band `[pages[k].top, last item y end)`:
//!
//! 1. Glyphs and strokes: strict, order-sensitive.
//! 2. Fills: strict and order-sensitive too — the ruling P19(b) "split
//!    fill bboxes at every page cut" step is subsumed by two facts. First,
//!    fills always record their FULL rect (clips are separate commands the
//!    fold strips), so a fill straddling a page cut folds to the same bbox
//!    on both sides — no splitting needed. Second, each page that visits a
//!    straddling block re-paints its block-level fills (code background,
//!    quote border) so the fill's portion in that page's band is actually
//!    painted; the reference fill's bbox overlaps every band its block
//!    visits (`filter_y`'s y-overlap test keeps it), so page and reference
//!    streams coincide per band without deduplication.
//! 3. The comparison is PER BAND rather than one global concatenated
//!    sequence because the reference's list rendering draws ALL markers
//!    and checkboxes before ALL items, while a page visit draws only its
//!    own band's markers — glyph order is faithful within a band, not
//!    across the page concatenation. A straddling list's later-page
//!    markers share a band with an earlier item's tail, and only the
//!    band-scoped comparison keeps both orders strict.
//!
//! The band boundaries never split content: a page's top is exactly where
//! the previous page's flow stopped (a piece boundary), and its band end
//! is its last item's end, so every glyph and stroke belongs to exactly
//! one band and every fill's band membership mirrors the pages that paint
//! it.

use imaging::record::{Command, Draw, Geometry, Scene};
use kurbo::Shape as _;
use std::ops::Range;

/// The geometry kind a fill or stroke painted (the folded scene keeps the
/// kind; exact path points are not needed for reconciliation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Rect,
    RoundedRect,
    Path,
}

/// One folded paint: a glyph, a fill or a stroke, in final coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum FoldedCmd {
    Glyph {
        font_hash: u64,
        index: u32,
        id: u32,
        x: f32,
        y: f32,
        size: f32,
        color: [u8; 4],
    },
    Fill {
        shape_kind: ShapeKind,
        bbox: [f32; 4],
        color: [u8; 4],
    },
    Stroke {
        shape_kind: ShapeKind,
        bbox: [f32; 4],
        width: f32,
        color: [u8; 4],
    },
}

/// Fold a recorded scene into final coordinates: clip / context / group
/// wrappers stripped, every draw's transform applied, `dy` added to every
/// folded y. See the module docs for the full semantics.
pub fn fold(scene: &Scene, dy: f64) -> Vec<FoldedCmd> {
    let mut out = Vec::new();
    for command in scene.commands() {
        // Only draws survive: Push/Pop clip, context and group commands
        // are stripped.
        if let Command::Draw(id) = command {
            match scene.draw_op(*id) {
                Draw::Fill {
                    transform,
                    brush,
                    shape,
                    ..
                } => {
                    let (shape_kind, bbox) = geometry_bbox(shape, *transform, dy);
                    out.push(FoldedCmd::Fill {
                        shape_kind,
                        bbox,
                        color: brush_color(brush),
                    });
                }
                Draw::Stroke {
                    transform,
                    stroke,
                    brush,
                    shape,
                    ..
                } => {
                    let (shape_kind, bbox) = geometry_bbox(shape, *transform, dy);
                    out.push(FoldedCmd::Stroke {
                        shape_kind,
                        bbox,
                        width: stroke.width as f32,
                        color: brush_color(brush),
                    });
                }
                Draw::GlyphRun(run) => {
                    let font_hash = fnv(run.font.data.data());
                    let color = brush_color(&run.brush);
                    for glyph in &run.glyphs {
                        let mut point = kurbo::Point::new(f64::from(glyph.x), f64::from(glyph.y));
                        if let Some(glyph_transform) = run.glyph_transform {
                            point = glyph_transform * point;
                        }
                        point = run.transform * point;
                        out.push(FoldedCmd::Glyph {
                            font_hash,
                            index: run.font.index,
                            id: glyph.id,
                            x: point.x as f32,
                            y: (point.y + dy) as f32,
                            size: run.font_size,
                            color,
                        });
                    }
                }
                // The renderer never emits blurred rects and the PDF sink
                // drops them; folding drops them too.
                Draw::BlurredRoundedRect(_) => {}
            }
        }
    }
    out
}

/// Keep the commands a y band touches: glyphs by origin containment
/// (`y.start <= y < y.end`), fills and strokes by y-range overlap — a
/// shape straddling the band edge belongs to every band that paints it.
pub fn filter_y(cmds: &[FoldedCmd], y: Range<f64>) -> Vec<FoldedCmd> {
    cmds.iter()
        .filter(|cmd| match cmd {
            FoldedCmd::Glyph { y: glyph_y, .. } => y.contains(&f64::from(*glyph_y)),
            FoldedCmd::Fill { bbox, .. } | FoldedCmd::Stroke { bbox, .. } => {
                f64::from(bbox[1]) < y.end && f64::from(bbox[3]) > y.start
            }
        })
        .cloned()
        .collect()
}

/// The transformed bounding box of a geometry payload, with `dy` on y.
fn geometry_bbox(shape: &Geometry, transform: kurbo::Affine, dy: f64) -> (ShapeKind, [f32; 4]) {
    let bbox = match shape {
        Geometry::Rect(rect) => *rect,
        Geometry::RoundedRect(rounded) => rounded.rect(),
        Geometry::Path(path) => path.bounding_box(),
    };
    let bbox = transform.transform_rect_bbox(bbox);
    let folded = [
        bbox.x0 as f32,
        (bbox.y0 + dy) as f32,
        bbox.x1 as f32,
        (bbox.y1 + dy) as f32,
    ];
    (shape_kind_of(shape), folded)
}

fn shape_kind_of(shape: &Geometry) -> ShapeKind {
    match shape {
        Geometry::Rect(_) => ShapeKind::Rect,
        Geometry::RoundedRect(_) => ShapeKind::RoundedRect,
        Geometry::Path(_) => ShapeKind::Path,
    }
}

/// The brush's folded color: solid → rgba8, gradient → first stop (the
/// PDF sink's degradation), image → the empty placeholder color.
fn brush_color(brush: &peniko::Brush) -> [u8; 4] {
    match brush {
        peniko::Brush::Solid(color) => color_rgba8(*color),
        peniko::Brush::Gradient(gradient) => {
            gradient.stops.first().map_or([0, 0, 0, 255], |stop| {
                color_rgba8(stop.color.to_alpha_color::<peniko::color::Srgb>())
            })
        }
        peniko::Brush::Image(_) => [0, 0, 0, 0],
    }
}

/// Premultiplied f32 components back to rgba8. Theme colors are opaque,
/// so the round trip is exact for everything the renderer paints.
fn color_rgba8(color: peniko::Color) -> [u8; 4] {
    let c = color.components;
    [
        (c[0] * 255.0).round() as u8,
        (c[1] * 255.0).round() as u8,
        (c[2] * 255.0).round() as u8,
        (c[3] * 255.0).round() as u8,
    ]
}

/// FNV-1a 64 over raw bytes — the rword `sink_counts` parity hash helper,
/// ported verbatim (constants included).
fn fnv(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
