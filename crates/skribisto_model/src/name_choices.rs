// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The story bible's names, offered at the caret: which ones match what the writer typed,
//! and in which order.
//!
//! A writer who forgot how a ship or a character is spelled opens a small list at the
//! caret and types a few letters of the name. This module answers that list. It takes the
//! alias table the mention scan built
//! ([`DiscoverableEntity`](crate::mentions::DiscoverableEntity)) and a query, and returns the
//! rows to show, each with the exact text to insert.
//!
//! ## Matching
//!
//! A query matches a name when it appears anywhere in it, under the mention matcher's own
//! fold ([`text_document::matching`]): diacritics are folded, so "aure" finds "Aurélien".
//! Case is folded too, unlike in the prose scan. The scan keeps capitals because "Hope" in
//! running prose is a name and "hope" is not; a writer typing in a search field means
//! neither, and would not expect to have to reach for Shift.
//!
//! Every name of an entry is matched on its own. A match on an alias is a row of its own,
//! carrying the alias as the text to insert and the entry's title to say whose it is. With
//! an empty query the list holds one row per entry, its title: listing every alias as well
//! would bury the entries under their nicknames.
//!
//! ## Order
//!
//! Names that begin with the query come first, then names that contain it elsewhere.
//! Within each group the order is alphabetical, letters compared without their case or
//! their accents, so "Élodie" sits among the E's. The app has no collation of its own for
//! names; this is the plain one a reader expects of a short list.

use std::collections::HashSet;

use text_document::matching::{FoldLocale, FoldedText, MatchOptions};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::mentions::DiscoverableEntity;

/// One row of the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameChoice {
    /// The story bible entry the name belongs to.
    pub entity_id: u64,
    /// The text to insert: the entry's title, or the alias this row matched.
    pub name: String,
    /// The entry's title, which an alias row shows to say whose name it is.
    pub entry_title: String,
    /// Whether [`name`](Self::name) is one of the entry's aliases.
    pub is_alias: bool,
    /// Whether the entry's tag asks for its names in italics.
    pub italic: bool,
}

/// The rows the picker shows for `query`. See the module docs for the rules.
///
/// `is_italic` answers whether an entry's names are written in italics. Names that are
/// empty once trimmed are never offered, and an alias written exactly as its entry's title
/// is offered once, as the title.
pub fn name_choices(
    table: &[DiscoverableEntity],
    is_italic: impl Fn(u64) -> bool,
    query: &str,
    locale: FoldLocale,
) -> Vec<NameChoice> {
    let query = query.trim();
    let spec = MatchOptions {
        case_sensitive: false,
        diacritic_sensitive: false,
        whole_word: false,
        locale,
    }
    .fold_spec();

    // (rank, sort key, row): rank 0 for a name that starts with the query.
    let mut ranked: Vec<(u8, String, NameChoice)> = Vec::new();
    let mut seen: HashSet<(u64, &str)> = HashSet::new();
    for entity in table {
        let italic = is_italic(entity.id);
        let names = std::iter::once((entity.title.as_str(), false)).chain(
            entity
                .aliases
                .iter()
                .map(|a| (a.as_str(), true))
                // With nothing typed, the entry is listed once, by its title.
                .filter(|_| !query.is_empty()),
        );
        for (name, is_alias) in names {
            let name = name.trim();
            if name.is_empty() || !seen.insert((entity.id, name)) {
                continue;
            }
            let rank = if query.is_empty() {
                0
            } else {
                let found = FoldedText::new(name, &spec).find_all(query, false);
                match found.first() {
                    None => continue,
                    Some(_) if found.iter().any(|m| m.char_start == 0) => 0,
                    Some(_) => 1,
                }
            };
            ranked.push((
                rank,
                sort_key(name),
                NameChoice {
                    entity_id: entity.id,
                    name: name.to_string(),
                    entry_title: entity.title.trim().to_string(),
                    is_alias,
                    italic,
                },
            ));
        }
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.name.cmp(&b.2.name))
            // A title before an alias spelled the same, then a stable order between
            // two entries that share a name.
            .then_with(|| a.2.is_alias.cmp(&b.2.is_alias))
            .then_with(|| a.2.entity_id.cmp(&b.2.entity_id))
    });
    ranked.into_iter().map(|(_, _, row)| row).collect()
}

/// A name as the alphabetical order compares it: lower case, accents taken off.
fn sort_key(name: &str) -> String {
    name.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(id: u64, title: &str, aliases: &[&str]) -> DiscoverableEntity {
        DiscoverableEntity {
            id,
            title: title.to_string(),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn table() -> Vec<DiscoverableEntity> {
        vec![
            entity(1, "Nautilus", &[]),
            entity(2, "Captain Nemo", &["Nemo"]),
            entity(3, "Pierre Aronnax", &["the professor", "Aronnax"]),
            entity(4, "Élodie", &[]),
            entity(5, "Conseil", &[]),
        ]
    }

    fn names(rows: &[NameChoice]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    fn choices(query: &str) -> Vec<NameChoice> {
        name_choices(&table(), |id| id == 1, query, FoldLocale::default())
    }

    /// Nothing typed: every entry once, by its title, in alphabetical order with the
    /// accented initial among its own letter.
    #[test]
    fn an_empty_query_lists_every_entry_by_its_title() {
        assert_eq!(
            names(&choices("")),
            vec![
                "Captain Nemo",
                "Conseil",
                "Élodie",
                "Nautilus",
                "Pierre Aronnax"
            ]
        );
        assert_eq!(names(&choices("   ")), names(&choices("")));
    }

    /// A name that begins with the query comes before one that only contains it, even
    /// when the second sorts first alphabetically.
    #[test]
    fn names_that_begin_with_the_query_come_first() {
        assert_eq!(
            names(&choices("ar")),
            vec!["Aronnax", "Pierre Aronnax"],
            "the alias starts with the query, the title only contains it"
        );
        // Prefixes: Nautilus, Nemo; then the rest, alphabetically.
        assert_eq!(
            names(&choices("n")),
            vec![
                "Nautilus",
                "Nemo",
                "Aronnax",
                "Captain Nemo",
                "Conseil",
                "Pierre Aronnax"
            ]
        );
    }

    /// An alias is a row of its own, saying which entry it belongs to.
    #[test]
    fn an_alias_match_is_its_own_row_naming_its_entry() {
        let rows = choices("profess");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "the professor");
        assert!(rows[0].is_alias);
        assert_eq!(rows[0].entry_title, "Pierre Aronnax");
        assert_eq!(rows[0].entity_id, 3);
    }

    /// Case and accents are folded both ways round, as the mention matcher folds accents.
    #[test]
    fn case_and_accents_are_folded() {
        assert_eq!(names(&choices("ELO")), vec!["Élodie"]);
        assert_eq!(names(&choices("élo")), vec!["Élodie"]);
        assert_eq!(names(&choices("nAUT")), vec!["Nautilus"]);
    }

    #[test]
    fn a_query_that_matches_nothing_lists_nothing() {
        assert!(choices("zzz").is_empty());
        assert!(name_choices(&[], |_| false, "", FoldLocale::default()).is_empty());
    }

    /// The italics travel with every row of the entry, alias rows included.
    #[test]
    fn the_italic_mark_is_the_entrys() {
        let rows = choices("naut");
        assert!(rows[0].italic);
        let rows = choices("nemo");
        assert!(rows.iter().all(|r| !r.italic));
    }

    /// An alias spelled as the title, or a blank one, is not offered twice or at all.
    #[test]
    fn a_duplicate_or_blank_alias_is_not_offered() {
        let table = vec![entity(9, "Mobilis", &["Mobilis", "  "])];
        let rows = name_choices(&table, |_| false, "mob", FoldLocale::default());
        assert_eq!(names(&rows), vec!["Mobilis"]);
        assert!(!rows[0].is_alias);
    }
}
