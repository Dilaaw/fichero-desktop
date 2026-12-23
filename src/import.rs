//! Conversion des documents en pages prêtes pour la tête d'impression.

#[cfg_attr(target_os = "macos", path = "import/mac.rs")]
#[cfg_attr(windows, path = "import/windows.rs")]
mod system;
pub use system::{fonts, image, pdf, text_document};

/// 8 points par millimètre, exprimés en points par point typographique.
const SCALE: f64 = 8.0 * 25.4 / 72.0;
const MAX_SIDE: f64 = 12000.0;
const MM: f64 = 72.0 / 25.4;
/// Plus longue page de texte sur un rouleau, en millimètres.
const LONGEST: f64 = 700.0;

pub struct Sheet {
    pub png: Vec<u8>,
    pub width_mm: f64,
    pub height_mm: f64,
}

#[derive(Debug, PartialEq)]
pub enum Error {
    Locked,
    /// Document Word, RTF ou OpenDocument : seul le Mac sait les mettre en page.
    Word,
    Unreadable,
}

#[cfg(test)]
mod tests {
    #[test]
    fn system_fonts_are_listed() {
        assert!(super::fonts().iter().any(|f| f == "Arial"));
    }

    #[cfg(windows)]
    #[test]
    fn word_documents_are_named_as_such() {
        assert!(matches!(super::text_document(b"PK\x03\x04", (210.0, 297.0)), Err(super::Error::Word)));
    }
}
