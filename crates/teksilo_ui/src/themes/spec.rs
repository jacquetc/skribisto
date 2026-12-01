// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a theme **is**: a light or dark appearance and a handful of colours,
//! each of them optional.
//!
//! A colour a theme does not set is worked out from the ones it does, over the
//! running design language's own light or dark palette (see
//! [`derive`](super::derive)). So a theme with no colour at all is exactly that
//! palette, and a theme setting three colours is a complete one.
//!
//! ## Why colours have their own names here
//!
//! A theme names what a writer sees (`page`, `ink`, `panels`), never one of
//! teksilo's 74 tokens. A file keyed on token names would break the day teksilo
//! renames one, and would ask a writer to tell `surface_container_raised` from
//! `surface_raised`. The mapping from the twelve names to the tokens is code,
//! in one table, and can follow the framework without touching a saved theme.

use teksilo::tokens::Color;

/// Whether a theme is a light or a dark one.
///
/// It decides which of the design language's two palettes everything the theme
/// leaves alone comes from (scroll bars, veils, disabled text), and which of
/// the two interface slots the theme can fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

impl Appearance {
    pub const fn is_dark(self) -> bool {
        matches!(self, Appearance::Dark)
    }

    /// The word a theme file stores.
    pub const fn key(self) -> &'static str {
        match self {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "light" => Some(Appearance::Light),
            "dark" => Some(Appearance::Dark),
            _ => None,
        }
    }

    /// The appearance a background of this colour belongs to: dark when white
    /// text reads better on it than black.
    pub fn suiting(background: Color) -> Self {
        if background.with_alpha(1.0).best_contrast_text() == Color::WHITE {
            Appearance::Dark
        } else {
            Appearance::Light
        }
    }
}

/// One of the colours a theme may set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Seed {
    /// Behind everything: the window, and the margin in distraction-free mode.
    Background,
    /// Labels, titles and icons.
    Text,
    /// Buttons that matter, the focus ring, what is selected.
    Accent,
    /// The page the manuscript is written on.
    Page,
    /// The manuscript's own text, and its caret.
    Ink,
    /// The band shaded around the caret while writing.
    CaretBand,
    /// The title bar, the toolbars and the menus.
    Panels,
    /// Lists, text fields and cards.
    Fields,
    /// Captions, hints and the readouts of the status bar.
    SecondaryText,
    /// The lines between things, and around fields.
    Borders,
    /// Links.
    Link,
    /// Errors, and the underline of a spelling mistake.
    Error,
}

impl Seed {
    /// Every colour, the six a theme is usually made of first.
    pub const ALL: [Seed; 12] = [
        Seed::Background,
        Seed::Text,
        Seed::Accent,
        Seed::Page,
        Seed::Ink,
        Seed::CaretBand,
        Seed::Panels,
        Seed::Fields,
        Seed::SecondaryText,
        Seed::Borders,
        Seed::Link,
        Seed::Error,
    ];

    /// The six the editor shows first.
    pub const BASIC: [Seed; 6] = [
        Seed::Background,
        Seed::Text,
        Seed::Accent,
        Seed::Page,
        Seed::Ink,
        Seed::CaretBand,
    ];

    /// The six behind "More colours".
    pub const MORE: [Seed; 6] = [
        Seed::Panels,
        Seed::Fields,
        Seed::SecondaryText,
        Seed::Borders,
        Seed::Link,
        Seed::Error,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    /// The name a theme file stores this colour under. A compatibility
    /// promise: renaming one orphans the colour in every saved theme.
    pub const fn key(self) -> &'static str {
        match self {
            Seed::Background => "background",
            Seed::Text => "text",
            Seed::Accent => "accent",
            Seed::Page => "page",
            Seed::Ink => "ink",
            Seed::CaretBand => "caret_band",
            Seed::Panels => "panels",
            Seed::Fields => "fields",
            Seed::SecondaryText => "secondary_text",
            Seed::Borders => "borders",
            Seed::Link => "link",
            Seed::Error => "error",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Seed::ALL.into_iter().find(|s| s.key() == key)
    }

    /// Whether the colour may be translucent. Only the caret band: it lies
    /// behind the text on a page the theme already fixes, so letting the page
    /// show through is a real choice. Everywhere else a translucent colour
    /// has no fixed look, and no contrast that can be promised.
    pub const fn allows_alpha(self) -> bool {
        matches!(self, Seed::CaretBand)
    }
}

/// The colours a theme sets. Each is there or it is not.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Seeds([Option<Color>; 12]);

impl Seeds {
    pub fn get(&self, seed: Seed) -> Option<Color> {
        self.0[seed.index()]
    }

    /// Set or clear a colour. A translucent colour is made opaque where the
    /// seed does not [allow](Seed::allows_alpha) one.
    pub fn set(&mut self, seed: Seed, color: Option<Color>) {
        self.0[seed.index()] = color.map(|c| {
            let c = if seed.allows_alpha() {
                c
            } else {
                c.with_alpha(1.0)
            };
            super::color::quantize(c)
        });
    }

    /// Builder form of [`set`](Self::set), for the shipped themes and tests.
    pub fn with(mut self, seed: Seed, color: Color) -> Self {
        self.set(seed, Some(color));
        self
    }

    pub fn is_set(&self, seed: Seed) -> bool {
        self.get(seed).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// The colours that are set, in [`Seed::ALL`] order.
    pub fn iter(&self) -> impl Iterator<Item = (Seed, Color)> + '_ {
        Seed::ALL
            .into_iter()
            .filter_map(|s| self.get(s).map(|c| (s, c)))
    }
}

/// One theme: a shipped one, or one of the writer's.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeSpec {
    /// What settings and files name the theme by. Never shown.
    pub id: String,
    /// The name as typed. A shipped theme is shown through
    /// [`display_name`](Self::display_name) instead.
    pub name: String,
    /// Shipped with the app: read-only, duplicated to be edited. Never read
    /// from a file, so no file can pass one of its themes off as shipped.
    pub builtin: bool,
    /// The id of the theme this one was duplicated from, when it was.
    pub source: Option<String>,
    pub appearance: Appearance,
    pub seeds: Seeds,
}

impl ThemeSpec {
    /// A theme of the writer's with no colour set.
    pub fn new(id: impl Into<String>, name: impl Into<String>, appearance: Appearance) -> Self {
        ThemeSpec {
            id: id.into(),
            name: name.into(),
            builtin: false,
            source: None,
            appearance,
            seeds: Seeds::default(),
        }
    }

    /// The theme's name on screen. A shipped theme named by a common word
    /// (Light, Paper) is named in the interface language; one with a name of
    /// its own (Space Opera) keeps it; a writer's theme is shown as typed.
    pub fn display_name(&self) -> teksilo::i18n::LocalizedString {
        use teksilo::prelude::*;
        if !self.builtin {
            return lit!(self.name.clone());
        }
        match self.id.as_str() {
            super::builtins::LIGHT_ID => tr!(settings_theme_light()),
            super::builtins::DARK_ID => tr!(settings_theme_dark()),
            "paper" => tr!(df_theme_paper()),
            "sepia" => tr!(df_theme_sepia()),
            "night" => tr!(df_theme_night()),
            "high-contrast" => tr!(df_theme_high_contrast()),
            "midnight" => tr!(df_theme_midnight()),
            _ => lit!(self.name.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_seed_has_its_own_key_and_reads_back() {
        let keys: HashSet<_> = Seed::ALL.iter().map(|s| s.key()).collect();
        assert_eq!(keys.len(), Seed::ALL.len());
        for seed in Seed::ALL {
            assert_eq!(Seed::from_key(seed.key()), Some(seed));
        }
        assert_eq!(Seed::from_key("surface_main"), None);
    }

    #[test]
    fn the_two_groups_make_up_the_whole_list_once() {
        let mut shown: Vec<Seed> = Seed::BASIC.into_iter().chain(Seed::MORE).collect();
        assert_eq!(shown, Seed::ALL.to_vec());
        shown.dedup();
        assert_eq!(shown.len(), Seed::ALL.len());
        // `index` is the position in `ALL`: the array in `Seeds` relies on it.
        for (i, seed) in Seed::ALL.into_iter().enumerate() {
            assert_eq!(seed.index(), i);
        }
    }

    #[test]
    fn only_the_caret_band_keeps_its_alpha() {
        let veil = Color::from_hex("#11223380");
        let mut seeds = Seeds::default();
        for seed in Seed::ALL {
            seeds.set(seed, Some(veil));
            let stored = seeds.get(seed).map(|c| c.a());
            if seed.allows_alpha() {
                assert!(stored.is_some_and(|a| a < 1.0), "{seed:?}");
            } else {
                assert_eq!(stored, Some(1.0), "{seed:?}");
            }
        }
    }

    #[test]
    fn seeds_start_empty_and_clear_back_to_empty() {
        let mut seeds = Seeds::default();
        assert!(seeds.is_empty());
        seeds.set(Seed::Page, Some(Color::WHITE));
        assert!(!seeds.is_empty() && seeds.is_set(Seed::Page));
        assert_eq!(seeds.iter().count(), 1);
        seeds.set(Seed::Page, None);
        assert!(seeds.is_empty());
    }

    #[test]
    fn the_appearance_suiting_a_background_is_the_one_its_text_needs() {
        assert_eq!(
            Appearance::suiting(Color::from_hex("#313131")),
            Appearance::Dark
        );
        assert_eq!(
            Appearance::suiting(Color::from_hex("#fdfdfb")),
            Appearance::Light
        );
        for a in [Appearance::Light, Appearance::Dark] {
            assert_eq!(Appearance::from_key(a.key()), Some(a));
        }
        assert_eq!(Appearance::from_key("Dark"), None);
    }
}
