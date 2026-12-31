// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What a merge found and what it asks: the plan the writer reads before
//! anything is written.

use crate::Side;
use std::collections::{BTreeMap, BTreeSet};

/// The writer's answer to one conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Choice {
    /// Keep the project's version.
    Mine,
    /// Take the copy's version.
    Other,
    /// Keep both: for a text, the copy's paragraphs after the project's.
    Both,
}

impl Choice {
    /// The side an answer keeps, when it keeps one.
    pub fn side(self) -> Option<Side> {
        match self {
            Choice::Mine => Some(Side::Mine),
            Choice::Other => Some(Side::Other),
            Choice::Both => None,
        }
    }

    /// The name an answer has in a use case's input.
    pub fn name(self) -> &'static str {
        match self {
            Choice::Mine => "mine",
            Choice::Other => "other",
            Choice::Both => "both",
        }
    }

    /// The answer a name stands for.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "mine" => Some(Choice::Mine),
            "other" => Some(Choice::Other),
            "both" => Some(Choice::Both),
            _ => None,
        }
    }
}

/// What kind of disagreement a conflict is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConflictKind {
    /// One text changed on both sides where the changes meet, or with no
    /// common version to tell the changes by. No default, as for a clash:
    /// the writer answers it before anything is written.
    Text,
    /// One field given two values.
    Scalar,
    /// Removed on one side, changed on the other. The default keeps it.
    RemovedVsChanged,
    /// Put in the trash on one side, changed on the other. The default leaves
    /// it out of the trash.
    TrashedVsEdited,
    /// Moved to two places. The default is the project's.
    Moved,
    /// A file whose bytes both sides changed. The default is the project's.
    Bytes,
    /// Files of the two sides that cannot stand side by side: one is where
    /// another needs a folder, or a disk may take their names for one. The
    /// readings are the paths each side has, and one side's are kept, all of
    /// them. No default: whatever is chosen leaves files out, so the writer
    /// chooses.
    Clash,
}

impl ConflictKind {
    /// The name a kind has in a use case's output.
    pub fn name(self) -> &'static str {
        match self {
            ConflictKind::Text => "text",
            ConflictKind::Scalar => "scalar",
            ConflictKind::RemovedVsChanged => "removed_vs_changed",
            ConflictKind::TrashedVsEdited => "trashed_vs_edited",
            ConflictKind::Moved => "moved",
            ConflictKind::Bytes => "bytes",
            ConflictKind::Clash => "clash",
        }
    }
}

/// One disagreement between the two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// Its name, the same at every run over the same two files: what an
    /// answer is given for.
    pub key: String,
    pub kind: ConflictKind,
    /// What it is about, for the writer: a field's name, a file's path. Empty
    /// for a text, which its row names.
    pub what: String,
    /// The project's version, the copy's, and the common one when there is
    /// one, as short readings. Empty for a text ([`crate::Merged::texts`] has
    /// the whole of it) and for something a side does not have.
    pub mine: String,
    pub other: String,
    pub base: String,
    /// What is done when the writer does not answer. `None`: nothing can be
    /// written until they do.
    pub default: Option<Choice>,
    /// The answers that can be given.
    pub allowed: Vec<Choice>,
    /// The answer in force: the writer's, or the default.
    pub chosen: Option<Choice>,
}

/// What a row of the plan is a row of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKind {
    /// One text of one item.
    Text,
    /// An item's own fields, its titles, its place.
    Item,
    Binder,
    Tag,
    Status,
    Template,
    /// A word of the project's dictionary.
    Word,
    /// A replacement rule.
    Rule,
    /// A picture.
    Asset,
    /// A stored or linked file.
    Resource,
    /// A writing plan.
    Pace,
    /// The project's own settings.
    Settings,
    /// A comment or a footnote.
    Note,
    /// A file the project carries for another part of the application.
    File,
}

impl RowKind {
    /// The name a kind has in a use case's output.
    pub fn name(self) -> &'static str {
        match self {
            RowKind::Text => "text",
            RowKind::Item => "item",
            RowKind::Binder => "binder",
            RowKind::Tag => "tag",
            RowKind::Status => "status",
            RowKind::Template => "template",
            RowKind::Word => "word",
            RowKind::Rule => "rule",
            RowKind::Asset => "asset",
            RowKind::Resource => "resource",
            RowKind::Pace => "pace",
            RowKind::Settings => "settings",
            RowKind::Note => "note",
            RowKind::File => "file",
        }
    }
}

/// How a row came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowClass {
    /// Only the project changed it: kept as the project has it.
    Mine,
    /// Only the copy changed it: taken from the copy.
    Other,
    /// Both changed it and the changes went together.
    Merged,
    /// Both changed it and the writer is asked, or told what was decided.
    Conflict,
}

impl RowClass {
    /// The name a class has in a use case's output.
    pub fn name(self) -> &'static str {
        match self {
            RowClass::Mine => "mine",
            RowClass::Other => "other",
            RowClass::Merged => "merged",
            RowClass::Conflict => "conflict",
        }
    }
}

/// One thing that differs between the two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Its name, the same at every run over the same two files.
    pub key: String,
    pub kind: RowKind,
    /// What the writer knows it by: a title, a name, a path.
    pub title: String,
    pub class: RowClass,
    pub conflicts: Vec<Conflict>,
}

/// Something the writer is told and does not decide.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    /// Nothing says what the two files had in common: every difference was
    /// decided without a third side.
    NoCommonState,
    /// No copy of the newest common state is at hand: some texts may have a common version
    /// to be compared against, and earlier common states say what both had.
    TextsOnly,
    /// The order of this binder could not be merged: the project's was kept
    /// and the copy's new items put after their neighbours.
    OrderKeptMine { binder: String },
    /// Items of this binder now read in a book, a part or a chapter neither
    /// file had them in.
    ReadingChanged { binder: String },
    /// An item could not be moved where one side put it (under itself): it
    /// stays where the project has it.
    MoveRefused { item: String },
    /// An item in the trash with no trash entry left was taken out of it.
    OutOfTrash { item: String },
    /// A comment no longer finds its words in the merged text: kept, detached.
    CommentDetached { item: String },
    /// The copy's paragraphs were put after the project's in this text.
    KeptBoth { item: String },
    /// Both files counted this day, and what they wrote on it cannot be counted
    /// together: no state the records prove to be the only latest one they have in
    /// common, or nothing left of what it showed that day; a row that lacks words an
    /// earlier merge left out; rows that cannot be joined (Book lists that do not line
    /// up, counts no figure fits). The project's count was kept, and what only the
    /// copy wrote or took out that day may not be counted for it. Said only when that
    /// may be so: not of a day the merge counted exactly, nor of a copy holding
    /// nothing this project has not been through (`lineage::only_merged_since`).
    DayKeptMine { day: String },
    /// Only the copy counted this day, and its count, which is taken, may not be exact: an
    /// earlier merge of the copy's left words written on the day out of it, or a build
    /// that keeps no baselines saved it over a figure (`crate::bare_rows`).
    DayShortInCopy { day: String },
    /// Something this item, tag or plan pointed at was removed for good, and
    /// it no longer points there.
    ReferenceDropped { item: String },
    /// An item went into the trash with the folder it stands in.
    TrashedWith { item: String },
    /// A footnote whose reference is not in the merged text: kept, detached.
    FootnoteDetached { item: String },
    /// A footnote was given a new label: both files had one under its label.
    FootnoteRelabelled { item: String },
    /// The two files name nothing alike, so their items were paired by
    /// binder and title: `items` are the titles of those paired, each the
    /// title both items have.
    PairedByTitle { items: Vec<String> },
}

impl Notice {
    /// Each name the notice says, through `name`.
    pub(crate) fn name_with(&mut self, name: impl Fn(&str) -> String) {
        match self {
            Notice::NoCommonState | Notice::TextsOnly => {}
            Notice::OrderKeptMine { binder } | Notice::ReadingChanged { binder } => {
                *binder = name(binder)
            }
            Notice::MoveRefused { item }
            | Notice::OutOfTrash { item }
            | Notice::CommentDetached { item }
            | Notice::KeptBoth { item }
            | Notice::ReferenceDropped { item }
            | Notice::TrashedWith { item }
            | Notice::FootnoteDetached { item }
            | Notice::FootnoteRelabelled { item } => *item = name(item),
            Notice::DayKeptMine { day } | Notice::DayShortInCopy { day } => *day = name(day),
            Notice::PairedByTitle { items } => {
                for item in items {
                    *item = name(item);
                }
            }
        }
    }
}

/// The base a merge had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseKind {
    /// A whole common state.
    Snapshot,
    /// Common versions of some texts only.
    TextHistory,
    /// Nothing.
    None,
}

impl BaseKind {
    /// The name a kind has in a use case's output.
    pub fn name(self) -> &'static str {
        match self {
            BaseKind::Snapshot => "snapshot",
            BaseKind::TextHistory => "text_history",
            BaseKind::None => "none",
        }
    }
}

/// What a merge found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// A name for the two files as they were read and the base found: an
    /// answer given for one plan is refused for another.
    pub fingerprint: String,
    pub base: BaseKind,
    /// Every difference, in the order the project lists things.
    pub rows: Vec<Row>,
    pub notices: Vec<Notice>,
}

impl Plan {
    /// Every conflict, with the key of its row.
    pub fn conflicts(&self) -> impl Iterator<Item = (&Row, &Conflict)> {
        self.rows
            .iter()
            .flat_map(|row| row.conflicts.iter().map(move |c| (row, c)))
    }

    /// The conflicts with no answer in force: while there is one, nothing is
    /// written.
    pub fn unanswered(&self) -> Vec<&Conflict> {
        self.conflicts()
            .map(|(_, c)| c)
            .filter(|c| c.chosen.is_none())
            .collect()
    }

    /// How many rows came out as `class`.
    pub fn count(&self, class: RowClass) -> usize {
        self.rows.iter().filter(|r| r.class == class).count()
    }
}

/// The plan while it is made.
#[derive(Debug)]
pub(crate) struct Cx<'a> {
    pub(crate) choices: &'a BTreeMap<String, Choice>,
    rows: Vec<Draft>,
    index: BTreeMap<String, usize>,
    pub(crate) notices: Vec<Notice>,
    /// The keys of the rows both files once had, when the state they last had in
    /// common is known by name only (`skrib_format::lineage::Base::before`).
    pub(crate) known_before: BTreeSet<String>,
}

#[derive(Debug)]
struct Draft {
    key: String,
    kind: RowKind,
    title: String,
    mine: bool,
    other: bool,
    conflicts: Vec<Conflict>,
}

impl<'a> Cx<'a> {
    pub(crate) fn new(choices: &'a BTreeMap<String, Choice>) -> Self {
        Self {
            choices,
            rows: Vec::new(),
            index: BTreeMap::new(),
            notices: Vec::new(),
            known_before: BTreeSet::new(),
        }
    }

    fn row(&mut self, at: &At<'_>) -> &mut Draft {
        let index = match self.index.get(at.key) {
            Some(index) => *index,
            None => {
                self.rows.push(Draft {
                    key: at.key.to_string(),
                    kind: at.kind,
                    title: at.title.to_string(),
                    mine: false,
                    other: false,
                    conflicts: Vec::new(),
                });
                self.index.insert(at.key.to_string(), self.rows.len() - 1);
                self.rows.len() - 1
            }
        };
        &mut self.rows[index]
    }

    /// Note that `side` changed the row `at`.
    pub(crate) fn changed(&mut self, at: &At<'_>, side: Side) {
        let row = self.row(at);
        match side {
            Side::Mine => row.mine = true,
            Side::Other => row.other = true,
        }
    }

    /// Record a conflict on the row `at` and return the answer in force:
    /// the writer's when it is one of `allowed`, else `default`.
    pub(crate) fn conflict(&mut self, at: &At<'_>, mut conflict: Conflict) -> Option<Choice> {
        // An answer the conflict does not offer is no answer: the conflict
        // stays open, and nothing is written while it is. Falling back to the
        // default would settle it by a choice nobody made.
        let chosen = match self.choices.get(&conflict.key) {
            Some(answer) if conflict.allowed.contains(answer) => Some(*answer),
            Some(_) => None,
            None => conflict.default,
        };
        conflict.chosen = chosen;
        let row = self.row(at);
        row.mine = true;
        row.other = true;
        row.conflicts.push(conflict);
        chosen
    }

    /// The answer in force for the conflict `key`, when one was recorded.
    pub(crate) fn answer(&self, key: &str) -> Option<Option<Choice>> {
        self.rows
            .iter()
            .flat_map(|r| &r.conflicts)
            .find(|c| c.key == key)
            .map(|c| c.chosen)
    }

    pub(crate) fn notice(&mut self, notice: Notice) {
        if !self.notices.contains(&notice) {
            self.notices.push(notice);
        }
    }

    /// The rows, each with its class.
    pub(crate) fn finish(self) -> (Vec<Row>, Vec<Notice>) {
        let rows = self
            .rows
            .into_iter()
            .filter(|r| r.mine || r.other)
            .map(|r| Row {
                class: if !r.conflicts.is_empty() {
                    RowClass::Conflict
                } else if r.mine && r.other {
                    RowClass::Merged
                } else if r.other {
                    RowClass::Other
                } else {
                    RowClass::Mine
                },
                key: r.key,
                kind: r.kind,
                title: r.title,
                conflicts: r.conflicts,
            })
            .collect();
        (rows, self.notices)
    }
}

/// The row something is noted on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At<'a> {
    pub(crate) key: &'a str,
    pub(crate) kind: RowKind,
    pub(crate) title: &'a str,
}
