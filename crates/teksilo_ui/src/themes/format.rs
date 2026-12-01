// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A theme as text: what Export writes, what Import reads, and what the
//! library keeps on disk.
//!
//! ```json
//! {
//!   "format": "skribisto-theme",
//!   "version": 1,
//!   "themes": [
//!     {
//!       "id": "space-opera-copy",
//!       "name": "My Space Opera",
//!       "appearance": "dark",
//!       "source": "skribisto.space-opera",
//!       "colors": { "background": "#313131", "page": "#6e6e6e" }
//!     }
//!   ]
//! }
//! ```
//!
//! Made to be written by hand as easily as by the app: every field of a theme
//! is optional, a colour is a hex string and nothing else, and a colour that is
//! not named is one the app works out. Teksilo can serialize its own `Theme`,
//! but only a document naming all 74 of its tokens, as floats, reads back.
//!
//! ## What reading tolerates, and what it says
//!
//! A file is from somewhere else: another machine, another version, a text
//! editor. So a theme is read as far as it can be and the rest is *reported*,
//! as typed [`Notice`]s the interface words in the writer's language. A colour
//! name this version does not know is skipped (a later version may have added
//! it). A colour that is not a colour is skipped, never painted as black. Only
//! three things refuse a file outright ([`ReadError`]): it is not JSON, it
//! holds no theme, or it says it was written by a later format.
//!
//! ## The old distraction-free file
//!
//! Before this library, distraction-free mode exported one theme per file as
//! five fixed colours. Those files are still read ([`LegacyTheme`]), here and
//! by the one-time copy of `distraction_free_themes.toml`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::color::{parse_hex, to_hex};
use super::spec::{Appearance, Seed, Seeds, ThemeSpec};

/// What the `format` field of a theme file says.
pub const FORMAT: &str = "skribisto-theme";
/// The version this build writes, and the newest it reads.
pub const VERSION: u32 = 1;

/// One theme as stored. Every field optional, so a hand-written file may hold
/// no more than a name and two colours.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
struct Record {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    appearance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    /// A `BTreeMap` so a theme always serializes the same way, whatever
    /// order its colours were set in.
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct Document {
    format: String,
    version: u32,
    themes: Vec<Record>,
}

/// A distraction-free theme as exported before the library existed.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct LegacyTheme {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    /// `"Light"` or `"Dark"`, as the old enum serialized.
    #[serde(default)]
    base: Option<String>,
    general_background: String,
    editor_background: String,
    editor_text: String,
    widget_text: String,
    /// Empty in a theme written before the band could be chosen.
    #[serde(default)]
    caret_band: String,
}

/// Something a file said that was not taken as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// A colour name this version does not know. Skipped.
    UnknownColour { theme: String, key: String },
    /// A value that is not `#rrggbb`. Skipped, so the colour is worked out.
    UnreadableColour {
        theme: String,
        key: String,
        value: String,
    },
    /// An appearance that is neither `light` nor `dark`. The theme gets the
    /// one its background needs.
    UnknownAppearance { theme: String, value: String },
}

/// Why a file gave no theme at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// Not JSON.
    NotJson,
    /// JSON, but neither a theme file nor an old distraction-free theme.
    NotAThemeFile,
    /// A theme file with an empty list.
    NoThemes,
    /// Written by a format this build is too old for.
    NewerVersion { version: u32 },
}

/// What a file held.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub themes: Vec<ThemeSpec>,
    pub notices: Vec<Notice>,
}

fn to_record(spec: &ThemeSpec) -> Record {
    Record {
        id: spec.id.clone(),
        name: spec.name.clone(),
        appearance: Some(spec.appearance.key().to_string()),
        source: spec.source.clone(),
        colors: spec
            .seeds
            .iter()
            .map(|(seed, color)| (seed.key().to_string(), to_hex(color)))
            .collect(),
    }
}

fn from_record(record: Record, notices: &mut Vec<Notice>) -> ThemeSpec {
    let label = if record.name.trim().is_empty() {
        record.id.clone()
    } else {
        record.name.clone()
    };
    let mut seeds = Seeds::default();
    for (key, value) in &record.colors {
        let Some(seed) = Seed::from_key(key) else {
            notices.push(Notice::UnknownColour {
                theme: label.clone(),
                key: key.clone(),
            });
            continue;
        };
        match parse_hex(value) {
            Some(color) => seeds.set(seed, Some(color)),
            None => notices.push(Notice::UnreadableColour {
                theme: label.clone(),
                key: key.clone(),
                value: value.clone(),
            }),
        }
    }
    let suiting = || {
        seeds
            .get(Seed::Background)
            .map_or(Appearance::Light, Appearance::suiting)
    };
    let appearance = match record.appearance.as_deref() {
        None => suiting(),
        Some(word) => Appearance::from_key(&word.to_ascii_lowercase()).unwrap_or_else(|| {
            notices.push(Notice::UnknownAppearance {
                theme: label.clone(),
                value: word.to_string(),
            });
            suiting()
        }),
    };
    ThemeSpec {
        id: record.id.trim().to_string(),
        name: record.name.trim().to_string(),
        builtin: false,
        source: record.source.filter(|s| !s.trim().is_empty()),
        appearance,
        seeds,
    }
}

impl LegacyTheme {
    /// The same theme in the library's terms: the margin is the background,
    /// the strip's text the secondary text.
    pub fn into_spec(self, notices: &mut Vec<Notice>) -> ThemeSpec {
        let mut colors = BTreeMap::new();
        for (seed, value) in [
            (Seed::Background, &self.general_background),
            (Seed::Page, &self.editor_background),
            (Seed::Ink, &self.editor_text),
            (Seed::SecondaryText, &self.widget_text),
            (Seed::CaretBand, &self.caret_band),
        ] {
            // An empty band meant "work it out", which is what unset means.
            if !value.trim().is_empty() {
                colors.insert(seed.key().to_string(), value.clone());
            }
        }
        from_record(
            Record {
                id: self.id,
                name: self.name,
                appearance: self.base,
                source: None,
                colors,
            },
            notices,
        )
    }
}

/// One theme as a single line of JSON: an entry of the library file.
pub fn entry(spec: &ThemeSpec) -> String {
    // A struct of strings and a map of strings cannot fail to serialize.
    serde_json::to_string(&to_record(spec)).unwrap_or_default()
}

/// Read back an [`entry`]. `None` for a line that is not one, which the
/// library keeps as it is and counts as damaged.
pub fn read_entry(line: &str) -> Option<ThemeSpec> {
    let record: Record = serde_json::from_str(line).ok()?;
    let spec = from_record(record, &mut Vec::new());
    (!spec.id.is_empty()).then_some(spec)
}

/// Read an entry of the old `distraction_free_themes.toml`.
pub fn read_legacy_entry(line: &str) -> Option<ThemeSpec> {
    let legacy: LegacyTheme = serde_json::from_str(line).ok()?;
    Some(legacy.into_spec(&mut Vec::new()))
}

/// The text of a file holding `themes`.
pub fn write_document(themes: &[ThemeSpec]) -> String {
    let document = Document {
        format: FORMAT.to_string(),
        version: VERSION,
        themes: themes.iter().map(to_record).collect(),
    };
    let mut text = serde_json::to_string_pretty(&document).unwrap_or_default();
    text.push('\n');
    text
}

/// Read a file: a theme file, or one old distraction-free theme.
pub fn read_document(text: &str) -> Result<Read, ReadError> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| ReadError::NotJson)?;
    let Some(object) = value.as_object() else {
        return Err(ReadError::NotAThemeFile);
    };
    let mut notices = Vec::new();
    if object.get("format").and_then(|f| f.as_str()) == Some(FORMAT) {
        let version = object
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1);
        if version > u64::from(VERSION) {
            return Err(ReadError::NewerVersion {
                version: u32::try_from(version).unwrap_or(u32::MAX),
            });
        }
        let records: Vec<Record> = object
            .get("themes")
            .cloned()
            .and_then(|t| serde_json::from_value(t).ok())
            .ok_or(ReadError::NotAThemeFile)?;
        if records.is_empty() {
            return Err(ReadError::NoThemes);
        }
        let themes = records
            .into_iter()
            .map(|r| from_record(r, &mut notices))
            .collect();
        return Ok(Read { themes, notices });
    }
    if object.contains_key("editor_background") {
        let legacy: LegacyTheme =
            serde_json::from_value(value).map_err(|_| ReadError::NotAThemeFile)?;
        let theme = legacy.into_spec(&mut notices);
        return Ok(Read {
            themes: vec![theme],
            notices,
        });
    }
    Err(ReadError::NotAThemeFile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes::builtins::builtin_themes;
    use teksilo::tokens::Color;

    #[test]
    fn every_shipped_theme_round_trips_through_a_file() {
        let shipped = builtin_themes();
        let read = read_document(&write_document(&shipped)).expect("our own file");
        assert!(read.notices.is_empty(), "{:?}", read.notices);
        assert_eq!(read.themes.len(), shipped.len());
        for (back, original) in read.themes.iter().zip(&shipped) {
            assert!(
                !back.builtin,
                "{}: a file never makes a theme shipped",
                back.id
            );
            assert_eq!(back.id, original.id);
            assert_eq!(back.name, original.name);
            assert_eq!(back.appearance, original.appearance);
            assert_eq!(back.seeds, original.seeds);
        }
    }

    #[test]
    fn an_entry_round_trips_and_is_one_line() {
        for original in builtin_themes() {
            let line = entry(&original);
            assert!(!line.contains('\n'));
            let back = read_entry(&line).expect("our own entry");
            assert_eq!(back.seeds, original.seeds, "{}", original.id);
            assert_eq!(back.id, original.id);
            assert!(!back.builtin);
        }
        assert_eq!(read_entry("{ not json"), None);
        assert_eq!(read_entry("{\"name\":\"no id\"}"), None);
    }

    #[test]
    fn the_caret_band_keeps_its_alpha_through_a_file() {
        let mut spec = ThemeSpec::new("t", "T", Appearance::Dark);
        spec.seeds
            .set(Seed::CaretBand, Some(Color::from_hex("#ffffff14")));
        let text = write_document(std::slice::from_ref(&spec));
        assert!(text.contains("\"#ffffff14\""));
        assert_eq!(read_document(&text).map(|r| r.themes), Ok(vec![spec]));
    }

    #[test]
    fn a_hand_written_file_needs_very_little() {
        let text = r##"{"format":"skribisto-theme","version":1,
            "themes":[{"name":"Mine","colors":{"background":"#202020","INK":"#fff"}}]}"##;
        let read = read_document(text).expect("readable");
        let theme = &read.themes[0];
        assert_eq!(theme.name, "Mine");
        assert_eq!(theme.id, "");
        // No appearance given: the one the background needs.
        assert_eq!(theme.appearance, Appearance::Dark);
        assert_eq!(theme.seeds.iter().count(), 1);
        assert_eq!(
            read.notices,
            vec![Notice::UnknownColour {
                theme: "Mine".into(),
                key: "INK".into()
            }]
        );
    }

    #[test]
    fn what_cannot_be_read_is_reported_and_never_painted_black() {
        let text = r##"{"format":"skribisto-theme","version":1,"themes":[
            {"id":"a","name":"A","appearance":"sepia",
             "colors":{"page":"#12","ink":"red","text":"#éé1","minimap":"#000000","accent":"#B56C17"}}]}"##;
        let read = read_document(text).expect("readable");
        let theme = &read.themes[0];
        assert_eq!(theme.seeds.iter().count(), 1, "only the accent is a colour");
        assert_eq!(
            theme.seeds.get(Seed::Accent),
            Some(Color::from_hex("#b56c17"))
        );
        assert_eq!(theme.appearance, Appearance::Light);
        let unreadable = read
            .notices
            .iter()
            .filter(|n| matches!(n, Notice::UnreadableColour { .. }))
            .count();
        assert_eq!(unreadable, 3);
        assert!(read.notices.contains(&Notice::UnknownColour {
            theme: "A".into(),
            key: "minimap".into()
        }));
        assert!(read.notices.contains(&Notice::UnknownAppearance {
            theme: "A".into(),
            value: "sepia".into()
        }));
    }

    #[test]
    fn a_file_that_holds_no_theme_is_refused_with_its_reason() {
        assert_eq!(read_document("not json at all"), Err(ReadError::NotJson));
        assert_eq!(read_document("[1, 2]"), Err(ReadError::NotAThemeFile));
        assert_eq!(
            read_document("{\"hello\": 1}"),
            Err(ReadError::NotAThemeFile)
        );
        assert_eq!(
            read_document(r#"{"format":"skribisto-theme","version":1,"themes":[]}"#),
            Err(ReadError::NoThemes)
        );
        assert_eq!(
            read_document(r#"{"format":"skribisto-theme","version":1,"themes":"x"}"#),
            Err(ReadError::NotAThemeFile)
        );
        assert_eq!(
            read_document(r#"{"format":"skribisto-theme","version":7,"themes":[{}]}"#),
            Err(ReadError::NewerVersion { version: 7 })
        );
    }

    /// The file distraction-free mode's own Export wrote, as it wrote it.
    #[test]
    fn an_old_distraction_free_export_is_still_read() {
        let text = r##"{
          "id": "sepia-copy", "name": "My sepia", "builtin": false, "source": "sepia",
          "base": "Light",
          "general_background": "#ddd0b8", "editor_background": "#f5ead6",
          "editor_text": "#3b3020", "widget_text": "#5c4a30", "caret_band": ""
        }"##;
        let read = read_document(text).expect("an old export");
        assert!(read.notices.is_empty());
        let theme = &read.themes[0];
        assert_eq!(
            (theme.id.as_str(), theme.name.as_str()),
            ("sepia-copy", "My sepia")
        );
        assert_eq!(theme.appearance, Appearance::Light);
        assert!(!theme.builtin);
        assert_eq!(
            theme.seeds.get(Seed::Background),
            Some(Color::from_hex("#ddd0b8"))
        );
        assert_eq!(
            theme.seeds.get(Seed::Page),
            Some(Color::from_hex("#f5ead6"))
        );
        assert_eq!(theme.seeds.get(Seed::Ink), Some(Color::from_hex("#3b3020")));
        assert_eq!(
            theme.seeds.get(Seed::SecondaryText),
            Some(Color::from_hex("#5c4a30"))
        );
        assert_eq!(
            theme.seeds.get(Seed::CaretBand),
            None,
            "empty meant work it out"
        );
        assert_eq!(theme.seeds.iter().count(), 4);
    }

    #[test]
    fn an_old_theme_with_a_dark_base_and_a_band_keeps_both() {
        let line = r##"{"id":"n","name":"N","base":"Dark","general_background":"#14161a",
            "editor_background":"#1e2126","editor_text":"#dfe3e8","widget_text":"#98a0aa",
            "caret_band":"#2b303880"}"##;
        let theme = read_legacy_entry(line).expect("an old entry");
        assert_eq!(theme.appearance, Appearance::Dark);
        assert_eq!(
            theme.seeds.get(Seed::CaretBand),
            Some(Color::from_hex("#2b303880"))
        );
        assert_eq!(read_legacy_entry("{\"id\":\"x\"}"), None);
    }

    #[test]
    fn hostile_text_is_refused_or_read_but_never_a_panic() {
        for text in [
            "",
            "null",
            "{\"format\":\"skribisto-theme\"}",
            "{\"format\":\"skribisto-theme\",\"version\":\"1\",\"themes\":[{\"colors\":{\"page\":\"ééé\"}}]}",
            "{\"format\":\"skribisto-theme\",\"version\":-3,\"themes\":[{\"colors\":{\"page\":7}}]}",
            "{\"editor_background\":3}",
            "{\"format\":\"skribisto-theme\",\"version\":18446744073709551615,\"themes\":[{}]}",
        ] {
            let _ = read_document(text);
            let _ = read_entry(text);
            let _ = read_legacy_entry(text);
        }
    }
}
