// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a theme is told about its own colours.
//!
//! A **warning, never a refusal**. A writer who wants pale grey on cream for
//! an afternoon is not making a mistake the app should stop; they are making a
//! choice the app should be honest about. So a theme is saved and painted
//! whatever [`report`] says, and each line of the report comes with the nearest
//! colour of the same hue that would clear it.
//!
//! ## Only what the writer chose is judged
//!
//! A pair is reported when the theme *sets* the colour the pair is about. What
//! the derivation worked out is already held to the stock palette's own
//! standard (rule 3 of [`derive`](super::derive)), and the stock palettes miss
//! some of WCAG's figures themselves: reporting those would have a writer who
//! changed nothing but the background told off for a link colour they never
//! saw, with no way to act on it but to start setting colours they did not
//! come to set.
//!
//! The figures are WCAG 2.2's: 4.5:1 for text (SC 1.4.3), 3:1 for what is not
//! text but must be seen (SC 1.4.11).

use teksilo::tokens::{Color, ColorTokens};

use super::color::{lift, over};
use super::derive::{GRAPHIC_CONTRAST, TEXT_CONTRAST};
use super::spec::{Appearance, Seed, ThemeSpec};

/// Two colours that meet on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pair {
    /// The manuscript on its page: what a writer looks at for hours.
    InkOnPage,
    /// The manuscript on the band around the caret, which is the page under
    /// the very words being written.
    InkOnCaretBand,
    TextOnBackground,
    TextOnPanels,
    TextOnFields,
    /// Also the strip of distraction-free mode, which sits on the background.
    SecondaryTextOnBackground,
    SecondaryTextOnPanels,
    SecondaryTextOnFields,
    LinkOnBackground,
    LinkOnPage,
    ErrorOnBackground,
    /// The label of a button filled with the accent.
    TextOnAccent,
    /// The accent as a shape: a focus ring, a checked box, a selected tab.
    AccentOnBackground,
}

impl Pair {
    pub const ALL: [Pair; 13] = [
        Pair::InkOnPage,
        Pair::InkOnCaretBand,
        Pair::TextOnBackground,
        Pair::TextOnPanels,
        Pair::TextOnFields,
        Pair::SecondaryTextOnBackground,
        Pair::SecondaryTextOnPanels,
        Pair::SecondaryTextOnFields,
        Pair::LinkOnBackground,
        Pair::LinkOnPage,
        Pair::ErrorOnBackground,
        Pair::TextOnAccent,
        Pair::AccentOnBackground,
    ];

    /// The colour of the theme this pair is about: the one that has to be set
    /// for the pair to be reported, and the one a fix changes.
    pub const fn seed(self) -> Seed {
        match self {
            Pair::InkOnPage => Seed::Ink,
            Pair::InkOnCaretBand => Seed::CaretBand,
            Pair::TextOnBackground | Pair::TextOnPanels | Pair::TextOnFields => Seed::Text,
            Pair::SecondaryTextOnBackground
            | Pair::SecondaryTextOnPanels
            | Pair::SecondaryTextOnFields => Seed::SecondaryText,
            Pair::LinkOnBackground | Pair::LinkOnPage => Seed::Link,
            Pair::ErrorOnBackground => Seed::Error,
            Pair::TextOnAccent | Pair::AccentOnBackground => Seed::Accent,
        }
    }

    /// The least ratio the pair should have.
    pub const fn required(self) -> f32 {
        match self {
            Pair::AccentOnBackground => GRAPHIC_CONTRAST,
            _ => TEXT_CONTRAST,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
}

/// One pair, measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub pair: Pair,
    /// The two colours as painted, translucent ones flattened onto what is
    /// under them.
    pub foreground: Color,
    pub background: Color,
    pub ratio: f32,
    pub required: f32,
    /// What to set [`Pair::seed`] to so the pair clears: the nearest colour of
    /// the same hue that also keeps every other pair of that seed clear.
    /// `None` when the pair passes, or when no colour would do.
    pub fix: Option<Color>,
}

impl Check {
    pub fn verdict(&self) -> Verdict {
        if self.ratio >= self.required {
            Verdict::Pass
        } else {
            Verdict::Fail
        }
    }
}

/// What a theme is told.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// One entry per pair whose colour the theme sets, passing or not, in
    /// [`Pair::ALL`] order.
    pub checks: Vec<Check>,
    /// The theme calls itself light on a background that needs white text, or
    /// dark on one that needs black. Everything it leaves alone (scroll bars,
    /// veils, disabled text) then comes from the wrong palette.
    pub appearance_mismatch: bool,
}

impl Report {
    pub fn failures(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|c| c.verdict() == Verdict::Fail)
    }

    pub fn is_clear(&self) -> bool {
        !self.appearance_mismatch && self.failures().next().is_none()
    }
}

/// The two colours of `pair` in `colors`, as painted.
fn colors_of(pair: Pair, c: &ColorTokens) -> (Color, Color) {
    match pair {
        Pair::InkOnPage => (c.editor_fg, c.editor_bg),
        Pair::InkOnCaretBand => (c.editor_fg, over(c.editor_current_line_bg, c.editor_bg)),
        Pair::TextOnBackground => (c.text_primary, c.surface_main),
        Pair::TextOnPanels => (c.text_primary, c.surface_raised),
        Pair::TextOnFields => (c.text_primary, c.surface_content),
        Pair::SecondaryTextOnBackground => (c.text_secondary, c.surface_main),
        Pair::SecondaryTextOnPanels => (c.text_secondary, c.surface_raised),
        Pair::SecondaryTextOnFields => (c.text_secondary, c.surface_content),
        Pair::LinkOnBackground => (c.text_link, c.surface_main),
        Pair::LinkOnPage => (c.text_link, c.editor_bg),
        Pair::ErrorOnBackground => (c.text_error, c.surface_main),
        Pair::TextOnAccent => (c.text_on_accent, c.accent),
        Pair::AccentOnBackground => (c.accent, c.surface_main),
    }
}

/// The colour to set `seed` to so that all of its pairs clear, if one exists.
fn fix_for(seed: Seed, c: &ColorTokens) -> Option<Color> {
    let (current, against, required): (Color, Vec<Color>, f32) = match seed {
        Seed::Ink => (c.editor_fg, vec![c.editor_bg], TEXT_CONTRAST),
        // The band is moved, not the ink: it is the band the writer came to
        // set, and the ink has its own pair with the page.
        Seed::CaretBand => (
            over(c.editor_current_line_bg, c.editor_bg),
            vec![c.editor_fg],
            TEXT_CONTRAST,
        ),
        Seed::Text => (
            c.text_primary,
            vec![c.surface_main, c.surface_raised, c.surface_content],
            TEXT_CONTRAST,
        ),
        Seed::SecondaryText => (
            c.text_secondary,
            vec![c.surface_main, c.surface_raised, c.surface_content],
            TEXT_CONTRAST,
        ),
        Seed::Link => (
            c.text_link,
            vec![c.surface_main, c.editor_bg],
            TEXT_CONTRAST,
        ),
        Seed::Error => (c.text_error, vec![c.surface_main], TEXT_CONTRAST),
        // Seen against the window first. Its label is black or white,
        // whichever it carries better, and follows the accent by itself.
        Seed::Accent => (c.accent, vec![c.surface_main], GRAPHIC_CONTRAST),
        Seed::Background | Seed::Page | Seed::Panels | Seed::Fields | Seed::Borders => {
            return None;
        }
    };
    let fixed = lift(current, &against, required);
    let clears = against
        .iter()
        .all(|bg| fixed.contrast_ratio(*bg) >= required);
    (clears && fixed != current).then_some(fixed)
}

/// Measure `spec` as painted with `colors`, the palette derived from it.
pub fn report(spec: &ThemeSpec, colors: &ColorTokens) -> Report {
    let checks = Pair::ALL
        .into_iter()
        .filter(|pair| spec.seeds.is_set(pair.seed()))
        .map(|pair| {
            let (foreground, background) = colors_of(pair, colors);
            let ratio = foreground.contrast_ratio(background);
            let required = pair.required();
            let fix = if ratio < required {
                fix_for(pair.seed(), colors)
            } else {
                None
            };
            Check {
                pair,
                foreground,
                background,
                ratio,
                required,
                fix,
            }
        })
        .collect();
    Report {
        checks,
        appearance_mismatch: Appearance::suiting(colors.surface_main) != spec.appearance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::AppStyle;
    use crate::themes::color::{parse_hex, to_hex};
    use crate::themes::derive::derive;
    use crate::themes::spec::Seeds;

    fn hex(s: &str) -> Color {
        parse_hex(s).unwrap_or(Color::BLACK)
    }

    fn dark(seeds: Seeds) -> (ThemeSpec, ColorTokens) {
        let mut spec = ThemeSpec::new("t", "T", Appearance::Dark);
        spec.seeds = seeds;
        let colors = derive(&spec.seeds, &AppStyle::IntUi.dark().colors).colors;
        (spec, colors)
    }

    #[test]
    fn a_theme_that_sets_nothing_is_told_nothing() {
        for style in AppStyle::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let spec = ThemeSpec::new("t", "T", appearance);
                let colors = derive(&spec.seeds, &style.theme(appearance.is_dark()).colors).colors;
                let r = report(&spec, &colors);
                assert!(r.checks.is_empty() && r.is_clear(), "{}", style.name());
            }
        }
    }

    #[test]
    fn only_the_colours_that_are_set_are_judged() {
        let (spec, colors) = dark(Seeds::default().with(Seed::Background, hex("#313131")));
        assert!(report(&spec, &colors).checks.is_empty());

        let (spec, colors) = dark(Seeds::default().with(Seed::Ink, hex("#e2e2e2")));
        let pairs: Vec<Pair> = report(&spec, &colors)
            .checks
            .iter()
            .map(|c| c.pair)
            .collect();
        assert_eq!(pairs, vec![Pair::InkOnPage]);
    }

    #[test]
    fn the_original_space_opera_prose_is_reported_with_its_fix() {
        let (spec, colors) = dark(
            Seeds::default()
                .with(Seed::Page, hex("#6e6e6e"))
                .with(Seed::Ink, hex("#e2e2e2")),
        );
        let r = report(&spec, &colors);
        let check = &r.checks[0];
        assert_eq!(check.pair, Pair::InkOnPage);
        assert_eq!(check.verdict(), Verdict::Fail);
        assert!((check.ratio - 3.94).abs() < 0.01, "{}", check.ratio);
        assert_eq!(check.fix.map(to_hex).as_deref(), Some("#f1f1f1"));
        assert!(!r.is_clear());
    }

    #[test]
    fn a_fix_clears_every_pair_of_its_colour_at_once() {
        // Secondary text is read on three surfaces; a fix for one that broke
        // another would send the writer round in circles.
        let (mut spec, colors) = dark(
            Seeds::default()
                .with(Seed::Background, hex("#313131"))
                .with(Seed::Panels, hex("#4a4842"))
                .with(Seed::Fields, hex("#525252"))
                .with(Seed::SecondaryText, hex("#b1b1b1")),
        );
        let r = report(&spec, &colors);
        let failing: Vec<&Check> = r.failures().collect();
        assert!(!failing.is_empty());
        let fix = failing[0].fix;
        assert!(failing.iter().all(|c| c.fix == fix), "one colour, one fix");
        spec.seeds.set(Seed::SecondaryText, fix);
        let colors = derive(&spec.seeds, &AppStyle::IntUi.dark().colors).colors;
        assert!(report(&spec, &colors).is_clear());
    }

    #[test]
    fn applying_each_fix_in_turn_always_ends_clear() {
        let (mut spec, mut colors) = dark(
            Seeds::default()
                .with(Seed::Background, hex("#303030"))
                .with(Seed::Text, hex("#707070"))
                .with(Seed::SecondaryText, hex("#606060"))
                .with(Seed::Accent, hex("#3a3a3a"))
                .with(Seed::Page, hex("#585858"))
                .with(Seed::Ink, hex("#707070"))
                .with(Seed::CaretBand, hex("#707070"))
                .with(Seed::Link, hex("#404080"))
                .with(Seed::Error, hex("#602020")),
        );
        for _ in 0..Seed::ALL.len() {
            let r = report(&spec, &colors);
            let Some(check) = r.failures().next().cloned() else {
                break;
            };
            assert!(check.fix.is_some(), "{:?} has no fix", check.pair);
            spec.seeds.set(check.pair.seed(), check.fix);
            colors = derive(&spec.seeds, &AppStyle::IntUi.dark().colors).colors;
        }
        let r = report(&spec, &colors);
        assert!(r.is_clear(), "{:?}", r.failures().collect::<Vec<_>>());
    }

    #[test]
    fn a_pair_no_colour_can_clear_is_reported_without_a_fix() {
        // A link is read on the window and on the page. Between a near-black
        // window and a mid-grey page, nothing is 4.5:1 from both.
        let (spec, colors) = dark(
            Seeds::default()
                .with(Seed::Background, hex("#303030"))
                .with(Seed::Page, hex("#808080"))
                .with(Seed::Link, hex("#404080")),
        );
        let r = report(&spec, &colors);
        let failing: Vec<&Check> = r.failures().collect();
        assert!(!failing.is_empty());
        assert!(failing.iter().all(|c| c.fix.is_none()));
    }

    #[test]
    fn a_translucent_band_is_judged_as_the_eye_sees_it() {
        // Nearly opaque white over a light page under dark ink is fine; the
        // same white, scored as though opaque over a dark page, would not be.
        let (spec, colors) = dark(
            Seeds::default()
                .with(Seed::Page, hex("#1e2126"))
                .with(Seed::Ink, hex("#dfe3e8"))
                .with(Seed::CaretBand, hex("#ffffff14")),
        );
        let r = report(&spec, &colors);
        let band = r.checks.iter().find(|c| c.pair == Pair::InkOnCaretBand);
        assert!(band.is_some_and(|c| c.verdict() == Verdict::Pass && c.background.a() == 1.0));
    }

    #[test]
    fn a_light_theme_on_a_dark_background_is_told_so() {
        let mut spec = ThemeSpec::new("t", "T", Appearance::Light);
        spec.seeds.set(Seed::Background, Some(hex("#202020")));
        let colors = derive(&spec.seeds, &AppStyle::IntUi.light().colors).colors;
        let r = report(&spec, &colors);
        assert!(r.appearance_mismatch && !r.is_clear());
        spec.appearance = Appearance::Dark;
        let colors = derive(&spec.seeds, &AppStyle::IntUi.dark().colors).colors;
        assert!(!report(&spec, &colors).appearance_mismatch);
    }

    #[test]
    fn every_pair_names_a_colour_a_fix_can_change() {
        let c = AppStyle::IntUi.dark().colors;
        for pair in Pair::ALL {
            // A seed with pairs must be one `fix_for` knows how to move.
            let known = !matches!(
                pair.seed(),
                Seed::Background | Seed::Page | Seed::Panels | Seed::Fields | Seed::Borders
            );
            assert!(known, "{pair:?}");
            let (fg, bg) = colors_of(pair, &c);
            assert_eq!(bg.a(), 1.0, "{pair:?} is measured on an opaque background");
            let _ = fg;
        }
    }
}
