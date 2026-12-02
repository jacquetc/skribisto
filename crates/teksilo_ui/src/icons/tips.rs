// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Icons for the status bar's tip. Line-style, `stroke="currentColor"`, on the
//! 16 px grid the other status-bar glyphs use, so they follow the theme. `res!`
//! embeds each asset at compile time and needs a literal path per call site, so
//! there is one function per icon.
//!
//! None of the four points left or right. A "next" chevron would have to be
//! mirrored for Arabic and Hebrew, and nothing in this crate mirrors an icon.

use teksilo::res;
use teksilo::widgets::IconWidget;

/// What marks the sentence as a tip: a light bulb.
pub fn bulb() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/tips/bulb.svg"))
}

/// Another tip: a turning arrow.
pub fn another() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/tips/another.svg"))
}

/// Show me what the tip is about: an eye.
pub fn show() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/tips/show.svg"))
}

/// Hide the tip: a cross.
pub fn hide() -> IconWidget {
    IconWidget::from_svg_icon(res!("assets/icons/tips/hide.svg"))
}
