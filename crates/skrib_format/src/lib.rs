// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The `.skrib` document format.
//!
//! A Skribisto document is RON manifests + Djot prose, stored either as a single
//! **zip** `.skrib` (canonical, cross-platform) or an **exploded folder** (opt-in,
//! git-friendly) — interconvertible at any time. This crate is the single source
//! for reading and writing it; it is consumed by `work_management` (`load_work`
//! read, `save_work`/`save_as` write, `backup_now` copy) and by `import_management`
//! (the Plume importer builds a `WorkBundle` directly and writes it).
//!
//! It lives in its own crate — rather than inside `work_management` — so two
//! features can share it without a feature-to-feature dependency (a house rule),
//! and because it may depend on `skribisto_model` (which `common` cannot).
//!
//! Prose is Djot end-to-end: `Content.data` holds Djot, so `.djot` blobs are
//! written and read verbatim — no conversion at the file boundary. Title-role
//! content stays inline in `items.ron`. See `bundle` for the on-disk schema. The
//! `convert` module bridges legacy Qt rich-text HTML into Djot (used by the
//! legacy `.skrib` upgrader and the Plume importer).

#[cfg(test)]
mod asset_tests;
/// Which binder folder holds which binder, in a folder a save was cut short in too.
mod binder_lists;
/// A stored file's bytes, in memory or on disk. `pub` because every producer of a
/// bundle (the importers, the save use cases) hands its pictures and files over as one.
pub mod blob;
mod bundle;
/// Preserving bundle files this build does not model, so a save never destroys
/// what it cannot read. `pub` because every write path has to fetch the carry
/// set off the bundle it derives from — exactly like [`history`].
mod canon;
pub mod carry;
#[cfg(test)]
mod carry_tests;
/// Which versions of a row are worth showing, and where its timeline begins and ends.
pub mod changes;
pub mod convert;
/// Stopping a save after a given number of its writes, for the tests of what it leaves.
#[cfg(any(test, feature = "test-cuts"))]
pub mod cut_short;
#[cfg(test)]
mod cut_short_tests;
/// What a single-file project is on disk right now: the check a save makes
/// before it writes over a project a sync service may have changed.
pub mod disk_state;
/// What the Djot parser cannot be given, refused as a bundle is read: nesting past
/// its recursion's reach, a heading deeper than it can count, a paragraph it would
/// take minutes to read, and one that holds something open over more lines than is
/// safe, which the read joins into one line instead wherever that changes nothing the
/// editor reads. `pub` because the boundary it guards is the format's, and a caller
/// reading prose from anywhere else wants the same check.
pub mod djot_depth;
/// The work the Djot parser's inline pass does and the lines it holds open, counted
/// as it would do them, which [`djot_depth`] refuses past their ceilings.
mod djot_inline;
/// The nesting the Djot parser builds, counted exactly, which [`djot_depth`] refuses
/// past its ceiling, and the fences that close what a text leaves open
/// ([`closing_fences`]).
mod djot_nesting;
mod djot_words;
mod errors;
mod fingerprint;
#[cfg(test)]
mod folder_door_tests;
mod folder_io;
pub mod folder_state;
/// The in-project history log: what each writing row said at each past save.
/// `pub` because the save use cases carry it across a write and the UI reads it.
pub mod history;
#[cfg(test)]
mod history_tests;
/// A bundle that did not come from the person opening it.
#[cfg(test)]
mod hostile_tests;
/// What the project importers tell the writer about a conversion, as data the UI
/// translates rather than English sentences. Here because both importers and the UI
/// depend on this crate.
pub mod import_notice;
/// What every whole-project importer does the same way: a staged output that leaves
/// either the finished project or nothing, and the slot a caller's title pattern
/// holds. `pub` because each converter crate writes its `.skrib` through it.
pub mod importing;
/// Which states a project file went through, so that two copies of one project
/// can be compared. `pub` because the save use cases carry it across a write and
/// the comparison of two copies reads it.
pub mod lineage;
/// Symbolic links in a folder project: what the reader refuses or leaves out, and
/// that a save never writes through one.
#[cfg(test)]
mod link_tests;
mod loaded;
/// Finding a bundle path on disk whatever Unicode normalisation a sync client or
/// another filesystem gave its name. Every reader and writer of bundle-supplied
/// paths resolves through it, on top of [`safe_path`]'s containment check.
mod locate;
/// One fingerprint of the manuscript alone, numbered by its method. `pub` because
/// whoever keeps one across sessions has to ask for it on a save, on an open and
/// after a merge.
pub mod manuscript;
mod mapping;
/// A ceiling on the nesting of the Markdown and HTML the converters read, so a hostile
/// or corrupt document cannot abort the process through `text-document`'s recursion or
/// lose its text past the depth its HTML reader stops at. `pub` because the importers
/// that convert Markdown and HTML test their own documents against the same ceilings.
pub mod markup_depth;
pub mod media;
mod migration;
#[cfg(test)]
mod normalisation_tests;
mod place;
/// Opening a file in a folder someone else made without following a link or
/// blocking on a FIFO. `pub` because every importer that reads a project folder
/// (Manuskript, Plume Creator, Scrivener) reads its files through it.
/// Presence files: how a computer tells the others a project is open on it.
pub mod presence;
#[cfg(test)]
mod property_tests;
/// Prose as paragraphs, headings and locked blocks, and back, keeping every unchanged
/// block's bytes.
pub mod prose_blocks;
mod reader;
pub mod regular_file;
#[cfg(test)]
mod resource_tests;
pub mod retention;
/// The numbers rows are written under in a project folder: those it already gives them.
mod row_numbers;
pub mod safe_path;
/// Where a zip read extracts and a zip write stages. `pub` so the app can point it
/// at a folder on disk rather than a RAM-backed temporary folder.
pub mod scratch;
/// Turning a path that came out of a bundle into a path on this machine, safely.
/// `pub` because every reader and writer of bundle-supplied paths has to go
/// through it, including the zip extractor and the carry-through set.
pub mod seal;
mod shape;
/// Filesystem-safe name shaping. `pub` because the UI's template export needs the same
/// `slugify` the bundle writer uses — a name the writer typed must land on one safe path
/// segment on both paths, and two spellings of that rule would be two behaviours.
pub mod slug;
mod sniff;
/// The names sync services give conflict copies, placeholders and litter.
pub mod sync_names;
#[cfg(test)]
mod tests;
/// One ordered, relationship-hydrated read of the open Work tree, shared by every use
/// case that snapshots it (`save_work` / `save_as` / `backup_now` / `export_work`).
pub mod tree_read;
/// A folder an earlier build left half written, whose files name rows by two numberings.
mod two_numberings;
/// The single authority on "can this build open this bundle" — the pre-parse version
/// gate and the content-derived read floor it judges. `pub` because
/// [`compute_min_read_version`](version_gate::compute_min_read_version) is the forcing
/// function a future format change has to reckon with, and hiding it would make that
/// contract invisible from outside the crate.
pub mod version_gate;
#[cfg(test)]
mod version_tests;
/// Reading a project's past — backups and the history log behind one trait.
pub mod versions;
mod writer;
/// A ceiling on XML nesting and a stack deep enough to parse under it, so a
/// hostile or corrupt file an importer reads cannot abort the process through a
/// parser's unbounded recursion. `pub` because every importer parses XML, and the
/// same check has to guard each of them.
pub mod xml_depth;
/// Reading an untrusted zip archive bounded before and while it inflates, so a
/// crafted one cannot exhaust memory. `pub` because every reader of a zip from
/// outside the app — the document, project and dictionary importers, and this
/// crate's own bundle reader — goes through it.
pub mod zip_guard;
mod zip_io;
/// The most bytes a project read from an archive may unpack to: what a copy of a
/// project is read up to anywhere (`zip_io`).
pub use zip_io::MAX_TOTAL_BYTES as MAX_PROJECT_BYTES;

// On-disk bundle DTOs + the in-memory `WorkBundle`. Public so an external
// producer (the Plume importer) can build a bundle directly, exactly the way
// `from_entities` builds one from store entities.
pub use blob::Blob;
pub use bundle::{
    AssetFile, BinderFile, BinderItemFile, BinderStatusFile, BinderTagFile, BinderWithItems,
    BundleKind, BundledBinder, BundledItem, CarriedFile, CommentFile, CommentReplyFile,
    CommentWithReplies, DictWordFile, FORMAT_VERSION, FootnoteFile, FootnoteWithContent,
    HolidayFile, InlineContent, ItemWithContents, ItemsFile, JoinedPart, MilestoneFile,
    NoteTemplateFile, PaceFile, PaceWithChildren, ProgressSnapshotFile, ProjectManifest, ProseRef,
    ResourceFile, ShapeTag, SmartPunctuationFile, TextReplacementRuleFile, TrashInfoFile,
    WorkBundle, WorkFile,
};
pub use convert::HTML_FOOTNOTE_ATTR;
pub use convert::{
    ConvertedDjot, DjotBlockReading, DjotEscaping, DjotInlineStyle, DjotReading, EscapeContext,
    TextEdit, djot_as_the_editor_writes_it, djot_link_destination, djot_plain_text,
    escape_djot_text, guard_djot_line_start, html_to_djot, html_to_djot_and_text,
    is_djot_whitespace, markdown_to_djot, markdown_to_djot_and_text,
    markdown_to_djot_within_list_levels, markdown_to_html, plain_text_to_djot_verbatim,
    push_djot_run, push_djot_run_with, push_djot_verbatim_run, read_djot, rewrite_djot_text,
    trim_djot_whitespace,
};
pub use djot_depth::{DjotRefusal, MAX_DEPTH as MAX_DJOT_DEPTH, TooDeep};
pub use djot_nesting::closing_fences;
pub use errors::SkribFormatError;
pub use fingerprint::content_fingerprint;
pub use folder_io::{
    FolderChanged, FolderTerms, doubtful_links, plan_removals, write_folder_checked,
};
pub use loaded::{
    LoadedBinder, LoadedHoliday, LoadedItem, LoadedMilestone, LoadedPace, LoadedProgressSnapshot,
    LoadedTrash, LoadedWork,
};
pub use locate::nfd;
pub use manuscript::ManuscriptFingerprint;
pub use mapping::{bundle_to_loaded, from_entities, mark_as_backup};
pub use markup_depth::{
    MARKUP_QUOTE_LEVELS_KEPT, MAX_HTML_DEPTH, MAX_MARKDOWN_DEPTH, MarkupTooDeep,
};
pub use place::{
    RecordWritten, SourceChanged, place_file_as_the_project_checked, rewrite_record_checked,
};
pub use reader::{is_archive_of_something_else, peek_manifest, read_bundle, read_bundle_until};
pub use safe_path::{UnsafePath, bundle_relative};
pub use shape::{
    MANIFEST_NAME, SkribShape, canonical_project_path, detect_shape, folder_root,
    free_place_for_one_file, holds_a_binder, is_folder_or_its_manifest, is_manifest_in_any_case,
    is_whole_project, one_file_named_as_a_manifest, place_for_one_file,
};
pub use slug::{
    binder_dir_name, nearest_titled_ancestor, nearest_titled_ancestors, prose_file_name,
    prose_kind, prose_relpath, short_id, slugify,
};
pub use sniff::{BackupSniff, sniff_backup, sniff_backup_filename};
pub use tree_read::{Gathered, TreeReader, gather, item_metas};
pub use two_numberings::Links;
pub use writer::{
    Written, mark_existing_as_backup, sync_file, temp_file_in, verify_backup_at, write_bundle,
    write_bundle_checked, write_bundle_guarded, write_zip_in_existing_folder,
};
pub use xml_depth::{FoldersTooDeep, MAX_DEPTH as MAX_XML_DEPTH, XmlDeclaresEntities, XmlTooDeep};
pub use zip_guard::{MAX_RATIO, RATIO_FLOOR_BYTES, ZipGuard, ZipLimits, ZipRefused};
pub use zip_io::FITS_TAG as ZIP_TOO_LARGE_TAG;

/// Generate a fresh, stable project identity string (UUID v4). Used to mint a
/// `Work.unique_id` for brand-new projects, to heal a load whose source carries
/// none, and by the Plume importer for the work it creates.
pub fn new_unique_id() -> String {
    // `Work.unique_id` is still a `string` field in the manifest, unlike the
    // row-level `uid`s which are typed `uuid`. Same generator, different
    // representation.
    common::uid::new_uid().to_string()
}

impl From<SkribShape> for Option<ShapeTag> {
    fn from(s: SkribShape) -> Self {
        match s {
            SkribShape::ZipFile => Some(ShapeTag::Zip),
            SkribShape::ExplodedFolder => Some(ShapeTag::Folder),
            SkribShape::LegacySqlite => None,
        }
    }
}
