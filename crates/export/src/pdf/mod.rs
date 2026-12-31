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

#[cfg(test)]
#[path = "spike_tests.rs"]
mod spike_tests;
