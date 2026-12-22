// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! On-disk DTOs for the `.skrib` bundle format plus the in-memory
//! [`WorkBundle`] that ties them together.
//!
//! These are deliberately **separate** from the `common::entities` structs:
//!  - datetimes are RFC3339 strings (human-readable, clean diffs) rather than
//!    the entities' `ts_milliseconds` integers;
//!  - title-role content is stored *inline* while prose-role content is a
//!    reference to a `.djot` file;
//!  - ids are stable `file_id`s (the entity `u64`s at save time), remapped to
//!    fresh store ids on load.
//!
//! RON serialises the typed `BinderItemRole`/`BinderItemSubRole`/`ContentRole`
//! enums as their plain variant names (`Item`, `Scene`, `SceneText`), so the
//! manifests stay readable and isomorphic to the domain model.

use common::entities::{
    BinderItemRole, BinderItemSubRole, CommentAnchorKind, CommentOrphanReason, ContentRole,
    GoalUnit, MilestoneKind, ResourceKind, StatusCategory,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Current on-disk format version. Bump + add a `migration` step when the
/// schema changes.
///
/// v2 added `WorkFile.unique_id` (a stable project identity). It's
/// `#[serde(default)]`, so v1 bundles still deserialize (empty id), and the
/// load path mints a fresh id when it's empty — see `load_work_uc::materialize`.
///
/// v3 added `BinderFile.uid` / `BinderItemFile.uid` — the same idea one level
/// down, so a binder row can be referenced durably (expand state, bookmarks,
/// cross-links) instead of by a position that every load renumbers. Also
/// `#[serde(default)]`; `migration::step_v2_to_v3` mints the empties, which is
/// the first real step the migration chain has ever had to run.
///
/// v5 added the per-project **note templates** (`templates.ron` + the
/// `templates/*.djot` bodies). The data itself is purely additive — a missing
/// `templates.ron` reads back as an empty list — so by the rule the fields above
/// follow it would need no bump at all. It gets one anyway, and the reason is the
/// *other* direction: `crate::zip_io::write_zip` rebuilds the archive from a fresh
/// staging dir on every save, so an older build — whose `WorkBundle` has no
/// `note_templates` field — would silently drop every template the first time it saved
/// a project that had them. Permanently, with nothing to notice it by. The bump makes
/// [`crate::version_gate`] refuse the file up front ("needs format 5 or newer")
/// instead, turning silent data loss into a loud, recoverable error.
/// That is the whole value of the bump; `step_v4_to_v5` itself has nothing to do.
///
/// v6 added **epigraphs** — `ContentRole::EpigraphText`, a `Content` row on the six
/// headed combinations, stored as `*.epigraph.djot` beside the scene and synopsis prose.
/// This one *is* caught mechanically, and by the intended mechanism: a new enum variant
/// stops [`compute_min_read_version`](crate::version_gate::compute_min_read_version)'s
/// exhaustive match from compiling until it is given a version. An older build cannot
/// deserialize the variant at all, so the floor refuses the bundle rather than letting
/// `items.ron` fail with a raw "unexpected variant". Like v5, the floor is claimed only
/// by projects that actually carry one: empty every epigraph and the next save drops
/// back to 4, because `from_entities` does not write a blank epigraph row (see
/// `is_droppable_blank` in `mapping`), as long as the history log holds no epigraph
/// state either: `compute_min_read_version` counts the role of every recorded entry too,
/// since an older build cannot parse a log naming a role it does not know, so an
/// epigraph recorded in the project's history keeps the floor at 6 until that history
/// is pruned away. `step_v5_to_v6` has nothing to do — the data is additive on read.
///
/// v7 added **paratexts** — `BinderItemSubRole::Paratext` and `ContentRole::ParatextText`,
/// a text that belongs to the book but not to its body. Two new enum variants, so the
/// floor's exhaustive matches caught it themselves. Like v5 and v6, the floor is claimed
/// only by projects that carry one.
///
/// v9 added **footnotes** — a `.footnotes.ron` sidecar beside the prose that
/// references them, plus an `orphan_footnotes.ron` orphanage. No new enum variant, so
/// the exhaustive matches said nothing and the floor arm is a deliberate choice: the
/// zip writer rebuilds the archive from a fresh staging directory and the exploded
/// writer prunes what it does not expect, so an older build's first save would delete
/// every note in the project. Unlike a comment — which an older build simply does not
/// show — a footnote is text the writer wrote *into the book*, so losing it silently is
/// exactly what the floor exists to prevent. Claimed only by projects that have one.
///
/// v10 added `NoteTemplateFile.uid` — the v3 idea applied to the one remaining row whose
/// on-disk blob was still named after an `EntityId`. Purely additive on read
/// (`#[serde(default)]` + `step_v9_to_v10` mints the empties), and it gets **no floor
/// arm**, deliberately: an older build that resaves a v10 bundle drops the uids, and the
/// next save by a current build renames those blobs once. That is cosmetic churn in a
/// diff, not a word of anyone's book — the opposite of the v8/v9 cases, where an older
/// build's first save *deleted* images and footnotes outright. Refusing to open a project
/// over a one-time rename would cost more than it saves. This mirrors v2 → v3, which
/// added the binder uids on exactly the same reasoning and likewise claimed no floor.
///
/// v11 added `uid` to `BinderTagFile`, `CommentFile`, `FootnoteFile`, `ProseRef` and
/// `InlineContent` — the v3/v10 idea extended to the rows an **out-of-tree** consumer needs
/// to name. Nothing in this workspace needed them: a comment finds its `Content` by where
/// its sidecar sits on disk, and a tag is found by name. Neither trick is available to code
/// outside this crate, and a name is editable, so a rename would silently rebind every
/// reference. Additive (`#[serde(default)]` + `step_v10_to_v11` mints the empties).
///
/// **No floor arm, deliberately** — the same call as v3 and v10, for the same reason. An
/// older build that resaves a v11 bundle drops these uids, and an external reference to one
/// then dangles. That is recoverable: whatever holds such references cannot rely on the core
/// tree to cascade deletions to it anyway, so it must already handle an orphan. Refusing to
/// open a project over a dangling reference would cost more than it saves — unlike v8/v9,
/// where an older build's first save *deleted* images and footnotes outright.
///
/// v13 added `WorkFile.goal_unit` and `MilestoneFile.kind` — two enums that name a
/// distinction the format was previously leaving to be re-derived, each from a signal that
/// can go missing.
///
/// `goal_unit` says which of `BinderItemFile`'s two long-standing targets
/// (`word_count_goal` / `char_count_goal`) this project's goals are expressed in. Both
/// fields have existed since the first commit of this crate and the legacy SQLite upgrader
/// has always migrated both, but nothing ever recorded which one a project *meant*: the
/// pre-Rust app decided that from a global display toggle at the moment the goal dialog
/// wrote. So the answer was only ever recoverable by looking at which number happened to
/// be non-zero, which is exactly what `step_v12_to_v13` does, once, and then stores.
///
/// `kind` says whether a milestone targets one item's own goal or the whole Book's
/// cumulative count. That was previously read off `target_item.is_some()` — and
/// `target_item` is a **weak** reference that stops resolving when the item is deleted, so
/// a deleted target silently reclassified the milestone and froze a stale number as if a
/// writer had typed it.
///
/// **No floor arm, deliberately** — the v10/v11 call, for the v10/v11 reason. Both fields
/// are additive with a `#[serde(default)]`, and an older build that resaves a v13 bundle
/// simply drops them; the next current-build load re-derives both from the same idempotent
/// heuristics this step uses. No word of anyone's book is at risk, unlike v8/v9 where an
/// older build's first save *deleted* images and footnotes outright. The one thing that can
/// be lost is a `goal_unit` a writer set on a project whose targets are still all empty,
/// which re-reads as `Words`: a preference, re-set in one click, not a manuscript.
///
/// # Before bumping this, answer one question
///
/// *Does this change need an arm in
/// [`compute_min_read_version`](crate::version_gate::compute_min_read_version) — or can
/// it be made tolerant instead?*
///
/// A new **enum variant** answers itself: the exhaustive matches there stop compiling
/// until you give it a version. Everything else is on you. Note that none of the four
/// bumps to date would have needed a floor arm on any other axis: v1 → v2, v2 → v3 and
/// v4 → v5 were purely additive, and v3 → v4's type change was absorbed by a **tolerant
/// deserializer** (`tags_or_legacy_string`, and cf. `quote_style` above) rather than by
/// a gate. Tolerance keeps files openable; a floor only refuses them. Prefer tolerance
/// wherever the change admits it, and reserve the floor for what genuinely cannot
/// round-trip through an older build.
///
/// A required field added without `#[serde(default)]` is the one shape that is *not*
/// caught mechanically. It degrades to a raw parse error — never to data loss — but it
/// degrades, so give every additive field its `default` and the question stays easy.
///
/// # v13 → v14: the status vocabulary
///
/// `statuses.ron` — the project's workflow ladder — plus a `status_id` on every item.
///
/// **This one claims a floor**, and it is the v5/v8/v9 call rather than the v10/v11/v13
/// one. `statuses.ron` is a *new root manifest*, and the mechanics are the same ones that
/// forced a floor for templates and images: `zip_io::write_zip` rebuilds the archive from a
/// fresh staging directory, and the exploded writer prunes what it does not expect. An
/// older build has no `statuses` field, so its first save would delete the whole vocabulary
/// — every rung the writer named, ordered and assigned — and leave every `status_id`
/// dangling behind it. That is authored content, not a preference re-set in one click, so
/// the floor turns a silent deletion into a loud refusal. As with templates and assets it
/// is gated on the project actually having any, so a bundle with an empty ladder stays
/// open to older builds.
///
/// `BinderItemFile.status_id` on its own would have needed nothing: it is additive with a
/// `#[serde(default)]` and an unset value was never invalid. It is the manifest that costs
/// the bump.
///
/// # v14 → v15: a cover per Book
///
/// `BinderItemFile.cover_id`: the Book's cover, as the `file_id` of one of the project's
/// pictures. It replaces `AssetFile.is_cover`, a single flag that made the cover belong
/// to the whole project, so a Work with three Books had one cover for all of them.
///
/// **No migration, deliberately.** A v14 `is_cover` is not read: serde ignores the
/// unknown field, and the project opens with no Book carrying a cover. The picture itself
/// is untouched; only the mark is gone.
///
/// **No floor arm** — the v10/v11/v13 call. `cover_id` is additive with a
/// `#[serde(default)]`, exactly as `status_id` was judged on its own at v14. An older build
/// that resaves a v15 bundle drops the link and keeps the picture: a choice re-made in one
/// click on the Book's page, not authored content an older save would delete.
///
/// # v15 → v16: starting a list as you type
///
/// `SmartPunctuationFile.auto_lists_off`: whether the writer turned off the rule that
/// makes a paragraph typed as `- ` or `1. ` into a list. Stored inverted so the bare
/// `#[serde(default)]` reads every older bundle as "on", which is what it meant.
///
/// **No floor arm**, the v15 call: additive with a default. An older build that resaves
/// a v16 bundle drops the field, and the project reads back with the rule on: a
/// preference re-set in one click, not authored content.
///
/// # v16 → v17: resources
///
/// `resources.ron`, the files and web links the writer attached to items, with each
/// stored file under `resources/<uid>/<name>`, plus `resource_ids` on every item.
///
/// **This one claims a floor**, the v5/v8/v14 call. `resources.ron` is a new root
/// manifest and `resources/` a new tree, and an older build's first save rebuilds the
/// archive without either (or prunes them from a folder): every title, description,
/// attachment, web link and stored file the writer added would go. Gated on the project
/// having any, so a project with none stays open to older builds.
///
/// `BinderItemFile.resource_ids` on its own would have needed nothing: additive with a
/// default, the v15 `cover_id` call.
///
/// # Not a version step: a line break inside a paragraph
///
/// A line break inside a paragraph (Shift+Enter, for verse or a letter) is saved in the
/// prose as Djot's own hard break, `\` at the end of a line, and needs neither a bump nor
/// a floor arm. Prose is not a manifest, and an older build reads every word of it: its
/// reader takes each hard break for the end of a paragraph, so the lines come back as
/// paragraphs, and only a row it then edits (see `is_stale` in the editor) is saved that
/// way. The words survive; their layout is re-made in a keystroke a line.
///
/// # v17 → v18: the scratchpad
///
/// `ContentRole::ScratchpadText`, the writer's private scratchpad beside an item, stored
/// as `*.scratchpad.djot` beside the item's other prose and recorded in the history log
/// like it. Never part of the book: the compiler, the counts and the mention scan all
/// leave it out.
///
/// **This one claims a floor**, the v6/v7 call, and caught the same way: the new variant
/// stopped `compute_min_read_version`'s exhaustive match from compiling. An older build
/// cannot deserialize the variant in `items.ron`, nor in `history/index.ron`, where its
/// reader would degrade the failure to an empty log and its next save would prune every
/// recorded state of every row. So the floor counts the roles of the history entries as
/// well as the live rows. Claimed only by a project that has a scratchpad with something
/// in it, or a recorded state of one: a blank scratchpad row is never written.
/// `step_v17_to_v18` has nothing to do.
///
/// # v18 → v19: the seal of a folder project
///
/// A save into a project in the folder shape writes `seal.ron` at its root: the
/// content of the folder as the save left it, which an open compares the folder
/// with before it trusts it for writing (see [`crate::seal`]). Nothing in a bundle
/// changes, and a single-file project holds no seal.
///
/// **No floor is claimed**: an older build opens a v19 project as it always did. The
/// stamp itself is what the bump is for. An older build does not know the seal: it
/// carries the file along unchanged while it changes the files beside it, and stamps
/// the manifest with its own, lower, version. So a seal beside a manifest stamped
/// below 19 is void ([`crate::seal::SEALED_FROM`]), and `format_version`, until now
/// informational, says which build wrote the folder last. `step_v18_to_v19` has
/// nothing to do.
///
/// # v19 → v20: lineage
///
/// A save writes `lineage.ron` at the root of the project, and a copy written for
/// another computer also holds `lineage/<state>.ron` (see [`crate::lineage`]): which
/// states the file went through, so that two copies of one project can be compared.
/// Nothing in a bundle changes.
///
/// **No floor is claimed**: an older build opens a v20 project as it always did. It
/// does not know these files, so it carries them along unchanged while it changes
/// the project beside them. The record's head then names another content than the
/// file holds, which a build that knows lineage reads as what it is: a later state
/// than the head. The older build's thinning of the history may drop a text a
/// snapshot names; that text then has nothing to be compared against, and only
/// that. `step_v19_to_v20` has nothing to do.
pub const FORMAT_VERSION: u32 = 20;

/// Read `dict_language` as a list, accepting the pre-v4 space-separated string.
///
/// A type change cannot be handled by [`migration`](crate::migration): that runs *after*
/// serde has parsed the bundle, and a v3 file would fail to parse before it ever got there.
/// So the tolerance lives in the deserializer, and the migration step only advances the
/// stamp — the same division `step_v1_to_v2` already uses for a field healed elsewhere.
///
/// This is not back-compatibility for its own sake: without it every project written before
/// this change becomes unopenable, and the list is the *only* record of which dictionaries a
/// writer chose.
fn tags_or_legacy_string<'de, D>(d: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use std::fmt;

    struct TagsOrString;

    impl<'de> serde::de::Visitor<'de> for TagsOrString {
        type Value = Vec<String>;

        // A hand-written visitor rather than `#[serde(untagged)]`: untagged reports every
        // malformed value as "data did not match any variant of untagged enum", and the
        // exploded-folder shape is meant to be hand-edited and diffed. A typo there deserves
        // to say what was expected.
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list of language tags, or (before format v4) one space-separated string")
        }

        fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Self::Value, E> {
            Ok(skribisto_model::language::parse_legacy_list(s))
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
            while let Some(tag) = seq.next_element::<String>()? {
                out.push(tag);
            }
            Ok(out)
        }
    }

    d.deserialize_any(TagsOrString)
}

/// The shape recorded in `project.skrib` (informational; the real shape is the
/// physical layout). Mirrors `common::entities::WorkShape`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeTag {
    Zip,
    Folder,
}

/// Is this bundle a regular project file, or a point-in-time **backup** copy?
///
/// The manifest — not the filename — is the authoritative answer to "is this a
/// backup". The `<stem>-<stamp>.skrib` naming stays a human/sort convention and a
/// fallback sniff for backups written before this field existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BundleKind {
    #[default]
    Regular,
    Backup,
}

/// `project.skrib` — the manifest, and the commit point of every save.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub format_version: u32,
    /// The lowest `format_version` a reader must implement to open this bundle
    /// **without loss** — the content-derived floor the version gate actually judges,
    /// as opposed to `format_version` above, which is only the writer's generation.
    ///
    /// Recomputed fresh at save time from what the bundle really contains
    /// ([`version_gate::compute_min_read_version`](crate::version_gate::compute_min_read_version),
    /// called from `folder_io::write_folder`'s manifest commit) — never carried over
    /// from what was loaded, or a project would keep a high floor forever after the
    /// content that justified it was deleted.
    ///
    /// The pair exists because `format_version` is stamped unconditionally on every
    /// write, autosave included: judging on it alone would lock a project out of the
    /// previous build the instant one autosave tick landed, regardless of content. See
    /// [`crate::version_gate`] for the full rationale.
    ///
    /// `#[serde(default)]` — absent on every manifest written before this field existed
    /// (that is, every file in any real user's hands, all `format_version <= 2`), in
    /// which case the gate falls back to `format_version` itself, which is exactly the
    /// refuse-if-greater rule this crate always had.
    #[serde(default)]
    pub format_min_read_version: Option<u32>,
    /// UUID-named directories under resources/ that already held unrelated files
    /// before resources became part of the format in v17.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub legacy_resource_dirs: std::collections::BTreeSet<uuid::Uuid>,
    pub shape: ShapeTag,
    pub work: WorkFile,
    /// Ordered binder `file_id`s (authoritative binder order).
    pub binder_order: Vec<u64>,
    /// Regular project vs. backup copy. Added post-v2; `#[serde(default)]` keeps
    /// every existing manifest (all `Regular`) readable — same additive pattern as
    /// `WorkFile.unique_id`/`chapter_flat`, so `FORMAT_VERSION` is not bumped.
    #[serde(default)]
    pub kind: BundleKind,
    /// For a backup: the original project's path at backup time (best-effort — a
    /// path can move/rename later; retention correlates on `WorkFile.unique_id`).
    #[serde(default)]
    pub backup_of: Option<String>,
    /// For a backup: its own creation timestamp (RFC3339), independent of the
    /// filename's `-YYYYMMDD-HHMMSS` suffix.
    #[serde(default)]
    pub backup_created_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub title: String,
    /// The writer's name, for the compiled title page and the exported metadata.
    /// Optional — an empty string means "not set" and is omitted downstream.
    ///
    /// `#[serde(default)]` like every other additive field here: without it a
    /// manifest written before this field existed fails to *deserialize*, which
    /// happens before `migration` ever runs, so no migration
    /// step could rescue it. It carries no version bump for the same reason
    /// `unique_id` and `chapter_flat` carry none — a purely additive optional
    /// field costs older readers nothing.
    #[serde(default)]
    pub author_name: String,
    #[serde(default, deserialize_with = "tags_or_legacy_string")]
    pub dict_language: Vec<String>,
    pub tag_ids: Vec<u64>,
    pub dict_word_ids: Vec<u64>,
    /// Stable project identity (UUID v4, or a preserved legacy id). Added in v2;
    /// `#[serde(default)]` keeps v1 bundles readable (empty → healed on load).
    #[serde(default)]
    pub unique_id: String,
    /// Per-project chapter storage: `true` = flat `Item/ChapterScene`, `false`
    /// (default) = `Folder/Chapter`. Added post-v2; `#[serde(default)]` keeps
    /// older bundles readable (missing → folder mode).
    #[serde(default)]
    pub chapter_flat: bool,
    /// The custom text-replacement lexicon's ids for this Work. Additive, like
    /// `chapter_flat` — `#[serde(default)]` keeps older bundles readable (missing
    /// → no rules, exactly what a project written before this feature existed
    /// should mean).
    #[serde(default)]
    pub text_replacement_rule_ids: Vec<u64>,
    /// Per-project master switch for the custom text-replacement lexicon, off by
    /// default — a writer opts a specific project in explicitly. `#[serde(default)]`
    /// for the same reason as `text_replacement_rule_ids`.
    #[serde(default)]
    pub custom_replacement_rules_enabled: bool,
    /// Which of a `BinderItemFile`'s two targets this project's goals are read in.
    /// Added in v13.
    ///
    /// Stored as the enum rather than as a bool, unlike `chapter_flat` above: that one
    /// predates the format's willingness to name its own vocabulary, and a `goal_unit:
    /// Characters` in a hand-read manifest says what `goal_chars: true` would not.
    ///
    /// `#[serde(default)]` lands `Words` on every bundle written before this existed,
    /// which `step_v12_to_v13` then corrects for the projects that were actually keeping
    /// a character target — the pre-Rust app wrote one field or the other depending on a
    /// global display toggle, so which unit a legacy project meant is recoverable only
    /// from which of the two numbers is non-zero.
    #[serde(default)]
    pub goal_unit: GoalUnit,
    /// The punctuation house style, nested rather than given a file of its own.
    ///
    /// `dictionary.ron` and `replacements.ron` are separate files because they
    /// hold *collections* that grow independently of the Work. This is a single
    /// row of seven scalars that exists exactly once per Work and is meaningless
    /// without it — the same shape as `chapter_flat` above, just wider. A
    /// `punctuation.ron` would buy file-level diff granularity nobody needs, at
    /// the cost of another read/write path and another id space.
    ///
    /// `None` means the bundle predates the feature, and is deliberately not
    /// collapsed to an all-false default here: only the loader can decide what
    /// absence should become, and it needs to be able to tell absence from a
    /// writer who switched everything off.
    #[serde(default)]
    pub smart_punctuation: Option<SmartPunctuationFile>,
    /// Does this book number its chapters and parts at all?
    ///
    /// **The one additive field here whose safe legacy state is `true`, not `false`.**
    /// Every bundle written before this field existed came from a build that always
    /// numbered, so a bare `#[serde(default)]` — `bool::default()` is `false` — would
    /// silently switch numbering off for every project in existence on its first load
    /// under a build that has this field. Hence the explicit `default_true`. Its
    /// `BinderItem` counterpart, `exclude_from_numbering`, is spelled as the *exception*
    /// precisely so it can use the bare shorthand and never grow this hazard.
    #[serde(default = "default_true")]
    pub number_chapters: bool,
    /// Whether a new Part restarts chapter numbering. Additive, and `false` — chapters
    /// running continuously across parts — is both the trade convention and what every
    /// bundle written before this field meant, so the bare shorthand is correct here.
    #[serde(default)]
    pub part_resets_chapter: bool,
    /// The export style this book was last exported with (`Preset::id`), or empty for
    /// none chosen yet.
    ///
    /// Additive, so no `FORMAT_VERSION` bump: the `part_resets_chapter` precedent. An
    /// older build that resaves the bundle drops it, and the Export panel opens on the
    /// first built-in style again, a choice re-made in one click rather than authored
    /// content. Left out of the file while empty, so a project that never exported
    /// writes the same manifest it always did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub export_style: String,
}

/// The `#[serde(default = "…")]` companion for [`WorkFile::number_chapters`] — see the
/// hazard described there. Deliberately not a generic helper: exactly one field in this
/// format has a non-`false` legacy default, and keeping it single-purpose makes any
/// second use somebody adds an obvious thing to think twice about.
fn default_true() -> bool {
    true
}

/// The punctuation house style, nested inside [`WorkFile`].
///
/// No `file_id`, unlike every sibling `*File` type: those ids exist so other
/// records can reference the row and so the materialiser can remap it. Nothing
/// references this one — it is reached only through its owning `WorkFile` — so
/// an id would be a value to keep unique for no reader's benefit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartPunctuationFile {
    pub created_at: String,
    pub updated_at: String,
    /// Whether this project overrides the app-level preference at all. False
    /// means "follow the application default", and the flags below are then
    /// inert — kept rather than cleared, so turning the override back on
    /// restores what the writer had configured.
    #[serde(default)]
    pub override_app_default: bool,
    #[serde(default)]
    pub dashes: bool,
    #[serde(default)]
    pub ellipsis: bool,
    #[serde(default)]
    pub quotes: bool,
    /// `LocaleDefault`, `CurlyDouble`, `Guillemets` or `LowHigh` — stored as a
    /// string so a future variant added by one build does not make the bundle
    /// unreadable to another; an unrecognised value falls back to the locale
    /// default on read.
    #[serde(default)]
    pub quote_style: String,
    #[serde(default)]
    pub pre_punctuation_spacing: bool,
    #[serde(default)]
    pub dialogue_marker: bool,
    /// The writer turned **off** starting a list from a paragraph typed as `- `
    /// or `1. ` (the `SmartPunctuation.auto_lists` flag, stored inverted).
    ///
    /// Spelled as the exception for the reason [`WorkFile::number_chapters`]
    /// explains: the rule is on by default, and every bundle written before this
    /// field existed means "on", so the bare `#[serde(default)]` (`false`, not
    /// turned off) is the right legacy reading without a second `default_true`.
    #[serde(default)]
    pub auto_lists_off: bool,
}

/// `tags.ron`
///
/// No text colour is stored: it is derived from `color` at render time via
/// `Color::best_contrast_text`, which always clears WCAG AA. Persisting it would be
/// redundant state every write path would have to keep in step.
///
/// **This revision is not purely additive** — it added `details`/`discoverable` *and*
/// dropped `text_color`, so unlike `WorkFile.unique_id`/`chapter_flat` the two directions
/// differ:
/// * *Reading older bundles still works*: the new fields default, and serde ignores the
///   now-unknown `text_color` (no `deny_unknown_fields` anywhere in this crate).
/// * *Older builds cannot read what we now write*: `text_color` is absent and they
///   require it. `FORMAT_VERSION` was deliberately not bumped for it, because the project
///   had no external users and no back-compat obligation at the time.
///
/// The original note here proposed bumping `FORMAT_VERSION` if the error quality ever
/// started to matter. **That remedy would not have worked**: the version check ran
/// *after* the sibling manifests were parsed, so a raw serde "missing field" error fired
/// several frames before the integer was ever compared. The ordering was the bug, not the
/// number — see [`crate::version_gate`], which fixed it by moving the check ahead of
/// parsing. This particular break stays unbumped and is now purely historical: it
/// predates the floor scheme, and the affected builds are all older than the oldest floor
/// any bundle claims.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BinderTagFile {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load cycle —
    /// unlike `file_id`, which is only the store id at save time. `#[serde(default)]`
    /// so pre-v11 bundles still deserialize (nil), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub name: String,
    pub color: String,
    /// What the tag means, shown in its hover tooltip.
    #[serde(default)]
    pub details: String,
    /// Items carrying this tag are story-bible material for the mention index.
    #[serde(default)]
    pub discoverable: bool,
    /// A name on an item carrying this tag turns italic as the writer types it. Acts
    /// only while `discoverable` is set.
    ///
    /// Additive, so no `FORMAT_VERSION` bump: a bundle written before this field
    /// existed loads with `false`, which is what every tag was until then.
    #[serde(default)]
    pub write_in_italics: bool,
    /// The folder a note created under this tag lands in, as a `file_id`, resolved on
    /// load exactly as `BinderItemFile::book_ids` is.
    ///
    /// Additive, so no `FORMAT_VERSION` bump: absent means "not filed yet", which was
    /// never an invalid state. A bundle written before this field existed loads with
    /// `None` and the writer is asked once, the same first-use question a tag created
    /// today gets.
    #[serde(default)]
    pub creates_in: Option<u64>,
    /// The note template a note created under this tag starts from, as a `file_id`.
    /// Additive on the same terms.
    #[serde(default)]
    pub note_template: Option<u64>,
}

/// `dictionary.ron`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DictWordFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub word: String,
}

/// `replacements.ron`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextReplacementRuleFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub trigger: String,
    pub replacement: String,
    pub enabled: bool,
}

/// One image (or other binary asset) a writer put in their project.
///
/// Metadata only. The bytes live at `path` inside the bundle and, while the
/// project is open, in its media directory — never in the store, and never in
/// this struct, so a project's photographs stay off the snapshot, undo and
/// fingerprint paths (see the `Asset` entity for the full reasoning).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    /// blake3 of the original bytes. This is the asset's identity — the prose
    /// references `assets/<content_hash>.<ext>` — so re-inserting the same
    /// picture costs nothing and an unchanged asset is recognisable without
    /// reading it back.
    pub content_hash: String,
    /// The name the writer's file had. Provenance, and what an export uses when
    /// it has to write the image beside its output. Never an identity.
    pub file_name: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
    /// Default description, seeding the alt text of a fresh insertion.
    #[serde(default)]
    pub alt: String,
    /// Path to this asset's bytes, relative to the bundle root.
    pub path: String,
}

/// One file or web link the writer attached to items — a row of `resources.ron` at the
/// bundle root. See the `Resource` entity for what each field means.
///
/// A stored file's bytes are at `path`, `resources/<uid>/<name>` (see
/// [`crate::slug::resource_relpath`]), never inline, exactly as an asset's are. A linked
/// file's `location` is relative to the folder holding the project (see
/// [`crate::media::relative_link`]), so the link survives the project and its research
/// moving to another computer together.
///
/// Every field but the ids carries a default, so a row a later build wrote with fewer
/// fields still reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceFile {
    pub file_id: u64,
    pub uid: uuid::Uuid,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub kind: ResourceKind,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub byte_size: u64,
    #[serde(default)]
    pub content_hash: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// Where a stored file's bytes are, relative to the bundle root; empty for a linked
    /// file or a web link. Written from `uid` and `file_name`, never taken from a read
    /// bundle as a place to write.
    #[serde(default)]
    pub path: String,
}

/// One rung of the project's workflow ladder — `statuses.ron` at the bundle root.
///
/// Ordered: the file is written in ladder order and read back the same way, which is what
/// `Work.statuses` (an `ordered_one_to_many`) means on disk. Nothing here stores a
/// position, for the same reason `NoteTemplateFile` stores none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BinderStatusFile {
    pub file_id: u64,
    /// Durable per-status identity, for the same reason `BinderTagFile` carries one: a
    /// `file_id` is the store's `EntityId` at save time and is re-minted on every
    /// `load_work`, so nothing outside this bundle may key on it.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub name: String,
    /// Which app-owned bucket this rung belongs to — what picks its glyph and its
    /// per-theme colour. Several rungs may share one.
    pub category: StatusCategory,
    pub details: String,
}

/// One row of `templates.ron`.
///
/// The body is **not** inline: it lives in a sibling `templates/<short_id>-<slug>.djot`
/// blob at `path`, exactly as a scene's prose does. Two reasons, both about the
/// exploded-folder shape: a multi-paragraph Djot document inside a RON string is
/// unreadable in a diff, and a writer who wants to hand-author a template should be
/// able to drop a `.djot` file in beside the others rather than escape it into RON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteTemplateFile {
    pub file_id: u64,
    /// Durable per-template identity (UUID v4), and what names the blob at `path`.
    ///
    /// `#[serde(default)]` so a pre-v10 bundle still deserializes (nil), with
    /// `migration::step_v9_to_v10` filling it in — the same shape `BinderItemFile.uid`
    /// uses. It exists because `file_id` is an `EntityId`, re-minted by every
    /// `load_work`: keyed by that, the blob's name changed on every reopen and
    /// `prune_dir` deleted the previous one, so an exploded-folder project rewrote its
    /// whole `templates/` directory each time it was opened and saved.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub name: String,
    pub starred: bool,
    /// Path to this template's Djot body, relative to the bundle root.
    pub path: String,
}

/// `trash.ron`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrashInfoFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub trashed_at: String,
    pub origin_binder_id: i64,
    pub trashed_binder: Option<u64>,
    pub trashed_binder_item: Option<u64>,
}

/// A skipped-days stretch inside a `PaceFile` (nested in `paces.ron`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HolidayFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub label: String,
    pub start_date: String,
    pub end_date: Option<String>,
}

/// A dated waypoint inside a `PaceFile`. `target_item` is a weak reference (item
/// `file_id`), `None` when it no longer resolves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MilestoneFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub label: String,
    pub target_item: Option<u64>,
    pub target_date: String,
    /// Authoritative for `BookCumulative` only; `None` for an `Item` milestone, whose
    /// number is derived live from its target item's own goal.
    pub target_word_count: Option<i64>,
    /// Which kind of waypoint this is. Added in v13.
    ///
    /// **The reason it is stored** is precisely that `target_item` is a *weak* reference:
    /// it can stop resolving, and before v13 that turned an item milestone into something
    /// the loader could not tell from a book-cumulative one. `#[serde(default)]` gives
    /// older bundles `Item`, which `step_v12_to_v13` then corrects using the only signal a
    /// v12 file has — whether it named a target item at all.
    #[serde(default)]
    pub kind: MilestoneKind,
}

/// `paces.ron` — one per-Book writing plan, children nested inline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaceFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    /// The Book item this plan targets (weak reference, item `file_id`).
    pub book_item: Option<u64>,
    pub start_date: String,
    pub end_date: String,
    pub weekday_mask: i64,
    pub active: bool,
    pub holidays: Vec<HolidayFile>,
    pub milestones: Vec<MilestoneFile>,
}

/// `snapshots.ron` — one day's writing-progress totals. `book_item_ids` /
/// `book_word_counts` are index-paired parallel arrays (the per-Book breakdown); the item
/// ids are weak references remapped on load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressSnapshotFile {
    pub file_id: u64,
    pub created_at: String,
    pub updated_at: String,
    pub day: String,
    pub total_word_count: i64,
    pub total_char_count: Option<i64>,
    pub book_item_ids: Vec<u64>,
    pub book_word_counts: Vec<i64>,
    /// The counting rule the totals were counted by. Additive, so no `FORMAT_VERSION`
    /// bump: a row written before it reads as 0, "before rules were numbered", which is
    /// what it is.
    #[serde(default)]
    pub counting_rule: i64,
    /// The totals the day is measured from; `baseline_book_word_counts` is index-paired
    /// with `book_item_ids`. Additive: absent on an older row, measured from the row
    /// before it.
    #[serde(default)]
    pub baseline_word_count: Option<i64>,
    #[serde(default)]
    pub baseline_book_word_counts: Vec<i64>,
    /// For a day a merge joined, what it was joined from: one part a state (see
    /// [`JoinedPart`]), empty on a row a record wrote and no merge joined. A record of the
    /// day carries the parts of the row it replaces over to the row it writes.
    ///
    /// Additive, so no `FORMAT_VERSION` bump and no floor: absent on an older row (no
    /// part), and left out when empty, so a row with none is written as before and
    /// fingerprints as before. A build that does not know the field reads a row holding
    /// it and ignores it (serde passes over a field a struct does not name); its save
    /// drops it. Skribisto 3.6.2 is such a build, and drops the counting rule and the
    /// baselines with it: the row is then bare ([`Self::is_bare`]), and shows another
    /// figure than it did wherever that is not the rise since the day before. A merge
    /// gives such a row back what it lost, or keeps this project's and says so
    /// (`project_merge`, its progress rows).
    ///
    /// Parts are content: a state's name ([`crate::lineage::state_fingerprint`]) is taken
    /// over them. A build that records lineage and does not know the field would name a
    /// file holding parts otherwise than this one, and take an untouched copy for a
    /// changed one. No such build was released: the field and the record are in the same
    /// first release, under the same [`crate::lineage::NAMING_SCHEME`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joined: Vec<JoinedPart>,
}

impl ProgressSnapshotFile {
    /// Whether the row holds nothing but its counts: written, or saved again, by a build
    /// that knows neither counting rules, nor baselines, nor parts.
    pub fn is_bare(&self) -> bool {
        self.counting_rule == 0
            && self.baseline_word_count.is_none()
            && self.baseline_book_word_counts.is_empty()
            && self.joined.is_empty()
    }
}

/// One part of a joined day ([`ProgressSnapshotFile::joined`]): the row of that day in
/// the state `state` showed `words` for the totals and, for each Book it held,
/// `book_word_counts` (index-paired with `book_item_ids`, which are weak references
/// remapped on load like the row's).
///
/// A part is what the snapshot of `state` would say of the day: the merge that wrote it
/// had that state's row in hand. So a later merge whose common state is `state`, and
/// whose snapshot of it is gone, reads the day's common figures from the part instead
/// (`project_merge`, its progress rows, says when).
///
/// A part says what a state showed, not that the row holding it holds that state's
/// words. A merge that cannot count a day keeps one file's row, with the parts it had;
/// the day is then named in the file's record ([`crate::lineage::ShortDay`]), and no
/// part is read for it again. Of a day not named there, the row holds every word
/// written on it in every state behind the file, those its parts name included.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct JoinedPart {
    /// The state's name ([`crate::lineage::state_fingerprint`]).
    pub state: String,
    /// What the state's row of the day showed for the totals: its count less the count it
    /// was measured from, not clamped.
    pub words: i64,
    /// The Books that row held, and what it showed for each, likewise.
    #[serde(default)]
    pub book_item_ids: Vec<u64>,
    #[serde(default)]
    pub book_word_counts: Vec<i64>,
}

impl JoinedPart {
    /// How many parts a row holds at most. A row holding more was made by no merge, and
    /// is read as holding none.
    pub const CAP: usize = 16;

    /// The parts `row` holds, read off the store's flat lists (the
    /// `ProgressSnapshot.joined_*` fields): one entry of `joined_states` and
    /// `joined_word_counts` a part, one entry of the three `joined_book_*` lists a Book
    /// of a part, named by the part's place. Lists that do not line up (a length that
    /// differs, a place past the parts) or of more parts than [`Self::CAP`] hold no part
    /// at all: a row with none is joined only from a snapshot, which is the safe side.
    pub fn of_row(row: &common::entities::ProgressSnapshot) -> Vec<JoinedPart> {
        let parts = row.joined_states.len();
        let books = row.joined_book_parts.len();
        if parts > Self::CAP
            || row.joined_word_counts.len() != parts
            || row.joined_book_item_ids.len() != books
            || row.joined_book_word_counts.len() != books
            || row
                .joined_book_parts
                .iter()
                .any(|&n| usize::try_from(n).map_or(true, |n| n >= parts))
        {
            return Vec::new();
        }
        let mut out: Vec<JoinedPart> = row
            .joined_states
            .iter()
            .zip(&row.joined_word_counts)
            .map(|(state, words)| JoinedPart {
                state: state.clone(),
                words: *words,
                book_item_ids: Vec::new(),
                book_word_counts: Vec::new(),
            })
            .collect();
        for ((n, id), words) in row
            .joined_book_parts
            .iter()
            .zip(&row.joined_book_item_ids)
            .zip(&row.joined_book_word_counts)
        {
            // In range: checked above.
            if let Some(part) = usize::try_from(*n).ok().and_then(|n| out.get_mut(n)) {
                part.book_item_ids.push(*id);
                part.book_word_counts.push(*words);
            }
        }
        out
    }

    /// `parts` put on `row` as the store holds them ([`Self::of_row`] reads them back).
    /// A part whose Book lists differ in length (a file edited by hand) says nothing
    /// that can be read, and is left out: cut to the shorter list, it would say another
    /// state's figures than its own. More parts than [`Self::CAP`] were written by no
    /// merge, and none is stored.
    pub fn onto_row(parts: &[JoinedPart], row: &mut common::entities::ProgressSnapshot) {
        let parts: Vec<&JoinedPart> = parts
            .iter()
            .filter(|_| parts.len() <= Self::CAP)
            .filter(|p| p.book_item_ids.len() == p.book_word_counts.len())
            .collect();
        row.joined_states = parts.iter().map(|p| p.state.clone()).collect();
        row.joined_word_counts = parts.iter().map(|p| p.words).collect();
        row.joined_book_parts.clear();
        row.joined_book_item_ids.clear();
        row.joined_book_word_counts.clear();
        for (n, part) in (0u64..).zip(parts) {
            for (id, words) in part.book_item_ids.iter().zip(&part.book_word_counts) {
                row.joined_book_parts.push(n);
                row.joined_book_item_ids.push(*id);
                row.joined_book_word_counts.push(*words);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BinderFile {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load
    /// cycle — unlike `file_id`, which is only the store id at save time and is
    /// re-minted on the next save. `#[serde(default)]` so pre-v3 bundles still
    /// deserialize (empty), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,

    pub created_at: String,
    pub updated_at: String,
    pub name: String,
    pub activated: bool,
    /// Ordered item `file_id`s (authoritative item order within the binder).
    pub item_order: Vec<u64>,
}

/// A title-role content row, stored inline in `items.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InlineContent {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load cycle —
    /// unlike `file_id`, which is only the store id at save time. `#[serde(default)]`
    /// so pre-v11 bundles still deserialize (nil), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub activated: bool,
    pub role: ContentRole,
    pub text: String,
}

/// One reply inside a [`CommentFile`]'s thread. Nested inline, exactly as
/// `HolidayFile`/`MilestoneFile` nest inside `PaceFile` — the "no Vec-of-composite"
/// rule is a Qleany *entity* constraint, not a serde one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommentReplyFile {
    pub file_id: u64,
    /// Durable per-row identity, on the same terms as [`CommentFile::uid`] and for the
    /// same reason one level down: an editorial round trip that recognised only the
    /// thread would have to match the replies inside it by position, so an editor
    /// answering in the *middle* of a conversation would re-import every later reply as
    /// a duplicate. `#[serde(default)]` so pre-v12 bundles still deserialize (nil), and
    /// `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub author_name: String,
    /// The replier's own initials, as Word shows them (`w:initials`). `#[serde(default)]`
    /// for pre-v12 bundles, where it reads as empty — and an empty value makes the
    /// writers emit no initials rather than a guessed one.
    #[serde(default)]
    pub author_initials: String,
    /// Djot, as on [`CommentFile::body`].
    pub body: String,
}

/// One comment thread anchored to a prose `Content` row.
///
/// Stored in a **per-Content sidecar** — `text/<id>-<slug>.comments.ron`, beside the
/// `.djot` blob it annotates — rather than in one project-wide file. That is not a
/// stylistic choice: `folder_io` is diff-minimal by design and unit-tested for it
/// (`writes_are_diff_minimal`), so a single shared comments file would rewrite on any
/// comment anywhere and defeat exactly the property the exploded form exists for.
///
/// The owning Content is identified by the file's own location, which is why no
/// `content` field appears here — and why `Content` needs no `uid` of its own.
///
/// The anchor is a W3C-Web-Annotation-style selector: a quote (prefix/exact/suffix)
/// plus a position hint in document-absolute CHARACTER offsets. On load the position
/// is tried first and the quote rescues it when the prose has moved underneath.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommentFile {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load cycle —
    /// unlike `file_id`, which is only the store id at save time. `#[serde(default)]`
    /// so pre-v11 bundles still deserialize (nil), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub kind: CommentAnchorKind,
    pub author_name: String,
    /// The author's initials, as Word shows them beside a comment (`w:initials`).
    /// Never derived from `author_name`: an editor's initials arrive in the file and are
    /// theirs to choose. `#[serde(default)]` for pre-v12 bundles.
    #[serde(default)]
    pub author_initials: String,
    /// Djot — an editor's remark arrives from `.docx`/`.odt` carrying its own emphasis.
    /// Plain text is still valid Djot, so a body written before this became rich reads
    /// back unchanged; `migrate_bundle` escapes the ones that would not.
    ///
    /// Held to the nesting ceiling on read, with every reply's, exactly as the prose it
    /// annotates is ([`crate::djot_depth`]): the comment cards and the exporter parse it.
    pub body: String,
    pub resolved: bool,
    pub orphaned: bool,
    pub orphan_reason: CommentOrphanReason,
    pub range_start: u64,
    pub range_length: u64,
    pub quote_prefix: String,
    pub quote_exact: String,
    pub quote_exact_truncated: bool,
    pub quote_suffix: String,
    pub block_ordinal_hint: u64,
    pub replies: Vec<CommentReplyFile>,
}

/// One footnote, in the sidecar beside the prose that references it.
///
/// Far smaller than [`CommentFile`], and the absence is the point: a comment
/// stores a quote and a position because it points at text it does not own, and
/// text moves. A footnote's reference is an object *in* the prose, carried along
/// by every edit, so the only thing to persist is which note the label names and
/// what the note says. There is nothing here to re-anchor and no orphan flag to
/// keep in step.
///
/// Like `CommentFile`, the owning `Content` is identified by the file's own
/// location, which is why no `content` field appears.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootnoteFile {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load cycle —
    /// unlike `file_id`, which is only the store id at save time. `#[serde(default)]`
    /// so pre-v11 bundles still deserialize (nil), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    /// What `[^label]` in the prose names.
    pub label: String,
    /// Djot, held to the nesting ceiling on read like the prose that cites it
    /// ([`crate::djot_depth`]): the footnote cards and the exporter parse it.
    pub body: String,
}

/// A prose-role content row: the text lives in a sibling `.djot` file at `path`
/// (relative to the bundle root).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProseRef {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load cycle —
    /// unlike `file_id`, which is only the store id at save time. `#[serde(default)]`
    /// so pre-v11 bundles still deserialize (nil), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,
    pub created_at: String,
    pub updated_at: String,
    pub activated: bool,
    pub role: ContentRole,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BinderItemFile {
    pub file_id: u64,
    /// Durable per-row identity (UUID v4), stable across every save→load
    /// cycle — unlike `file_id`, which is only the store id at save time and is
    /// re-minted on the next save. `#[serde(default)]` so pre-v3 bundles still
    /// deserialize (empty), and `migrate_bundle` fills them in.
    #[serde(default)]
    pub uid: uuid::Uuid,

    pub created_at: String,
    pub updated_at: String,
    pub title: String,
    pub sub_title: String,
    pub role: BinderItemRole,
    pub sub_role: BinderItemSubRole,
    pub label: String,
    pub activated: bool,
    pub is_favorite: bool,
    pub is_exportable: bool,
    /// The prologue lever: in the book, headed and word-counted, but neither printing a
    /// structural number nor consuming one.
    ///
    /// Purely additive, and spelled as the *exception* so `false` — every row of every
    /// existing bundle, all of them numbered — is exactly what the bare shorthand gives.
    /// Same precedent as `aliases` / `point_of_view_ids`: no FORMAT_VERSION bump, no heal
    /// step, because the missing state was never an invalid one.
    #[serde(default)]
    pub exclude_from_numbering: bool,
    pub indent: i64,
    pub word_count_goal: i64,
    pub char_count_goal: i64,
    #[serde(default, deserialize_with = "tags_or_legacy_string")]
    pub dict_language: Vec<String>,
    /// Other names this item answers to in prose, matched alongside its title by the
    /// mention index. Purely additive, so an existing `items.ron` reads back with an
    /// empty vector (`parses_a_bundle_written_before_these_fields_existed` covers it).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// This row's rung on the workflow ladder, as the `file_id` of a `BinderStatusFile` —
    /// the same within-bundle reference `tag_ids` uses, resolved to a store id at load.
    ///
    /// `None` is "no status", a real and common state, and `#[serde(default)]` gives
    /// exactly that for every bundle written before v14. Purely additive on its own: it is
    /// `statuses.ron` beside it that claims the read floor, not this field.
    ///
    /// A `file_id` that no longer resolves to a live status must be read as `None` rather
    /// than rendered as a broken entry — the relationship is weak, so deleting a rung from
    /// the vocabulary leaves the scenes that wore it intact and statusless.
    #[serde(default)]
    pub status_id: Option<u64>,
    /// This Book's cover, as the `file_id` of an `AssetFile` in the same bundle. Only a
    /// row that opens a book carries one (`skribisto_model::cover_capable`).
    ///
    /// `None` is "no cover". Written only when the picture itself is written: an asset
    /// whose bytes could not be read is dropped from the bundle, and its Book is saved
    /// without a cover rather than pointing at nothing. A `file_id` that still fails to
    /// resolve at load reads as `None` too, since the relationship is weak.
    #[serde(default)]
    pub cover_id: Option<u64>,
    /// The resources attached to this row, as `file_id`s of `ResourceFile`s in the same
    /// bundle. Additive with a default (an item written before v17 has none); a
    /// `file_id` that no longer resolves is skipped at load, the relationship being weak.
    #[serde(default)]
    pub resource_ids: Vec<u64>,
    pub inline_contents: Vec<InlineContent>,
    pub prose_refs: Vec<ProseRef>,
    /// M2M self-references (cross-links), as `file_id`s.
    pub reference_ids: Vec<u64>,
    /// Whose eyes this row is told through, as `file_id`s of story-bible items.
    ///
    /// Purely additive — an empty vector is a legal, ordinary state (an unassigned scene,
    /// a front-matter row), so an existing `items.ron` reads back correctly with `default`
    /// and FORMAT_VERSION does not move. That is the `aliases` / `discoverable` precedent,
    /// not the `uid` one: a nil uid was never a valid value, which is why *that* addition
    /// needed a version bump and a heal step.
    #[serde(default)]
    pub point_of_view_ids: Vec<u64>,
    /// Which Book or Books the writer has filed this item under, as `file_id`s of
    /// `Folder/Book` items. A declaration, never an observation: it never replaces the
    /// positional read of which Book a row physically sits inside, and nothing here
    /// derives it from where a name appears in prose.
    ///
    /// Purely additive, the identical shape as `point_of_view_ids` above: an empty
    /// vector was never an invalid state, so an existing `items.ron` reads back
    /// correctly with `default` and `FORMAT_VERSION` does not move. Empty means "not yet
    /// filed" and nothing else, never "applies to every Book": that matches how
    /// `reference_ids`, `point_of_view_ids` and `tag_ids` all already read an empty
    /// vector as none.
    ///
    /// The one real cost of skipping a version bump, stated plainly rather than
    /// discovered later: a build compiled before this field existed opens a bundle
    /// carrying `book_ids` with no error, because serde silently skips a field it does
    /// not recognise (no `deny_unknown_fields` anywhere in this crate). If that older
    /// build then saves, `book_ids` does not survive the write; it is not refused or
    /// flagged, simply gone, because the older struct never had a slot for it. The same
    /// failure shape already on record for `BinderTagFile`'s dropped `text_color` above,
    /// with one difference: `text_color` was a field an old build once had and lost,
    /// `book_ids` is a field an old build never had to begin with.
    #[serde(default)]
    pub book_ids: Vec<u64>,
    /// M2M tag `file_id`s.
    pub tag_ids: Vec<u64>,
}

/// The content of one `binders/NN-slug/items.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemsFile {
    pub binder: BinderFile,
    pub items: Vec<BinderItemFile>,
    /// The uids of the items in [`Self::items`] that a save is moving to another binder,
    /// kept here only until that binder's list names them. Empty, and not written, in
    /// every list but the one a save writes first while it moves items between binders
    /// (`folder_io::write_binder_lists`), so a list on disk holds it only when that save
    /// was cut short. The reader then drops these copies wherever the item's new binder
    /// already holds it. Additive: a build that does not know the field ignores it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moving_out: Vec<uuid::Uuid>,
}

/// The whole document, in memory. Not serialised as a single file — `writer`
/// splits it across `project.skrib`, `tags.ron`, … and the `.djot` blobs. The
/// `Serialize` derive is used only to compute a stable content fingerprint (see
/// `fingerprint`); the on-disk format is still the split layout, never this.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkBundle {
    pub manifest: ProjectManifest,
    pub tags: Vec<BinderTagFile>,
    pub dict_words: Vec<DictWordFile>,
    pub text_replacement_rules: Vec<TextReplacementRuleFile>,
    pub note_templates: Vec<NoteTemplateFile>,
    /// The workflow ladder — `statuses.ron` at the bundle root, in ladder order.
    ///
    /// `#[serde(default)]` so a pre-v14 bundle reads back with an empty ladder, which is
    /// the correct "this project has no statuses" state and needs no heal step.
    #[serde(default)]
    pub statuses: Vec<BinderStatusFile>,
    /// Image metadata rows — `assets.ron` at the bundle root.
    #[serde(default)]
    pub assets: Vec<AssetFile>,
    /// Template body text keyed by template `file_id` (the `templates/*.djot` blobs) —
    /// the same split `BundledItem::prose` uses for scene text.
    pub note_template_bodies: BTreeMap<u64, String>,
    /// Asset bytes keyed by `content_hash`, the `assets/*` blobs.
    ///
    /// A [`Blob`](crate::Blob), not a `Vec<u8>`: a bundle read from disk points at
    /// the files rather than holding them, and a writer streams or links each one
    /// into place, so no save or open holds a project's pictures in memory.
    ///
    /// `#[serde(skip)]` because this map is never part of the bundle's
    /// *serialised* form: the bytes are written as real files, and the only
    /// place the whole bundle is serialised is the content fingerprint, where
    /// including them would RON-encode every image as a bracketed decimal list
    /// several times its own size — on a code path that runs on every save.
    /// The hashes in `AssetFile::content_hash` already cover the bytes.
    #[serde(skip)]
    pub asset_blobs: BTreeMap<String, crate::Blob>,
    /// The files and links attached to items — `resources.ron` at the bundle root.
    ///
    /// `#[serde(default)]` so a pre-v17 bundle reads back with none, the correct
    /// "nothing attached" state.
    #[serde(default)]
    pub resources: Vec<ResourceFile>,
    /// Stored resources' bytes keyed by the resource's `uid` (hyphenated), the
    /// `resources/<uid>/<name>` files. `#[serde(skip)]` for the reasons
    /// [`Self::asset_blobs`] is, and more so: a resource can be an hour of audio.
    ///
    /// A stored resource with no blob here is written without its file rather than
    /// dropped: its title, description and attachments are the writer's, and a file a
    /// save could not find is better shown as missing than lost with its card.
    #[serde(skip)]
    pub resource_blobs: BTreeMap<String, crate::Blob>,
    pub trash_infos: Vec<TrashInfoFile>,
    pub paces: Vec<PaceFile>,
    pub progress_snapshots: Vec<ProgressSnapshotFile>,
    /// Comments whose anchored `Content` no longer exists — `orphan_comments.ron`
    /// at the bundle root.
    ///
    /// Every other comment is persisted in a sidecar *beside the prose it
    /// annotates*, which is what identifies its owning Content. A comment whose
    /// Content was purged has no such home, and without somewhere to put it, saving
    /// would silently destroy the writer's note — precisely the outcome the orphan
    /// contract exists to prevent. So it moves here, stays listed in the docks'
    /// "no home" bucket, and remains deletable or relinkable.
    ///
    /// Keeping them out of the per-Content sidecars also preserves diff-minimality:
    /// this file only churns when the orphan set itself changes.
    pub orphan_comments: Vec<CommentFile>,
    /// Footnotes whose annotated `Content` no longer exists —
    /// `orphan_footnotes.ron` at the bundle root, the same orphanage comments
    /// get. Kept rather than dropped because a footnote is *book content*: the
    /// writer wrote those words, and losing them silently on a save is the one
    /// outcome this format exists to prevent.
    #[serde(default)]
    pub orphan_footnotes: Vec<FootnoteFile>,
    /// What each writing row said at each past save — `history/` at the bundle
    /// root. See [`crate::history`].
    ///
    /// `#[serde(skip)]` for the same reason as [`Self::asset_blobs`], and it is
    /// the more load-bearing of the two: the only place a whole bundle is
    /// serialised is the content fingerprint, and a log that grows on every save
    /// would change that fingerprint on every save — so `skip_if_unchanged` would
    /// never skip again and every close would write a full backup of a project
    /// nobody edited. The blobs are real files; the index is its own `.ron`.
    #[serde(skip)]
    pub history: crate::history::HistoryLog,
    /// Which states this file went through: `lineage.ron` and `lineage/` at the
    /// bundle root. See [`crate::lineage`].
    ///
    /// `#[serde(skip)]` for the reason [`Self::history`] is: the record moves at
    /// every save that changes the content, and hashed, it would make the content
    /// it names another one.
    #[serde(skip)]
    pub lineage: crate::lineage::Lineage,
    pub binders: Vec<BundledBinder>,
    /// Files found in the bundle that **this build does not model**, preserved
    /// verbatim across a load→save cycle. Keyed by path relative to the bundle
    /// root, always with `/` separators.
    ///
    /// Without this the format destroys what it does not understand: every
    /// write rebuilds the archive (or prunes the folder) from the modelled
    /// fields alone, so a file written by a newer build — or by an edition with
    /// features this one lacks — vanishes the first time an older build saves.
    /// A writer who opened their project in a build without feature X to check
    /// one thing would lose all of X's data, with no error and no way back.
    ///
    /// Carrying is deliberately *dumb*: opaque bytes in, the same bytes out, no
    /// parsing and no interpretation. That is what makes it safe for a build to
    /// preserve data whose meaning it cannot know.
    ///
    /// Anything that *does* understand one of these files reads it from here and
    /// writes it back here; `folder_io::write_folder` writes carried
    /// files **before** the modelled ones, so a file that is both carried and
    /// modelled ends up with the modelled bytes.
    #[serde(default)]
    pub carried: BTreeMap<String, CarriedFile>,
}

impl WorkBundle {
    /// Give every resource a uid of its own before anything is placed by it.
    ///
    /// A resource's uid names its folder, so a row written by hand without one (nil), or
    /// two rows sharing one, would have no folder or share a single file. Healed on the
    /// bundle, before the load places the files, and the bytes follow the new uid: a uid
    /// minted only once the rows exist named a folder nothing was in, and the next open
    /// pruned the bytes away. Two rows that shared a file each keep a copy.
    ///
    /// The new uid is derived from what the row is (`healed_resource_uid`), not drawn
    /// at random, so healing the same `resources.ron` again gives the same uids. That is
    /// what keeps the file. Opening a project changes nothing that marks it unsaved, so
    /// `resources.ron` can keep the old uid through any number of opens; the load copies
    /// the file into the new uid's folder and prunes every folder no uid names. With a
    /// fresh uid at every open, the second open named another folder, pruned the first
    /// one, and the copy in it was the only one left.
    pub fn heal_resource_uids(&mut self) {
        // Every uid a row already has, so a derived one never takes a later row's.
        let mut taken: std::collections::BTreeSet<uuid::Uuid> =
            self.resources.iter().map(|r| r.uid).collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut blobs = BTreeMap::new();
        let project = self.manifest.work.unique_id.clone();
        for (row, r) in self.resources.iter_mut().enumerate() {
            let old = r.uid.hyphenated().to_string();
            if r.uid.is_nil() || !seen.insert(r.uid) {
                r.uid = (0u32..)
                    .map(|attempt| healed_resource_uid(&project, row, r.uid, &r.file_name, attempt))
                    .find(|uid| !taken.contains(uid))
                    .unwrap_or_else(uuid::Uuid::new_v4);
                taken.insert(r.uid);
                seen.insert(r.uid);
            }
            if let Some(blob) = self.resource_blobs.get(&old) {
                blobs.insert(r.uid.hyphenated().to_string(), blob.clone());
            }
        }
        self.resource_blobs = blobs;
    }
}

/// The uid [`WorkBundle::heal_resource_uids`] gives the resource row at position `row`,
/// whose uid `old` is nil or another row's: the same for the same project, row, old uid,
/// file name and `attempt`, which counts the derived uids already found taken. A uid in
/// the shape of a random (version 4) one, so nothing that reads it can tell the
/// difference.
fn healed_resource_uid(
    project: &str,
    row: usize,
    old: uuid::Uuid,
    file_name: &str,
    attempt: u32,
) -> uuid::Uuid {
    derived_uid(
        "skribisto resource uid heal 2026-11",
        &[
            project.as_bytes(),
            &(row as u64).to_le_bytes(),
            old.as_bytes(),
            file_name.as_bytes(),
            &attempt.to_le_bytes(),
        ],
    )
}

/// A uid that is the same every time it is derived from the same `parts` for the same
/// `purpose`, in the shape of a random (version 4) one, so nothing that reads it can tell
/// the difference. For a uid a read has to give a row anew, and has to give it the same
/// way at every read until a save writes it down.
pub(crate) fn derived_uid(purpose: &str, parts: &[&[u8]]) -> uuid::Uuid {
    let mut hasher = blake3::Hasher::new_derive_key(purpose);
    for part in parts {
        // Each part's length first, so no two lists of parts hash alike.
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hasher.finalize().as_bytes()[..16]);
    uuid::Builder::from_random_bytes(bytes).into_uuid()
}

/// One unmodelled bundle file, held as opaque bytes plus a digest.
///
/// The split mirrors `AssetFile`: the bytes are `#[serde(skip)]` so the
/// content fingerprint — which RON-serialises the whole bundle on every save —
/// never encodes an opaque blob as a bracketed decimal list, while the `digest`
/// *is* serialised so a change to a carried file still changes the project's
/// fingerprint. Skipping both would make carried data invisible to
/// skip-if-unchanged, and a project whose only change was an extension's
/// structure plan would silently stop being backed up.
#[derive(Debug, Clone, Serialize)]
pub struct CarriedFile {
    /// blake3 of [`Self::bytes`], hex. Cheap to hash, stable across runs, and
    /// the only part of a carried file the fingerprint needs to see.
    pub digest: String,
    #[serde(skip)]
    pub bytes: Vec<u8>,
    /// For a file a save read from a binder's folder (`binders/<folder>/…`, read by
    /// `carry::load_for_save`), the `uid` of the binder that folder's `items.ron` names;
    /// `None` for any other file, for every file of a bundle `read_bundle` returned, and
    /// for one written by hand or by an extension, which names its place itself.
    ///
    /// A binder's folder is named by its position and its name (`02-notes`), so a
    /// binder renamed or moved gets another folder and the old one is pruned. This is
    /// what lets a write put the file in the binder's folder of today rather than lose
    /// it with the old one (`folder_io::place_carried`). Where the file came from, not
    /// what it holds: left out of the fingerprint and of equality.
    #[serde(skip)]
    pub binder: Option<uuid::Uuid>,
}

impl PartialEq for CarriedFile {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest && self.bytes == other.bytes
    }
}

impl CarriedFile {
    pub fn new(bytes: Vec<u8>) -> Self {
        let digest = blake3::hash(&bytes).to_hex().to_string();
        Self {
            digest,
            bytes,
            binder: None,
        }
    }

    /// The same file, read from the folder of the binder `binder` (see [`Self::binder`]).
    pub fn in_binder(self, binder: Option<uuid::Uuid>) -> Self {
        Self { binder, ..self }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BundledBinder {
    pub binder: BinderFile,
    pub items: Vec<BundledItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BundledItem {
    pub item: BinderItemFile,
    /// Prose content text keyed by content `file_id` (the `.djot` blobs).
    pub prose: BTreeMap<u64, String>,
    /// Comment threads keyed by the annotated content `file_id` (the
    /// `.comments.ron` sidecars). A content row with no comments has no entry
    /// here and no file on disk.
    pub comments: BTreeMap<u64, Vec<CommentFile>>,
    /// Footnotes keyed by the annotated content `file_id` (the
    /// `.footnotes.ron` sidecars). A content row with no footnotes has no entry
    /// here and no file on disk.
    pub footnotes: BTreeMap<u64, Vec<FootnoteFile>>,
}

/// Pre-fetched, ordered store data handed to [`super::from_entities`] at save
/// time (the use case reads the tree through its UoW and fills these).
pub struct BinderWithItems {
    pub binder: common::entities::Binder,
    pub items: Vec<ItemWithContents>,
}

pub struct ItemWithContents {
    pub item: common::entities::BinderItem,
    pub contents: Vec<common::entities::Content>,
}

/// Pre-fetched Comment + its ordered reply thread, handed to
/// [`super::from_entities`] at save time (mirrors [`PaceWithChildren`]).
pub struct CommentWithReplies {
    pub comment: common::entities::Comment,
    pub replies: Vec<common::entities::CommentReply>,
}

/// A footnote as gathered from the store.
///
/// No `_with_children` shape, because there are none: a footnote has no replies,
/// no thread and no anchor rows — only its label and its prose.
pub struct FootnoteWithContent {
    pub footnote: common::entities::Footnote,
}

/// Pre-fetched Pace + its child Holiday/Milestone entities, handed to
/// [`super::from_entities`] at save time (mirrors [`BinderWithItems`]).
pub struct PaceWithChildren {
    pub pace: common::entities::Pace,
    pub holidays: Vec<common::entities::Holiday>,
    pub milestones: Vec<common::entities::Milestone>,
}

#[cfg(test)]
mod joined_part_tests {
    use super::JoinedPart;
    use common::entities::ProgressSnapshot;

    fn part(n: usize, books: &[(u64, i64)]) -> JoinedPart {
        JoinedPart {
            state: format!("{n:032x}"),
            words: -(n as i64),
            book_item_ids: books.iter().map(|b| b.0).collect(),
            book_word_counts: books.iter().map(|b| b.1).collect(),
        }
    }

    fn stored(parts: &[JoinedPart]) -> ProgressSnapshot {
        let mut row = ProgressSnapshot::default();
        JoinedPart::onto_row(parts, &mut row);
        row
    }

    /// Parts go to the store's lists and back as they are; one whose Books and figures
    /// do not pair is not stored, and the ones after it keep their Books.
    #[test]
    fn parts_go_to_the_store_and_back() {
        let parts = vec![
            part(1, &[(3, 4), (5, -6)]),
            part(2, &[]),
            part(3, &[(3, 9)]),
        ];
        assert_eq!(JoinedPart::of_row(&stored(&parts)), parts);
        let mut cut = parts.clone();
        cut[0].book_word_counts.pop();
        assert_eq!(JoinedPart::of_row(&stored(&cut)), parts[1..]);
    }

    /// Lists that do not line up, or hold more parts than a merge writes, hold none.
    #[test]
    fn lists_that_do_not_line_up_hold_no_part() {
        let parts = vec![part(1, &[(3, 4), (5, -6)]), part(2, &[(3, 9)])];
        let spoils: [fn(&mut ProgressSnapshot); 5] = [
            |r| {
                r.joined_states.pop();
            },
            |r| {
                r.joined_word_counts.pop();
            },
            |r| {
                r.joined_book_item_ids.pop();
            },
            |r| {
                r.joined_book_word_counts.pop();
            },
            |r| r.joined_book_parts[0] = 2,
        ];
        for spoil in spoils {
            let mut row = stored(&parts);
            spoil(&mut row);
            assert_eq!(JoinedPart::of_row(&row), []);
        }
        let many: Vec<JoinedPart> = (0..JoinedPart::CAP + 1).map(|n| part(n, &[])).collect();
        assert!(stored(&many).joined_states.is_empty());
        let mut row = stored(&many[1..]);
        row.joined_states.push(many[0].state.clone());
        row.joined_word_counts.push(0);
        assert_eq!(JoinedPart::of_row(&row), []);
        assert_eq!(
            JoinedPart::of_row(&stored(&many[1..])).len(),
            JoinedPart::CAP
        );
    }
}
