// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The QR code of a payload, as a matrix of modules each front end draws as
//! rectangles.

use crate::LinkError;
use qrcode::{Color, EcLevel, QrCode};

/// A QR code: `width` modules a side, `modules` row by row from the top left,
/// `true` for a dark module. No quiet zone: a drawer leaves four light modules
/// around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    pub width: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    /// The QR code of `text`, at error-correction level M (15 %): a code on a
    /// screen is read from a few centimetres, rarely damaged.
    pub fn of(text: &str) -> Result<Self, LinkError> {
        let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)
            .map_err(|e| LinkError::Noise(format!("drawing the QR code: {e}")))?;
        let width = code.width();
        let modules = code
            .to_colors()
            .into_iter()
            .map(|c| c == Color::Dark)
            .collect();
        Ok(QrMatrix { width, modules })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_payload_gives_a_square_with_its_finder_patterns() {
        let qr = QrMatrix::of(&"skribisto-link:1?".repeat(7)).unwrap();
        assert_eq!(qr.modules.len(), qr.width * qr.width);
        assert!(qr.width >= 21 && (qr.width - 17).is_multiple_of(4));
        // The top-left finder pattern: a dark ring of seven, a light ring, a dark
        // core of three.
        let at = |x: usize, y: usize| qr.modules[y * qr.width + x];
        for i in 0..7 {
            assert!(at(i, 0) && at(0, i) && at(i, 6) && at(6, i));
        }
        assert!(!at(1, 1) && !at(5, 5));
        assert!(at(3, 3));
    }
}
