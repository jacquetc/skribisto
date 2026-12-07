// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

// Custom implementation (hand-maintained — do NOT blanket-regenerate): the write
// half of document import. It takes the plan the writer reviewed and accepted and
// creates it, as one undo entry.
//
// Synchronous, and deliberately so. Qleany drops `undoable` under
// `long_operation`, and the expensive part — reading and converting files —
// already happened in `analyze_document_import`. Rows arrive with their Djot
// already built, so this opens a transaction, creates, splices and commits
// without parsing anything.
//
// Undo is `snapshot_binder` / `restore_binder`, the same pair `duplicate_uc`
// uses. It costs a walk of the whole destination binder rather than of what was
// imported; that is the accepted trade for reusing a proven primitive instead of
// building a new one.
//
// Three traps this has to step around, none of which the backend will catch:
//
//  1. `is_exportable` and `activated` both default to `false`, because their DTO
//     derives `Default` and `bool::default()` is false. A row created without
//     setting them is present in the binder and invisible to export and to
//     chapter numbering — with no gap left behind, since chapters renumber to
//     fill it. They are set explicitly on every row below.
//  2. `validate_item` is called only by the UI. Nothing at this layer rejects an
//     illegal `(role, sub_role)`, so this checks the combination itself.
//  3. `content_allowed` is enforced only at save time, where it *drops the row
//     silently*. Prose that its type cannot hold is refused here, while the
//     writer can still see why.
//
// Imported comments are created here, in the same transaction and therefore the
// same undo entry as the rows they annotate. That is not a convenience: a comment
// belongs to a passage, and an undo that took back the passage while leaving the
// note behind would leave a comment pointing into a manuscript that no longer has
// the sentence it was about.
//
// Their anchors are copied across field for field and never reinterpreted. The
// plan already proved every quote against the very Djot being stored here (see
// `document_ingest::plan::anchor_comments`), so second-guessing it at this layer
// could only make it worse.
//
// ── M-S7: recognition on re-import ──────────────────────────────────────────
//
// A `.docx`/`.odt` Skribisto itself exported carries a `uid` on every comment and
// reply it wrote (a private-namespace attribute neither format's own vocabulary
// has — see `document_ingest`'s DOCX/ODT scanners). `ImportComment::uid` /
// `ImportReply::uid` are `None` for a comment the plan never traced a uid for —
// an editor's own remark typed straight into Word or LibreOffice — and `Some` for
// one Skribisto minted on a previous export. That distinction is the whole of the
// recognition rule: a `Some` uid found among `Work.comments` means "the writer
// already has this note, keep it and refresh it"; anything else means "this is
// new," and gets a freshly minted uid exactly as before M-S7. Without it, running
// the same returned file through this use case twice (or once against a file the
// writer had already imported once) created a second copy of every comment and
// reply, because nothing before M-S7 ever looked at what already existed.
//
// **What "update" overwrites, and what it never touches** — because a returning
// file is a sync source, not a full replacement:
//   * File-authoritative (copied across on every match, same as a fresh create):
//     body, resolved state, orphan state, the anchor (kind + every quote/range
//     field), author name + initials, and the reply thread's membership. This is
//     the editor's current say on the passage, and the whole point of reading
//     their file back is to bring it in.
//   * Locally-kept (never touched once assigned): `id` (obviously), `uid` (the
//     very identity the match was found by — a uid a file "changes" is a
//     different comment, not an edit to this one) and `created_at` (the moment
//     the note was first authored is a historical fact a later re-read of the
//     same file must not revise, even though `updated_at` bumps every time).
//   * A **reply's** thread membership is rebuilt from the file's own order on
//     every match: a reply whose uid is recognised is updated in place (same
//     split as the comment itself), a reply with no uid or an unrecognised one is
//     newly created, and the resulting id list — in the file's order — becomes
//     `Comment.replies`. Matching is by **uid, never position**, which is what
//     lets an editor insert a brand-new reply in the middle of a thread without
//     the replies after it being mistaken for new ones too (they still carry
//     their own uids, wherever they now sit in the list).
//   * A reply the returning file does not mention is **kept**, appended after
//     the ones it does. It used to be detached, on the reading that an absence
//     meant the editor had deleted it in their own app. That reading does not
//     survive more than one copy being out at a time: a second reader's file was
//     cut before the first reader's reply existed and so cannot mention it, and
//     rebuilding the thread from that file alone detached a reply nobody had
//     deleted — permanently, since nothing renders a `CommentReply` except
//     through this list. The file cannot tell the two cases apart (it says what
//     it holds, never what it once held), so the tie goes to the safer error:
//     a stale line the writer can delete beats a reader's remark destroyed with
//     no trace. Actual reply deletion still needs its own `Remove` action and
//     undo story, and remains out of scope.
//   * A matched comment's `content` link is always repointed at the `Content` row
//     *this* pass is writing into, never left on whatever row a previous import
//     attached it to — the returning file describes the current pass at the
//     passage, and the old row a previous import made is that pass's own
//     business, not this one's. For a creation that row is the one just made; for
//     an update it is the row the matched item already had, which is the whole
//     point of updating in place.
//
// **Undo has to put an updated row's PREVIOUS state back, not just detach it.**
// The existing `Binder`-scoped snapshot (see the note above) does not cover
// `Comment`/`CommentReply` at all, and the existing `set_comments_attached`
// detach/reattach trick is only correct for a row this transaction *created* —
// detaching a row that already existed and was visible before this import ran
// would make an unrelated, pre-existing comment vanish on undo. So every matched
// row's pre-transaction state is captured before it is touched
// (`updated_comments`/`updated_replies`, both `(before, after)` pairs) and undo
// writes `before` back — including its relationships, since `Update` itself is
// scalar-only (see the trait's own doc below) — while redo re-applies `after`.
//
// ── Pictures ─────────────────────────────────────────────────────────────────
//
// The rows' Djot already names each picture as the project will hold it,
// `assets/<hash>.<ext>`, and `analyze_document_import` wrote each one's bytes into the
// caller's `picture_dir` under that same `<hash>.<ext>`. This is where they become the
// project's:
//
//   * **Where the project is now.** The media directory is resolved here, from the
//     caller's `media_root`, the Work's `unique_id` and the path its `WorkInfo` holds at
//     this moment (`skrib_format::media::media_dir`), which is exactly what a save
//     resolves it from. A directory the caller resolved once goes stale when the project
//     moves: a new folder project's first save turns it from the uid-keyed directory into
//     the bundle's own `assets/`, and a Save As can do the same. A picture written into
//     the stale one was dropped by the next save, silently, its prose still naming it.
//   * **Bytes first, then rows.** Every picture a written row shows is copied from
//     `picture_dir` into that media directory before anything references it, checked
//     against its hash on the way, the same order the editor's own insertion keeps. A
//     picture that cannot be copied refuses the whole import while nothing has been
//     written: prose naming a picture that never arrived is the loss this avoids. A file
//     already in the media directory is left alone, since the name is the content.
//   * **One `Asset` row per picture the project does not already hold**, matched by content
//     hash against `Work.assets`: importing the same picture twice, or a picture the writer
//     inserted by hand, reuses the row that is there. Created in this transaction, so in
//     this undo entry, and appended to `Work.assets`, which is what a save writes.
//   * **Undo** detaches the rows this import created from `Work.assets`, the way it does
//     comments, and **redo** attaches them again. Their files stay where they are. That is
//     not enough on its own for a folder project, whose media directory is the bundle's own
//     `assets/`: a save while the import is undone prunes the files no row names, and a
//     redo after it would bring back rows naming files that are gone. So undo reads each
//     created picture's file into this entry, and redo writes back any that went missing
//     before it attaches anything, into the media directory resolved again at that moment:
//     a Save As between the two moves the project, and the files belong where its next
//     save will look, not where they were first written. The bytes are held only between
//     the two: a redo lets them go, and so does the entry being dropped when a new edit
//     clears the redo branch.
//   * A picture the writer copied from an imported passage into another one before undoing
//     the import is, like any picture whose row is gone, kept only as long as its file is:
//     a zip project's media directory is never pruned, a folder project's is at its next
//     save. The prose keeps naming it either way, so restoring the file restores the picture.
//
// The `#[macros::uow_action(...)]` list below is hand-trimmed to what this
// actually does, and must stay in lockstep with the identical list in
// ../units_of_work/apply_document_import_uow.rs.

use crate::ApplyDocumentImportDto;
use crate::ApplyDocumentImportResultDto;
use crate::dtos::{
    ApplyImportRow, ApplyImportRows, DropPosition, ImportComment, ImportCommentKind,
    ImportFootnote, ImportOrphanReason, ImportPicture, ImportPictures, ImportReply,
};
use crate::kind_mapping::kind_to_create_type;
use anyhow::{Result, anyhow};
use binder_ordering::{DropPlace, anchor_for_binder_target, insert_block, resolve_item_target};
use common::database::CommandUnitOfWork;
use common::direct_access::binder::BinderRelationshipField;
use common::direct_access::binder_item::BinderItemRelationshipField;
use common::direct_access::comment::CommentRelationshipField;
use common::direct_access::footnote::FootnoteRelationshipField;
use common::direct_access::work::WorkRelationshipField;
use common::entities::{
    Asset, BinderItem, BinderItemSubRole, Comment, CommentAnchorKind, CommentOrphanReason,
    CommentReply, Content, ContentRole, Footnote, Work, WorkInfo,
};
use common::snapshot::EntityTreeSnapshot;
use common::types::EntityId;
use skribisto_model::{allowed_content, content_allowed, is_valid_combination};
use std::collections::{HashMap, HashSet};

pub trait ApplyDocumentImportUnitOfWorkFactoryTrait: Send + Sync {
    fn create(&self) -> Box<dyn ApplyDocumentImportUnitOfWorkTrait>;
}

// `Work` for `chapter_mode` (how a Chapter is encoded, with no per-item
// override), and for its `comments` collection, which is where an imported comment
// hangs. `Binder` to read the destination order, splice into it, and snapshot it
// for undo. `BinderItem` + `Content` to create the rows themselves. `Comment` +
// `CommentReply` for the editor's notes that came with them.
//
// The undo snapshot is still `Binder`-scoped, and that is deliberate rather than an
// oversight: `Comment` hangs off `Work`, so a comment created here is *not* inside
// the snapshot. `undo` therefore removes it from `Work.comments` explicitly — see
// the note there.
#[macros::uow_action(entity = "Work", action = "Get")]
#[macros::uow_action(entity = "Work", action = "GetRelationship")]
#[macros::uow_action(entity = "Work", action = "SetRelationship")]
#[macros::uow_action(entity = "Binder", action = "GetRelationship")]
#[macros::uow_action(entity = "Binder", action = "SetRelationship")]
#[macros::uow_action(entity = "Binder", action = "Snapshot")]
#[macros::uow_action(entity = "Binder", action = "Restore")]
#[macros::uow_action(entity = "BinderItem", action = "CreateOrphan")]
#[macros::uow_action(entity = "BinderItem", action = "GetMulti")]
#[macros::uow_action(entity = "BinderItem", action = "SetRelationship")]
#[macros::uow_action(entity = "Content", action = "CreateOrphan")]
#[macros::uow_action(entity = "BinderItem", action = "GetRelationship")]
#[macros::uow_action(entity = "Content", action = "GetMulti")]
#[macros::uow_action(entity = "Content", action = "Update")]
#[macros::uow_action(entity = "Comment", action = "CreateOrphan")]
#[macros::uow_action(entity = "Comment", action = "SetRelationship")]
// M-S7 (recognition on re-import): `GetMulti` reads `Work.comments` up front so
// every incoming uid can be checked against what already exists, and `Update`
// rewrites a matched row's scalar fields in place — see `execute`'s own doc for
// why this is scalar-only and `Content`/`Replies` still go through the existing
// `SetRelationship` action below.
#[macros::uow_action(entity = "Comment", action = "GetMulti")]
#[macros::uow_action(entity = "Comment", action = "Update")]
#[macros::uow_action(entity = "CommentReply", action = "CreateOrphan")]
#[macros::uow_action(entity = "CommentReply", action = "GetMulti")]
#[macros::uow_action(entity = "CommentReply", action = "Update")]
// Footnotes ride the same three actions a comment does, for the same reasons: a
// `Footnote` hangs off `Work` (so it is created orphaned and attached in one
// `SetRelationship`), and its `content` link is a relationship rather than a field.
// `GetMulti` is what reads the project's existing labels — a label must be free
// across the whole project, not merely within this import.
#[macros::uow_action(entity = "Footnote", action = "CreateOrphan")]
#[macros::uow_action(entity = "Footnote", action = "GetMulti")]
#[macros::uow_action(entity = "Footnote", action = "SetRelationship")]
// The pictures the rows show: `GetMulti` reads the ones `Work.assets` already holds, so a
// picture the project has is reused by its hash, and `CreateOrphan` makes the rest, attached
// to `Work.assets` through the `SetRelationship` above.
#[macros::uow_action(entity = "Asset", action = "CreateOrphan")]
#[macros::uow_action(entity = "Asset", action = "GetMulti")]
// Where the project is now, which its media directory is resolved from, as a save resolves
// it: `WorkInfo.file_name`, found by its `work` back-pointer (see the module doc).
#[macros::uow_action(entity = "WorkInfo", action = "GetAll")]
pub trait ApplyDocumentImportUnitOfWorkTrait: CommandUnitOfWork {
    /// This open Work's in-process key, for the event payload. See
    /// [`common::open_work`].
    fn open_work(&self, work_id: EntityId) -> common::open_work::OpenWork;
    /// Read the prose a restore must not revert: see [`common::prose_keep`].
    fn keep_prose(
        &self,
        target: &common::snapshot::EntityTreeSnapshot,
        other: &common::snapshot::EntityTreeSnapshot,
    ) -> Result<common::prose_keep::KeptProse>;
    /// Write that prose back after the restore, in the same transaction.
    fn put_back_prose(&self, kept: common::prose_keep::KeptProse) -> Result<()>;

    fn publish_apply_document_import_event(&self, ids: Vec<EntityId>, data: Option<String>);
}

pub struct ApplyDocumentImportUseCase {
    uow_factory: Box<dyn ApplyDocumentImportUnitOfWorkFactoryTrait>,
    snap_before: Option<EntityTreeSnapshot>,
    snap_after: Option<EntityTreeSnapshot>,
    /// The `Work` the import landed in, and the comments it created there.
    ///
    /// Kept because `Comment` hangs off `Work` and the undo snapshot is
    /// `Binder`-scoped, so restoring the binder does not unlink them. Undo detaches
    /// these ids by hand; redo puts them back.
    work_id: EntityId,
    created_comment_ids: Vec<EntityId>,
    /// Existing `Comment` rows this import *recognised* (a matching uid) and
    /// updated in place, each paired with the exact state it was in just before
    /// this transaction touched it. See `execute`'s own module doc ("Undo has to
    /// put an updated row's PREVIOUS state back") for why a detach/reattach trick
    /// — correct for `created_comment_ids` — is not correct here: these rows
    /// existed and were visible before this import ran.
    updated_comments: Vec<(Comment, Comment)>,
    /// Same as `updated_comments`, for a reply recognised (matched uid) within a
    /// recognised or freshly created comment's thread.
    updated_replies: Vec<(CommentReply, CommentReply)>,
    /// The `Footnote` rows this import created, for exactly the reason
    /// `created_comment_ids` exists: a `Footnote` hangs off `Work`, the undo
    /// snapshot is `Binder`-scoped, so restoring the binder deletes the `Content`
    /// each note annotates and leaves the note itself in `Work.footnotes` pointing
    /// at nothing.
    ///
    /// There is no `updated_footnotes` beside it, and there does not need to be:
    /// this import never *edits* an existing note. A note that came home unchanged
    /// has its label reused and its row left exactly as it was
    /// (`FootnoteWriter::resolve`), which is nothing to put back.
    created_footnote_ids: Vec<EntityId>,
    /// The `Asset` rows this import created, for exactly the reason `created_comment_ids`
    /// exists: an `Asset` hangs off `Work`, outside the `Binder` snapshot. A picture the
    /// project already held is not here, and an undo leaves its row alone.
    created_asset_ids: Vec<EntityId>,
    /// The name of the file behind each created asset, `<hash>.<ext>`, in whichever media
    /// directory the project has when it is asked for (see the module doc).
    created_asset_names: Vec<String>,
    /// The media directory the import wrote into, where `undo` still looks for a file the
    /// project's present one lacks.
    applied_media_dir: std::path::PathBuf,
    /// The caller's media root, which `undo` and `redo` resolve the project's media directory
    /// from again, as the import did.
    media_root: String,
    /// Those files' bytes by name, read by `undo` and written back by `redo` where a save
    /// pruned them in between. Empty except while the import is undone: see the module doc.
    held_pictures: Vec<(String, Vec<u8>)>,
}

impl ApplyDocumentImportUseCase {
    pub fn new(uow_factory: Box<dyn ApplyDocumentImportUnitOfWorkFactoryTrait>) -> Self {
        ApplyDocumentImportUseCase {
            uow_factory,
            snap_before: None,
            snap_after: None,
            work_id: 0,
            created_comment_ids: Vec::new(),
            updated_comments: Vec::new(),
            updated_replies: Vec::new(),
            created_footnote_ids: Vec::new(),
            created_asset_ids: Vec::new(),
            created_asset_names: Vec::new(),
            applied_media_dir: std::path::PathBuf::new(),
            media_root: String::new(),
            held_pictures: Vec::new(),
        }
    }

    pub fn execute(
        &mut self,
        dto: &ApplyDocumentImportDto,
    ) -> Result<ApplyDocumentImportResultDto> {
        let ApplyImportRows::Create(rows) = &dto.rows else {
            return Err(anyhow!("apply_document_import: no rows to create"));
        };
        let rows: Vec<&ApplyImportRow> = rows
            .iter()
            .filter(|r| !matches!(r, ApplyImportRow::Empty))
            .collect();
        if rows.is_empty() {
            return Err(anyhow!("apply_document_import: no rows to create"));
        }

        let mut uow = self.uow_factory.create();
        uow.begin_transaction()?;

        let work = uow
            .get_work(&dto.work_id)?
            .ok_or_else(|| anyhow!("apply_document_import: work {} not found", dto.work_id))?;
        let chapter_mode = work.chapter_mode.clone();

        let snap_before = uow.snapshot_binder(&[dto.binder_id])?;
        let order =
            uow.get_binder_relationship(&dto.binder_id, &BinderRelationshipField::BinderItems)?;

        // Every existing comment (and every reply nested under one) this Work
        // already has, read once up front so each incoming uid can be checked
        // against what is already there — the whole mechanism M-S7 adds. Still
        // read-only, so it belongs here, before the first mutation below, the
        // same discipline `snap_before` itself already follows.
        let existing_comment_ids =
            uow.get_work_relationship(&dto.work_id, &WorkRelationshipField::Comments)?;
        let existing_comments: Vec<Comment> = uow
            .get_comment_multi(&existing_comment_ids)?
            .into_iter()
            .flatten()
            .collect();
        let existing_reply_ids: Vec<EntityId> = existing_comments
            .iter()
            .flat_map(|c| c.replies.iter().copied())
            .collect();
        // Which thread each existing reply currently sits in, keyed by reply id.
        //
        // The uid lookup below is Work-wide, and on its own that is not safe: a returning file
        // naming a reply uid belonging to a *different* comment — a hand-edited file, a
        // corrupted one, or one produced by some later feature that duplicates a thread — would
        // have that reply's text overwritten and its id appended to this comment's `replies`,
        // while the original comment still lists it too. One row in two threads, with only the
        // last write visible under both. `create_or_update_comment` therefore requires a
        // recognised reply to already belong to the thread being updated.
        let reply_owner_by_id: HashMap<EntityId, EntityId> = existing_comments
            .iter()
            .flat_map(|c| c.replies.iter().map(|r| (*r, c.id)))
            .collect();
        let existing_replies_by_uid: HashMap<uuid::Uuid, CommentReply> = uow
            .get_comment_reply_multi(&existing_reply_ids)?
            .into_iter()
            .flatten()
            .filter(|r| !r.uid.is_nil())
            .map(|r| (r.uid, r))
            .collect();
        let reply_owner_by_uid: HashMap<uuid::Uuid, EntityId> = existing_replies_by_uid
            .values()
            .filter_map(|r| reply_owner_by_id.get(&r.id).map(|owner| (r.uid, *owner)))
            .collect();
        // A nil uid is a pre-M-S1 legacy row (or a struct literal that never set
        // one) — never a value an incoming comment's own uid should be matched
        // against, since every genuinely minted uid is a real, non-nil UUID and a
        // coincidental nil-vs-nil "match" would silently merge two unrelated rows.
        let existing_comments_by_uid: HashMap<uuid::Uuid, Comment> = existing_comments
            .into_iter()
            .filter(|c| !c.uid.is_nil())
            .map(|c| (c.uid, c))
            .collect();

        // The same rows, indexed by the tag a round-trip mark spells — see
        // `ExistingComments::by_tag` for why this, and not the uid map above, is what a real
        // returning file is recognised through.
        let existing_comments_by_tag: HashMap<String, uuid::Uuid> = existing_comments_by_uid
            .keys()
            .map(|uid| (skribisto_model::round_trip::uid_tag(uid), *uid))
            .collect();

        // Everything the import creates gets one timestamp, the way every other
        // creation path in this codebase does — a row's `created_at` records the
        // import, not how long the parsing took.
        // Where the block actually goes, resolved here rather than trusted from the
        // plan: the binder can move between the writer reviewing an import and
        // accepting it, and the plan's own indent was only ever a preview.
        let (base_indent, insertion_anchor) = resolve_destination(uow.as_mut(), dto, &order)?;
        // The plan's rows sit at whatever depth the preview assumed. Shift the whole
        // block so its shallowest row lands at the depth just resolved — one offset for
        // all of them, so the tree the writer reviewed keeps its shape.
        let shift = indent_shift(&rows, base_indent);

        let now = chrono::Utc::now();
        let mut created_ids: Vec<EntityId> = Vec::with_capacity(rows.len());
        // Where each row's words came from, for the completion event. Built as
        // the rows are written, because this is the only moment both halves are
        // in hand: the plan knows the file, the store is about to know the row,
        // and afterwards nothing knows the pair. See `crate::events`.
        let mut origins: Vec<crate::events::ImportedRow> = Vec::with_capacity(rows.len());

        let mut created_comment_ids: Vec<EntityId> = Vec::new();
        // (before, after) pairs for every existing Comment/CommentReply this
        // import recognised and updated in place — see the module doc's "Undo
        // has to put an updated row's PREVIOUS state back" for why these are
        // tracked separately from `created_comment_ids`.
        let mut ledger = ImportLedger::default();

        // Every footnote the project already holds, read once. Two questions need it:
        // which labels are taken (a label must be free across the whole project, not
        // merely within this import), and whether a note coming home is one that went
        // out — see `FootnoteWriter`.
        let mut created_footnote_ids: Vec<EntityId> = Vec::new();
        let existing_footnotes: Vec<Footnote> = if rows_carry_footnotes(&rows) {
            let ids = uow.get_work_relationship(&dto.work_id, &WorkRelationshipField::Footnotes)?;
            uow.get_footnote_multi(&ids)?
                .into_iter()
                .flatten()
                .collect()
        } else {
            Vec::new()
        };
        let mut footnotes = FootnoteWriter::new(&existing_footnotes);

        // The pictures, before any row that shows one: the bytes reach the project's media
        // directory, then the rows naming them are made. See the module doc.
        let pictures = bring_pictures_home(uow.as_mut(), dto, &rows, now)?;

        // ── Rows the returning file brings home to ones already here ──────────────────
        //
        // Run before the creations, and touching nothing they touch: an update names a row
        // that is already in the binder, at its own depth, and takes no part in the splice
        // below. The two passes are disjoint by construction — a row is either one the mark
        // matched or one it did not.
        let by_tag = items_by_uid_tag(uow.as_mut(), &order)?;
        for row in &rows {
            let ApplyImportRow::Update {
                target_uid_tag,
                replace_prose,
                djot,
                epigraph,
                comments,
                footnotes: incoming_notes,
                source_file_name,
                source_file_digest,
            } = row
            else {
                continue;
            };

            // A tag naming no row in this binder is not an error to abort the whole import
            // over: the writer may have deleted the chapter locally between exporting and
            // reading the file back, which is an ordinary thing to do. The row is skipped and
            // the rest of the import lands.
            let Some(&(item_id, item_uid)) = by_tag.get(target_uid_tag.as_str()) else {
                continue;
            };

            // ⚠ **Recorded before the write, and the distinction is the point.** An
            // update that leaves `replace_prose` false is the case the returning-file
            // feature exists for: an editor's remarks come home and not one word of the
            // manuscript changes. Reporting that as text arriving would describe
            // something that did not happen.
            origins.push(crate::events::ImportedRow {
                item_uid: item_uid.to_string(),
                action: if *replace_prose {
                    crate::events::ImportAction::ProseReplaced
                } else {
                    crate::events::ImportAction::CommentsOnly
                },
                source_file_name: source_file_name.clone(),
                source_file_digest: source_file_digest.clone(),
                char_count: if *replace_prose {
                    djot.chars().count() as u64
                } else {
                    0
                },
            });

            // Resolved against the row *as it stands now*, not as it was when exported:
            // `promote_uc` retypes an item in place, so the chapter that carried an epigraph
            // on the way out may be a scene by the time the file comes back.
            let target = uow
                .get_binder_item_multi(&[item_id])?
                .into_iter()
                .flatten()
                .next()
                .ok_or_else(|| {
                    anyhow!("apply_document_import: item {item_id} vanished mid-import")
                })?;
            let (djot, epigraph) =
                split_epigraph(&target.role, &target.sub_role, djot.clone(), epigraph);
            let (djot, epigraph) = (&djot, &epigraph);

            let content_id = prose_content_of(uow.as_mut(), item_id)?;
            let Some(content_id) = content_id else {
                // The row holds no prose row to write into or anchor against — a Book, a Part,
                // a bare folder. An update naming one is a disagreement between the two halves
                // of this feature, the same disagreement the creation pass below refuses
                // outright, and it reaches here when a row was retyped between the export and
                // the reimport.
                //
                // Skipping it silently is the one thing it must not do. Everything an update
                // carries is the editor's work, and dropping the lot without a word leaves the
                // writer believing their remarks came home. Nothing has been written yet — the
                // whole import is one transaction — so refusing puts them back on the wizard
                // with the row still there to untick or retype.
                // What would actually be lost, which is not the same as what the row carries.
                // A comments-only update never writes its `djot` — the writer asked for the
                // remarks and nothing else — so prose it was never going to store is not a
                // loss, and refusing over it would abort an ordinary re-import. Only prose an
                // update *would* have written, and comments, count.
                // `djot` here already carries anything `split_epigraph` folded in, so an
                // epigraph coming home to a row that stores nothing is counted with the
                // prose rather than slipping through as "not prose".
                let prose_at_risk = *replace_prose && !djot.trim().is_empty();
                if prose_at_risk || !comments.is_empty() {
                    return Err(anyhow!(
                        "apply_document_import: a returning row brings {} comment(s) and \
                         {} character(s) of prose home to a row that stores none",
                        comments.len(),
                        if prose_at_risk {
                            djot.trim().chars().count()
                        } else {
                            0
                        }
                    ));
                }
                // Nothing to lose: either the row was empty, or the only thing it carried is
                // prose this update was not going to write anyway.
                continue;
            };

            // **Notes ride the prose, and only the prose.** A comments-only update leaves
            // the manuscript untouched, so its stored prose still cites whatever labels it
            // already did and carries no `[^srcfn-…]` for a new note to be referenced by.
            // Creating one anyway would leave a `Footnote` row the finished book never
            // prints a marker for. Nothing is lost that the writer did not choose to
            // leave: a footnote is part of the text it hangs off.
            let resolved = if *replace_prose {
                footnotes.resolve(incoming_notes, Some(content_id), &existing_footnotes)
            } else {
                Vec::new()
            };

            if *replace_prose {
                let djot = &rewrite_footnote_labels(djot, &resolved);
                let epigraph = &rewrite_footnote_labels(epigraph, &resolved);
                let mut content = uow
                    .get_content_multi(&[content_id])?
                    .into_iter()
                    .flatten()
                    .next()
                    .ok_or_else(|| {
                        anyhow!("apply_document_import: content {content_id} vanished mid-import")
                    })?;
                content.data = djot.clone();
                content.updated_at = now;
                uow.update_content(&content)?;

                for note in &resolved {
                    // `body: None` is a note the row already had, matched by its text and
                    // reused — the prose now cites the label it always had, and there is
                    // nothing to create.
                    let Some(body) = &note.body else {
                        continue;
                    };
                    created_footnote_ids.push(create_footnote(
                        uow.as_mut(),
                        content_id,
                        &note.label,
                        body,
                        now,
                    )?);
                }

                // The epigraph rides `replace_prose` because it *is* manuscript — an editor
                // who corrected the attribution under a chapter's quotation edited the book,
                // and a writer who asked for remarks only has asked for the manuscript to be
                // left alone, epigraph included.
                write_epigraph(uow.as_mut(), item_id, epigraph, now)?;
            }

            for comment in comments {
                let outcome = create_or_update_comment(
                    uow.as_mut(),
                    comment,
                    content_id,
                    now,
                    &ExistingComments {
                        comments: &existing_comments_by_uid,
                        replies: &existing_replies_by_uid,
                        reply_owner: &reply_owner_by_uid,
                        by_tag: &existing_comments_by_tag,
                    },
                    &mut ledger,
                )?;
                if outcome.newly_created {
                    created_comment_ids.push(outcome.id);
                }
            }
        }

        for row in &rows {
            let ApplyImportRow::Create {
                indent,
                kind,
                title,
                djot,
                epigraph,
                comments,
                footnotes: incoming_notes,
                // Deliberately unread on this arm. Acting on a recovered identity is what
                // `ApplyImportRow::Update` above is for, and a row reaching *this* arm is one
                // the reconcile step decided to create — either because nothing in the
                // destination paired with it, or because the writer chose a new row over
                // updating the one that did. Its tag says where it came from, which is
                // history, not an instruction. Named rather than `..` so the next reader can
                // see that it was considered and not forgotten.
                source_uid_tag: _,
                // Read, but not by the write: these two are provenance for the
                // completion event, collected below once the row has its uid.
                source_file_name,
                source_file_digest,
            } = row
            else {
                continue;
            };

            let (role, sub_role) = kind_to_create_type(kind).combo(chapter_mode.clone());

            // Trap 2: nothing below this layer checks the combination.
            if !is_valid_combination(&role, &sub_role) {
                return Err(anyhow!(
                    "apply_document_import: '{title}' resolves to an invalid {role:?}/{sub_role:?}"
                ));
            }

            // The review step lets the writer retype a row, so a Chapter that carried an
            // epigraph may arrive here as a Scene. `split_epigraph` folds it back into the
            // prose rather than refusing — see its own doc for why that beats an error.
            let (djot, epigraph) = split_epigraph(&role, &sub_role, djot.clone(), epigraph);

            // Nothing to match against on a row being created, so every note here is a
            // new one and every placeholder resolves to a freshly minted label.
            let resolved = footnotes.resolve(incoming_notes, None, &existing_footnotes);
            let djot = rewrite_footnote_labels(&djot, &resolved);
            let epigraph = rewrite_footnote_labels(&epigraph, &resolved);

            // Trap 3: prose whose row cannot hold it would be dropped silently at
            // the next save. Refuse it here, where the writer can still be told.
            let content_id = if djot.trim().is_empty() {
                None
            } else {
                let content_role = prose_role_for(&role, &sub_role).ok_or_else(|| {
                    anyhow!(
                        "apply_document_import: '{title}' is a {role:?}/{sub_role:?}, \
                         which holds no prose"
                    )
                })?;
                let created = uow.create_orphan_content(&Content {
                    created_at: now,
                    updated_at: now,
                    activated: true,
                    role: content_role,
                    data: djot.clone(),
                    ..Default::default()
                })?;
                Some(created.id)
            };

            // The epigraph, as a `Content` of its own. `split_epigraph` already proved this
            // combination may hold one, so no second check is needed — and none would be
            // right, since the two must agree about which of the two contents the text is in.
            let epigraph_content_id = if epigraph.trim().is_empty() {
                None
            } else {
                let created = uow.create_orphan_content(&Content {
                    created_at: now,
                    updated_at: now,
                    activated: true,
                    role: ContentRole::EpigraphText,
                    data: epigraph.clone(),
                    ..Default::default()
                })?;
                Some(created.id)
            };

            // **A note starts out of the export**, whichever door made it. The review step
            // lets the writer retype any row to Note, and a note is their own workings:
            // research, a reminder, a character page. Computed here because the literal
            // below moves `sub_role` into the row.
            let is_note = sub_role == BinderItemSubRole::Note;
            let item = uow.create_orphan_binder_item(&BinderItem {
                // A created row mints its own durable identity. Everything
                // persisted about an item keys on this — including, since the
                // prose-filename fix, its own file on disk.
                uid: common::uid::new_uid(),
                created_at: now,
                updated_at: now,
                title: title.clone(),
                role,
                sub_role,
                // Trap 1: both default to false, and a row that is neither
                // exportable nor activated is present but invisible to export and
                // to chapter numbering.
                activated: true,
                // Without this the same note is exportable or not depending on whether it
                // was imported or typed, and a preset with `include_notes` on prints one
                // and not the other.
                is_exportable: !is_note,
                indent: *indent + shift,
                ..Default::default()
            })?;

            // Prose first, so a row created by an import has its contents in the order one
            // created in the editor does. Set in one call rather than two — the relationship
            // is *replaced*, not appended to, so a second call would drop the first's id.
            let contents: Vec<EntityId> = [content_id, epigraph_content_id]
                .into_iter()
                .flatten()
                .collect();
            if !contents.is_empty() {
                uow.set_binder_item_relationship(
                    &item.id,
                    &BinderItemRelationshipField::Contents,
                    &contents,
                )?;
            }

            // A footnote points into prose exactly as a comment does, and reaching here
            // with notes and no content would mean the two halves of this feature
            // disagree: the planner only ever attaches a note to a row whose Djot it
            // found the reference in.
            if !resolved.is_empty() {
                let Some(content_id) = content_id else {
                    return Err(anyhow!(
                        "apply_document_import: '{title}' carries {} footnote(s) but no prose \
                         for them to hang off",
                        resolved.len()
                    ));
                };
                for note in &resolved {
                    let Some(body) = &note.body else {
                        continue;
                    };
                    created_footnote_ids.push(create_footnote(
                        uow.as_mut(),
                        content_id,
                        &note.label,
                        body,
                        now,
                    )?);
                }
            }

            // A comment points into prose, so a row that stored none can hold none.
            // That is not a loss to hide: the analyse half only ever attaches
            // comments to rows whose prose it anchored them against, so reaching
            // here with comments and no content would mean the two halves disagree.
            if !comments.is_empty() {
                let Some(content_id) = content_id else {
                    return Err(anyhow!(
                        "apply_document_import: '{title}' carries {} comment(s) but no prose \
                         to anchor them to",
                        comments.len()
                    ));
                };
                for comment in comments {
                    let outcome = create_or_update_comment(
                        uow.as_mut(),
                        comment,
                        content_id,
                        now,
                        &ExistingComments {
                            comments: &existing_comments_by_uid,
                            replies: &existing_replies_by_uid,
                            reply_owner: &reply_owner_by_uid,
                            by_tag: &existing_comments_by_tag,
                        },
                        &mut ledger,
                    )?;
                    if outcome.newly_created {
                        created_comment_ids.push(outcome.id);
                    }
                }
            }

            created_ids.push(item.id);
            origins.push(crate::events::ImportedRow {
                // The uid the row just minted, never `item.id`: an `EntityId` is
                // re-minted by every `load_work`, so a listener caching one would
                // be naming an unrelated row the next time the project opened.
                item_uid: item.uid.to_string(),
                action: crate::events::ImportAction::Created,
                source_file_name: source_file_name.clone(),
                source_file_digest: source_file_digest.clone(),
                char_count: djot.chars().count() as u64,
            });
        }

        // Comments hang off the Work, not off the row they annotate — appended to
        // whatever is already there rather than replacing it, since an import is not
        // the only thing that ever made a comment in this project.
        if !created_comment_ids.is_empty() {
            let mut all =
                uow.get_work_relationship(&dto.work_id, &WorkRelationshipField::Comments)?;
            all.extend_from_slice(&created_comment_ids);
            uow.set_work_relationship(&dto.work_id, &WorkRelationshipField::Comments, &all)?;
        }

        // And so do footnotes, on exactly the same terms and for the same reason —
        // appended, never replaced: an import is not the only thing that ever made a
        // note in this project.
        if !created_footnote_ids.is_empty() {
            let mut all =
                uow.get_work_relationship(&dto.work_id, &WorkRelationshipField::Footnotes)?;
            all.extend_from_slice(&created_footnote_ids);
            uow.set_work_relationship(&dto.work_id, &WorkRelationshipField::Footnotes, &all)?;
        }

        // Splice the new block in as one run, before the resolved insertion anchor
        // (or at the end when there is none). Keeping it contiguous is what makes the
        // import one movable, one undoable thing rather than rows scattered through
        // the binder.
        let new_order = insert_block(&order, &created_ids, insertion_anchor);
        uow.set_binder_relationship(
            &dto.binder_id,
            &BinderRelationshipField::BinderItems,
            &new_order,
        )?;

        // Read inside the transaction, because after `commit()` there is no
        // transaction left to read through — and the payload below has to be
        // self-contained. Several `Work`s are open at once, and a listener with a
        // list of created rows and no project to attach them to has nothing.
        let work_unique_id = uow
            .get_work(&dto.work_id)?
            .map(|w| w.unique_id)
            .unwrap_or_default();

        let snap_after = uow.snapshot_binder(&[dto.binder_id])?;
        uow.commit()?;
        // **`Event.data`'s first real payload in this workspace**, and it is here
        // because this is the only moment the answer exists: the plan knows which
        // file each row came from, the store never will, and afterwards nothing
        // holds the pair. See `crate::events` for what is in it and what is
        // deliberately left out.
        //
        // After `commit()`, and publishing is a send on a channel another thread
        // drains — so a listener that panics, that cannot parse this, or that is
        // not there at all changes nothing about what was just written.
        uow.publish_apply_document_import_event(
            created_ids.clone(),
            crate::events::ImportOrigins::new(uow.open_work(dto.work_id), work_unique_id, origins)
                .to_payload(),
        );

        self.snap_before = Some(snap_before);
        self.snap_after = Some(snap_after);
        self.work_id = dto.work_id;
        self.created_comment_ids = created_comment_ids;
        self.updated_comments = ledger.comments;
        self.updated_replies = ledger.replies;
        self.created_footnote_ids = created_footnote_ids;
        self.created_asset_ids = pictures.created_ids;
        self.created_asset_names = pictures.created_names;
        self.applied_media_dir = pictures.media_dir;
        self.media_root = dto.media_root.clone();
        Ok(ApplyDocumentImportResultDto { created_ids })
    }
}

impl ApplyDocumentImportUseCase {
    /// Add or remove this import's comments from `Work.comments`.
    ///
    /// `Comment` hangs off `Work`, and the undo snapshot is `Binder`-scoped — so
    /// restoring the binder puts the rows back exactly and leaves the comments
    /// dangling in the Work, attached to `Content` rows that no longer exist. That
    /// is the shape of the bug the trash feature's own notes warn about: an index
    /// that outlives what it indexes.
    ///
    /// Detaching by id rather than by snapshot is deliberate too. A `Work`-wide
    /// snapshot would take back comments the writer made *after* the import, which
    /// an undo of the import has no business touching.
    ///
    /// **Only for `created_comment_ids`** — a row this import minted fresh. A row
    /// it *recognised* (matched by uid) already existed and was already reachable
    /// through `Work.comments` before this import ran; detaching it here would
    /// make an unrelated, pre-existing comment vanish on undo. Those go through
    /// `updated_comments`/`updated_replies` instead — see the module doc.
    fn set_comments_attached(
        &self,
        uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
        attached: bool,
    ) -> Result<()> {
        if self.created_comment_ids.is_empty() || self.work_id == 0 {
            return Ok(());
        }
        let current = uow.get_work_relationship(&self.work_id, &WorkRelationshipField::Comments)?;
        let mut next: Vec<EntityId> = current
            .into_iter()
            .filter(|id| !self.created_comment_ids.contains(id))
            .collect();
        if attached {
            next.extend_from_slice(&self.created_comment_ids);
        }
        uow.set_work_relationship(&self.work_id, &WorkRelationshipField::Comments, &next)?;
        Ok(())
    }

    /// Add or remove this import's footnotes from `Work.footnotes`.
    ///
    /// The exact sibling of [`Self::set_comments_attached`], for the exact same
    /// reason — see its doc. Only rows this import *created*: a note whose label was
    /// reused was already in `Work.footnotes` before this import ran, and detaching
    /// it here would make a pre-existing note vanish on undo.
    fn set_footnotes_attached(
        &self,
        uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
        attached: bool,
    ) -> Result<()> {
        if self.created_footnote_ids.is_empty() || self.work_id == 0 {
            return Ok(());
        }
        let current =
            uow.get_work_relationship(&self.work_id, &WorkRelationshipField::Footnotes)?;
        let mut next: Vec<EntityId> = current
            .into_iter()
            .filter(|id| !self.created_footnote_ids.contains(id))
            .collect();
        if attached {
            next.extend_from_slice(&self.created_footnote_ids);
        }
        uow.set_work_relationship(&self.work_id, &WorkRelationshipField::Footnotes, &next)?;
        Ok(())
    }

    /// Add or remove this import's pictures from `Work.assets`.
    ///
    /// The sibling of [`Self::set_comments_attached`], for the same reason and on the same
    /// terms: only rows this import created, never one it found already there by its hash.
    fn set_assets_attached(
        &self,
        uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
        attached: bool,
    ) -> Result<()> {
        if self.created_asset_ids.is_empty() || self.work_id == 0 {
            return Ok(());
        }
        let current = uow.get_work_relationship(&self.work_id, &WorkRelationshipField::Assets)?;
        let mut next: Vec<EntityId> = current
            .into_iter()
            .filter(|id| !self.created_asset_ids.contains(id))
            .collect();
        if attached {
            next.extend_from_slice(&self.created_asset_ids);
        }
        uow.set_work_relationship(&self.work_id, &WorkRelationshipField::Assets, &next)?;
        Ok(())
    }

    /// Put every recognised row this import updated back to `before` (undo) or
    /// forward to `after` (redo).
    ///
    /// `update_comment`/`update_comment_reply` are scalar-only (see the trait's
    /// own `#[macros::uow_action]` doc) — `Comment.content`/`Comment.replies` are
    /// relationships, so they are re-applied through the same `SetRelationship`
    /// action `create_or_update_comment` used the first time, not folded into the
    /// scalar update.
    fn reapply_comment_edits(
        &self,
        uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
        forward: bool,
    ) -> Result<()> {
        for (before, after) in &self.updated_comments {
            let target = if forward { after } else { before };
            uow.update_comment(target)?;
            // `target.content` may legitimately be `None` on the vanishingly rare
            // row that predates a `content` link at all — the zero-or-one-element
            // slice this collects into is `CommentRelationshipField::Content`'s
            // (a `one_to_one`) own shape, the same one `create_or_update_comment`
            // sends via its literal `&[content_id]`.
            let content_ids: Vec<EntityId> = target.content.iter().copied().collect();
            uow.set_comment_relationship(
                &target.id,
                &CommentRelationshipField::Content,
                &content_ids,
            )?;
            uow.set_comment_relationship(
                &target.id,
                &CommentRelationshipField::Replies,
                &target.replies,
            )?;
        }
        for (before, after) in &self.updated_replies {
            let target = if forward { after } else { before };
            uow.update_comment_reply(target)?;
        }
        Ok(())
    }
}

/// The outcome of resolving one imported comment against what the Work already
/// has — see `create_or_update_comment`.
struct CommentOutcome {
    id: EntityId,
    /// True for a genuinely new `Comment` row (no local uid match). Only a new
    /// row belongs in `created_comment_ids` — a recognised one was already
    /// reachable through `Work.comments` before this import ran.
    newly_created: bool,
}

/// Create or update one imported comment and its replies, and return its id.
///
/// **Recognition (M-S7):** `comment.uid` (and each reply's own uid) is looked up
/// in `existing_comments`/`existing_replies` — populated once, up front, from
/// `Work.comments` — before deciding whether to create or update. See the module
/// doc at the top of this file for exactly which fields the returning file gets
/// to overwrite on a match (body, resolved state, the anchor, author display
/// fields, thread membership) and which a local row keeps regardless (`id`,
/// `uid`, `created_at`). Every anchor field is otherwise copied straight across
/// unexamined either way: `document_ingest::plan` already resolved the quote
/// against this exact Djot with the same matcher the editor uses, so
/// second-guessing it at this layer could only make it worse.
/// What the Work already holds, indexed the way recognition asks about it.
///
/// Grouped rather than passed as three loose maps: they are read together, built together, and
/// meaningless apart — `reply_owner` in particular only makes sense alongside the replies it
/// scopes.
struct ExistingComments<'a> {
    comments: &'a HashMap<uuid::Uuid, Comment>,
    replies: &'a HashMap<uuid::Uuid, CommentReply>,
    /// Reply uid → the comment that currently owns it. A recognised reply is updated in place
    /// only when it already belongs to the thread being updated; see the map's own
    /// construction for what reparenting one would corrupt.
    reply_owner: &'a HashMap<uuid::Uuid, EntityId>,
    /// `round_trip::uid_tag(comment.uid)` → that uid, for every comment the Work holds.
    ///
    /// The index recognition actually runs on. `ImportComment::uid` arrives populated only from
    /// a file no editor has saved — Word and LibreOffice both delete the private attribute it
    /// comes from — so on a real returning file the only identity present is the bookmark's
    /// tag, and a tag is a one-way hash that cannot be turned back into a uid. Hashing what the
    /// project already has is how the two are brought together.
    by_tag: &'a HashMap<String, uuid::Uuid>,
}

/// What this import has written so far, across every comment it handles.
#[derive(Default)]
struct ImportLedger {
    /// `(before, after)` for every comment recognised and updated in place.
    comments: Vec<(Comment, Comment)>,
    /// `(before, after)` for every reply recognised and updated in place.
    replies: Vec<(CommentReply, CommentReply)>,
    /// Uids this import gave to comments it created. A new comment keeps the file's uid
    /// only when neither the Work nor an earlier comment of this import already wears it:
    /// a comment copied and pasted in the editor comes back twice with one uid, and two
    /// rows wearing it would leave the next round trip unable to tell them apart.
    new_comment_uids: HashSet<uuid::Uuid>,
    /// The same, for replies, whichever thread they were created in.
    new_reply_uids: HashSet<uuid::Uuid>,
}

fn create_or_update_comment(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    comment: &ImportComment,
    content_id: EntityId,
    now: chrono::DateTime<chrono::Utc>,
    existing: &ExistingComments<'_>,
    ledger: &mut ImportLedger,
) -> Result<CommentOutcome> {
    let ExistingComments {
        comments: existing_comments,
        replies: existing_replies,
        reply_owner,
        by_tag,
    } = existing;
    let ImportComment::Found {
        kind,
        uid,
        uid_tag,
        author_name,
        author_initials,
        created_at,
        body,
        resolved,
        orphaned,
        orphan_reason,
        range_start,
        range_length,
        quote_prefix,
        quote_exact,
        quote_exact_truncated,
        quote_suffix,
        block_ordinal_hint,
        replies,
    } = comment
    else {
        return Err(anyhow!("apply_document_import: an empty comment row"));
    };

    // The author's own date, when the source carried a readable one. A comment
    // stamped with the moment of import would tell the writer nothing they did not
    // already know, and would lose the one fact the file actually recorded.
    let written = parse_created_at(created_at).unwrap_or(now);

    // Every reply, resolved the same way as the comment itself below: a matching
    // uid updates the existing row in place, anything else is new. Rebuilt from
    // the file's own order and matched by **uid, never position** — the whole
    // reason an editor inserting a brand-new reply mid-thread does not make every
    // reply after it look new too (they still carry their own uids, wherever they
    // now sit in this list).
    // Resolved before the replies, because whether an incoming reply may be updated in place
    // depends on whether it already belongs to *this* thread — and that question needs the
    // thread's own id. `None` while creating a brand-new comment, where no incoming reply can
    // legitimately have an existing owner at all.
    // Which comment this *is*, resolved from whichever carrier the file still has.
    //
    // The uid first, because it is exact when present — a file this app wrote that no editor
    // has opened. Then the mark's tag, which is the case that actually happens: both Word and
    // LibreOffice delete the private attribute the uid rides on, so a manuscript coming back
    // from a real editor carries only the bookmark. Without this second step, recognition
    // works in tests and never once in practice, and every returning file duplicates every
    // comment it brought.
    let resolved_uid: Option<uuid::Uuid> = uid
        .filter(|u| existing_comments.contains_key(u))
        .or_else(|| {
            if uid_tag.is_empty() {
                return None;
            }
            by_tag.get(uid_tag.as_str()).copied()
        });
    let existing_comment = resolved_uid.and_then(|u| existing_comments.get(&u));
    let existing_id: Option<EntityId> = existing_comment.map(|c| c.id);

    // Existing replies of *this* thread already claimed by an incoming one, so two incoming
    // replies cannot both match the same row — see the natural-key fallback below.
    let mut claimed: HashSet<uuid::Uuid> = HashSet::new();

    let mut reply_ids: Vec<EntityId> = Vec::with_capacity(replies.len());
    for reply in replies {
        let ImportReply::Found {
            uid: reply_uid,
            author_name,
            author_initials,
            created_at,
            body,
        } = reply
        else {
            continue;
        };
        let at = parse_created_at(created_at).unwrap_or(written);

        // Recognised only when the reply already belongs to *this* thread. A uid naming a reply
        // that currently sits under a different comment is treated as unrecognised and creates
        // a new row, rather than lifting someone else's reply out of their conversation — see
        // `reply_owner`'s construction. `existing_id` is the comment being updated, and is
        // `None` while creating a brand-new one, where no incoming reply can legitimately
        // already have an owner.
        let recognised = reply_uid
            .filter(|u| reply_owner.get(u).copied() == existing_id && !claimed.contains(u))
            .or_else(|| {
                // **A reply carries no mark of its own.** Both formats anchor a reply to the
                // same range as the thread it answers, so there is no span for a bookmark to
                // bracket and nothing to name it with — and the uid above is gone the moment
                // an editor saves. Left there, the *second* round trip re-creates every reply
                // the first one brought home, and a thread grows a duplicate of itself on
                // every exchange.
                //
                // So a reply falls back to its natural key: the author who wrote it and the
                // moment they wrote it, both carried natively by ODF (`dc:creator`/`dc:date`)
                // and OOXML (`w:author`/`w:date`). Two replies by one author in the same
                // second is not a thing that happens; two replies by *different* authors, or
                // the same author at different times, never collide. Scoped to this thread's
                // own replies, and each existing row can be claimed only once.
                existing_id?;
                let hit = existing_replies.values().find(|r| {
                    reply_owner.get(&r.uid).copied() == existing_id
                        && !claimed.contains(&r.uid)
                        && r.author_name == *author_name
                        && r.created_at == at
                })?;
                Some(hit.uid)
            })
            .inspect(|u| {
                claimed.insert(*u);
            });
        let reply_id = match recognised.and_then(|u| existing_replies.get(&u)) {
            Some(existing) => {
                let updated = CommentReply {
                    id: existing.id,
                    // Kept: identity, and the moment this reply was first
                    // authored — a later re-read of the same file must not
                    // revise history, even though `updated_at` bumps every time.
                    created_at: existing.created_at,
                    uid: existing.uid,
                    // File-authoritative: everything describing what it says.
                    updated_at: at,
                    author_name: author_name.clone(),
                    author_initials: author_initials.clone(),
                    body: body.clone(),
                };
                uow.update_comment_reply(&updated)?;
                ledger.replies.push((existing.clone(), updated));
                existing.id
            }
            None => {
                let created = uow.create_orphan_comment_reply(&CommentReply {
                    // A reply the file carried no recognisable uid for is new —
                    // mint one exactly as the pre-M-S7 path always did (or reuse
                    // the file's own uid when it named one this Work simply
                    // never had — e.g. the local row it once matched was
                    // deleted), so it can itself be recognised on the *next*
                    // round trip.
                    // Not when a reply of the Work, in any thread, or one this import
                    // already created wears it: see `ImportLedger::new_comment_uids`.
                    uid: reply_uid
                        .filter(|u| {
                            !existing_replies.contains_key(u) && !ledger.new_reply_uids.contains(u)
                        })
                        .unwrap_or_else(common::uid::new_uid),
                    created_at: at,
                    updated_at: at,
                    author_name: author_name.clone(),
                    author_initials: author_initials.clone(),
                    body: body.clone(),
                    ..Default::default()
                })?;
                ledger.new_reply_uids.insert(created.uid);
                created.id
            }
        };
        reply_ids.push(reply_id);
    }

    // Replies this thread already has that the returning file never mentioned.
    //
    // **Kept, not detached** — and that is a reversal. The file's reply list used
    // to be taken as the whole truth, on the reading that an absence meant the
    // editor had deleted it in their own app. That reading is not available once
    // more than one copy is out at a time: reader two's file was cut before
    // reader one's reply existed, so it cannot mention it, and rebuilding the
    // thread from that file alone silently detached a reply nobody deleted.
    // Nothing renders a `CommentReply` except through this list, so detaching is
    // losing it.
    //
    // The two cases are genuinely indistinguishable from the file — it says only
    // what it holds, never what it once held — so the tie goes to the safer
    // error. Keeping a reply the editor meant to delete leaves the writer one
    // stale line they can remove themselves; detaching one nobody deleted
    // destroys a reader's remark with no trace and no undo path back to it. The
    // module's own rule elsewhere is that nothing here deletes; this brings the
    // reply thread into line with it.
    //
    // Appended after the file's own, so the returning copy still decides the
    // order of everything it knows about.
    let carried: std::collections::HashSet<EntityId> = reply_ids.iter().copied().collect();
    let mut kept: Vec<&CommentReply> = existing_replies
        .values()
        .filter(|r| reply_owner.get(&r.uid).copied() == existing_id)
        .filter(|r| !carried.contains(&r.id))
        .collect();
    // Oldest first, matching how a thread is read and how the file lists its own.
    kept.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    reply_ids.extend(kept.into_iter().map(|r| r.id));

    let (id, newly_created) = match existing_comment {
        Some(existing) => {
            let updated = Comment {
                id: existing.id,
                // Kept, for the same reason a reply's are above.
                created_at: existing.created_at,
                uid: existing.uid,
                // File-authoritative: everything describing what the note says
                // and where it points, including which `Content` row it is
                // anchored to — always the row this pass is writing into, never
                // whatever an earlier import last attached it to. On an update
                // that is the matched item's existing row; on a creation, the
                // one just made.
                updated_at: written,
                content: Some(content_id),
                kind: anchor_kind(kind),
                author_name: author_name.clone(),
                author_initials: author_initials.clone(),
                body: body.clone(),
                // **Monotone, unlike every other file-authoritative field.** A
                // returning file was cut at some moment in the past, so its
                // "unresolved" is not a claim that the thread is open *now* —
                // only that it was open when that copy left. Taking it verbatim
                // re-opens every thread the writer settled while the file was
                // out, and with several readers holding copies at once that
                // happens on every return after the first.
                //
                // Resolution is also the writer's workflow state rather than the
                // reader's: an editor marking a thread done is information worth
                // taking, an editor's stale copy un-marking one is not. So the
                // file may only ever resolve.
                resolved: existing.resolved || *resolved,
                orphaned: *orphaned,
                orphan_reason: orphan_reason_of(orphan_reason),
                range_start: (*range_start).max(0) as u64,
                range_length: (*range_length).max(0) as u64,
                quote_prefix: quote_prefix.clone(),
                quote_exact: quote_exact.clone(),
                quote_exact_truncated: *quote_exact_truncated,
                quote_suffix: quote_suffix.clone(),
                block_ordinal_hint: (*block_ordinal_hint).max(0) as u64,
                replies: reply_ids.clone(),
            };
            // `Update` is scalar-only (see the trait's own doc); `content` and
            // `replies` are relationships and go through the same
            // `SetRelationship` action the create branch below uses.
            uow.update_comment(&updated)?;
            uow.set_comment_relationship(
                &updated.id,
                &CommentRelationshipField::Content,
                &[content_id],
            )?;
            uow.set_comment_relationship(
                &updated.id,
                &CommentRelationshipField::Replies,
                &reply_ids,
            )?;
            ledger.comments.push((existing.clone(), updated));
            (existing.id, false)
        }
        None => {
            let created = uow.create_orphan_comment(&Comment {
                // No local uid match — either the file names none at all (an
                // editor's own remark, typed straight into Word or LibreOffice)
                // or names one this Work does not currently have (e.g. the row
                // it once matched was deleted locally). Either way this is a
                // fresh row: reuse the file's own uid when it offered one —
                // preserving that identity is strictly better than discarding it
                // — and mint a new one otherwise, exactly as the pre-M-S7 path
                // always did. Not when an earlier comment of this import already
                // took it: see `ImportLedger::new_comment_uids`.
                uid: uid
                    .filter(|u| !ledger.new_comment_uids.contains(u))
                    .unwrap_or_else(common::uid::new_uid),
                created_at: written,
                updated_at: written,
                kind: anchor_kind(kind),
                author_name: author_name.clone(),
                author_initials: author_initials.clone(),
                body: body.clone(),
                resolved: *resolved,
                orphaned: *orphaned,
                orphan_reason: orphan_reason_of(orphan_reason),
                range_start: (*range_start).max(0) as u64,
                range_length: (*range_length).max(0) as u64,
                quote_prefix: quote_prefix.clone(),
                quote_exact: quote_exact.clone(),
                quote_exact_truncated: *quote_exact_truncated,
                quote_suffix: quote_suffix.clone(),
                block_ordinal_hint: (*block_ordinal_hint).max(0) as u64,
                ..Default::default()
            })?;
            ledger.new_comment_uids.insert(created.uid);

            uow.set_comment_relationship(
                &created.id,
                &CommentRelationshipField::Content,
                &[content_id],
            )?;
            if !reply_ids.is_empty() {
                uow.set_comment_relationship(
                    &created.id,
                    &CommentRelationshipField::Replies,
                    &reply_ids,
                )?;
            }
            (created.id, true)
        }
    };

    Ok(CommentOutcome { id, newly_created })
}

/// RFC 3339, and the two shapes producers write without an offset.
/// Create one `Footnote` annotating `content_id`.
///
/// Orphaned then linked, the way a `Comment` is: `Footnote.content` is a
/// relationship, and `Work.footnotes` is set once for the whole import rather than
/// per note (a `SetRelationship` *replaces*, so a call per note would drop every
/// previous one).
///
/// The uid is minted here rather than left to the controller's `with_identity`,
/// which this layer does not go through — a nil-identified footnote survives the
/// session but not the save that re-mints every `EntityId`, and the note would come
/// back unable to say it was the same note.
fn create_footnote(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    content_id: EntityId,
    label: &str,
    body: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<EntityId> {
    let created = uow.create_orphan_footnote(&Footnote {
        uid: common::uid::new_uid(),
        created_at: now,
        updated_at: now,
        label: label.to_string(),
        body: body.to_string(),
        ..Default::default()
    })?;
    uow.set_footnote_relationship(
        &created.id,
        &FootnoteRelationshipField::Content,
        &[content_id],
    )?;
    Ok(created.id)
}

/// Whether any row in this import brings a footnote with it.
///
/// A guard, not an optimisation of style: without it every import — including the
/// Markdown ones that can never carry a note — would read the project's whole
/// footnote table to answer a question with no rows to ask it about.
fn rows_carry_footnotes(rows: &[&ApplyImportRow]) -> bool {
    rows.iter().any(|row| match row {
        ApplyImportRow::Create { footnotes, .. } | ApplyImportRow::Update { footnotes, .. } => {
            !footnotes.is_empty()
        }
        ApplyImportRow::Empty => false,
    })
}

/// Turns the scanner's placeholders into labels this project has free.
///
/// A source format numbers its notes however it likes, and the scanner's `srcfn-…`
/// placeholder is unique only within one file (see
/// `document_ingest::block::SourceFootnote::label`). Two things therefore have to
/// happen at the same moment, or the prose and the notes disagree: the row's Djot is
/// rewritten to cite a free label, and the `Footnote` row is created under it.
/// Doing both from one place is what makes that impossible to get half-right.
///
/// # A note that came home is not a new note
///
/// The returning file is the case this feature exists for, and it has a trap. A
/// `.docx` this app exported carries its footnotes as real OOXML notes — the *body*
/// travels, the label does not, because OOXML has nowhere to put one. So a chapter
/// sent to an editor and read back would mint a second `Footnote` for every note it
/// already had, leaving the originals orphaned and doubling the count.
///
/// [`Self::resolve`] closes that: on a row that already exists, a note whose body
/// reads the same as one already on that row's `Content` **reuses that note's label**
/// and creates nothing. The body is what travels, so the body is what identifies, read
/// as the editor shows it: the same words with the same formatting (see [`same_note`]).
/// Two genuinely distinct notes with identical text collapse into one, which is the right
/// answer anyway: they are the same note, cited twice.
struct FootnoteWriter {
    /// The highest `fn<N>` the project already uses. Labels are minted above it.
    ///
    /// Read once and advanced in memory rather than re-derived per note: the rows
    /// this import creates are not in the store yet, so a second read would hand out
    /// the same label twice.
    highest: u64,
}

/// What one placeholder resolved to.
struct ResolvedFootnote {
    /// The placeholder the row's prose cites, e.g. `srcfn-1`.
    placeholder: String,
    /// The label the prose will cite instead, e.g. `fn7`.
    label: String,
    /// The note's own text, or `None` when an existing note already holds it and
    /// nothing needs creating.
    body: Option<String>,
}

impl FootnoteWriter {
    fn new(existing: &[Footnote]) -> Self {
        FootnoteWriter {
            highest: existing
                .iter()
                .filter_map(|f| label_number(&f.label))
                .max()
                .unwrap_or(0),
        }
    }

    /// Resolve this row's placeholders, reusing a note already on `content` where one
    /// matches and minting a free label otherwise.
    ///
    /// `content` is `None` for a row being created, which by definition has no notes
    /// to match against.
    fn resolve(
        &mut self,
        incoming: &[ImportFootnote],
        content: Option<EntityId>,
        existing: &[Footnote],
    ) -> Vec<ResolvedFootnote> {
        let mut out = Vec::with_capacity(incoming.len());
        for note in incoming {
            let ImportFootnote::Found { label, body } = note else {
                continue;
            };
            // A placeholder resolved twice in one row would rewrite the first
            // occurrence's label and leave the second citing a note that no longer
            // exists under that name. The planner already deduplicates, and this is
            // the belt to its braces.
            if out
                .iter()
                .any(|r: &ResolvedFootnote| r.placeholder == *label)
            {
                continue;
            }
            let already = content.and_then(|content_id| {
                existing
                    .iter()
                    .find(|f| f.content == Some(content_id) && same_note(&f.body, body))
            });
            match already {
                Some(found) => out.push(ResolvedFootnote {
                    placeholder: label.clone(),
                    label: found.label.clone(),
                    body: None,
                }),
                None => {
                    self.highest += 1;
                    out.push(ResolvedFootnote {
                        placeholder: label.clone(),
                        label: format!("fn{}", self.highest),
                        body: Some(body.clone()),
                    });
                }
            }
        }
        out
    }
}

/// Whether two footnote bodies are the same note: the same words with the same formatting
/// and links, however the markup spells them.
///
/// Compared as the editor writes each one back
/// ([`skrib_format::djot_as_the_editor_writes_it`]), neither byte for byte nor by words
/// alone. The same note written by the footnote editor and brought back through a document
/// import differs in markup only (the importer writes styles with braced delimiters and
/// escapes what the parser would otherwise rewrite), and byte equality minted a second note
/// for every formatted note that came home. Words alone went too far the other way: a note
/// whose only change was its formatting, a title an editor put in italics, was taken for the
/// stored one and the change was dropped. A note that differs in either is a new note, as a
/// note with new words always was. A body that cannot be read is never taken for another.
fn same_note(stored: &str, incoming: &str) -> bool {
    if stored == incoming {
        return true;
    }
    match (
        skrib_format::djot_as_the_editor_writes_it(stored),
        skrib_format::djot_as_the_editor_writes_it(incoming),
    ) {
        (Ok(stored), Ok(incoming)) => stored == incoming,
        _ => false,
    }
}

/// `"fn12"` → `Some(12)`; anything else → `None`.
///
/// The same reading `models::footnotes_list_model::mint_label` does in the editor,
/// and it has to stay the same: a label this import mints must not collide with the
/// next one the writer creates by hand.
fn label_number(label: &str) -> Option<u64> {
    label.strip_prefix("fn")?.parse().ok()
}

/// Point every `[^placeholder]` in `djot` at the label it resolved to.
///
/// A plain substring replacement, deliberately, and safe for the same reason
/// `skribisto_model::footnote_numbering` searches that way: `[^` and `]` bracket the
/// label on both sides, so `[^srcfn-1]` cannot match inside `[^srcfn-10]`.
fn rewrite_footnote_labels(djot: &str, resolved: &[ResolvedFootnote]) -> String {
    let mut out = djot.to_string();
    for note in resolved {
        out = out.replace(
            &format!("[^{}]", note.placeholder),
            &format!("[^{}]", note.label),
        );
    }
    out
}

fn parse_created_at(value: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&chrono::Utc));
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(value, format) {
            return Some(naive.and_utc());
        }
    }
    None
}

fn anchor_kind(kind: &ImportCommentKind) -> CommentAnchorKind {
    match kind {
        ImportCommentKind::Range => CommentAnchorKind::Range,
        ImportCommentKind::Paragraph => CommentAnchorKind::Paragraph,
        ImportCommentKind::Document => CommentAnchorKind::Document,
    }
}

fn orphan_reason_of(reason: &ImportOrphanReason) -> CommentOrphanReason {
    match reason {
        ImportOrphanReason::NotOrphaned => CommentOrphanReason::NotOrphaned,
        ImportOrphanReason::TextNotFound => CommentOrphanReason::TextNotFound,
        ImportOrphanReason::Ambiguous => CommentOrphanReason::Ambiguous,
        ImportOrphanReason::TargetDeleted => CommentOrphanReason::TargetDeleted,
    }
}

/// The `ContentRole` a row of this type stores its prose under, or `None` when
/// the type holds no prose at all.
///
/// Asks `skribisto_model` rather than deciding: the constraint matrix is the one
/// authority on what a combination may carry, and a second copy of that judgement
/// here would drift.
fn prose_role_for(
    role: &common::entities::BinderItemRole,
    sub_role: &common::entities::BinderItemSubRole,
) -> Option<ContentRole> {
    for candidate in [
        ContentRole::SceneText,
        ContentRole::NoteText,
        ContentRole::ParatextText,
    ] {
        if content_allowed(role, sub_role, &candidate) {
            return Some(candidate);
        }
    }
    // Nothing prose-shaped is allowed here. `allowed_content` is consulted so the
    // reason is visible in a debugger rather than inferred.
    let _ = allowed_content(role, sub_role);
    None
}

/// Every row of this binder, indexed by the tag a round-trip mark spells.
///
/// Built once per import rather than per row: a manuscript has hundreds of rows and a
/// returning file updates many of them, and hashing every uid once is the difference between
/// one pass over the binder and one pass per update.
///
/// A nil uid is skipped. It means a row created before identity was minted, which no mark can
/// name — and hashing it would give every such row the same tag, so the first would answer for
/// all of them.
///
/// A **trashed** row is skipped too. Trashing flips `activated` and leaves the row exactly
/// where it was (see the trash model), so it is still in this list and its tag still resolves.
/// The wizard filters it out when it builds the merge, but the writer may trash a chapter from
/// another window between reviewing the merge and pressing Import — and an update that landed
/// then would write the editor's prose and remarks into a row nothing on screen shows. The
/// writer would find it only by restoring from the trash, or lose it by emptying it.
/// Returns the store id **and** the durable uid, because an update needs the
/// first to write and the completion event needs the second to say which row it
/// was. Both come off the same fetched item, so asking for the pair costs one
/// tuple and saves a second read of the whole binder.
fn items_by_uid_tag(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    order: &[EntityId],
) -> Result<HashMap<String, (EntityId, uuid::Uuid)>> {
    Ok(uow
        .get_binder_item_multi(order)?
        .into_iter()
        .flatten()
        .filter(|item| !item.uid.is_nil() && item.activated)
        .map(|item| {
            (
                skribisto_model::round_trip::uid_tag(&item.uid),
                (item.id, item.uid),
            )
        })
        .collect())
}

/// Split an imported row's text into the prose and the epigraph this combination can
/// actually store.
///
/// The plan only ever attaches an epigraph to a row whose type can hold one, so in the
/// ordinary case this returns both untouched. It exists for the case the plan cannot see:
/// **the review step lets the writer retype a row**, and a Chapter that carried an
/// epigraph out of a file can reach this use case as a Scene.
///
/// Then the quotation is moved to the head of the row's prose rather than refused. Both
/// halves of that are deliberate:
///
/// * **Not refused**, because refusing aborts the whole import — every other row with it —
///   over one retype the writer made on purpose, and the thing at stake is a quotation
///   that can simply be moved back afterwards. The prose refusal above earns its severity
///   by having nowhere at all to put the text; this has somewhere.
/// * **At the head**, because that is where an epigraph is: it is the row's opening
///   matter, and appending it would put the quotation after the scene it introduces.
///
/// A row that can hold neither is still refused, by the prose check downstream — the
/// folded text arrives there as prose and is counted as prose.
fn split_epigraph(
    role: &common::entities::BinderItemRole,
    sub_role: &common::entities::BinderItemSubRole,
    djot: String,
    epigraph: &str,
) -> (String, String) {
    if epigraph.trim().is_empty() {
        return (djot, String::new());
    }
    if content_allowed(role, sub_role, &ContentRole::EpigraphText) {
        return (djot, epigraph.to_string());
    }
    let mut folded = epigraph.trim_end().to_string();
    if !djot.trim().is_empty() {
        folded.push_str("\n\n");
        folded.push_str(djot.trim_start());
    }
    (folded, String::new())
}

/// Write `epigraph` onto an existing row, creating its `Content` if it has none yet.
///
/// A no-op for an empty `epigraph`, and that is a decision rather than a shortcut: a
/// returning file carries no epigraph whenever the export it came from had
/// `Preset::include_epigraphs` off, and reading that absence as "delete the quotation
/// this chapter has" would destroy content on the strength of a choice made about the
/// *export*. An epigraph the editor genuinely deleted stays until the writer deletes it
/// here, which is the recoverable direction of the two.
///
/// `split_epigraph` has already established this row may hold one, so an item whose
/// combination refuses `EpigraphText` never reaches here with anything to write.
fn write_epigraph(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    item_id: EntityId,
    epigraph: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    if epigraph.trim().is_empty() {
        return Ok(());
    }
    let ids = uow.get_binder_item_relationship(&item_id, &BinderItemRelationshipField::Contents)?;
    let existing = uow
        .get_content_multi(&ids)?
        .into_iter()
        .flatten()
        .find(|c| c.role == ContentRole::EpigraphText);

    match existing {
        Some(mut content) => {
            content.data = epigraph.to_string();
            // A row whose epigraph was trashed rather than deleted comes back through the
            // same door the writer would use to retype one, so it is reactivated rather
            // than left as a second, hidden copy beside a new row.
            content.activated = true;
            content.updated_at = now;
            uow.update_content(&content)?;
        }
        None => {
            let created = uow.create_orphan_content(&Content {
                created_at: now,
                updated_at: now,
                activated: true,
                role: ContentRole::EpigraphText,
                data: epigraph.to_string(),
                ..Default::default()
            })?;
            // Appended to what the row already has — this relationship is *replaced* by a
            // set, so writing only the new id would detach the row's prose.
            let mut all = ids;
            all.push(created.id);
            uow.set_binder_item_relationship(
                &item_id,
                &BinderItemRelationshipField::Contents,
                &all,
            )?;
        }
    }
    Ok(())
}

/// The `Content` row holding this item's prose, if it has one.
///
/// "Prose" is the same three roles [`prose_role_for`] can create — scene text, note text,
/// paratext — never a title or a synopsis. A returning file's chapter is the chapter's *prose*,
/// and writing it into the row that holds the title would put a manuscript where a heading goes.
///
/// `None` when the item has no prose row at all, which is an ordinary shape (an empty chapter
/// folder) and not an error.
fn prose_content_of(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    item_id: EntityId,
) -> Result<Option<EntityId>> {
    let ids = uow.get_binder_item_relationship(&item_id, &BinderItemRelationshipField::Contents)?;
    Ok(uow
        .get_content_multi(&ids)?
        .into_iter()
        .flatten()
        .find(|c| {
            matches!(
                c.role,
                ContentRole::SceneText | ContentRole::NoteText | ContentRole::ParatextText
            )
        })
        .map(|c| c.id))
}

/// How far to move the whole accepted block so its shallowest row sits at
/// `base_indent`.
///
/// One offset for every row, never a per-row rewrite: the tree the writer reviewed
/// has to arrive with the shape they reviewed, and only its depth may move. The plan's
/// own indents were a preview computed against the destination as it looked during
/// analysis; this re-bases them onto the destination as it is at the moment of writing.
fn indent_shift(rows: &[&ApplyImportRow], base_indent: i64) -> i64 {
    let shallowest = rows
        .iter()
        .filter_map(|row| match row {
            ApplyImportRow::Create { indent, .. } => Some(*indent),
            // An update touches a row already in the binder at its own depth; it takes part
            // in no splice and must not drag the created block up or down.
            ApplyImportRow::Update { .. } | ApplyImportRow::Empty => None,
        })
        .min()
        .unwrap_or(0);
    base_indent - shallowest
}

/// Where the accepted block lands: `(base indent, the row to insert before)`.
///
/// **The reason this is not a one-line splice.** It used to be: find the anchor in
/// the order, insert immediately after it. But a container's children *follow* it in
/// the same flat list, so inserting after the anchor row put the import between a
/// chapter and its own scenes — and since parentage is derived purely from indent
/// ("the nearest preceding row with a smaller indent"), those scenes silently
/// re-parented onto the imported book. `binder_ordering::resolve_item_target` steps
/// over the anchor's whole subtree, which is the same answer `restore_items_to`
/// already resolves for the identical question.
///
/// An anchor that is not in this binder is an error rather than a silent append: the
/// writer chose a destination, and quietly putting a hundred rows somewhere else is
/// the "it worked, just not where you said" outcome this whole feature exists to
/// avoid.
fn resolve_destination(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    dto: &ApplyDocumentImportDto,
    order: &[EntityId],
) -> Result<(i64, Option<EntityId>)> {
    let place = match dto.drop_position {
        DropPosition::Before => DropPlace::Before,
        DropPosition::After => DropPlace::After,
        DropPosition::Into => DropPlace::Into,
    };
    let nothing_moving = std::collections::HashSet::new();

    if dto.anchor_item_id == 0 {
        return Ok((0, anchor_for_binder_target(order, place, &nothing_moving)));
    }
    if !order.contains(&dto.anchor_item_id) {
        return Err(anyhow!(
            "apply_document_import: anchor {} is not in this binder",
            dto.anchor_item_id
        ));
    }

    // Indents for the whole destination order — `resolve_item_target` needs them to
    // find where the anchor's subtree ends.
    let items = uow.get_binder_item_multi(order)?;
    let indent: std::collections::HashMap<EntityId, i64> = items
        .iter()
        .flatten()
        .map(|item| (item.id, item.indent))
        .collect();
    let anchor = items
        .iter()
        .flatten()
        .find(|item| item.id == dto.anchor_item_id)
        .ok_or_else(|| {
            anyhow!(
                "apply_document_import: anchor {} could not be read",
                dto.anchor_item_id
            )
        })?;

    resolve_item_target(
        order,
        &indent,
        anchor.id,
        anchor.indent,
        anchor.role == common::entities::BinderItemRole::Folder,
        place,
        &nothing_moving,
    )
}

/// The pictures this import added to the project.
#[derive(Default)]
struct BroughtPictures {
    /// The `Asset` rows it created.
    created_ids: Vec<EntityId>,
    /// The name of the file behind each, `<hash>.<ext>`.
    created_names: Vec<String>,
    /// The media directory they were written into.
    media_dir: std::path::PathBuf,
}

/// The media directory of the Work `work_id` where it is now: resolved from `media_root`,
/// its `unique_id` and the path its `WorkInfo` holds, the three a save resolves it from
/// (`skrib_format::media::media_dir`), so the two cannot disagree. A Work with no path yet is
/// one never saved, whose pictures wait in the uid-keyed directory under `media_root`.
///
/// `None` for an empty `media_root`: a caller with no media directory at all.
fn project_media_dir(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    work_id: EntityId,
    media_root: &str,
) -> Result<Option<std::path::PathBuf>> {
    if media_root.trim().is_empty() {
        return Ok(None);
    }
    let work = uow
        .get_work(&work_id)?
        .ok_or_else(|| anyhow!("apply_document_import: work {work_id} is not open"))?;
    let project = uow
        .get_all_work_info()?
        .into_iter()
        .find(|info| info.work == Some(work_id))
        .and_then(|info| info.file_name)
        .unwrap_or_default();
    Ok(Some(skrib_format::media::media_dir(
        std::path::Path::new(&project),
        &work.unique_id,
        std::path::Path::new(media_root),
        &work.unique_id,
    )))
}

/// Every `assets/…` picture the rows will write, each once, in the order they show them.
///
/// What is written, not what is carried: an update that keeps the project's prose
/// (`replace_prose` false) writes none of its text, so none of its pictures are needed.
fn shown_pictures(rows: &[&ApplyImportRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |djot: &str| {
        for path in skrib_format::media::referenced_paths(djot) {
            if !out.contains(&path) {
                out.push(path);
            }
        }
    };
    for row in rows {
        let (djot, epigraph, footnotes) = match row {
            ApplyImportRow::Create {
                djot,
                epigraph,
                footnotes,
                ..
            } => (djot, epigraph, footnotes),
            ApplyImportRow::Update {
                replace_prose: true,
                djot,
                epigraph,
                footnotes,
                ..
            } => (djot, epigraph, footnotes),
            ApplyImportRow::Update { .. } | ApplyImportRow::Empty => continue,
        };
        add(djot);
        add(epigraph);
        for note in footnotes {
            if let ImportFootnote::Found { body, .. } = note {
                add(body);
            }
        }
    }
    out
}

/// Copy the pictures the rows show into the project's media directory, and make an `Asset`
/// row for each the project does not already hold. See the module doc.
fn bring_pictures_home(
    uow: &mut dyn ApplyDocumentImportUnitOfWorkTrait,
    dto: &ApplyDocumentImportDto,
    rows: &[&ApplyImportRow],
    now: chrono::DateTime<chrono::Utc>,
) -> Result<BroughtPictures> {
    let shown = shown_pictures(rows);
    let ImportPictures::Found(listed) = &dto.pictures else {
        return Ok(BroughtPictures::default());
    };
    if shown.is_empty() || listed.is_empty() {
        return Ok(BroughtPictures::default());
    }
    // The pictures the plan listed, by the name the prose gives them.
    let by_path: HashMap<String, &ImportPicture> = listed
        .iter()
        .filter_map(|picture| match picture {
            ImportPicture::Found {
                content_hash,
                mime_type,
                ..
            } => Some((
                skrib_format::media::asset_relpath(
                    content_hash,
                    &skrib_format::media::extension_for(mime_type),
                ),
                picture,
            )),
            ImportPicture::Empty => None,
        })
        .collect();
    let needed: Vec<&ImportPicture> = shown
        .iter()
        .filter_map(|path| by_path.get(path).copied())
        .collect();
    if needed.is_empty() {
        return Ok(BroughtPictures::default());
    }
    let Some(media_dir) = project_media_dir(uow, dto.work_id, &dto.media_root)? else {
        return Err(anyhow!(
            "apply_document_import: {} picture(s) come with these documents, and the project \
             has no folder to keep pictures in",
            needed.len()
        ));
    };
    let media_dir = media_dir.as_path();
    // Empty is a caller that kept no copies: only pictures already in the project can come.
    let staged_dir =
        (!dto.picture_dir.trim().is_empty()).then(|| std::path::Path::new(&dto.picture_dir));

    // The project's own pictures, by content: one it already holds is reused, whoever put it
    // there. This Work's assets only, never every one in the store — several projects are
    // open in one store, and another book's picture is not this one's.
    let asset_ids = uow.get_work_relationship(&dto.work_id, &WorkRelationshipField::Assets)?;
    let mut held: HashSet<String> = uow
        .get_asset_multi(&asset_ids)?
        .into_iter()
        .flatten()
        .map(|asset| asset.content_hash)
        .collect();

    let mut brought = BroughtPictures {
        media_dir: media_dir.to_path_buf(),
        ..BroughtPictures::default()
    };
    for picture in needed {
        let ImportPicture::Found {
            content_hash,
            file_name,
            mime_type,
            width,
            height,
            byte_size,
        } = picture
        else {
            continue;
        };
        let stored_name = format!(
            "{content_hash}.{}",
            skrib_format::media::extension_for(mime_type)
        );
        let destination = media_dir.join(&stored_name);
        copy_picture(
            staged_dir.map(|dir| dir.join(&stored_name)).as_deref(),
            &destination,
            content_hash,
        )?;
        if !held.insert(content_hash.clone()) {
            continue;
        }
        let asset = uow.create_orphan_asset(&Asset {
            created_at: now,
            updated_at: now,
            content_hash: content_hash.clone(),
            file_name: file_name.clone(),
            mime_type: mime_type.clone(),
            width: u64::try_from(*width).unwrap_or_default(),
            height: u64::try_from(*height).unwrap_or_default(),
            byte_size: u64::try_from(*byte_size).unwrap_or_default(),
            // The description lives in the prose, where the document put it, as it does for a
            // picture the editor inserts.
            alt: String::new(),
            ..Default::default()
        })?;
        brought.created_ids.push(asset.id);
        brought.created_names.push(stored_name);
    }

    if !brought.created_ids.is_empty() {
        let mut all = uow.get_work_relationship(&dto.work_id, &WorkRelationshipField::Assets)?;
        all.extend_from_slice(&brought.created_ids);
        uow.set_work_relationship(&dto.work_id, &WorkRelationshipField::Assets, &all)?;
    }
    Ok(brought)
}

/// Put the picture staged at `from` at `to` in the project, unless it is already there.
///
/// Checked against `content_hash` on the way: the name is the content, and the project is
/// about to trust it. A staged file that is gone or changed refuses the import rather than
/// storing prose that names a picture the project does not have.
fn copy_picture(
    from: Option<&std::path::Path>,
    to: &std::path::Path,
    content_hash: &str,
) -> Result<()> {
    if to.exists() {
        return Ok(());
    }
    let from = from.ok_or_else(|| {
        anyhow!(
            "apply_document_import: the picture {} is not in the project, and no copy of it was \
             kept since the documents were analysed; analyse them again",
            to.display()
        )
    })?;
    let bytes = std::fs::read(from).map_err(|e| {
        anyhow!(
            "apply_document_import: the picture {} could not be read ({e}); analyse the \
             documents again",
            from.display()
        )
    })?;
    if document_ingest::pictures::content_hash(&bytes) != content_hash {
        return Err(anyhow!(
            "apply_document_import: the picture {} changed after the documents were analysed; \
             analyse them again",
            from.display()
        ));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| {
            anyhow!(
                "apply_document_import: the picture folder {} could not be made ({e})",
                dir.display()
            )
        })?;
    }
    write_whole(to, &bytes)
}

/// Write `bytes` at `path` through a temporary name, so the file under the final name is
/// always whole.
fn write_whole(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension("part");
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, path))
        // Into a folder project's own `assets/`, this is a file its next save
        // finds there without having written it: said to be this process's.
        .map(|()| skrib_format::folder_state::note_own_write(path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            anyhow!(
                "apply_document_import: the picture {} could not be written ({e})",
                path.display()
            )
        })
}

use common::undo_redo::UndoRedoCommand;
use std::any::Any;
impl UndoRedoCommand for ApplyDocumentImportUseCase {
    fn undo(&mut self) -> Result<()> {
        let snap = self
            .snap_before
            .as_ref()
            .ok_or_else(|| anyhow!("apply_document_import: nothing to undo"))?;
        let mut uow = self.uow_factory.create();
        uow.begin_transaction()?;
        // The binder first — this removes the `BinderItem`/`Content` rows this
        // import created, which is what makes it safe for the next step to point
        // a recognised comment's `content` back at whatever *older* row it was
        // attached to before this import ran: that row lives outside the Binder
        // snapshot (an earlier, already-committed transaction), so it is
        // untouched by this restore and still there to point at.
        let other = self.snap_after.as_ref().ok_or_else(|| {
            anyhow!("apply_document_import: the other end of this command is missing")
        })?;
        let kept = uow.keep_prose(snap, other)?;
        uow.restore_binder(snap)?;
        uow.put_back_prose(kept)?;
        self.set_comments_attached(uow.as_mut(), false)?;
        self.set_footnotes_attached(uow.as_mut(), false)?;
        self.set_assets_attached(uow.as_mut(), false)?;
        self.reapply_comment_edits(uow.as_mut(), false)?;
        // Where the project keeps its pictures now, which a Save As since the import may have
        // moved. Only a read, and no reason for the undo to fail: without it the files are
        // looked for where the import wrote them.
        let current = if self.created_asset_names.is_empty() {
            None
        } else {
            project_media_dir(uow.as_mut(), self.work_id, &self.media_root)
                .ok()
                .flatten()
        };
        uow.commit()?;
        // Held for a redo, since a save while the import is undone may prune them. A file
        // that cannot be read is simply not held: nothing a redo does depends on it being
        // there, and the undo itself has already happened.
        let places: Vec<std::path::PathBuf> = current
            .into_iter()
            .chain(std::iter::once(self.applied_media_dir.clone()))
            .collect();
        self.held_pictures = self
            .created_asset_names
            .iter()
            .filter_map(|name| {
                places
                    .iter()
                    .find_map(|dir| std::fs::read(dir.join(name)).ok())
                    .map(|bytes| (name.clone(), bytes))
            })
            .collect();
        Ok(())
    }

    fn redo(&mut self) -> Result<()> {
        let snap = self
            .snap_after
            .as_ref()
            .ok_or_else(|| anyhow!("apply_document_import: nothing to redo"))?;
        let mut uow = self.uow_factory.create();
        uow.begin_transaction()?;
        // The files back before the rows naming them, as on the way in, and into the media
        // directory the project has now, which is where its next save looks: not the one the
        // import wrote into, should a Save As have moved the project since. A redo that
        // cannot write one fails before it has touched the store, and can be tried again.
        if !self.held_pictures.is_empty() {
            let restored = project_media_dir(uow.as_mut(), self.work_id, &self.media_root)
                .and_then(|current| {
                    let dir = current.unwrap_or_else(|| self.applied_media_dir.clone());
                    for (name, bytes) in &self.held_pictures {
                        let path = dir.join(name);
                        if !path.exists() {
                            if let Some(parent) = path.parent() {
                                std::fs::create_dir_all(parent).map_err(|e| {
                                    anyhow!(
                                        "apply_document_import: the picture folder {} could \
                                         not be made ({e})",
                                        parent.display()
                                    )
                                })?;
                            }
                            write_whole(&path, bytes)?;
                        }
                    }
                    Ok(())
                });
            if let Err(error) = restored {
                uow.rollback()?;
                return Err(error);
            }
        }
        let other = self.snap_before.as_ref().ok_or_else(|| {
            anyhow!("apply_document_import: the other end of this command is missing")
        })?;
        let kept = uow.keep_prose(snap, other)?;
        uow.restore_binder(snap)?;
        uow.put_back_prose(kept)?;
        self.set_comments_attached(uow.as_mut(), true)?;
        self.set_footnotes_attached(uow.as_mut(), true)?;
        self.set_assets_attached(uow.as_mut(), true)?;
        self.reapply_comment_edits(uow.as_mut(), true)?;
        uow.commit()?;
        self.held_pictures = Vec::new();
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(indent: i64) -> ApplyImportRow {
        ApplyImportRow::Create {
            indent,
            kind: crate::dtos::ImportRowKind::Scene,
            title: "row".into(),
            djot: String::new(),
            epigraph: String::new(),
            comments: Vec::new(),
            footnotes: Vec::new(),
            source_uid_tag: String::new(),
            source_file_name: String::new(),
            source_file_digest: String::new(),
        }
    }

    /// The block moves as one piece: its shallowest row lands at the resolved depth
    /// and every other row keeps its distance from it.
    ///
    /// (There is no `splice_after` to test any more. It inserted immediately after the
    /// anchor *row*, which put an import between a container and its own children —
    /// `binder_ordering::resolve_item_target` steps over the anchor's subtree instead,
    /// and is tested in that crate. The end-to-end consequence is pinned by
    /// `importing_into_a_chapter_never_re_parents_what_was_already_there`.)
    #[test]
    fn the_block_is_rebased_onto_the_destination_as_one_piece() {
        let rows = [create(0), create(1), create(2), create(1)];
        let refs: Vec<&ApplyImportRow> = rows.iter().collect();

        assert_eq!(indent_shift(&refs, 0), 0, "already at the top level");
        assert_eq!(
            indent_shift(&refs, 3),
            3,
            "a nested destination pushes it down"
        );
    }

    /// A plan that was previewed against a deep destination and applied to a shallow
    /// one moves *up*, rather than keeping a depth nothing under it justifies.
    #[test]
    fn a_block_previewed_deeper_than_it_lands_moves_up() {
        let rows = [create(2), create(3)];
        let refs: Vec<&ApplyImportRow> = rows.iter().collect();
        assert_eq!(indent_shift(&refs, 0), -2);
    }

    #[test]
    fn an_empty_block_needs_no_shift() {
        assert_eq!(indent_shift(&[], 4), 4);
    }

    #[test]
    fn a_scene_stores_its_prose_as_scene_text() {
        use common::entities::{BinderItemRole, BinderItemSubRole};
        assert_eq!(
            prose_role_for(&BinderItemRole::Item, &BinderItemSubRole::Scene),
            Some(ContentRole::SceneText)
        );
    }

    #[test]
    fn a_book_holds_no_prose_and_says_so() {
        use common::entities::{BinderItemRole, BinderItemSubRole};
        assert_eq!(
            prose_role_for(&BinderItemRole::Folder, &BinderItemSubRole::Book),
            None
        );
    }
}
