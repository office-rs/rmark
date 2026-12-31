//! Stable digest of a laid-out document (spec §6.1 — the pixel-consistency
//! gate). [`layout_digest`] folds every field that reaches the renderer
//! into one FNV-1a 64 value; a refactor proves "the output did not change"
//! by comparing 16 hex digits against the committed baseline.
//!
//! What keeps a digest stable across engines, processes and machines:
//!
//! - floats enter as `to_bits()`, never formatted or rounded (every
//!   fixture lays out cold on a fresh golden engine — a cold pass is
//!   bit-reproducible);
//! - font identity is a memoized hash of the blob's whole content —
//!   `peniko::Blob`'s allocation id is a process-wide counter and differs
//!   per engine;
//! - every sequence is length-prefixed and every variant carries an
//!   explicit tag.
//!
//! `laid`/`pending`/progressive estimates are deliberately outside the
//! digest: they say how the layout was produced, not what it shows.

use crate::block::{BlockContent, LaidBlock, TableLayout};
use crate::document::DocumentLayout;
use crate::inline::FlatText;
use crate::text_block::TextBlock;

const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

/// A running FNV-1a 64 hash (rword's `Digest`, same basis and prime).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digest(u64);

impl Digest {
    pub fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    pub fn u8(&mut self, byte: u8) {
        self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
    }

    /// Four little-endian bytes.
    pub fn u32(&mut self, v: u32) {
        for byte in v.to_le_bytes() {
            self.u8(byte);
        }
    }

    /// Two little-endian bytes.
    pub fn u16(&mut self, v: u16) {
        for byte in v.to_le_bytes() {
            self.u8(byte);
        }
    }

    /// Eight little-endian bytes.
    pub fn u64(&mut self, v: u64) {
        for byte in v.to_le_bytes() {
            self.u8(byte);
        }
    }

    /// Always eight little-endian bytes, whatever the pointer width.
    pub fn usize(&mut self, v: usize) {
        for byte in (v as u64).to_le_bytes() {
            self.u8(byte);
        }
    }

    /// The raw IEEE-754 bits — never a decimal rendering.
    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }

    /// UTF-8 bytes behind their length.
    pub fn str(&mut self, s: &str) {
        self.usize(s.len());
        for byte in s.as_bytes() {
            self.u8(*byte);
        }
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}

impl Default for Digest {
    fn default() -> Self {
        Self::new()
    }
}

// FNV-1a of each font blob's bytes, memoized by `peniko::Blob`'s
// allocation id — a process-unique, never-recycled counter that clones
// share (rword's same mechanism).
thread_local! {
    static FONT_HASHES: std::cell::RefCell<std::collections::HashMap<u64, u64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn font_content_hash(blob: &peniko::Blob<u8>) -> u64 {
    let id = blob.id();
    if let Some(hash) = FONT_HASHES.with(|map| map.borrow().get(&id).copied()) {
        return hash;
    }
    let bytes = blob.as_ref();
    let mut d = Digest::new();
    d.usize(bytes.len());
    for byte in bytes {
        d.u8(*byte);
    }
    let hash = d.finish();
    FONT_HASHES.with(|map| map.borrow_mut().insert(id, hash));
    hash
}

fn write_rect(d: &mut Digest, rect: crate::types::Rect) {
    d.f32(rect.x0);
    d.f32(rect.y0);
    d.f32(rect.x1);
    d.f32(rect.y1);
}

fn write_flag(d: &mut Digest, v: bool) {
    d.u8(u8::from(v));
}

/// RunStyle's role (2 bits), its nine flags, then the class tag — the
/// renderer's whole paint decision except the color itself (colors come
/// from the theme, which the geometry digest deliberately ignores).
fn write_style(d: &mut Digest, style: &crate::types::RunStyle) {
    let mut bits: u16 = match style.role {
        crate::types::FontRole::Body => 0,
        crate::types::FontRole::Heading => 1,
        crate::types::FontRole::Code => 2,
    };
    let mut flag = |v: bool, bit: u16| {
        if v {
            bits |= 1 << bit;
        }
    };
    flag(style.bold, 3);
    flag(style.italic, 4);
    flag(style.underline, 5);
    flag(style.strike, 6);
    flag(style.link, 7);
    flag(style.code, 8);
    flag(style.image, 9);
    flag(style.task, 10);
    flag(style.footnote, 11);
    d.u16(bits);
    match style.class {
        None => d.u8(0),
        Some(class) => {
            d.u8(1);
            d.u8(class as u8);
        }
    }
}

/// The content tag frozen for baseline stability.
mod tag {
    pub const PARAGRAPH: u8 = 0;
    pub const HEADING: u8 = 1;
    pub const CODE: u8 = 2;
    pub const LIST: u8 = 3;
    pub const QUOTE: u8 = 4;
    pub const TABLE: u8 = 5;
    pub const RULE: u8 = 6;
    pub const IMAGE: u8 = 7;
    pub const FOOTNOTE: u8 = 8;
    pub const HTML: u8 = 9;
    pub const HIDDEN: u8 = 10;
    pub const PENDING: u8 = 11;
    pub const SOURCE_BLOCK: u8 = 12;
}

/// The digest of a laid document: mode tag, document geometry, then every
/// block in order.
pub fn layout_digest(layout: &DocumentLayout) -> u64 {
    let mut d = Digest::new();
    d.u8(match layout.mode {
        crate::types::Mode::Rendered => 0,
        crate::types::Mode::Source => 1,
        crate::types::Mode::LivePreview => 2,
    });
    d.f32(layout.width);
    d.f32(layout.content_x);
    d.f32(layout.content_width);
    d.f32(layout.total_height);
    d.usize(layout.blocks.len());
    for block in &layout.blocks {
        write_block(&mut d, block);
    }
    d.finish()
}

/// The digest of what an explicit format pass (spec appendix G-3) must not
/// change: everything [`layout_digest`] folds, with the laid text's
/// flat→source map and footnote backref offsets neutralized. Realignment
/// and delimiter normalization move source offsets of visible text
/// without touching a single painted glyph, so the pinned golden digest
/// differs even when the rendering is byte-identical — compare with THIS
/// across a format pass; [`layout_digest`] itself remains the golden
/// instrument (this function never feeds a baseline).
pub fn layout_digest_visible(layout: &DocumentLayout) -> u64 {
    let mut copy = layout.clone();
    neutralize_blocks(&mut copy.blocks);
    layout_digest(&copy)
}

/// Zero every source-coordinate entry a format pass may legally shift:
/// flat text's map source half, and footnote backref targets. Both sides
/// of a before/after comparison get the same treatment, so only a real
/// rendering difference (glyphs, geometry, styles) survives into the
/// digest pair.
fn neutralize_blocks(blocks: &mut [LaidBlock]) {
    for block in blocks {
        match &mut block.content {
            BlockContent::Paragraph(text) | BlockContent::Heading { text, .. } => {
                neutralize_text(text);
            }
            // Laid code / html lines fold flat coordinates only.
            BlockContent::Code(_) | BlockContent::Html(_) => {}
            BlockContent::List(list) => {
                neutralize_blocks(&mut list.items);
                neutralize_flat(&mut list.marker_flat);
            }
            BlockContent::Quote { children, .. } => neutralize_blocks(children),
            BlockContent::Table(table) => {
                for row in &mut table.rows {
                    neutralize_blocks(&mut row.cells);
                }
            }
            BlockContent::Footnote {
                backref,
                marker_flat,
                children,
                ..
            } => {
                *backref = None;
                neutralize_flat(marker_flat);
                neutralize_blocks(children);
            }
            BlockContent::SourceBlock(children) => neutralize_blocks(children),
            BlockContent::Rule { .. }
            | BlockContent::Image { .. }
            | BlockContent::Hidden
            | BlockContent::Pending => {}
        }
    }
}

/// Lines fold flat coordinates only; the flat text's map is the only
/// source-coordinate carrier here.
fn neutralize_text(text: &mut TextBlock) {
    neutralize_flat(&mut text.flat);
}

fn neutralize_flat(text: &mut FlatText) {
    for (_, source) in &mut text.map {
        *source = 0;
    }
}

fn write_block(d: &mut Digest, block: &LaidBlock) {
    write_rect(d, block.rect);
    write_content(d, &block.content);
}

fn write_content(d: &mut Digest, content: &BlockContent) {
    match content {
        BlockContent::Paragraph(text) => {
            d.u8(tag::PARAGRAPH);
            write_text_block(d, text);
        }
        BlockContent::Heading { level, text } => {
            d.u8(tag::HEADING);
            d.u8(*level);
            write_text_block(d, text);
        }
        BlockContent::Code(code) | BlockContent::Html(code) => {
            d.u8(if matches!(content, BlockContent::Code(_)) {
                tag::CODE
            } else {
                tag::HTML
            });
            d.str(code.lang.as_deref().unwrap_or(""));
            write_text_block_lines(d, &code.rect, &code.lines);
        }
        BlockContent::List(list) => {
            d.u8(tag::LIST);
            d.usize(list.depth);
            d.usize(list.items.len());
            for item in &list.items {
                write_block(d, item);
            }
            d.usize(list.markers.len());
            for marker in &list.markers {
                write_line(d, marker);
            }
            write_text(d, &list.marker_flat);
            d.usize(list.checkboxes.len());
            for checkbox in &list.checkboxes {
                match checkbox {
                    None => d.u8(0),
                    Some(rect) => {
                        d.u8(1);
                        write_rect(d, *rect);
                    }
                }
            }
            for checked in &list.checkbox_checked {
                write_flag(d, *checked);
            }
        }
        BlockContent::Quote { border, children } => {
            d.u8(tag::QUOTE);
            write_rect(d, *border);
            d.usize(children.len());
            for child in children {
                write_block(d, child);
            }
        }
        BlockContent::Table(table) => write_table(d, table),
        BlockContent::Rule { line } => {
            d.u8(tag::RULE);
            write_rect(d, *line);
        }
        BlockContent::Image(image) => {
            d.u8(tag::IMAGE);
            write_rect(d, image.rect);
            d.str(&image.url);
            match image.intrinsic {
                None => d.u8(0),
                Some((w, h)) => {
                    d.u8(1);
                    d.u32(w);
                    d.u32(h);
                }
            }
        }
        BlockContent::Footnote {
            number,
            children,
            backref,
            marker,
            marker_flat,
        } => {
            d.u8(tag::FOOTNOTE);
            d.usize(*number);
            match backref {
                None => d.u8(0),
                Some(at) => d.usize(*at),
            }
            match marker {
                None => d.u8(0),
                Some(marker) => write_line(d, marker),
            }
            write_text(d, marker_flat);
            d.usize(children.len());
            for child in children {
                write_block(d, child);
            }
        }
        BlockContent::SourceBlock(children) => {
            d.u8(tag::SOURCE_BLOCK);
            d.usize(children.len());
            for child in children {
                write_block(d, child);
            }
        }
        BlockContent::Hidden => d.u8(tag::HIDDEN),
        BlockContent::Pending => d.u8(tag::PENDING),
    }
}

fn write_table(d: &mut Digest, table: &TableLayout) {
    d.u8(tag::TABLE);
    write_rect(d, table.rect);
    d.usize(table.columns.len());
    for column in &table.columns {
        d.f32(column.x);
        d.f32(column.width);
        d.u8(match column.align {
            rmark_doc::Alignment::None => 0,
            rmark_doc::Alignment::Left => 1,
            rmark_doc::Alignment::Center => 2,
            rmark_doc::Alignment::Right => 3,
        });
    }
    d.usize(table.rows.len());
    for row in &table.rows {
        write_rect(d, row.rect);
        write_flag(d, row.is_head);
        d.usize(row.cells.len());
        for cell in &row.cells {
            write_block(d, cell);
        }
    }
}

fn write_text_block(d: &mut Digest, text: &TextBlock) {
    write_rect(d, text.rect);
    d.f32(text.width);
    d.u8(match text.align {
        rmark_doc::Alignment::None => 0,
        rmark_doc::Alignment::Left => 1,
        rmark_doc::Alignment::Center => 2,
        rmark_doc::Alignment::Right => 3,
    });
    write_text_block_lines(d, &text.rect, &text.lines);
    write_text(d, &text.flat);
}

fn write_text_block_lines(
    d: &mut Digest,
    _block_rect: &crate::types::Rect,
    lines: &[crate::place::PlacedLine],
) {
    d.usize(lines.len());
    for line in lines {
        write_line(d, line);
    }
}

fn write_line(d: &mut Digest, line: &crate::place::PlacedLine) {
    write_rect(d, line.rect);
    d.f32(line.baseline);
    write_flag(d, line.hard_break);
    d.usize(line.runs.len());
    for run in &line.runs {
        d.u64(font_content_hash(&run.run.font.data));
        d.u32(run.run.font.index);
        d.f32(run.run.font_size);
        write_flag(d, run.synthetic_bold);
        write_style(d, &run.style);
        d.usize(run.run.glyphs.len());
        for glyph in &run.run.glyphs {
            d.u32(glyph.id);
            d.f32(glyph.x);
            d.f32(glyph.y);
            d.f32(glyph.advance);
        }
    }
    d.usize(line.cells.len());
    for cell in &line.cells {
        d.usize(cell.flat.start);
        d.usize(cell.flat.end);
        d.f32(cell.x);
        d.f32(cell.advance);
        write_style(d, &cell.style);
    }
}

fn write_text(d: &mut Digest, text: &crate::inline::FlatText) {
    d.str(&text.text);
    d.usize(text.runs.len());
    for run in &text.runs {
        d.usize(run.range.start);
        d.usize(run.range.end);
        write_style(d, &run.style);
    }
    d.usize(text.map.len());
    for (flat, source) in &text.map {
        d.usize(*flat);
        d.usize(*source);
    }
}
