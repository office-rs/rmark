//! Host-side file services: the file session (open/save/save-as,
//! autosave, watcher, external change), the image base derivation, and
//! the PDF export job (Plan G task 6).
pub mod document_io;
pub mod export_pdf;
pub mod file_session;
