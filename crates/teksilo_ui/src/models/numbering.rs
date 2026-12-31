// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Reading the open Work's structural numbering — one mapping, one policy, one default.
//!
//! Five row sources need the same two things: turn `BinderItemDto`s into the
//! [`ItemMeta`] stream [`skribisto_model::numbering`] counts, and decide whether this
//! manuscript numbers at all. Both used to be copied into each of them, which is how the
//! outline came to default numbering *on* after a failed `get_work` while the corkboard,
//! Overview, stream and export tree all defaulted *off* — the same transient error showing
//! "Chapter 3" in one dock and no badge at all in the next.
//!
//! The counting itself is not here. That is
//! [`skribisto_model::numbering::number_map`], the one function the exporter also calls,
//! and [`skribisto_model::numbering::scene_ordinals`], which names untitled scenes ("Scene
//! 3") and which the exporter never reads. This module only feeds them and gates them,
//! and hands the answers on together as one [`WorkNumbers`].

use std::collections::HashMap;

use teksilo::prelude::*;

use frontend::AppContext;
use frontend::commands::work_commands;
use frontend::common::entities::BinderItemSubRole;
use frontend::direct_access::BinderItemDto;
use skribisto_model::compile::ItemMeta;
use skribisto_model::numbering::{self, GeneratedName, Numbered, NumberingRules};

/// One binder item as the numbering pass sees it.
///
/// The single place this mapping lives. It was written out by hand in five row sources, so
/// adding a field meant editing all five in lockstep — and missing one would have silently
/// numbered that view against a stale view of the model, with no compiler error, because
/// every field of `ItemMeta` is default-able.
///
/// **`binder_id` is the binder the row lives in**, and it matters. The chapter pass is
/// deliberately work-wide and ignores it: a chapter's ordinal counts across the
/// concatenated stream, exactly as the outline and the exported file do, so a manuscript
/// whose chapters span two binders keeps counting rather than restarting. The scene pass
/// does read it: a scene at the top of a notes binder is not the next scene of the
/// manuscript's last chapter, and only the binder edge says so when no end-of-book marker
/// sits between them.
pub fn item_meta_of(binder_id: u64, it: &BinderItemDto) -> ItemMeta {
    ItemMeta {
        id: it.id,
        binder_id,
        role: it.role.clone(),
        sub_role: it.sub_role.clone(),
        indent: it.indent as i32,
        activated: it.activated,
        is_exportable: it.is_exportable,
        exclude_from_numbering: it.exclude_from_numbering,
    }
}

/// Every ordinal the rows of one Work are named by, read once for a whole rebuild.
///
/// Two maps with two different policies, kept together so a caller cannot ask for one and
/// forget the other:
///
/// * **Structural** (books, parts, chapters): the numbers the book prints, gated by the
///   Work's numbering settings. [`Self::get`] reads them, and they are the only ones that
///   ever show as a badge beside a title.
/// * **Scenes**: which scene of its chapter each scene is, only ever used to name an
///   untitled scene ("Scene 3"). Never a badge and never gated: a writer who does not
///   number chapters still has a third scene. [`Self::scene`] reads them.
///
/// Empty by default, which names every untitled row by its bare word ("Chapter",
/// "Scene"): the right answer for a row that is out of the stream, such as a trashed one.
#[derive(Clone, Debug, Default)]
pub struct WorkNumbers {
    structural: HashMap<u64, Numbered>,
    scenes: HashMap<u64, usize>,
}

impl WorkNumbers {
    /// Both passes over an ordered stream, with no store behind it.
    ///
    /// `rules` is `None` when the manuscript does not number (`Work.number_chapters` off):
    /// the structural map is then empty, while the scene ordinals are counted all the same.
    /// [`numbers_for_work`] reads the rules from the live Work; a caller holding a frozen
    /// snapshot (the export's Choose… dialog) passes the snapshot's own.
    pub fn of_stream(metas: &[ItemMeta], rules: Option<NumberingRules>) -> Self {
        Self {
            structural: rules
                .map(|rules| numbering::number_map(metas, rules))
                .unwrap_or_default(),
            scenes: numbering::scene_ordinals(metas),
        }
    }

    /// A structural row's number, for its badge and its generated name. `None` for a scene,
    /// a note, an excluded row, or any row when the manuscript does not number.
    pub fn get(&self, item_id: &u64) -> Option<&Numbered> {
        self.structural.get(item_id)
    }

    /// Which scene of its chapter `item_id` is, or `None` for a scene in no chapter, a
    /// trashed scene, or a row that is not a scene.
    pub fn scene(&self, item_id: u64) -> Option<usize> {
        self.scenes.get(&item_id).copied()
    }

    /// The structural numbers alone, for a caller that compares titles against them.
    pub fn structural(&self) -> &HashMap<u64, Numbered> {
        &self.structural
    }
}

/// Every ordinal for `work_id`: the structural numbers and the scene ordinals.
///
/// `metas` must be the **whole** Work's ordered stream — every binder, binder-major, in
/// each binder's stored relationship order, each row with its real binder (see
/// [`item_meta_of`]). Handing this a scoped or filtered slice is the one way to misuse it:
/// a chapter's number would then depend on which binder is showing, what is typed in a
/// search box, or which container a tab happens to be open on.
///
/// The structural map is empty when the manuscript does not number
/// (`Work.number_chapters`), and **also when the Work cannot be read**. Numbering off is
/// the safe failure default: showing no badge for one rebuild is a smaller lie than showing
/// a number computed from guessed rules, and it is what every caller but one already did.
/// The scene ordinals are always counted: they name what the writer sees in the binder,
/// whatever the book prints.
pub fn numbers_for_work(ctx: &AppContext, work_id: u64, metas: &[ItemMeta]) -> WorkNumbers {
    let rules = match work_commands::get_work(ctx, &work_id) {
        Ok(Some(w)) if w.number_chapters => Some(NumberingRules {
            part_resets_chapter: w.part_resets_chapter,
        }),
        _ => None,
    };
    WorkNumbers::of_stream(metas, rules)
}

/// The name an untitled row falls back to — "Chapter 3" or "Scene 2", in the row's own
/// language, or "End of Book" for the marker that closes one — or `None` when the row has
/// no generated name at all (a note, a paratext).
///
/// Built here rather than in each row source so the language resolution happens once: the
/// row's own `dict_language` tag wins, else the Work's, which is what the exporter's
/// `HeadingLanguage::Auto` does per row. The string itself comes from
/// `skribisto_compiler::headings::numbered`, the very function that writes the heading into
/// the exported file, so an untitled chapter reads the same in the binder and in the book.
///
/// `DigitStyle::Western` unconditionally: the digit style is an *export style*'s choice
/// (Mashriq vs. Maghreb), and the binder is not an export — a writer's tree should not
/// change shape because they picked a different preset in a dialog.
///
/// `numbers` is the Work's [`WorkNumbers`]. Pass `&WorkNumbers::default()` for a row that
/// is out of the stream (a trashed one): it is then named by its bare word.
pub fn fallback_label_for(
    it: &BinderItemDto,
    numbers: &WorkNumbers,
    work_langs: &[String],
) -> Option<String> {
    let interface = crate::shared::ui_locale::current_tag().unwrap_or_default();
    fallback_label_in(it, numbers, work_langs, &interface)
}

/// [`fallback_label_for`] with the interface language given rather than read, so
/// the case it decides can be tested without a running i18n manager.
fn fallback_label_in(
    it: &BinderItemDto,
    numbers: &WorkNumbers,
    work_langs: &[String],
    interface: &str,
) -> Option<String> {
    if !it.title.trim().is_empty() {
        return None; // it has a name of its own
    }
    let name = numbering::generated_name(&it.sub_role, numbers.get(&it.id), numbers.scene(it.id))?;
    // A project with no language yet has no book language to name the row in. The
    // writer is reading the app in one, so that is the language the row speaks:
    // the export, which has the same gap, is a book and keeps its own rule.
    let lang = match numbering::naming_language(&it.dict_language, work_langs) {
        "" => interface,
        tag => tag,
    };
    Some(generated_name_in(name, lang))
}

/// `name` in the language `lang`; in the interface's when `lang` is empty.
pub fn say_generated_name(name: GeneratedName, lang: &str) -> String {
    if lang.is_empty() {
        let interface = crate::shared::ui_locale::current_tag().unwrap_or_default();
        generated_name_in(name, &interface)
    } else {
        generated_name_in(name, lang)
    }
}

fn generated_name_in(name: GeneratedName, lang: &str) -> String {
    use skribisto_compiler::{DigitStyle, headings};
    match name {
        // It opens no level, so it can carry no ordinal, and it is contentless by
        // construction, so it can never have a title either. That combination rendered a
        // row with an icon and no text at all: not "the end of the book", just a blank
        // line under the last chapter, on every project the New Work templates have ever
        // made.
        GeneratedName::BookEnd => tr!(create_book_end()).resolve_now(),
        // A scene is born untitled, so a writer who does not name scenes reads "Scene 2",
        // the second scene of its chapter. One that sits in no chapter has no ordinal,
        // and reads the bare word. Never a badge: `label_and_badge` is handed no number
        // for a scene.
        GeneratedName::Scene(Some(n)) => headings::scene_numbered(lang, n, DigitStyle::Western),
        GeneratedName::Scene(None) => headings::scene_word(lang),
        // Numbered: the full heading, "Chapter 3".
        GeneratedName::Level(level, Some(n)) => {
            headings::numbered(lang, level, n, DigitStyle::Western)
        }
        // **Neither numbered nor titled**: an untitled prologue, the combination Tidy
        // chapter titles… made reachable. It has no ordinal and no name, and it used to
        // render as a completely blank row: not "an unnamed chapter", just nothing.
        // The bare structural word at least says what the row *is*.
        //
        // The export deliberately does not do this. A writer who has removed both the
        // number and the title has said what they want, and synthesising the word
        // "Chapter" as a heading would put a word in their book that they did not write;
        // there, the chapter's page break carries the boundary instead.
        GeneratedName::Level(level, None) => headings::word(lang, level),
    }
}

/// What a row **out of the stream** is called when it has no title: one deleted since a
/// version recorded it, or a row only a version still holds. The bare word of its type
/// ("Scene", "Chapter", "Part"), in `langs`, exactly as a trashed row is named; `None` for
/// a titled row and for a type with no generated name (a note).
///
/// Never a number. An ordinal is a place among the rows the manuscript has now, and this
/// row has none: "Scene 3" would name whichever scene is third today, not this one.
pub fn out_of_stream_name(
    sub_role: &BinderItemSubRole,
    title: &str,
    langs: &[String],
) -> Option<String> {
    let it = BinderItemDto {
        title: title.to_string(),
        sub_role: sub_role.clone(),
        ..Default::default()
    };
    fallback_label_for(&it, &WorkNumbers::default(), langs)
}

/// What **one** item is called on screen: its title, or for an untitled one the name the
/// binder shows it under ("Scene 2", "Chapter 3"). `None` for an untitled item with no
/// generated name (a note), which the caller words as it words one elsewhere.
///
/// For a caller naming a single item now and then (a header, a status line). A titled
/// item costs nothing; an untitled one reads the whole Work's numbering, once.
pub fn shown_name(ctx: &AppContext, work_id: Option<u64>, it: &BinderItemDto) -> Option<String> {
    if !it.title.trim().is_empty() {
        return Some(it.title.clone());
    }
    NameContext::read(ctx, work_id?).generated_name(it)
}

/// The Work's own language tags, for [`fallback_label_for`]'s per-row resolution.
pub fn work_language_tags(ctx: &AppContext, work_id: u64) -> Vec<String> {
    work_commands::get_work(ctx, &work_id)
        .ok()
        .flatten()
        .map(|w| skribisto_model::language::parse_legacy_list(&w.dict_language.join(" ")))
        .unwrap_or_default()
}

/// What a row is called on screen, and whether its ordinal badge shows beside it.
///
/// One rule, because it has to hold identically in the outline, its three pickers, the
/// Overview, the stream, the corkboard and the export tree — a writer who clears a chapter's
/// title must not find it named in one dock and a bare "3." in the next.
///
/// * **Titled** → the writer's title, with the badge beside it.
/// * **Untitled, with a generated name** → that name ("Chapter 3" when numbered, "Chapter"
///   when not, "Scene 2" for a scene), and **no** badge: showing both gives "3. Chapter 3",
///   the exact duplication this feature removes. [`fallback_label_for`] decides which.
/// * **Untitled, with no generated name** → the empty string. Only a note or a paratext
///   reaches this: it has nothing to be called.
///
/// This mirrors the exporter's own `NumberAndTitle` composition, which renders an untitled
/// chapter as its number alone and a titled one as number-then-title.
pub fn label_and_badge(
    title: &str,
    fallback: Option<&str>,
    number: Option<usize>,
) -> (String, Option<usize>) {
    if title.trim().is_empty() {
        match fallback {
            Some(f) => (f.to_string(), None),
            None => (String::new(), number),
        }
    } else {
        (title.to_string(), number)
    }
}

/// [`numbers_for_work`] straight from `(binder id, item)` pairs, for the callers that hold
/// them.
pub fn numbers_for_items(
    ctx: &AppContext,
    work_id: u64,
    items: &[(u64, BinderItemDto)],
) -> WorkNumbers {
    let metas: Vec<ItemMeta> = items
        .iter()
        .map(|(binder_id, it)| item_meta_of(*binder_id, it))
        .collect();
    numbers_for_work(ctx, work_id, &metas)
}

/// Every binder item of `work_id` with the binder it lives in, binder-major, in each
/// binder's stored relationship order — the **whole** stream [`numbers_for_items`] must be
/// handed (see its docs for why a scoped slice is the one way to misuse it).
///
/// Trashed rows included: they stay in place, and the numbering pass filters them itself.
/// Empty on any backend hiccup, which numbering already treats as "do not number".
pub fn ordered_item_dtos(ctx: &AppContext, work_id: u64) -> Vec<(u64, BinderItemDto)> {
    super::binder_stream::ordered_all_items(ctx, work_id)
}

/// What the manuscript's rows are **called on screen**, read once for a whole batch.
///
/// The row sources under `models/` each derive this while building their rows, because they
/// are re-sourcing the whole view anyway. A caller that names a *handful* of items — the
/// editor's open tabs — cannot: it has ids, not rows, and the generated name of one untitled
/// chapter depends on every item before it. This reads that context once so naming N tabs
/// costs one pass, not N.
///
/// Snapshot, not a live handle: read it, use it, drop it. Anything that can change a name
/// (a rename, a move, a new chapter, the Work's numbering settings) fires a backend event,
/// and the caller re-reads.
pub struct NameContext {
    items: HashMap<u64, BinderItemDto>,
    numbers: WorkNumbers,
    langs: Vec<String>,
}

impl NameContext {
    /// Read `work_id`'s ordered stream, its numbering and its languages.
    pub fn read(ctx: &AppContext, work_id: u64) -> Self {
        let ordered = ordered_item_dtos(ctx, work_id);
        let numbers = numbers_for_items(ctx, work_id, &ordered);
        Self {
            items: ordered.into_iter().map(|(_, it)| (it.id, it)).collect(),
            numbers,
            langs: work_language_tags(ctx, work_id),
        }
    }

    /// `item_id`'s row, or `None` when this Work has no such item.
    ///
    /// Kept separate from [`Self::generated_name`] so a caller can tell "the store does not
    /// know this item" (leave whatever is on screen alone) from "this item has no generated
    /// name" (an untitled note) — two answers that a single `Option<String>` would blur
    /// into one, and the second is the one that must overwrite a stale caption.
    pub fn item(&self, item_id: u64) -> Option<&BinderItemDto> {
        self.items.get(&item_id)
    }

    /// What the item `uid` is called on screen: its title, or its generated name. `None`
    /// when this Work has no such item, or it has neither.
    pub fn shown_name(&self, uid: uuid::Uuid) -> Option<String> {
        let it = self.items.values().find(|it| it.uid == uid)?;
        if it.title.trim().is_empty() {
            self.generated_name(it)
        } else {
            Some(it.title.clone())
        }
    }

    /// The name an **untitled** row is shown under — "Chapter 3", or "Chapter" when the
    /// manuscript does not number, or "Scene 2". `None` for a titled row (it has its own
    /// name) and for a note (which has none to generate).
    pub fn generated_name(&self, it: &BinderItemDto) -> Option<String> {
        fallback_label_for(it, &self.numbers, &self.langs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use frontend::common::entities::BinderItemSubRole;
    use skribisto_model::compile::StreamLevel;

    fn dto(title: &str, sub_role: BinderItemSubRole) -> BinderItemDto {
        BinderItemDto {
            title: title.to_string(),
            sub_role,
            ..Default::default()
        }
    }

    fn numbered(level: StreamLevel, n: usize) -> Numbered {
        Numbered {
            level,
            book: n,
            part: n,
            chapter: n,
        }
    }

    /// The numbers of a Work in which the row built by [`dto`] (id 0) carries `n`.
    fn numbers_of(n: &Numbered) -> WorkNumbers {
        WorkNumbers {
            structural: HashMap::from([(0, *n)]),
            scenes: HashMap::new(),
        }
    }

    /// The numbers of a Work in which the row built by [`dto`] is scene `n` of its chapter.
    fn scene_numbers(n: usize) -> WorkNumbers {
        WorkNumbers {
            structural: HashMap::new(),
            scenes: HashMap::from([(0, n)]),
        }
    }

    /// A titled row is named by its writer, whatever else is true of it.
    #[test]
    fn a_titled_row_has_no_fallback() {
        let it = dto("The Storm", BinderItemSubRole::ChapterScene);
        let n = numbered(StreamLevel::Chapter, 3);
        assert_eq!(
            fallback_label_for(&it, &numbers_of(&n), &["en".into()]),
            None
        );
    }

    /// Untitled but numbered: the full heading, exactly what the export prints.
    #[test]
    fn an_untitled_numbered_chapter_is_named_by_its_heading() {
        let it = dto("", BinderItemSubRole::ChapterScene);
        let n = numbered(StreamLevel::Chapter, 3);
        assert_eq!(
            fallback_label_for(&it, &numbers_of(&n), &["en".into()]).as_deref(),
            Some("Chapter 3")
        );
        assert_eq!(
            fallback_label_for(&it, &numbers_of(&n), &["fr".into()]).as_deref(),
            Some("Chapitre 3")
        );
    }

    /// A project with no language yet names its rows in the interface's language, not
    /// in English: a French writer who has not picked a manuscript language reads
    /// "Chapitre 3", and one who has picked one reads that language's word.
    #[test]
    fn a_project_without_a_language_speaks_the_interface_s() {
        let it = dto("", BinderItemSubRole::ChapterScene);
        let n = numbered(StreamLevel::Chapter, 3);
        assert_eq!(
            fallback_label_in(&it, &numbers_of(&n), &[], "fr-FR").as_deref(),
            Some("Chapitre 3")
        );
        assert_eq!(
            fallback_label_in(&it, &numbers_of(&n), &["de".into()], "fr-FR").as_deref(),
            Some("Kapitel 3"),
            "the project's own language wins"
        );
        assert_eq!(
            fallback_label_in(&it, &numbers_of(&n), &[], "").as_deref(),
            Some("Chapter 3"),
            "no interface language either: the catalogue's source"
        );
    }

    /// **Untitled *and* unnumbered — an untitled prologue.** It has no ordinal and no name,
    /// and it used to render as a completely blank row. The bare structural word at least
    /// says what it is.
    #[test]
    fn an_untitled_unnumbered_chapter_still_says_what_it_is() {
        let it = dto("", BinderItemSubRole::ChapterScene);
        assert_eq!(
            fallback_label_for(&it, &WorkNumbers::default(), &["en".into()]).as_deref(),
            Some("Chapter")
        );
        assert_eq!(
            fallback_label_for(&it, &WorkNumbers::default(), &["fr".into()]).as_deref(),
            Some("Chapitre")
        );
        // And a Part says "Part", not "Chapter".
        let part = dto("", BinderItemSubRole::Part);
        assert_eq!(
            fallback_label_for(&part, &WorkNumbers::default(), &["en".into()]).as_deref(),
            Some("Part")
        );
    }

    /// An untitled scene is named after its place in its chapter, in the row's language,
    /// with no badge; a titled one keeps its title.
    #[test]
    fn an_untitled_scene_is_named_by_its_ordinal() {
        let it = dto("", BinderItemSubRole::Scene);
        assert_eq!(
            fallback_label_for(&it, &scene_numbers(3), &["en".into()]).as_deref(),
            Some("Scene 3")
        );
        assert_eq!(
            fallback_label_for(&it, &scene_numbers(3), &["fr".into()]).as_deref(),
            Some("Scène 3")
        );
        assert_eq!(
            fallback_label_in(&it, &scene_numbers(2), &[], "de").as_deref(),
            Some("Szene 2"),
            "no project language: the interface's"
        );
        let (shown, badge) = label_and_badge("", Some("Scene 3"), None);
        assert_eq!((shown.as_str(), badge), ("Scene 3", None));

        let titled = dto("The Storm", BinderItemSubRole::Scene);
        assert_eq!(
            fallback_label_for(&titled, &scene_numbers(3), &["en".into()]),
            None
        );
    }

    /// A scene in no chapter, or out of the stream (in the trash), reads the bare word.
    #[test]
    fn a_scene_without_an_ordinal_reads_the_bare_word() {
        let it = dto("", BinderItemSubRole::Scene);
        assert_eq!(
            fallback_label_for(&it, &WorkNumbers::default(), &["en".into()]).as_deref(),
            Some("Scene")
        );
        assert_eq!(
            fallback_label_for(&it, &WorkNumbers::default(), &["it".into()]).as_deref(),
            Some("Scena")
        );
    }

    /// A row out of the stream is named by its bare word, never by a number, and in the
    /// language given; a titled row and a note have no such name.
    #[test]
    fn a_row_out_of_the_stream_is_named_by_its_bare_word() {
        let en = ["en".to_string()];
        assert_eq!(
            out_of_stream_name(&BinderItemSubRole::Scene, "", &en).as_deref(),
            Some("Scene")
        );
        assert_eq!(
            out_of_stream_name(&BinderItemSubRole::ChapterScene, " ", &["fr".into()]).as_deref(),
            Some("Chapitre")
        );
        assert_eq!(
            out_of_stream_name(&BinderItemSubRole::Scene, "Rain", &en),
            None
        );
        assert_eq!(out_of_stream_name(&BinderItemSubRole::Note, "", &en), None);
    }

    /// A note has no generated name, so it stays blank rather than acquiring a label like
    /// "Note" that would be noise on every untitled note in the binder.
    #[test]
    fn a_note_gets_no_fallback() {
        let it = dto("", BinderItemSubRole::Note);
        assert_eq!(
            fallback_label_for(&it, &WorkNumbers::default(), &["en".into()]),
            None
        );
    }

    /// **The end-of-book marker is the one row that is always nameless.** It is
    /// contentless by construction, so it can never be titled, and it opens no level, so
    /// it can never be numbered — which rendered it as an icon and no text at all, on
    /// every project a New Work template has ever made. It is named after what it is.
    #[test]
    fn the_end_of_book_marker_is_named_after_what_it_is() {
        let it = dto("", BinderItemSubRole::BookEnd);
        let label = fallback_label_for(&it, &WorkNumbers::default(), &["en".into()]);
        assert!(
            label.as_deref().is_some_and(|s| !s.trim().is_empty()),
            "the end marker must not render as a blank row"
        );
        // And `label_and_badge` shows it rather than an empty string with a badge.
        let (shown, badge) = crate::models::label_and_badge("", label.as_deref(), None);
        assert_eq!(shown, label.unwrap());
        assert_eq!(badge, None);
    }

    /// A marker the writer *did* name keeps their name — the titled check runs first, as
    /// it does for every other row.
    #[test]
    fn a_named_end_marker_keeps_its_name() {
        let it = dto("Finis", BinderItemSubRole::BookEnd);
        assert_eq!(
            fallback_label_for(&it, &WorkNumbers::default(), &["en".into()]),
            None
        );
    }

    /// [`ordered_item_dtos`] must answer in the **binder's stored relationship order**, not
    /// in whatever order the store hands rows back.
    ///
    /// `get_binder_item_multi` answers in db-key order, which for a freshly created
    /// manuscript happens to match creation order — so a version that forgot to re-order by
    /// `item_ids` looks correct until the writer moves a chapter, and then every chapter
    /// after it is numbered by where it *was*.
    #[test]
    fn the_ordered_stream_follows_the_binders_own_order_not_the_stores() {
        use frontend::commands::{binder_commands, binder_item_commands, work_commands};
        use frontend::common::entities::BinderItemRole;
        use frontend::direct_access::{CreateBinderDto, CreateBinderItemDto, CreateWorkDto};

        let ctx = AppContext::new();
        let work =
            work_commands::create_orphan_work(&ctx, None, &CreateWorkDto::default()).unwrap();
        let binder = binder_commands::create_binder(
            &ctx,
            None,
            &CreateBinderDto {
                name: "Manuscript".into(),
                activated: true,
                ..Default::default()
            },
            work.id,
            0,
        )
        .unwrap();
        let make = |title: &str, index: i32| {
            binder_item_commands::create_binder_item(
                &ctx,
                None,
                &CreateBinderItemDto {
                    status: None,
                    title: title.into(),
                    role: BinderItemRole::Item,
                    sub_role: BinderItemSubRole::ChapterScene,
                    activated: true,
                    is_exportable: true,
                    ..Default::default()
                },
                binder.id,
                index,
            )
            .unwrap()
            .id
        };
        let first = make("first", -1);
        let second = make("second", -1);
        // Created last, inserted at the top: creation order and stream order now disagree.
        let inserted = make("inserted", 0);

        let stream: Vec<u64> = ordered_item_dtos(&ctx, work.id)
            .iter()
            .map(|(_, it)| it.id)
            .collect();
        assert_eq!(stream, vec![inserted, first, second]);

        // And the numbering that reads it agrees: the newest row is chapter 1.
        let names = NameContext::read(&ctx, work.id);
        let it = names
            .item(inserted)
            .expect("the inserted row is in the stream");
        assert_eq!(it.title, "inserted");
        assert_eq!(names.item(u64::MAX).map(|it| it.id), None);
    }

    /// The display rule: a badge accompanies a real title, and never a generated name —
    /// "3. Chapter 3" is the duplication the whole feature removes.
    #[test]
    fn the_badge_never_doubles_a_generated_name() {
        assert_eq!(
            label_and_badge("The Storm", None, Some(3)),
            ("The Storm".to_string(), Some(3))
        );
        assert_eq!(
            label_and_badge("", Some("Chapter 3"), Some(3)),
            ("Chapter 3".to_string(), None)
        );
        assert_eq!(label_and_badge("", None, None), (String::new(), None));
    }
}
