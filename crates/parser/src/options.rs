//! Parse options: which pulldown-cmark extensions are on. Defaults enable
//! the GFM set rmark renders (tables, strikethrough, task lists, footnotes,
//! both frontmatter styles); heading attributes stay off so ids always come
//! from our own GitHub-style slugs unless a caller opts in.

use pulldown_cmark::Options;

/// Which markdown extensions the parser accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOptions {
    pub tables: bool,
    pub strikethrough: bool,
    pub tasklists: bool,
    pub footnotes: bool,
    pub frontmatter: bool,
    pub heading_attributes: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        ParseOptions {
            tables: true,
            strikethrough: true,
            tasklists: true,
            footnotes: true,
            frontmatter: true,
            heading_attributes: false,
        }
    }
}

impl ParseOptions {
    /// The pulldown-cmark option bits matching these switches.
    pub fn pulldown(&self) -> Options {
        let mut opts = Options::empty();
        if self.tables {
            opts.insert(Options::ENABLE_TABLES);
        }
        if self.strikethrough {
            opts.insert(Options::ENABLE_STRIKETHROUGH);
        }
        if self.tasklists {
            opts.insert(Options::ENABLE_TASKLISTS);
        }
        if self.footnotes {
            opts.insert(Options::ENABLE_FOOTNOTES);
        }
        if self.frontmatter {
            opts.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
            opts.insert(Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS);
        }
        if self.heading_attributes {
            opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
        }
        opts
    }
}
