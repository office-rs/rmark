//! PDF export (Plan G): the deterministic export engine and `to_pdf`
//! pipeline ([`engine`]) plus the ported Scene→krilla sink ([`sink`]),
//! behind the `pdf-export` feature (default on). If the feature is off,
//! this module does not exist and rmark-export stays krilla-free.

pub mod engine;
pub mod sink;

pub use engine::{
    to_pdf, to_pdf_with_warnings, ExportEngine, ExportError, ExportWarning, ImagePolicy, PdfOptions,
};
pub use sink::PageScene;

// The option types a host needs to BUILD `PdfOptions`, re-exported so
// hosts stay behind this facade (they never name rmark-layout or
// rmark-parser — the layer table forbids the layout reach-around).
pub use rmark_layout::{Margins, PageSize, PageSpec};
pub use rmark_parser::ParseOptions;

#[cfg(test)]
#[path = "spike_tests.rs"]
mod spike_tests;
