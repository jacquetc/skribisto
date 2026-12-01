// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! From a [`ThemeSpec`] to the teksilo `Theme` a window is painted with.
//!
//! [`derive`](super::derive) is pure colour arithmetic over one palette. This
//! is the step around it that knows about the running design language: which
//! stock theme the colours go over, and how that theme is named.
//!
//! ## Under Fluent and macOS, the accent goes through the style first
//!
//! Those two paint part of their chrome (button fills, the glyph of a checked
//! box, a text field's own fill) from a palette of their own that sits beside
//! the tokens, and each can rebuild that palette around an accent. So a theme
//! that sets an accent starts from `light_with_accent` / `dark_with_accent`,
//! and its accent-coloured chrome follows. What those palettes hold besides
//! the accent (a text field's fill under macOS) stays the style's own: there
//! a theme's fields colour reaches lists and cards but not that fill.

use teksilo::prelude::Theme;
use teksilo::tokens::{Color, ColorTokens};

use super::derive::{derive, project_distraction_free};
use super::spec::{Appearance, Seed, ThemeSpec};
use crate::style::AppStyle;

/// What the `ThemeId` of every theme painted from the library starts with.
///
/// A prefix, because the id is also how teksilo says "this theme follows the
/// desktop" (`"system"`), and a writer's theme may be called exactly that.
pub const THEME_ID_PREFIX: &str = "skribisto-theme:";

/// The `ThemeId` a library theme is painted under.
pub fn theme_id(spec_id: &str) -> String {
    format!("{THEME_ID_PREFIX}{spec_id}")
}

/// A theme ready for a window.
#[derive(Debug, Clone)]
pub struct Painted {
    pub theme: Theme,
    /// The colours not painted as set (see [`derive`](super::derive), rule 4).
    pub floored: Vec<Seed>,
}

/// The design language's own theme `spec` is painted over.
pub(crate) fn base(style: AppStyle, appearance: Appearance, accent: Option<Color>) -> Theme {
    use teksilo::prelude::{fluent, macos};
    let dark = appearance.is_dark();
    match (style, accent) {
        (AppStyle::Fluent, Some(a)) if dark => fluent::dark_with_accent(a),
        (AppStyle::Fluent, Some(a)) => fluent::light_with_accent(a),
        (AppStyle::MacOs, Some(a)) if dark => macos::dark_with_accent(a),
        (AppStyle::MacOs, Some(a)) => macos::light_with_accent(a),
        _ => style.theme(dark),
    }
}

/// Paint `spec` for the interface, under `style`.
pub fn paint(spec: &ThemeSpec, style: AppStyle) -> Painted {
    let mut theme = base(style, spec.appearance, spec.seeds.get(Seed::Accent));
    let derived = derive(&spec.seeds, &theme.colors);
    theme.colors = derived.colors;
    Painted {
        theme: theme.with_id(theme_id(&spec.id)),
        floored: derived.floored,
    }
}

/// The palette of `spec` for the distraction-free surface, under `style`.
pub fn distraction_free_colors(spec: &ThemeSpec, style: AppStyle) -> ColorTokens {
    let mut colors = paint(spec, style).theme.colors;
    project_distraction_free(&mut colors);
    colors
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes::builtins::{SPACE_OPERA_ID, builtin, builtin_themes, default_for};
    use crate::themes::derive::stock;

    #[test]
    fn the_two_defaults_are_the_styles_own_themes_but_for_the_name() {
        for style in AppStyle::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let stock_theme = style.theme(appearance.is_dark());
                let painted = paint(&default_for(appearance), *style);
                assert!(painted.floored.is_empty());
                assert!(
                    painted.theme.colors == stock(&stock_theme.colors),
                    "{} {appearance:?}",
                    style.name()
                );
                // Everything that is not a colour is the style's, untouched.
                // (Token group by group: two builds of one Fluent theme do
                // not compare equal as wholes.)
                let (p, s) = (&painted.theme, &stock_theme);
                assert!(
                    p.appearance == s.appearance
                        && p.layout == s.layout
                        && p.typography == s.typography
                        && p.shape == s.shape
                        && p.motion == s.motion
                        && p.input == s.input,
                    "{} {appearance:?}",
                    style.name()
                );
                assert_eq!(painted.theme.is_dark(), appearance.is_dark());
            }
        }
    }

    #[test]
    fn a_painted_theme_is_named_after_its_spec_and_never_passes_for_system() {
        let mut spec = default_for(Appearance::Dark);
        spec.id = "system".into();
        let painted = paint(&spec, AppStyle::IntUi);
        assert_eq!(painted.theme.id.as_str(), "skribisto-theme:system");
        assert_eq!(
            crate::settings_keys::theme_mode_of(&painted.theme),
            crate::THEME_MODE_DARK
        );
    }

    #[test]
    fn every_shipped_theme_paints_under_every_style() {
        for spec in builtin_themes() {
            for style in AppStyle::ALL {
                let painted = paint(&spec, *style);
                assert_eq!(painted.theme.is_dark(), spec.appearance.is_dark());
                for (seed, color) in spec.seeds.iter() {
                    let c = &painted.theme.colors;
                    let got = match seed {
                        Seed::Background => c.surface_main,
                        Seed::Text => c.text_primary,
                        Seed::Accent => c.accent,
                        Seed::Page => c.editor_bg,
                        Seed::Ink => c.editor_fg,
                        Seed::CaretBand => c.editor_current_line_bg,
                        Seed::Panels => c.surface_raised,
                        Seed::Fields => c.surface_content,
                        Seed::SecondaryText => c.text_secondary,
                        Seed::Borders => c.border,
                        Seed::Link => c.text_link,
                        Seed::Error => c.text_error,
                    };
                    assert_eq!(got, color, "{} under {}: {seed:?}", spec.id, style.name());
                }
            }
        }
    }

    #[test]
    fn distraction_free_puts_the_page_and_the_ink_on_the_card() {
        let spec = builtin(SPACE_OPERA_ID).unwrap_or_else(|| default_for(Appearance::Dark));
        for style in AppStyle::ALL {
            let c = distraction_free_colors(&spec, *style);
            assert_eq!(c.surface_content, c.editor_bg);
            assert_eq!(c.text_primary, c.editor_fg);
            assert_eq!(Some(c.surface_main), spec.seeds.get(Seed::Background));
        }
    }
}
