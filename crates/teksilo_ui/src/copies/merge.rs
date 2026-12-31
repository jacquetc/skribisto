// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What bringing a copy into the project would do, as the writer reads it
//! before anything is written, and the answers they give.
//!
//! [`Review`] is the plan `copy_management` made of the two files, with one
//! answer per question. It holds no widget and no signal: the review dialog
//! (`merge_view`) shows it, and `merge_flow` sends its answers. The words for
//! each line of it are chosen here too, by plain functions of the plan.
//!
//! The plan arrives as names (`"text"`, `"removed_vs_changed"`, `"mine"`),
//! which are those of `project_merge::plan`. A name this build does not know
//! is not dropped: an unknown kind of row is listed by its title alone, and an
//! unknown kind of question is worded as a field given two values. Every
//! question about a value shows the two values, in the writer's words: yes
//! and no, a choice the project file names (a type, a category, a quotation
//! style) by the word the app uses for it, the days of a writing plan by
//! their names. A field or a choice this build has no word for (one a later
//! build added) is called "Another setting", and its values are shown as the
//! file writes them, which is all there is to show.

use std::collections::BTreeMap;

use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;

use frontend::copy_management::{
    CopyMergeAnalysis, CopyMergeBase, CopyMergeOutcome, CopyMergePlanDto, CopyMergeResultDto,
};

use super::CopyNow;

/// The writer's answer to one question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Answer {
    /// Keep the project's version.
    Mine,
    /// Take the copy's version.
    Other,
    /// Keep both: for a text, the copy's paragraphs after the project's.
    Both,
}

impl Answer {
    /// The name an answer has in the commands.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Answer::Mine => "mine",
            Answer::Other => "other",
            Answer::Both => "both",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        match name {
            "mine" => Some(Answer::Mine),
            "other" => Some(Answer::Other),
            "both" => Some(Answer::Both),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> LocalizedString {
        match self {
            Answer::Mine => tr!(copies_merge_answer_mine()),
            Answer::Other => tr!(copies_merge_answer_other()),
            Answer::Both => tr!(copies_merge_answer_both()),
        }
    }
}

/// What kind of disagreement a question is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConflictKind {
    Text,
    Scalar,
    RemovedVsChanged,
    TrashedVsEdited,
    Moved,
    Bytes,
    Clash,
}

impl ConflictKind {
    fn named(name: &str) -> Self {
        match name {
            "text" => ConflictKind::Text,
            "removed_vs_changed" => ConflictKind::RemovedVsChanged,
            "trashed_vs_edited" => ConflictKind::TrashedVsEdited,
            "moved" => ConflictKind::Moved,
            "bytes" => ConflictKind::Bytes,
            "clash" => ConflictKind::Clash,
            _ => ConflictKind::Scalar,
        }
    }
}

/// What a row of the plan is a row of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    Text,
    Item,
    Binder,
    Tag,
    Status,
    Template,
    Word,
    Rule,
    Asset,
    Resource,
    Pace,
    Settings,
    Note,
    File,
}

impl RowKind {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "text" => RowKind::Text,
            "item" => RowKind::Item,
            "binder" => RowKind::Binder,
            "tag" => RowKind::Tag,
            "status" => RowKind::Status,
            "template" => RowKind::Template,
            "word" => RowKind::Word,
            "rule" => RowKind::Rule,
            "asset" => RowKind::Asset,
            "resource" => RowKind::Resource,
            "pace" => RowKind::Pace,
            "settings" => RowKind::Settings,
            "note" => RowKind::Note,
            "file" => RowKind::File,
            _ => return None,
        })
    }

    fn label(self) -> LocalizedString {
        match self {
            RowKind::Text => tr!(copies_merge_kind_text()),
            RowKind::Item => tr!(copies_merge_kind_item()),
            RowKind::Binder => tr!(copies_merge_kind_binder()),
            RowKind::Tag => tr!(copies_merge_kind_tag()),
            RowKind::Status => tr!(copies_merge_kind_status()),
            RowKind::Template => tr!(copies_merge_kind_template()),
            RowKind::Word => tr!(copies_merge_kind_word()),
            RowKind::Rule => tr!(copies_merge_kind_rule()),
            RowKind::Asset => tr!(copies_merge_kind_asset()),
            RowKind::Resource => tr!(copies_merge_kind_resource()),
            RowKind::Pace => tr!(copies_merge_kind_pace()),
            RowKind::Settings => tr!(copies_merge_kind_settings()),
            RowKind::Note => tr!(copies_merge_kind_note()),
            RowKind::File => tr!(copies_merge_kind_file()),
        }
    }
}

/// How a row came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowClass {
    /// Only the project changed it: it is already there.
    Mine,
    /// Only the copy changed it: taken.
    Other,
    /// Both changed it, and it merged without a question.
    Merged,
    /// Both changed it, and the writer is asked.
    Conflict,
}

impl RowClass {
    /// A row with questions is one to decide, whatever name its class came
    /// under.
    fn named(name: &str, has_conflicts: bool) -> Self {
        match name {
            _ if has_conflicts => RowClass::Conflict,
            "mine" => RowClass::Mine,
            "other" => RowClass::Other,
            _ => RowClass::Merged,
        }
    }
}

/// `text` from a plan, with what it says by a mark
/// (`frontend::copy_management::merging::UNNAMED_BINDER_MARK`, two of them around it) said
/// in the writer's language: a binder with no name by its place, "Binder 2"; an untitled
/// scene or chapter by the name the binder shows it under; what only the copy has, by
/// those words after its name; and what no file holds, two marks with nothing between, as
/// untitled.
pub(crate) fn spoken(text: &str) -> String {
    use frontend::copy_management::merging::{IN_COPY, UNNAMED_BINDER_MARK as MARK, marked_name};
    if !text.contains(MARK) {
        return text.to_string();
    }
    let mut out = String::new();
    for (n, part) in text.split(MARK).enumerate() {
        // Every odd part lies between two marks: a place, when it is one.
        match (n % 2, part.parse::<u64>()) {
            (1, Ok(place)) => {
                out.push_str(&tr!(copies_merge_unnamed_binder(place = place as i64)).resolve_now())
            }
            (1, Err(_)) if part == IN_COPY => {
                out.push_str(&tr!(copies_merge_in_copy()).resolve_now())
            }
            // Two marks with nothing between: what no file holds, untitled.
            (1, Err(_)) if part.is_empty() => out.push_str(&tr!(untitled()).resolve_now()),
            (1, Err(_)) => match marked_name(part) {
                Some((name, lang)) => {
                    out.push_str(&crate::models::say_generated_name(name, lang));
                }
                None => {
                    out.push(MARK);
                    out.push_str(part);
                    out.push(MARK);
                }
            },
            _ => out.push_str(part),
        }
    }
    out
}

/// One thing that differs between the two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) key: String,
    /// `None`: a kind this build has no word for.
    pub(crate) kind: Option<RowKind>,
    pub(crate) title: String,
    pub(crate) class: RowClass,
}

impl Row {
    /// The item whose text this row is.
    pub(crate) fn item_uid(&self) -> Option<uuid::Uuid> {
        self.key
            .strip_prefix("text/")?
            .split('/')
            .next()?
            .parse()
            .ok()
    }

    /// A text can be read side by side.
    pub(crate) fn is_text(&self) -> bool {
        self.kind == Some(RowKind::Text)
    }

    /// The row as the list names it: its kind, then its title.
    pub(crate) fn label(&self) -> LocalizedString {
        match (self.kind, self.title.is_empty()) {
            (Some(kind), true) => kind.label(),
            (Some(kind), false) => {
                let title = self.title.clone();
                teksilo::i18n::localized(move || {
                    tr!(copies_merge_row(
                        kind = kind.label().resolve_now(),
                        title = title.clone()
                    ))
                    .resolve_now()
                })
            }
            (None, _) => lit!(self.title.clone()),
        }
    }
}

/// What a question about a value is about, by the name the plan gives the
/// field. The plan names fields as the project file does; the writer is shown
/// a word of their own language, and "another setting" for a field this
/// build has no word for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Title,
    Subtitle,
    Name,
    Label,
    Color,
    Description,
    Body,
    Author,
    Status,
    Cover,
    Favorite,
    Exportable,
    Numbering,
    Goal,
    Category,
    Resolved,
    Type,
    Schedule,
    TypingAids,
    Replacement,
    Word,
    PictureDescription,
    Location,
    TagOptions,
    ExportStyle,
    Order,
    InUse,
    TargetDate,
    TargetCount,
    PictureFile,
    Language,
    Other,
}

impl Field {
    /// The field a plan calls `what`. A field of a group (`group.field`) is
    /// told by its group when the group has a word.
    pub(crate) fn named(what: &str) -> Self {
        let (group, last) = match what.split_once('.') {
            Some((group, rest)) => (group, rest.rsplit('.').next().unwrap_or(rest)),
            None => ("", what),
        };
        if group == "smart_punctuation" {
            return Field::TypingAids;
        }
        match last {
            "title" | "text" => Field::Title,
            "sub_title" => Field::Subtitle,
            "name" => Field::Name,
            "label" => Field::Label,
            "color" => Field::Color,
            "details" | "description" => Field::Description,
            "body" => Field::Body,
            "author_name" | "author_initials" => Field::Author,
            "status_id" => Field::Status,
            "cover_id" => Field::Cover,
            "is_favorite" | "starred" => Field::Favorite,
            "is_exportable" => Field::Exportable,
            "exclude_from_numbering"
            | "number_chapters"
            | "part_resets_chapter"
            | "chapter_flat" => Field::Numbering,
            "word_count_goal" | "char_count_goal" | "goal_unit" => Field::Goal,
            "category" => Field::Category,
            "resolved" => Field::Resolved,
            "role" | "sub_role" | "kind" => Field::Type,
            "start_date" | "end_date" | "weekday_mask" | "active" => Field::Schedule,
            "smart_punctuation" | "custom_replacement_rules_enabled" => Field::TypingAids,
            "trigger" | "replacement" | "enabled" => Field::Replacement,
            "word" => Field::Word,
            "alt" => Field::PictureDescription,
            "location" => Field::Location,
            "discoverable" | "write_in_italics" | "creates_in" | "note_template" => {
                Field::TagOptions
            }
            "export_style" => Field::ExportStyle,
            "order" => Field::Order,
            "activated" => Field::InUse,
            "target_date" => Field::TargetDate,
            "target_word_count" => Field::TargetCount,
            "file_name" | "mime_type" | "width" | "height" | "byte_size" => Field::PictureFile,
            "dict_language" => Field::Language,
            _ => Field::Other,
        }
    }

    pub(crate) fn label(self) -> LocalizedString {
        match self {
            Field::Title => tr!(copies_merge_field_title()),
            Field::Subtitle => tr!(copies_merge_field_subtitle()),
            Field::Name => tr!(copies_merge_field_name()),
            Field::Label => tr!(copies_merge_field_label()),
            Field::Color => tr!(copies_merge_field_color()),
            Field::Description => tr!(copies_merge_field_description()),
            Field::Body => tr!(copies_merge_field_body()),
            Field::Author => tr!(copies_merge_field_author()),
            Field::Status => tr!(copies_merge_field_status()),
            Field::Cover => tr!(copies_merge_field_cover()),
            Field::Favorite => tr!(copies_merge_field_favorite()),
            Field::Exportable => tr!(copies_merge_field_exportable()),
            Field::Numbering => tr!(copies_merge_field_numbering()),
            Field::Goal => tr!(copies_merge_field_goal()),
            Field::Category => tr!(copies_merge_field_category()),
            Field::Resolved => tr!(copies_merge_field_resolved()),
            Field::Type => tr!(copies_merge_field_type()),
            Field::Schedule => tr!(copies_merge_field_schedule()),
            Field::TypingAids => tr!(copies_merge_field_typing_aids()),
            Field::Replacement => tr!(copies_merge_field_replacement()),
            Field::Word => tr!(copies_merge_field_word()),
            Field::PictureDescription => tr!(copies_merge_field_picture_description()),
            Field::Location => tr!(copies_merge_field_location()),
            Field::TagOptions => tr!(copies_merge_field_tag_options()),
            Field::ExportStyle => tr!(copies_merge_field_export_style()),
            Field::Order => tr!(copies_merge_field_order()),
            Field::InUse => tr!(copies_merge_field_in_use()),
            Field::TargetDate => tr!(copies_merge_field_target_date()),
            Field::TargetCount => tr!(copies_merge_field_target_count()),
            Field::PictureFile => tr!(copies_merge_field_picture_file()),
            Field::Language => tr!(copies_merge_field_language()),
            Field::Other => tr!(copies_merge_field_other()),
        }
    }
}

/// How the two values of a question about a field are shown. Every field
/// shows them: a question the writer cannot see the two sides of is one they
/// cannot answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// The writer's own words, a number, a date, a name: as they are. Also a
    /// field this build has no word for (one a later build added), whose
    /// values are all there is to show.
    AsIs,
    /// Yes or no, in the writer's language.
    YesNo,
    /// In use, or in the trash: what a row's `activated` says.
    InUse,
    /// A name the project file gives one of a few choices (`Folder`,
    /// `NeedsWork`, `curly_double`), said in the writer's language.
    Choice,
    /// The days of the week a writing plan counts, from its mask.
    Weekdays,
    /// A list of languages.
    Languages,
    /// A group of settings a project keeps of its own, or follows the
    /// application's for (the typing aids).
    OwnSettings,
}

fn shown(what: &str) -> Shown {
    let last = what.rsplit('.').next().unwrap_or(what);
    match last {
        "is_favorite"
        | "starred"
        | "is_exportable"
        | "exclude_from_numbering"
        | "number_chapters"
        | "part_resets_chapter"
        | "chapter_flat"
        | "resolved"
        | "active"
        | "enabled"
        | "discoverable"
        | "write_in_italics"
        | "custom_replacement_rules_enabled"
        | "override_app_default"
        | "dashes"
        | "ellipsis"
        | "quotes"
        | "pre_punctuation_spacing"
        | "dialogue_marker"
        | "auto_lists_off" => Shown::YesNo,
        "activated" => Shown::InUse,
        "role" | "sub_role" | "kind" | "category" | "goal_unit" | "quote_style"
        | "export_style" => Shown::Choice,
        "weekday_mask" => Shown::Weekdays,
        "dict_language" => Shown::Languages,
        "smart_punctuation" => Shown::OwnSettings,
        _ => Shown::AsIs,
    }
}

/// The value `value` of the field `what`, as the writer reads it. The plan
/// gives each value as the project file writes it; a name of a choice this
/// build does not know (one a later build added) is shown as it is.
fn said(what: &str, value: &str) -> String {
    if shown(what) == Shown::OwnSettings {
        // The group itself differs: one file has settings of its own, the
        // other follows the application's.
        return if value.is_empty() {
            tr!(copies_merge_value_app_settings())
        } else {
            tr!(copies_merge_value_own_settings())
        }
        .resolve_now();
    }
    if value.is_empty() {
        return tr!(copies_merge_value_empty()).resolve_now();
    }
    let last = what.rsplit('.').next().unwrap_or(what);
    let word = match (shown(what), value) {
        (Shown::YesNo, "yes") => Some(tr!(copies_merge_value_yes())),
        (Shown::YesNo, "no") => Some(tr!(copies_merge_value_no())),
        (Shown::InUse, "yes") => Some(tr!(copies_merge_value_in_use())),
        (Shown::InUse, "no") => Some(tr!(copies_merge_value_in_trash())),
        (Shown::Choice, _) => choice_word(last, value),
        (Shown::Weekdays, _) => return weekdays(value).unwrap_or_else(|| value.to_string()),
        (Shown::Languages, _) => return languages(value),
        _ => None,
    };
    word.map(|w| w.resolve_now())
        .unwrap_or_else(|| value.to_string())
}

/// The word for the choice the project file names `value`, in the field
/// `last`. `None` for a name this build does not know.
fn choice_word(last: &str, value: &str) -> Option<LocalizedString> {
    use common::entities::{BinderItemRole, BinderItemSubRole as S};
    Some(match (last, value) {
        ("role", "Item") => tr!(copies_merge_value_role_item()),
        ("role", "Folder") => tr!(create_folder()),
        ("sub_role", _) => {
            let sub_role = match value {
                "Text" => S::Text,
                "None" => S::None,
                "Note" => S::Note,
                "Book" => S::Book,
                "Part" => S::Part,
                "Scene" => S::Scene,
                "ChapterScene" => S::ChapterScene,
                "BookBegin" => S::BookBegin,
                "BookEnd" => S::BookEnd,
                "Paratext" => S::Paratext,
                _ => return None,
            };
            // An item's type is named by its sub-role; the role only tells a
            // folder of notes or of paratext from a single one, and a folder
            // with no sub-role is a folder.
            let role = match sub_role {
                S::None => BinderItemRole::Folder,
                _ => BinderItemRole::Item,
            };
            crate::binder::create_labels::item_type_label(&role, &sub_role)
        }
        ("category", "Planned") => tr!(status_category_planned()),
        ("category", "Drafting") => tr!(status_category_drafting()),
        ("category", "NeedsWork") => tr!(status_category_needs_work()),
        ("category", "Revised") => tr!(status_category_revised()),
        ("category", "Final") => tr!(status_category_final()),
        ("goal_unit", "Words") => tr!(goal_unit_words()),
        ("goal_unit", "Characters") => tr!(goal_unit_characters()),
        ("quote_style", "locale_default") => tr!(settings_quote_style_locale()),
        ("quote_style", "curly_double") => tr!(settings_quote_style_curly()),
        ("quote_style", "curly_single") => tr!(settings_quote_style_curly_single()),
        ("quote_style", "guillemets") => tr!(settings_quote_style_guillemets()),
        ("quote_style", "low_high") => tr!(settings_quote_style_low_high()),
        // A style of the app's own is named in words. A style the writer made
        // is named by the name its file was given from theirs.
        ("export_style", _) => {
            return skribisto_compiler::builtin_presets()
                .iter()
                .find(|p| p.id == value)
                .map(crate::export::preset_display_name);
        }
        // Three lists say `kind`: a resource's, a comment's, a milestone's.
        // Their names do not meet, but for `Item`, which only a milestone uses.
        ("kind", "StoredFile") => tr!(copies_merge_value_resource_stored()),
        ("kind", "LinkedFile") => tr!(copies_merge_value_resource_linked()),
        ("kind", "WebLink") => tr!(copies_merge_value_resource_web()),
        ("kind", "Range") => tr!(copies_merge_value_comment_range()),
        ("kind", "Paragraph") => tr!(copies_merge_value_comment_paragraph()),
        ("kind", "Document") => tr!(copies_merge_value_comment_document()),
        ("kind", "Item") => tr!(copies_merge_value_milestone_item()),
        ("kind", "BookCumulative") => tr!(copies_merge_value_milestone_book()),
        _ => return None,
    })
}

/// The days a writing plan's mask counts, Monday first: bit 0 is Monday, bit
/// 6 Sunday (`pace::is_scheduled_day`). `None` for a value that is no mask.
fn weekdays(value: &str) -> Option<String> {
    let mask: i64 = value.trim().parse().ok()?;
    let days = [
        tr!(pace_day_mon()),
        tr!(pace_day_tue()),
        tr!(pace_day_wed()),
        tr!(pace_day_thu()),
        tr!(pace_day_fri()),
        tr!(pace_day_sat()),
        tr!(pace_day_sun()),
    ];
    let counted: Vec<String> = days
        .into_iter()
        .enumerate()
        .filter(|(bit, _)| mask & (1_i64 << bit) != 0)
        .map(|(_, day)| day.resolve_now())
        .collect();
    Some(if counted.is_empty() {
        tr!(copies_merge_value_no_day()).resolve_now()
    } else {
        counted.join(", ")
    })
}

/// A list of languages as the plan gives it (the file's list, written out),
/// one after the other. A value that is not such a list is shown as it is.
fn languages(value: &str) -> String {
    match serde_json::from_str::<Vec<String>>(value) {
        Ok(list) if list.is_empty() => tr!(copies_merge_value_empty()).resolve_now(),
        Ok(list) => list.join(", "),
        Err(_) => value.to_string(),
    }
}

/// One question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Conflict {
    pub(crate) key: String,
    pub(crate) row_key: String,
    pub(crate) kind: ConflictKind,
    pub(crate) what: String,
    pub(crate) mine: String,
    pub(crate) other: String,
    pub(crate) base: String,
    /// What is done when the writer does not answer. `None`: nothing can be
    /// written until they do.
    pub(crate) default: Option<Answer>,
    pub(crate) allowed: Vec<Answer>,
    /// Whether the plan measured both files against a whole state they had in common.
    /// Without one, that a row one side removed was changed on the other is not known.
    pub(crate) measured: bool,
}

impl Conflict {
    /// What disagrees, in one sentence.
    pub(crate) fn sentence(&self) -> LocalizedString {
        match self.kind {
            ConflictKind::Text => tr!(copies_merge_conflict_text()),
            ConflictKind::Scalar => {
                let field = Field::named(&self.what);
                teksilo::i18n::localized(move || {
                    tr!(copies_merge_conflict_scalar(
                        what = field.label().resolve_now()
                    ))
                    .resolve_now()
                })
            }
            // The default keeps it, so it names the side that still has it: a
            // title cannot tell, an item may have none.
            ConflictKind::RemovedVsChanged => {
                match (self.default == Some(Answer::Other), self.measured) {
                    (true, true) => tr!(copies_merge_conflict_removed_mine()),
                    (false, true) => tr!(copies_merge_conflict_removed_other()),
                    (true, false) => tr!(copies_merge_conflict_gone_mine()),
                    (false, false) => tr!(copies_merge_conflict_gone_other()),
                }
            }
            // Neither side gives a reading here. The default leaves the item
            // out of the trash, so it names the side that changed it.
            ConflictKind::TrashedVsEdited => {
                if self.default == Some(Answer::Other) {
                    tr!(copies_merge_conflict_trashed_mine())
                } else {
                    tr!(copies_merge_conflict_trashed_other())
                }
            }
            ConflictKind::Moved => tr!(copies_merge_conflict_moved()),
            ConflictKind::Bytes => tr!(copies_merge_conflict_bytes(what = self.what.clone())),
            ConflictKind::Clash => tr!(copies_merge_conflict_clash()),
        }
    }

    /// The two versions and the common one, as lines to show under the
    /// sentence: for the kinds whose readings are values. The others carry a
    /// title or a path there, which the sentence and the row already say. Not so a
    /// thing removed inside its row (a comment of a text, a day off of a plan): the
    /// row names the text, and only the reading says which comment.
    pub(crate) fn value_lines(&self) -> Vec<LocalizedString> {
        // A move's readings are the places, and those of files that cannot stand
        // side by side their paths, which are written out as they are.
        let what = match self.kind {
            ConflictKind::Moved | ConflictKind::Clash => String::new(),
            ConflictKind::Scalar => self.what.clone(),
            ConflictKind::RemovedVsChanged if self.key != format!("{}/removed", self.row_key) => {
                String::new()
            }
            _ => return Vec::new(),
        };
        let (mine, other, base) = (self.mine.clone(), self.other.clone(), self.base.clone());
        let mut lines = vec![
            {
                let what = what.clone();
                teksilo::i18n::localized(move || {
                    tr!(copies_merge_value_mine(value = said(&what, &mine))).resolve_now()
                })
            },
            {
                let what = what.clone();
                teksilo::i18n::localized(move || {
                    tr!(copies_merge_value_other(value = said(&what, &other))).resolve_now()
                })
            },
        ];
        if !self.base.is_empty() && self.kind != ConflictKind::RemovedVsChanged {
            lines.push(teksilo::i18n::localized(move || {
                tr!(copies_merge_value_base(value = said(&what, &base))).resolve_now()
            }));
        }
        lines
    }
}

/// Something the writer is told and does not decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoticeKind {
    NoCommonState,
    TextsOnly,
    OrderKeptMine,
    ReadingChanged,
    MoveRefused,
    OutOfTrash,
    CommentDetached,
    KeptBoth,
    DayKeptMine,
    DayShortInCopy,
    ReferenceDropped,
    TrashedWith,
    FootnoteDetached,
    FootnoteRelabelled,
    PairedByTitle,
}

impl NoticeKind {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "no_common_state" => NoticeKind::NoCommonState,
            "texts_only" => NoticeKind::TextsOnly,
            "order_kept_mine" => NoticeKind::OrderKeptMine,
            "reading_changed" => NoticeKind::ReadingChanged,
            "move_refused" => NoticeKind::MoveRefused,
            "out_of_trash" => NoticeKind::OutOfTrash,
            "comment_detached" => NoticeKind::CommentDetached,
            "kept_both" => NoticeKind::KeptBoth,
            "day_kept_mine" => NoticeKind::DayKeptMine,
            "day_short_in_copy" => NoticeKind::DayShortInCopy,
            "reference_dropped" => NoticeKind::ReferenceDropped,
            "trashed_with" => NoticeKind::TrashedWith,
            "footnote_detached" => NoticeKind::FootnoteDetached,
            "footnote_relabelled" => NoticeKind::FootnoteRelabelled,
            "paired_by_title" => NoticeKind::PairedByTitle,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) kind: NoticeKind,
    pub(crate) subject: String,
}

impl Notice {
    /// The notice in one sentence. `None` for the two that say what the merge
    /// is measured against: the first line of the review says it
    /// ([`base_line`]), once.
    pub(crate) fn sentence(&self) -> Option<LocalizedString> {
        let subject = self.subject.clone();
        Some(match self.kind {
            NoticeKind::NoCommonState | NoticeKind::TextsOnly => return None,
            NoticeKind::OrderKeptMine => {
                tr!(copies_merge_notice_order_kept_mine(subject = subject))
            }
            NoticeKind::ReadingChanged => {
                tr!(copies_merge_notice_reading_changed(subject = subject))
            }
            NoticeKind::MoveRefused => tr!(copies_merge_notice_move_refused(subject = subject)),
            NoticeKind::OutOfTrash => tr!(copies_merge_notice_out_of_trash(subject = subject)),
            NoticeKind::CommentDetached => {
                tr!(copies_merge_notice_comment_detached(subject = subject))
            }
            NoticeKind::KeptBoth => tr!(copies_merge_notice_kept_both(subject = subject)),
            NoticeKind::DayKeptMine => tr!(copies_merge_notice_day_kept_mine(subject = subject)),
            NoticeKind::DayShortInCopy => {
                tr!(copies_merge_notice_day_short_in_copy(subject = subject))
            }
            NoticeKind::ReferenceDropped => {
                tr!(copies_merge_notice_reference_dropped(subject = subject))
            }
            NoticeKind::TrashedWith => tr!(copies_merge_notice_trashed_with(subject = subject)),
            NoticeKind::FootnoteDetached => {
                tr!(copies_merge_notice_footnote_detached(subject = subject))
            }
            NoticeKind::FootnoteRelabelled => {
                tr!(copies_merge_notice_footnote_relabelled(subject = subject))
            }
            NoticeKind::PairedByTitle => {
                tr!(copies_merge_notice_paired_by_title(subject = subject))
            }
        })
    }
}

/// What the merge is measured against, in one line.
pub(crate) fn base_line(base: &CopyMergeBase) -> LocalizedString {
    match base {
        CopyMergeBase::Snapshot => tr!(copies_merge_base_snapshot()),
        CopyMergeBase::TextHistory => tr!(copies_merge_base_text_history()),
        CopyMergeBase::None => tr!(copies_merge_base_none()),
    }
}

/// What is said when the two files gave no plan. `None` for a plan that is
/// ready. `name` is the copy's file name; `now`, where the copy stands once this
/// is read ([`CopyNow`]).
pub(crate) fn analysis_refusal(
    outcome: &CopyMergeAnalysis,
    name: &str,
    now: CopyNow,
) -> Option<LocalizedString> {
    let name = name.to_string();
    let gone = now == CopyNow::Gone;
    Some(match outcome {
        CopyMergeAnalysis::Ready => return None,
        CopyMergeAnalysis::NothingToMerge if gone => tr!(copies_merge_nothing_gone()),
        CopyMergeAnalysis::NothingToMerge => tr!(copies_merge_nothing()),
        CopyMergeAnalysis::OtherUnreadable => tr!(copies_unreadable_text(name = name)),
        CopyMergeAnalysis::OtherNeedsNewerVersion if gone => {
            tr!(copies_newer_version_text_gone(name = name))
        }
        CopyMergeAnalysis::OtherNeedsNewerVersion => tr!(copies_newer_version_text(name = name)),
        CopyMergeAnalysis::DifferentProject => tr!(copies_different_text(name = name)),
        CopyMergeAnalysis::MineFolderNotWhole => super::folder_not_whole(now),
    })
}

/// What is said when a merge ended with nothing brought together. `None` for
/// one that was. `name` is the copy's file name; `now`, where the copy stands
/// once this is read ([`CopyNow`]).
pub(crate) fn not_merged(
    done: &CopyMergeResultDto,
    name: &str,
    now: CopyNow,
) -> Option<LocalizedString> {
    let name = name.to_string();
    let gone = now == CopyNow::Gone;
    Some(match done.outcome {
        CopyMergeOutcome::Merged => return None,
        CopyMergeOutcome::PlanChanged => tr!(copies_merge_plan_changed()),
        CopyMergeOutcome::Unanswered => tr!(copies_merge_unanswered()),
        // The project's file was replaced by somebody else meanwhile. When a
        // copy of the file that was read is kept, it is the only one left of
        // it: the writer has to be told where it is.
        //
        // So has the copy that was brought in, when the merge kept it. With
        // nothing kept of the project's file, the merge kept that copy only
        // because it was no longer where it came from: the kept one is the
        // only one left, wherever the copy stands for the exchange.
        CopyMergeOutcome::MineChanged
            if done.mine_aside_path.is_empty() && !done.other_aside_path.is_empty() =>
        {
            tr!(copies_merge_mine_changed_incoming_kept(
                path = done.other_aside_path.clone()
            ))
        }
        // With both kept, the copy that was brought in may still be where it
        // came from (the merge lets go of nothing once the project's file was
        // touched): then it is brought in again. Gone from there, the kept one
        // is what is left of it, and is named too.
        CopyMergeOutcome::MineChanged
            if gone && !done.mine_aside_path.is_empty() && !done.other_aside_path.is_empty() =>
        {
            tr!(copies_merge_mine_changed_both_kept(
                path = done.mine_aside_path.clone(),
                copy = done.other_aside_path.clone()
            ))
        }
        CopyMergeOutcome::MineChanged if done.mine_aside_path.is_empty() => {
            if gone {
                tr!(copies_merge_mine_changed_gone())
            } else {
                tr!(copies_merge_mine_changed())
            }
        }
        CopyMergeOutcome::MineChanged if gone => {
            tr!(copies_merge_mine_changed_kept_gone(
                path = done.mine_aside_path.clone()
            ))
        }
        CopyMergeOutcome::MineChanged => {
            tr!(copies_merge_mine_changed_kept(
                path = done.mine_aside_path.clone()
            ))
        }
        CopyMergeOutcome::OtherUnreadable => tr!(copies_merge_other_unreadable(name = name)),
        CopyMergeOutcome::OtherNeedsNewerVersion if gone => {
            tr!(copies_merge_other_newer_version_gone(name = name))
        }
        CopyMergeOutcome::OtherNeedsNewerVersion => {
            tr!(copies_merge_other_newer_version(name = name))
        }
        CopyMergeOutcome::DifferentProject => tr!(copies_merge_different_project(name = name)),
        CopyMergeOutcome::TargetFolderNotWhole => super::folder_not_whole(now),
        CopyMergeOutcome::TargetMissing => tr!(copies_merge_target_missing()),
    })
}

/// What follows "the two are brought together": where the two versions from
/// before are, what happened to the comments, and which texts to reread.
/// `in_backups`: the versions were kept in the app's own folder, which Backups
/// lists; otherwise they are named by their paths.
pub(crate) fn merged_details(
    done: &CopyMergeResultDto,
    in_backups: bool,
    reread: &[String],
) -> Vec<LocalizedString> {
    let mut lines = vec![if in_backups {
        tr!(copies_merge_kept_in_backups())
    } else {
        tr!(copies_merge_kept_at(
            mine = done.mine_aside_path.clone(),
            other = done.other_aside_path.clone()
        ))
    }];
    if done.comments_moved > 0 {
        lines.push(tr!(copies_merge_comments_moved(
            count = done.comments_moved as i64
        )));
    }
    if done.comments_orphaned > 0 {
        lines.push(tr!(copies_merge_comments_orphaned(
            count = done.comments_orphaned as i64
        )));
    }
    if !reread.is_empty() {
        let titles = reread
            .iter()
            .map(|title| format!("“{title}”"))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(tr!(copies_merge_reread(titles = titles)));
    }
    lines
}

/// A row to decide, with its questions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) row: Row,
    pub(crate) conflicts: Vec<Conflict>,
}

/// The plan of one merge and the writer's answers to it.
#[derive(Debug, Clone)]
pub(crate) struct Review {
    /// The project's file and the copy's, as the plan read them.
    pub(crate) mine: String,
    pub(crate) other: String,
    /// Names the two files as read: an answer is given for this plan only.
    pub(crate) fingerprint: String,
    pub(crate) base: CopyMergeBase,
    rows: Vec<Row>,
    conflicts: Vec<Conflict>,
    notices: Vec<Notice>,
    /// One answer per conflict key: the writer's, or the default it came with.
    answers: BTreeMap<String, Answer>,
}

impl Review {
    /// The review of `plan`, with every default preselected. The parallel
    /// vectors are read by position; a position one of them lacks reads as
    /// empty.
    pub(crate) fn of(plan: &CopyMergePlanDto, mine: &str, other: &str) -> Self {
        fn at(values: &[String], i: usize) -> &str {
            values.get(i).map(String::as_str).unwrap_or_default()
        }
        let conflicts: Vec<Conflict> = (0..plan.conflict_keys.len())
            .map(|i| Conflict {
                key: plan.conflict_keys[i].clone(),
                row_key: at(&plan.conflict_row_keys, i).to_string(),
                kind: ConflictKind::named(at(&plan.conflict_kinds, i)),
                what: spoken(at(&plan.conflict_whats, i)),
                mine: spoken(at(&plan.conflict_mine, i)),
                other: spoken(at(&plan.conflict_other, i)),
                base: spoken(at(&plan.conflict_base, i)),
                default: Answer::named(at(&plan.conflict_defaults, i)),
                allowed: at(&plan.conflict_allowed, i)
                    .split(',')
                    .filter_map(|name| Answer::named(name.trim()))
                    .collect(),
                measured: plan.base_kind == CopyMergeBase::Snapshot,
            })
            .collect();
        let rows = (0..plan.row_keys.len())
            .map(|i| {
                let key = plan.row_keys[i].clone();
                let has_conflicts = conflicts.iter().any(|c| c.row_key == key);
                Row {
                    kind: RowKind::named(at(&plan.row_kinds, i)),
                    title: spoken(at(&plan.row_titles, i)),
                    class: RowClass::named(at(&plan.row_classes, i), has_conflicts),
                    key,
                }
            })
            .collect();
        let notices = (0..plan.notice_kinds.len())
            .filter_map(|i| {
                Some(Notice {
                    kind: NoticeKind::named(&plan.notice_kinds[i])?,
                    subject: spoken(at(&plan.notice_subjects, i)),
                })
            })
            .collect();
        let answers = conflicts
            .iter()
            .filter_map(|c| Some((c.key.clone(), c.default?)))
            .collect();
        Self {
            mine: mine.to_string(),
            other: other.to_string(),
            fingerprint: plan.plan_fingerprint.clone(),
            base: plan.base_kind.clone(),
            rows,
            conflicts,
            notices,
            answers,
        }
    }

    pub(crate) fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    pub(crate) fn conflict(&self, key: &str) -> Option<&Conflict> {
        self.conflicts.iter().find(|c| c.key == key)
    }

    pub(crate) fn row(&self, key: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.key == key)
    }

    /// The notices that have a sentence of their own, in the plan's order.
    pub(crate) fn notice_lines(&self) -> Vec<LocalizedString> {
        self.notices.iter().filter_map(Notice::sentence).collect()
    }

    /// The answer in force for the conflict `key`.
    pub(crate) fn answer(&self, key: &str) -> Option<Answer> {
        self.answers.get(key).copied()
    }

    /// Answer the conflict `key`. `false`, and nothing changes, when there is
    /// no such conflict or it does not allow that answer.
    pub(crate) fn set_answer(&mut self, key: &str, answer: Answer) -> bool {
        let allowed = self
            .conflict(key)
            .is_some_and(|c| c.allowed.contains(&answer));
        if allowed {
            self.answers.insert(key.to_string(), answer);
        }
        allowed
    }

    /// How many conflicts have no answer yet. Nothing is written while one
    /// does.
    pub(crate) fn unanswered(&self) -> usize {
        self.conflicts
            .iter()
            .filter(|c| !self.answers.contains_key(&c.key))
            .count()
    }

    /// Whether "keep both for all" would answer anything.
    pub(crate) fn can_keep_both(&self) -> bool {
        self.conflicts
            .iter()
            .any(|c| !self.answers.contains_key(&c.key) && c.allowed.contains(&Answer::Both))
    }

    /// Answer Both on every conflict still without an answer that allows it.
    /// An answer already given, a default included, is left alone. Returns the
    /// keys it answered.
    pub(crate) fn keep_both_for_all(&mut self) -> Vec<String> {
        let keys: Vec<String> = self
            .conflicts
            .iter()
            .filter(|c| !self.answers.contains_key(&c.key) && c.allowed.contains(&Answer::Both))
            .map(|c| c.key.clone())
            .collect();
        for key in &keys {
            self.answers.insert(key.clone(), Answer::Both);
        }
        keys
    }

    /// The answers as the command takes them: conflict keys, and the name of
    /// the answer to each, in the plan's order. Every answer in force is
    /// sent, a default left as it was included: what is written is what was
    /// shown.
    pub(crate) fn choices_for_apply(&self) -> (Vec<String>, Vec<String>) {
        self.conflicts
            .iter()
            .filter_map(|c| {
                let answer = self.answers.get(&c.key)?;
                Some((c.key.clone(), answer.name().to_string()))
            })
            .unzip()
    }

    /// The rows to decide, each with its questions, in the plan's order.
    pub(crate) fn groups(&self) -> Vec<Group> {
        self.rows
            .iter()
            .filter_map(|row| {
                let conflicts: Vec<Conflict> = self
                    .conflicts
                    .iter()
                    .filter(|c| c.row_key == row.key)
                    .cloned()
                    .collect();
                (!conflicts.is_empty()).then(|| Group {
                    row: row.clone(),
                    conflicts,
                })
            })
            .collect()
    }

    fn of_class(&self, class: RowClass) -> Vec<Row> {
        self.rows
            .iter()
            .filter(|row| row.class == class)
            .cloned()
            .collect()
    }

    /// Rows both changed, merged without a question.
    pub(crate) fn merged_rows(&self) -> Vec<Row> {
        self.of_class(RowClass::Merged)
    }

    /// Rows only the copy changed: taken from it.
    pub(crate) fn taken_rows(&self) -> Vec<Row> {
        self.of_class(RowClass::Other)
    }

    /// How many rows only the project changed: already there, and kept.
    pub(crate) fn kept_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.class == RowClass::Mine)
            .count()
    }

    /// The rows of the texts answered Both: the copy's paragraphs are put
    /// after the project's there, unmarked, so the writer rereads them.
    pub(crate) fn texts_kept_both(&self) -> Vec<&Row> {
        self.conflicts
            .iter()
            .filter(|c| {
                c.kind == ConflictKind::Text && self.answers.get(&c.key) == Some(&Answer::Both)
            })
            .filter_map(|c| self.row(&c.row_key))
            .collect()
    }
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
