//! GitHub-style light/dark defaults. Colors are GitHub Primer values; the
//! two sets differ only in colors — sizes, spacing, fonts and layout are
//! shared.

use crate::tokens::{
    CodeColors, Color, Colors, Fonts, LayoutTokens, LineHeights, Sizes, Spacing, Theme,
};

fn shared_fonts() -> Fonts {
    Fonts {
        body: [
            "Noto Sans",
            "Segoe UI",
            "Helvetica Neue",
            "Arial",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        heading: Vec::new(),
        code: [
            "Noto Sans Mono",
            "Cascadia Code",
            "Consolas",
            "Menlo",
            "DejaVu Sans Mono",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
    }
}

fn shared_sizes() -> Sizes {
    Sizes {
        base: 16.0,
        heading: [32.0, 24.0, 20.0, 18.0, 16.0, 16.0],
        code: 14.0,
        small: 13.0,
    }
}

fn shared_line_heights() -> LineHeights {
    LineHeights {
        body: 1.5,
        heading: 1.25,
        code: 1.4,
    }
}

fn shared_spacing() -> Spacing {
    Spacing {
        paragraph: 16.0,
        heading_top: [24.0, 24.0, 24.0, 16.0, 16.0, 16.0],
        heading_bottom: [16.0, 16.0, 16.0, 8.0, 8.0, 8.0],
        list_indent: 28.0,
        list_item_gap_tight: 2.0,
        list_item_gap_loose: 16.0,
        blockquote_indent: 16.0,
        blockquote_border_width: 4.0,
        code_padding: 12.0,
        code_block_radius: 6.0,
        code_inline_padding_x: 4.0,
        table_cell_padding_x: 12.0,
        table_cell_padding_y: 6.0,
        table_border_width: 1.0,
        hr_margin: 24.0,
        image_placeholder_width: 320.0,
        image_placeholder_height: 180.0,
        checkbox_size: 16.0,
        footnote_scale: 0.75,
    }
}

fn shared_layout() -> LayoutTokens {
    LayoutTokens {
        max_content_width: 860.0,
        viewport_padding: 24.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn code_colors(
    keyword: &str,
    string: &str,
    comment: &str,
    number: &str,
    function: &str,
    type_: &str,
    operator: &str,
    punctuation: &str,
    constant: &str,
    variable: &str,
) -> CodeColors {
    CodeColors {
        keyword: Color::from_hex(keyword),
        string: Color::from_hex(string),
        comment: Color::from_hex(comment),
        number: Color::from_hex(number),
        function: Color::from_hex(function),
        type_: Color::from_hex(type_),
        operator: Color::from_hex(operator),
        punctuation: Color::from_hex(punctuation),
        constant: Color::from_hex(constant),
        variable: Color::from_hex(variable),
    }
}

/// GitHub Primer light.
pub fn light() -> Theme {
    Theme {
        fonts: shared_fonts(),
        sizes: shared_sizes(),
        line_heights: shared_line_heights(),
        spacing: shared_spacing(),
        layout: shared_layout(),
        colors: Colors {
            bg: Color::from_hex("#ffffff"),
            text: Color::from_hex("#1f2328"),
            muted: Color::from_hex("#656d76"),
            heading: Color::from_hex("#1f2328"),
            link: Color::from_hex("#0969da"),
            code_text: Color::from_hex("#1f2328"),
            code_bg: Color::from_hex("#f6f8fa"),
            quote_border: Color::from_hex("#d0d7de"),
            quote_text: Color::from_hex("#59636e"),
            table_border: Color::from_hex("#d0d7de"),
            table_header_bg: Color::from_hex("#f6f8fa"),
            hr: Color::from_hex("#d0d7de"),
            selection: Color {
                r: 173,
                g: 214,
                b: 255,
                a: 128,
            },
            scrollbar_thumb: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 77,
            },
            scrollbar_track: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            },
            image_placeholder_bg: Color::from_hex("#f6f8fa"),
            image_placeholder_border: Color::from_hex("#d0d7de"),
            checkbox_border: Color::from_hex("#d0d7de"),
        },
        code: code_colors(
            "#cf222e", "#0a3069", "#6e7781", "#0550ae", "#8250df", "#953800", "#cf222e",
            "#1f2328", "#0550ae", "#953800",
        ),
    }
}

/// GitHub Primer dark.
pub fn dark() -> Theme {
    Theme {
        fonts: shared_fonts(),
        sizes: shared_sizes(),
        line_heights: shared_line_heights(),
        spacing: shared_spacing(),
        layout: shared_layout(),
        colors: Colors {
            bg: Color::from_hex("#0d1117"),
            text: Color::from_hex("#e6edf3"),
            muted: Color::from_hex("#8d96a0"),
            heading: Color::from_hex("#e6edf3"),
            link: Color::from_hex("#4493f8"),
            code_text: Color::from_hex("#e6edf3"),
            code_bg: Color::from_hex("#161b22"),
            quote_border: Color::from_hex("#3d444d"),
            quote_text: Color::from_hex("#9198a1"),
            table_border: Color::from_hex("#3d444d"),
            table_header_bg: Color::from_hex("#161b22"),
            hr: Color::from_hex("#3d444d"),
            selection: Color {
                r: 31,
                g: 111,
                b: 235,
                a: 102,
            },
            scrollbar_thumb: Color {
                r: 255,
                g: 255,
                b: 255,
                a: 77,
            },
            scrollbar_track: Color {
                r: 255,
                g: 255,
                b: 255,
                a: 0,
            },
            image_placeholder_bg: Color::from_hex("#161b22"),
            image_placeholder_border: Color::from_hex("#3d444d"),
            checkbox_border: Color::from_hex("#3d444d"),
        },
        code: code_colors(
            "#ff7b72", "#a5d6ff", "#8b949e", "#79c0ff", "#d2a8ff", "#ffa657", "#ff7b72",
            "#e6edf3", "#79c0ff", "#ffa657",
        ),
    }
}
