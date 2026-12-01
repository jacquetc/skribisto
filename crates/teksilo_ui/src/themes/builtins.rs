// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The themes the app ships.
//!
//! Values in Rust, like the export presets and the tag presets: they cannot
//! fail to parse, and a test reads every one of them for contrast. They are
//! read-only on screen; a writer duplicates one to change it.
//!
//! ## Ids
//!
//! The five themes distraction-free mode has shipped since 3.0 keep their bare
//! ids (`paper`, `night`…): `editor.distraction_free.theme` holds them in
//! every installation. Everything added since is under `skribisto.`, because a
//! theme a writer made or imported before this library existed may be called
//! `light` or `dark` already.
//!
//! ## The three from Skribisto 1
//!
//! Space Opera, Snowblind and The Answer to Snowblind come from the QML
//! Skribisto of 2020 to 2022 (`src/app/themes/*.json` at `7aae0d284`), carried
//! over colour for colour where a colour still has a place, and **tuned** where
//! the original missed WCAG AA. Each departure is listed beside its theme and
//! pinned by `the_skribisto_1_themes_differ_from_their_files_only_where_listed`.
//! What was not carried over at all: the buttons' own background (buttons have
//! no colour role of their own now), the page toolbar (there is none), the
//! spelling colour (it was black, and the error colour also paints error text,
//! which black on a dark window would hide), the find colour (find follows the
//! accent) and the minimap's.

use teksilo::tokens::Color;

use super::spec::{Appearance, Seed, Seeds, ThemeSpec};

/// The design language's own light palette, untouched.
pub const LIGHT_ID: &str = "skribisto.light";
/// The design language's own dark palette, untouched.
pub const DARK_ID: &str = "skribisto.dark";
pub const SPACE_OPERA_ID: &str = "skribisto.space-opera";
pub const SNOWBLIND_ID: &str = "skribisto.snowblind";
pub const ANSWER_TO_SNOWBLIND_ID: &str = "skribisto.answer-to-snowblind";
/// What distraction-free mode uses until the writer picks another.
pub const DISTRACTION_FREE_DEFAULT_ID: &str = "paper";

fn theme(id: &str, name: &str, appearance: Appearance, colors: &[(Seed, &str)]) -> ThemeSpec {
    let mut seeds = Seeds::default();
    for (seed, hex) in colors {
        // `from_hex` on a literal: the test below reads every one back
        // through the strict parser, so a typo cannot ship as black.
        seeds.set(*seed, Some(Color::from_hex(hex)));
    }
    ThemeSpec {
        id: id.to_string(),
        name: name.to_string(),
        builtin: true,
        source: None,
        appearance,
        seeds,
    }
}

/// A seed and its colour as written, in hex.
type Written = (Seed, &'static str);

/// One shipped theme as written: id, name, appearance and colours.
type Shipped = (&'static str, &'static str, Appearance, Vec<Written>);

/// The colours of every shipped theme, as written. Kept apart from
/// [`builtin_themes`] so a test can read the literals themselves.
fn table() -> Vec<Shipped> {
    use Appearance::{Dark, Light};
    use Seed::*;
    vec![
        (LIGHT_ID, "Light", Light, vec![]),
        (DARK_ID, "Dark", Dark, vec![]),
        // Skribisto 1's dark grey theme with an orange accent, on a page
        // lighter than the window around it.
        //   page           #6e6e6e → #5f5f5f  (the text was 3.94:1 on it, now
        //                  4.93). The page is darkened and the text kept as
        //                  it was: lightening the text to near white instead
        //                  read as glare on a mid-grey sheet.
        //   secondary text #b1b1b1 → #c5c5c5  (3.64:1 on the lists, now 4.53)
        //   links          added:    #ffd98a  (4.73:1 on the page). The file
        //                  set none, and the colour worked out from the accent
        //                  came out almost white.
        (
            SPACE_OPERA_ID,
            "Space Opera",
            Dark,
            vec![
                (Background, "#313131"),
                (Text, "#e2e2e2"),
                (Accent, "#b56c17"),
                (Page, "#5f5f5f"),
                (Ink, "#e2e2e2"),
                (Panels, "#4a4842"),
                (Fields, "#525252"),
                (SecondaryText, "#c5c5c5"),
                (Borders, "#9a9996"),
                (Link, "#ffd98a"),
            ],
        ),
        // White on white with a pale teal: the brightest of the three.
        //   accent  #8bcecb → #489592  (1.78:1 on white, now 3.5; the
        //           original teal could not be told from the page)
        //   borders #83d9d0 kept: a line between things carries no meaning
        //           of its own, and the fields get their edge from the accent
        //           family when focused
        (
            SNOWBLIND_ID,
            "Snowblind",
            Light,
            vec![
                (Background, "#ffffff"),
                (Text, "#000000"),
                (Accent, "#489592"),
                (Page, "#ffffff"),
                (Ink, "#000000"),
                (Panels, "#b2d9d7"),
                (Fields, "#fbfbfb"),
                (Borders, "#83d9d0"),
            ],
        ),
        // Space Opera's window around a page darker than it.
        //   secondary text #b1b1b1 → #c5c5c5  (as in Space Opera)
        (
            ANSWER_TO_SNOWBLIND_ID,
            "The Answer to Snowblind",
            Dark,
            vec![
                (Background, "#313131"),
                (Text, "#e2e2e2"),
                (Accent, "#b56c17"),
                (Page, "#282525"),
                (Ink, "#deddda"),
                (Panels, "#4a4842"),
                (Fields, "#525252"),
                (SecondaryText, "#c5c5c5"),
                (Borders, "#9a9996"),
            ],
        ),
        // The five distraction-free mode has always shipped. Each states its
        // caret band outright: a shipped theme says what it means, and is
        // checked saying it.
        //
        // Paper: a near-white page on a soft grey margin, the closest to the
        // docked editor. Its band is warm and a touch darker than the page;
        // the docked editor's pale yellow is lighter than this page and would
        // not show on it.
        (
            "paper",
            "Paper",
            Light,
            vec![
                (Background, "#e8e6e1"),
                (Page, "#fdfdfb"),
                (Ink, "#1f1f1d"),
                (SecondaryText, "#5c5a55"),
                (CaretBand, "#f1eddd"),
            ],
        ),
        // Sepia: warm and low in blue, for long sessions. The secondary text
        // is darker than it looks like it needs to be, because it is read on
        // the margin, the darker of the two surfaces.
        (
            "sepia",
            "Sepia",
            Light,
            vec![
                (Background, "#ddd0b8"),
                (Page, "#f5ead6"),
                (Ink, "#3b3020"),
                (SecondaryText, "#5c4a30"),
                (CaretBand, "#e8d8b8"),
            ],
        ),
        // Night: dark without being black on black, a slate page so the text
        // has an edge. The band is the lighter of the two, or it would merge
        // with the margin the page floats on.
        (
            "night",
            "Night",
            Dark,
            vec![
                (Background, "#14161a"),
                (Page, "#1e2126"),
                (Ink, "#dfe3e8"),
                (SecondaryText, "#98a0aa"),
                (CaretBand, "#2b3038"),
            ],
        ),
        // High contrast: for tired eyes and bright rooms.
        (
            "high-contrast",
            "High contrast",
            Light,
            vec![
                (Background, "#cfcfcf"),
                (Page, "#ffffff"),
                (Ink, "#000000"),
                (SecondaryText, "#2b2b2b"),
                (CaretBand, "#d8d8d8"),
            ],
        ),
        // Midnight: the dark counterpart of High contrast.
        (
            "midnight",
            "Midnight",
            Dark,
            vec![
                (Background, "#000000"),
                (Page, "#0b0b0c"),
                (Ink, "#f2f2f2"),
                (SecondaryText, "#bdbdbd"),
                (CaretBand, "#22222a"),
            ],
        ),
    ]
}

/// The shipped themes, in the order every list shows them.
pub fn builtin_themes() -> Vec<ThemeSpec> {
    table()
        .into_iter()
        .map(|(id, name, appearance, colors)| theme(id, name, appearance, &colors))
        .collect()
}

/// The shipped theme with this id.
pub fn builtin(id: &str) -> Option<ThemeSpec> {
    builtin_themes().into_iter().find(|t| t.id == id)
}

pub fn is_builtin(id: &str) -> bool {
    table().iter().any(|(known, ..)| *known == id)
}

/// The shipped theme an interface slot falls back to.
pub fn default_for(appearance: Appearance) -> ThemeSpec {
    let (id, name) = match appearance {
        Appearance::Light => (LIGHT_ID, "Light"),
        Appearance::Dark => (DARK_ID, "Dark"),
    };
    theme(id, name, appearance, &[])
}

/// The id of the shipped theme an interface slot falls back to.
pub const fn default_id_for(appearance: Appearance) -> &'static str {
    match appearance {
        Appearance::Light => LIGHT_ID,
        Appearance::Dark => DARK_ID,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::AppStyle;
    use crate::themes::color::{parse_hex, to_hex};
    use crate::themes::contrast::{Verdict, report};
    use crate::themes::derive::derive;
    use std::collections::HashSet;

    #[test]
    fn every_literal_is_a_real_colour() {
        for (id, _, _, colors) in table() {
            for (seed, hex) in colors {
                let parsed = parse_hex(hex);
                assert!(parsed.is_some(), "{id}: {seed:?} = {hex:?}");
                assert_eq!(parsed.map(to_hex).as_deref(), Some(hex), "{id}: {seed:?}");
                if !seed.allows_alpha() {
                    assert_eq!(hex.len(), 7, "{id}: {seed:?} must be opaque");
                }
            }
        }
    }

    #[test]
    fn ids_are_unique_and_the_old_five_kept_theirs() {
        let themes = builtin_themes();
        let ids: HashSet<_> = themes.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), themes.len());
        for old in ["paper", "sepia", "night", "high-contrast", "midnight"] {
            assert!(ids.contains(old), "{old} is stored in installed settings");
        }
        for t in &themes {
            assert!(t.builtin && t.source.is_none(), "{}", t.id);
            assert!(is_builtin(&t.id));
            assert_eq!(builtin(&t.id).as_ref(), Some(t));
            // Everything added since the first five is namespaced.
            assert!(
                t.id.starts_with("skribisto.") || !t.id.contains('.'),
                "{}",
                t.id
            );
        }
        assert!(is_builtin(DISTRACTION_FREE_DEFAULT_ID));
        assert!(!is_builtin("light") && !is_builtin("system"));
    }

    #[test]
    fn the_two_defaults_set_no_colour() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let t = default_for(appearance);
            assert!(t.seeds.is_empty() && t.builtin);
            assert_eq!(t.appearance, appearance);
            assert_eq!(t.id, default_id_for(appearance));
            assert_eq!(builtin(&t.id), Some(t));
        }
    }

    #[test]
    fn every_theme_sits_on_the_palette_its_background_needs() {
        for t in builtin_themes() {
            if let Some(bg) = t.seeds.get(Seed::Background) {
                assert_eq!(Appearance::suiting(bg), t.appearance, "{}", t.id);
            }
        }
    }

    /// A writer can make a theme nobody can read and be warned. One the app
    /// ships would be a bug, under whichever design language it runs.
    #[test]
    fn every_shipped_theme_passes_every_check_under_every_style() {
        for t in builtin_themes() {
            for style in AppStyle::ALL {
                // The palette a window is really given: two of the styles
                // rebuild theirs around the theme's accent.
                let base = crate::themes::paint::base(
                    *style,
                    t.appearance,
                    t.seeds.get(crate::themes::spec::Seed::Accent),
                )
                .colors;
                let derived = derive(&t.seeds, &base);
                assert!(
                    derived.floored.is_empty(),
                    "{} under {}",
                    t.id,
                    style.name()
                );
                let report = report(&t, &derived.colors);
                assert!(
                    !report.appearance_mismatch,
                    "{} under {}",
                    t.id,
                    style.name()
                );
                for check in &report.checks {
                    assert_eq!(
                        check.verdict(),
                        Verdict::Pass,
                        "{} under {}: {:?} is {:.2}:1, needs {}",
                        t.id,
                        style.name(),
                        check.pair,
                        check.ratio,
                        check.required
                    );
                }
            }
        }
    }

    /// The Skribisto 1 files, as they were, beside what ships now.
    #[test]
    fn the_skribisto_1_themes_differ_from_their_files_only_where_listed() {
        /// A shipped id, the colours of its Skribisto 1 file, the seeds tuned
        /// away from them, and the seeds the file did not set at all.
        type Original = (
            &'static str,
            &'static [Written],
            &'static [Seed],
            &'static [Seed],
        );
        let original: &[Original] = &[
            (
                SPACE_OPERA_ID,
                &[
                    (Seed::Background, "#313131"),
                    (Seed::Text, "#e2e2e2"),
                    (Seed::Accent, "#b56c17"),
                    (Seed::Page, "#6e6e6e"),
                    (Seed::Ink, "#e2e2e2"),
                    (Seed::Panels, "#4a4842"),
                    (Seed::Fields, "#525252"),
                    (Seed::SecondaryText, "#b1b1b1"),
                    (Seed::Borders, "#9a9996"),
                ],
                &[Seed::Page, Seed::SecondaryText],
                &[Seed::Link],
            ),
            (
                SNOWBLIND_ID,
                &[
                    (Seed::Background, "#ffffff"),
                    (Seed::Text, "#000000"),
                    (Seed::Accent, "#8bcecb"),
                    (Seed::Page, "#ffffff"),
                    (Seed::Ink, "#000000"),
                    (Seed::Panels, "#b2d9d7"),
                    (Seed::Fields, "#fbfbfb"),
                    (Seed::Borders, "#83d9d0"),
                ],
                &[Seed::Accent],
                &[],
            ),
            (
                ANSWER_TO_SNOWBLIND_ID,
                &[
                    (Seed::Background, "#313131"),
                    (Seed::Text, "#e2e2e2"),
                    (Seed::Accent, "#b56c17"),
                    (Seed::Page, "#282525"),
                    (Seed::Ink, "#deddda"),
                    (Seed::Panels, "#4a4842"),
                    (Seed::Fields, "#525252"),
                    (Seed::SecondaryText, "#b1b1b1"),
                    (Seed::Borders, "#9a9996"),
                ],
                &[Seed::SecondaryText],
                &[],
            ),
        ];
        for (id, file, tuned, added) in original {
            let shipped = builtin(id).unwrap_or_else(|| panic!("{id} is not shipped"));
            assert_eq!(
                shipped.seeds.iter().count(),
                file.len() + added.len(),
                "{id}"
            );
            for seed in *added {
                assert!(
                    shipped.seeds.get(*seed).is_some(),
                    "{id}: {seed:?} is listed as added"
                );
                assert!(
                    file.iter().all(|(s, _)| s != seed),
                    "{id}: {seed:?} is in the file"
                );
            }
            for (seed, hex) in *file {
                let now = shipped.seeds.get(*seed).map(to_hex);
                if tuned.contains(seed) {
                    assert_ne!(
                        now.as_deref(),
                        Some(*hex),
                        "{id}: {seed:?} is listed as tuned"
                    );
                } else {
                    assert_eq!(now.as_deref(), Some(*hex), "{id}: {seed:?}");
                }
            }
        }
    }
}
