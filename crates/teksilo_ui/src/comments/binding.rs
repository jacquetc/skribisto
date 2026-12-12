// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Everything one editor needs in order to create and repaint comments on the
//! document it is showing, in a single handle.
//!
//! An editor widget knows its `TextDocument` and its selection, but nothing about
//! which `Content` row that document came from, nor how to reach the comment
//! store. A `CommentBinding` closes that gap: it is minted by the [`OpenDoc`](crate::models::OpenDoc) that
//! already owns both facts, and handed down to `writing_column` exactly the way
//! the spell session is. That keeps the editor free of any dependency on a
//! view-model, and keeps "which Content is this" answered by the one place that
//! genuinely knows — a `BinderItem` owns up to three Content rows, so an editor
//! guessing would be a coin flip between body and synopsis.

use std::rc::Rc;

use common::undo_redo::UNTRACKED_STACK_ID;
use teksilo::prelude::{Signal, tr};
use teksilo::text_document::TextDocument;

use crate::comments::CommentsViewModel;
use crate::comments::anchor;
use crate::comments::session::{CommentHighlightSession, LiveAnchor};

/// A deeper shade of the wash, for a span two threads both cover.
///
/// Derived rather than a fourth palette entry: "stacked" must always read as
/// *more of the same colour*, and an independent value would eventually be set to
/// an unrelated one.
fn deepen(c: teksilo::prelude::Color) -> teksilo::prelude::Color {
    c.darken(0.18)
}

/// Bridge the theme's colour type to text-document's.
///
/// Two distinct `Color` types meet here: the widget/canvas one the theme speaks,
/// and text-document's own, which `HighlightFormat` takes. Converting in one place
/// is what keeps the wash and the margin marks the same colour.
fn to_doc_color(c: teksilo::prelude::Color) -> teksilo::text_document::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    teksilo::text_document::Color::rgb(q(c.r()), q(c.g()), q(c.b()))
}

/// One editor's door to the comment feature.
#[derive(Clone)]
pub struct CommentBinding {
    vm: CommentsViewModel,
    doc: TextDocument,
    session: Rc<CommentHighlightSession>,
    /// The `Content` row this editor's document reads and writes.
    content_id: u64,
    /// The gutter this editor's **page** reserves, whatever this document holds.
    ///
    /// Zero for a tab, whose single margin decides for itself. A stream sets it
    /// for every row at once — see
    /// [`ColumnWithMargin::reserve`](crate::comments::pane::ColumnWithMargin::reserve)
    /// for why the reservation cannot be per-row. It rides on the binding rather
    /// than on a `writing_column` parameter because the binding is already *this
    /// editor's door to the comment feature*, and an editor with no comments needs
    /// no door at all.
    gutter: Signal<f32>,
}

impl CommentBinding {
    pub fn new(
        vm: CommentsViewModel,
        doc: TextDocument,
        session: Rc<CommentHighlightSession>,
        content_id: u64,
    ) -> Self {
        Self {
            vm,
            doc,
            session,
            content_id,
            gutter: Signal::new(0.0),
        }
    }

    /// Reserve a page-level gutter for this editor — see [`Self::gutter`].
    pub fn with_gutter(mut self, gutter: Signal<f32>) -> Self {
        self.gutter = gutter;
        self
    }

    pub fn gutter(&self) -> Signal<f32> {
        self.gutter.clone()
    }

    /// Whether this editor would show any card at all.
    ///
    /// The one predicate the margin's `build`, its marks and the page-level gutter
    /// all have to agree on — a thread that is resolved, collapsed to nothing, or
    /// hidden by Tools ▸ Comments produces no card, and a gutter reserved for it
    /// would be an empty column the writer cannot get rid of.
    pub fn has_live_cards(&self) -> bool {
        if !self.vm.is_visible() {
            return false;
        }
        // The row lookup is not redundant with the anchor filter: `CommentMargin::build`
        // skips any anchor whose id does not resolve against `rows_for_content`, so an
        // anchor the session still lists but the model no longer backs mounts no card.
        // Answering `true` for one of those would reserve the full column and then put
        // nothing in it — the empty gutter this predicate exists to prevent. Both sides
        // must ask the same question, so ask it the same way.
        let rows = self.vm.model().rows_for_content(self.content_id);
        self.live()
            .iter()
            .any(|a| !a.resolved && a.end > a.start && rows.iter().any(|r| r.id == a.comment_id))
    }

    pub fn view_model(&self) -> CommentsViewModel {
        self.vm.clone()
    }

    pub fn content_id(&self) -> u64 {
        self.content_id
    }

    /// The document's addressable text and every block's start offset, both in the
    /// document-absolute **character** space the anchor engine speaks.
    ///
    /// `to_addressable_text()`, NOT `to_plain_text()`: the selection offsets the editor
    /// hands [`add_range`](Self::add_range) and the block starts read here live in the
    /// document's own char space, where an embedded table occupies its `U+FFFC` anchor
    /// plus a `\n` separator. The plain-text *export* omits that anchor, so slicing it
    /// with these offsets captured the quote two characters off per preceding table —
    /// a comment on `"salt-bleached"` stored `"lt-bleached d"`.
    ///
    /// Read fresh on each use rather than cached: the caller is about to anchor
    /// against it, and a snapshot taken a keystroke ago would anchor to text that
    /// is no longer there.
    fn snapshot(&self) -> (String, Vec<usize>) {
        let text = self.doc.to_addressable_text().unwrap_or_default();
        let starts: Vec<usize> = self
            .doc
            .blocks()
            .into_iter()
            .map(|b| b.position())
            .collect();
        (text, starts)
    }

    /// Comment on `[start, end)`. No-op on an empty selection — there would be
    /// nothing to anchor to, and the thread would be born orphaned.
    pub fn add_range(&self, start: usize, end: usize) -> Option<u64> {
        if end <= start {
            return None;
        }
        let (text, _) = self.snapshot();
        let id =
            self.vm
                .add_range_comment(self.content_id, &text, start, end, "", self.vm.stack())?;
        self.push_live();
        Some(id)
    }

    /// Comment on the paragraph(s) the selection touches — one block for a bare
    /// caret, every covered block for a real selection.
    pub fn add_paragraph(&self, sel_start: usize, sel_end: usize) -> Option<u64> {
        let (text, starts) = self.snapshot();
        let id = self.vm.add_paragraph_comment(
            self.content_id,
            &text,
            &starts,
            sel_start,
            sel_end,
            "",
            self.vm.stack(),
        )?;
        self.push_live();
        Some(id)
    }

    /// Re-derive every live anchor for this document from the persisted quotes and
    /// hand them to the highlight session.
    ///
    /// Called when the document is opened and whenever the comment set changes.
    /// Tier 1 of the re-anchor (the stored offset still holds) is the overwhelming
    /// common case, so this is cheap in the normal path.
    pub fn push_live(&self) {
        self.refresh_wash();
        // Tell the view-model which document the margin is showing, so a card's
        // "delete all comments here" is scoped to this document rather than to
        // the whole project.
        //
        // Deliberately *not* part of [`Self::refresh_wash`]: a stream mounts one
        // margin per row, and a refresh that claimed this slot would leave it
        // holding whichever row happened to rebuild last.
        self.vm.set_margin_content(self.content_id);
    }

    /// Re-derive the anchors and repaint the wash, without claiming the margin.
    ///
    /// The half of [`Self::push_live`] that has to run whenever the comment set
    /// *changes shape*, not merely when one is created. The wash is painted from
    /// [`CommentHighlightSession`]'s own anchor list, and nothing else refreshes
    /// it — so a deleted thread's ochre stayed on the text, and a resolved one's
    /// too, since `repaint`'s `!resolved` filter reads a flag on that same stale
    /// list. The cards vanished on cue, which is what made it look like a paint
    /// bug rather than a stale-model one: `build` drops a card whose id no longer
    /// resolves against the *model*, while `repaint` needs no such lookup.
    ///
    /// Called from [`CommentMargin::build`](crate::comments::margin::CommentMargin),
    /// which already rebuilds on exactly the two signals that matter — the
    /// structure version and Tools ▸ Comments. Refreshing there rather than at each
    /// mutation site is what keeps the next one added from re-introducing this.
    pub fn refresh_wash(&self) {
        // Where the tracked comments are now is stored first, each with the quote of
        // what is there: the anchors are then derived from storage, and would be
        // looked for by the words a comment was made on where those have been
        // edited since.
        self.persist();
        self.derive();
    }

    /// Derive the anchors from storage against the document as it reads, and paint.
    fn derive(&self) {
        // One palette for the wash, the marks and the cards. Pushed here rather
        // than at construction because the theme can change under a live document,
        // and this runs on every set that matters.
        let p = self.vm.palette_signal().get();
        self.session
            .set_colors(to_doc_color(p.wash), to_doc_color(deepen(p.wash)));

        // Inherit Tools ▸ Comments. Applied here as well as by the toggle's own walk
        // over the open documents, because a document opened *while* comments are
        // hidden has no other way to learn it — and would come up painting.
        self.session.set_active(self.vm.is_visible());

        let (text, starts) = self.snapshot();
        // Untracked, as a prose flush is ([`UNTRACKED_STACK_ID`]): a comment following
        // its text when a document opens is not something the writer did, and `None`
        // is not "no stack" but stack 0, which exists from the start and which no
        // window undoes. Each write left a command there for the rest of the session.
        let live = self
            .vm
            .reanchor(self.content_id, &text, &starts, Some(UNTRACKED_STACK_ID));
        self.session.set_anchors(live);
    }

    /// Store where each tracked comment is in the document as it now reads, with the
    /// quote of what is there.
    ///
    /// At a flush of the prose, and before the anchors are derived again from
    /// storage. Untracked, as the prose flush is: a comment that followed the
    /// writer's typing is in the document's own history. Nothing is stored while the
    /// document has been replaced and the anchors not yet derived for the new one:
    /// they name places in a text that is gone.
    pub fn persist(&self) {
        if !self.session.caught_up() {
            return;
        }
        let live = self.session.anchors();
        if live.is_empty() {
            return;
        }
        let (text, starts) = self.snapshot();
        self.vm
            .persist_live_anchors(&live, &text, &starts, Some(UNTRACKED_STACK_ID));
    }

    /// Drain a frame's worth of edits, then flag anything whose text vanished.
    ///
    /// Returning the ids rather than swallowing them keeps the orphan contract
    /// honest: an anchor that collapsed while typing becomes a *visible* orphan on
    /// the spot, instead of quietly reappearing as one at the next load.
    pub fn tick(&self) {
        // A wholesale replacement first: `OpenDoc::reload` (a merge absorbing a
        // neighbour, a split cutting the source in two) and a restore both land
        // as a `DocumentReset`, which carries no delta to shift by. The margin
        // rebuilds on the structure version and on Tools ▸ Comments, and a
        // text-only reset moves neither — so before this, the highlights simply
        // stayed where the old text had put them, painting at stale offsets with
        // nothing to make it look wrong.
        if self.session.take_reset() {
            // Derived only: the anchors tracked until now are those of the text
            // that was replaced, and are not to be stored against this one.
            self.derive();
            return;
        }
        let orphaned = self.session.tick();
        if !orphaned.is_empty() {
            // Untracked for the same reason as the re-anchor in `refresh_wash`: the
            // edit that took the text away is in the document's own history, and that
            // is where it is undone.
            self.vm.mark_orphaned(&orphaned, Some(UNTRACKED_STACK_ID));
        }
    }

    /// The live anchors currently tracked, for hit-testing a click.
    pub fn live(&self) -> Vec<LiveAnchor> {
        self.session.anchors()
    }

    /// The annotation spans this document's editor should expose to AccessKit.
    ///
    /// Built from the *live* anchors, so an orphaned thread contributes nothing —
    /// it has no range to announce, and a screen reader pointed at a dead offset
    /// would be worse than silence. Resolved threads are likewise omitted: they
    /// are settled, and the docks remain their home.
    ///
    /// The summary is what a reader speaks. It leads with the author and body
    /// because that is the answer to "what does this say"; the reply count comes
    /// last, as context rather than as the headline.
    pub fn annotation_spans(&self) -> Vec<teksilo::widgets::rich_text::TextAnnotationSpan> {
        let rows = self.vm.model().rows_for_content(self.content_id);
        self.session
            .anchors()
            .into_iter()
            .filter(|a| !a.resolved && a.end > a.start)
            .filter_map(|a| {
                let row = rows.iter().find(|r| r.id == a.comment_id)?;
                if row.orphaned {
                    return None;
                }
                // The body is Djot (M-S4), and a screen reader speaking it verbatim
                // would announce an editor's own emphasis as literal asterisks and
                // underscores — `crate::comments::preview::plain_preview` is the one
                // shared conversion every such summary goes through.
                let preview = crate::comments::preview::plain_preview(&row.body);
                // One message per shape, so a language can order author, text and
                // reply count its own way.
                let replies = row.reply_count() as i64;
                let summary = match (row.author_name.is_empty(), replies > 0) {
                    (true, false) => preview,
                    (true, true) => tr!(comments_a11y_summary_replies(
                        text = preview,
                        count = replies
                    ))
                    .resolve_now(),
                    (false, false) => tr!(comments_a11y_summary_author(
                        author = row.author_name.clone(),
                        text = preview
                    ))
                    .resolve_now(),
                    (false, true) => tr!(comments_a11y_summary_author_replies(
                        author = row.author_name.clone(),
                        text = preview,
                        count = replies
                    ))
                    .resolve_now(),
                };
                Some(teksilo::widgets::rich_text::TextAnnotationSpan {
                    start: a.start,
                    end: a.end,
                    // The comment's own id, not its index: a stable synthetic
                    // NodeId is what keeps a screen reader's cursor inside the
                    // thread across an unrelated edit.
                    group_id: row.id,
                    summary,
                })
            })
            .collect()
    }

    /// The shared palette every mark and card for this document is painted with.
    pub fn palette(&self) -> teksilo::prelude::Signal<crate::comments::CommentPalette> {
        self.vm.palette_signal()
    }

    /// A one-shot seek parked for this document, if any — consumed on attach.
    pub fn take_seek(&self) -> Option<(usize, usize)> {
        self.vm.take_seek(self.content_id)
    }

    /// Which block a document offset falls in — the paragraph a caret is "in".
    pub fn block_of(&self, offset: usize) -> usize {
        let (_, starts) = self.snapshot();
        anchor::block_of(&starts, offset)
    }
}

/// The anchor writes a document makes on its own (a comment following its text when
/// the document opens, a comment whose text was deleted becoming an orphan) against the
/// real store: they must reach the comment and leave no command on any undo stack.
#[cfg(all(test, not(feature = "mocks")))]
mod untracked_tests {
    use super::*;
    use crate::comments::ThreadEntry;
    use crate::models::CommentsListModel;
    use frontend::AppContext;
    use frontend::commands::{comment_commands, content_commands, work_commands};
    use frontend::common::entities::{CommentAnchorKind, ContentRole};
    use frontend::direct_access::{CreateContentDto, CreateWorkDto};
    use teksilo::text_document::MoveMode;

    /// A binding over a document reading `shown`, with one range comment stored on
    /// "lamp" as it stood in "The lamp guttered.". Everything is created untracked, so
    /// the undo stacks are empty when the test starts.
    fn binding_showing(shown: &str) -> (Rc<AppContext>, CommentBinding, u64) {
        let untracked = Some(UNTRACKED_STACK_ID);
        let ctx = Rc::new(AppContext::new());
        let ids = crate::app_ids::AppIds::new();
        let now = chrono::Utc::now();
        let work = work_commands::create_orphan_work(
            &ctx,
            untracked,
            &CreateWorkDto {
                created_at: now,
                updated_at: now,
                title: "W".into(),
                ..Default::default()
            },
        )
        .expect("create work")
        .id;
        ids.work_id.set(Some(work));
        let content = content_commands::create_orphan_content(
            &ctx,
            untracked,
            &CreateContentDto {
                uid: Default::default(),
                created_at: now,
                updated_at: now,
                activated: true,
                role: ContentRole::SceneText,
                data: "The lamp guttered.".into(),
            },
        )
        .expect("create content")
        .id;
        // The window's own stack, as the app gives each window one.
        let stack = frontend::commands::undo_redo_commands::create_new_stack(&ctx);
        let vm = CommentsViewModel::new(
            CommentsListModel::new(ctx.clone(), ids),
            ctx.clone(),
            Signal::new(Some(stack)),
        );
        let stored = anchor::capture("The lamp guttered.", 4, 8, 0);
        let comment = vm
            .model()
            .create(
                content,
                CommentAnchorKind::Range,
                &crate::comments::signature::resolve("Jane", "", ""),
                "note",
                &stored,
                untracked,
            )
            .expect("create comment");
        assert!(!has_history(&ctx), "the fixture itself leaves no history");

        let doc = TextDocument::new();
        doc.set_djot_sync(shown).expect("the document reads");
        let session = CommentHighlightSession::new(&doc);
        (ctx, CommentBinding::new(vm, doc, session, content), comment)
    }

    /// Whether stack 0, the one `None` names, holds anything to undo.
    fn has_history(ctx: &AppContext) -> bool {
        common::long_operation::lock_or_recover(&ctx.undo_redo_manager).can_undo(None)
    }

    #[test]
    fn a_comment_re_anchored_at_open_leaves_nothing_to_undo() {
        // The prose gained a word before the comment since the anchor was stored.
        let (ctx, binding, comment) = binding_showing("Then the lamp guttered.");

        binding.refresh_wash();

        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert_eq!(
            (row.range_start, row.orphaned),
            (9, false),
            "the comment followed its text, and the store was told"
        );
        assert!(
            !has_history(&ctx),
            "a re-anchor is not the writer's action: no stack holds a command for it"
        );
    }

    #[test]
    fn a_comment_orphaned_by_typing_leaves_nothing_to_undo() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        binding.refresh_wash();

        // The writer deletes the commented word.
        let cursor = binding.doc.cursor();
        cursor.set_position(4, MoveMode::MoveAnchor);
        cursor.set_position(8, MoveMode::KeepAnchor);
        cursor.remove_selected_text().expect("delete the word");
        binding.tick();

        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert!(
            row.orphaned,
            "the comment lost its text, and the store was told"
        );
        assert!(
            !has_history(&ctx),
            "the deletion is in the document's own history, not on a project stack"
        );
    }

    /// The writer corrects a letter inside the commented word: `lamp`, `lump`.
    fn correct_lamp_to_lump(binding: &CommentBinding) {
        let cursor = binding.doc.cursor();
        cursor.set_position(5, MoveMode::MoveAnchor);
        cursor.set_position(6, MoveMode::KeepAnchor);
        cursor.insert_text("u").expect("retype the letter");
        binding.tick();
    }

    /// A comment whose words were corrected is still on them when its anchors are
    /// derived again from storage, which every rebuild of the margin does. It was
    /// looked for by the quote of the words as they were when it was made, and lost.
    #[test]
    fn a_comment_survives_a_correction_inside_it_when_the_margin_is_rebuilt() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        binding.refresh_wash();
        correct_lamp_to_lump(&binding);

        binding.refresh_wash();

        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert!(!row.orphaned, "{:?}", row.orphan_reason);
        assert_eq!((row.range_start, row.range_length), (4, 4));
        assert_eq!(row.quote_exact, "lump", "the quote says what is there now");
        assert_eq!(binding.live().len(), 1);
        assert!(!has_history(&ctx), "stored as the prose is: on no stack");
    }

    /// The same through a flush and the document opened again: the stored range and
    /// quote are those of the text as flushed, and the comment is found on it.
    #[test]
    fn a_comment_survives_a_correction_inside_it_through_a_flush_and_a_reopening() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        binding.refresh_wash();
        // A word before it as well, so the range moves too.
        let cursor = binding.doc.cursor();
        cursor.set_position(0, MoveMode::MoveAnchor);
        cursor.insert_text("Then ").expect("type");
        binding.tick();
        let cursor = binding.doc.cursor();
        cursor.set_position(10, MoveMode::MoveAnchor);
        cursor.set_position(11, MoveMode::KeepAnchor);
        cursor.insert_text("u").expect("retype the letter");

        // The flush, with no frame in between: the edits are still to be folded in.
        binding.persist();

        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert_eq!((row.range_start, row.range_length), (9, 4));
        assert_eq!(row.quote_exact, "lump");
        let stored_at = row.updated_at;

        // A second flush with nothing typed writes nothing.
        binding.persist();
        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert_eq!(row.updated_at, stored_at);

        // Opened again: another document reading the stored text, another session.
        let doc = TextDocument::new();
        doc.set_djot_sync("Then the lump guttered.")
            .expect("the document reads");
        let session = CommentHighlightSession::new(&doc);
        let reopened =
            CommentBinding::new(binding.view_model(), doc, session, binding.content_id());
        reopened.refresh_wash();
        let live = reopened.live();
        assert_eq!(live.len(), 1);
        assert_eq!((live[0].start, live[0].end), (9, 13));
        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert!(!row.orphaned);
        assert_eq!(row.updated_at, stored_at, "found where it was stored");
    }

    /// A document replaced whole (a merge, a restore) has anchors that name places
    /// in the text that is gone: they are derived again, never stored.
    #[test]
    fn anchors_of_a_replaced_document_are_not_stored() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        binding.refresh_wash();
        binding
            .doc
            .set_djot_sync("Before it all. The lamp guttered.")
            .expect("the document reads");

        binding.persist();
        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert_eq!(row.range_start, 4, "not stored against the new text");

        binding.tick();
        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment");
        assert_eq!(
            (row.range_start, row.orphaned),
            (19, false),
            "derived again"
        );
    }

    fn can_undo(ctx: &AppContext, stack: Option<u64>) -> bool {
        common::long_operation::lock_or_recover(&ctx.undo_redo_manager).can_undo(stack)
    }

    /// Commenting is the writer's act: it is recorded where the window's Undo finds
    /// it. It used to go to the stack no window undoes.
    #[test]
    fn a_new_comment_is_recorded_on_the_windows_stack() {
        let (ctx, binding, _) = binding_showing("The lamp guttered.");
        let stack = binding.vm.stack();
        assert!(stack.is_some() && !can_undo(&ctx, stack));

        binding.add_range(0, 3).expect("a comment on a selection");
        assert!(
            can_undo(&ctx, stack),
            "the window can take the comment back"
        );
        assert!(!has_history(&ctx), "and no other stack holds it");

        common::long_operation::lock_or_recover(&ctx.undo_redo_manager)
            .undo(stack)
            .expect("undo");
        binding
            .add_paragraph(0, 0)
            .expect("a comment on the paragraph");
        assert!(can_undo(&ctx, stack));
        assert!(!has_history(&ctx));
    }

    /// A body is stored on every change of its editor, and none of those writes is an
    /// undo command: each used to be one, on the stack no window undoes.
    #[test]
    fn typing_a_comments_body_leaves_no_undo_command() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        let stack = binding.vm.stack();
        let reply = binding
            .vm
            .reply(comment, "", Some(UNTRACKED_STACK_ID))
            .expect("a reply");
        for typed in ["W", "Wh", "Why *lamp*?"] {
            binding.vm.commit_body(ThreadEntry::Comment(comment), typed);
            binding.vm.commit_body(ThreadEntry::Reply(reply), typed);
        }
        let body = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment")
            .body;
        assert_eq!(body, "Why *lamp*?", "the store holds what was typed");
        let reply_body =
            frontend::commands::comment_reply_commands::get_comment_reply(&ctx, &reply)
                .expect("read")
                .expect("the reply")
                .body;
        assert_eq!(reply_body, "Why *lamp*?");
        assert!(
            !has_history(&ctx),
            "no command on the stack no window undoes"
        );
        assert!(!can_undo(&ctx, stack), "nor on the window's");
    }

    /// A body an editor holds past what a load accepts is stored as a body the next
    /// load accepts, with the part within it as written. Stored as written, a comment
    /// or a reply kept the whole project from opening.
    #[test]
    fn a_body_a_load_would_refuse_is_stored_as_one_it_accepts() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        let reply = binding
            .vm
            .reply(comment, "", Some(UNTRACKED_STACK_ID))
            .expect("a reply");
        let deep = format!(
            "A _kept_ remark.\n\n{}the deepest words",
            "> ".repeat(skrib_format::MAX_DJOT_DEPTH + 4)
        );
        assert!(skrib_format::djot_depth::check(&deep).is_err());

        binding.vm.commit_body(ThreadEntry::Comment(comment), &deep);
        binding.vm.commit_body(ThreadEntry::Reply(reply), &deep);

        let body = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment")
            .body;
        let reply_body =
            frontend::commands::comment_reply_commands::get_comment_reply(&ctx, &reply)
                .expect("read")
                .expect("the reply")
                .body;
        for stored in [body, reply_body] {
            assert_eq!(stored, "A _kept_ remark.\n\nthe deepest words");
            assert_eq!(skrib_format::djot_depth::check(&stored), Ok(()));
        }
    }

    fn undo(ctx: &AppContext, stack: Option<u64>) {
        common::long_operation::lock_or_recover(&ctx.undo_redo_manager)
            .undo(stack)
            .expect("undo");
    }

    fn redo(ctx: &AppContext, stack: Option<u64>) {
        common::long_operation::lock_or_recover(&ctx.undo_redo_manager)
            .redo(stack)
            .expect("redo");
    }

    fn steps(ctx: &AppContext, stack: Option<u64>) -> usize {
        frontend::commands::undo_redo_commands::get_stack_size(ctx, stack.expect("a stack"))
    }

    fn comments_of_the_work(ctx: &AppContext) -> Vec<u64> {
        let work = work_commands::get_all_work(ctx).expect("works")[0].id;
        work_commands::get_work_relationship(
            ctx,
            &work,
            &frontend::common::direct_access::work::WorkRelationshipField::Comments,
        )
        .expect("comments")
    }

    /// A comment made, and a body typed into it: one press of Undo takes the comment
    /// away, and one of Redo brings it back with the body as it was last typed. It
    /// took three presses each way, two of which showed nothing, and came back empty.
    #[test]
    fn a_new_comment_is_one_step_and_comes_back_with_the_body_typed() {
        let (ctx, binding, first) = binding_showing("The lamp guttered.");
        let stack = binding.vm.stack();
        let comment = binding.add_range(0, 3).expect("a comment on a selection");
        assert_eq!(steps(&ctx, stack), 1, "one step");
        binding
            .vm
            .commit_body(ThreadEntry::Comment(comment), "Why *The*?");
        assert_eq!(steps(&ctx, stack), 1, "typing adds none");

        undo(&ctx, stack);
        assert!(
            comment_commands::get_comment(&ctx, &comment)
                .expect("read")
                .is_none()
        );
        assert_eq!(comments_of_the_work(&ctx), vec![first]);
        assert!(!can_undo(&ctx, stack), "nothing else to take back");

        redo(&ctx, stack);
        let row = comment_commands::get_comment(&ctx, &comment)
            .expect("read")
            .expect("the comment is back");
        assert_eq!(row.body, "Why *The*?");
        assert_eq!(row.content, Some(binding.content_id()));
        assert_eq!(comments_of_the_work(&ctx), vec![first, comment]);
    }

    /// The same for a reply.
    #[test]
    fn a_reply_is_one_step_and_comes_back_with_the_body_typed() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        let stack = binding.vm.stack();
        let reply = binding.vm.reply(comment, "", stack).expect("a reply");
        assert_eq!(steps(&ctx, stack), 1, "one step");
        binding
            .vm
            .commit_body(ThreadEntry::Reply(reply), "Because.");
        let replies = || {
            comment_commands::get_comment(&ctx, &comment)
                .expect("read")
                .expect("the comment")
                .replies
        };

        undo(&ctx, stack);
        assert!(replies().is_empty());
        redo(&ctx, stack);
        assert_eq!(replies(), vec![reply]);
        let body = frontend::commands::comment_reply_commands::get_comment_reply(&ctx, &reply)
            .expect("read")
            .expect("the reply is back")
            .body;
        assert_eq!(body, "Because.");
    }

    /// Resolving and reopening are undone as that alone. Words typed into the thread
    /// after it was reopened are stored on no stack, and undoing the reopening put
    /// the whole row back as it was before, those words included.
    #[test]
    fn undoing_a_reopening_keeps_what_was_typed_since() {
        let (ctx, binding, comment) = binding_showing("The lamp guttered.");
        let stack = binding.vm.stack();
        let row = || {
            comment_commands::get_comment(&ctx, &comment)
                .expect("read")
                .expect("the comment")
        };
        binding.vm.resolve(comment, stack);
        binding.vm.reopen(comment, stack);
        assert_eq!(steps(&ctx, stack), 2);
        binding
            .vm
            .commit_body(ThreadEntry::Comment(comment), "A long remark, typed since.");
        // Something else the writer does, and takes back with the reopening.
        binding.add_range(0, 3).expect("another comment");

        undo(&ctx, stack);
        undo(&ctx, stack);
        assert!(row().resolved, "resolved again");
        assert_eq!(row().body, "A long remark, typed since.");
        undo(&ctx, stack);
        assert!(!row().resolved);
        assert_eq!(row().body, "A long remark, typed since.");
        redo(&ctx, stack);
        redo(&ctx, stack);
        assert!(!row().resolved, "reopened again");
        assert_eq!(row().body, "A long remark, typed since.");

        // Resolving what is resolved already records nothing.
        let before = steps(&ctx, stack);
        binding.vm.reopen(comment, stack);
        assert_eq!(steps(&ctx, stack), before);
    }
}
