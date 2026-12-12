// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `OpenDocsStore` + `OpenDoc` — the app's shared holder of open editing state.
//!
//! An [`OpenDoc`] is one binder item's **live, shareable** editing state: its main
//! text + synopsis documents, its title fields and the dirty flag — everything a
//! `RichTextEditor` binds to. It is a **leaf**: it owns documents and nothing else (see
//! [`OpenDoc::build`] for why the container tabs' stream view-model deliberately does
//! *not* live here). Because a
//! [`TextDocument`](teksilo::text_document::TextDocument) is a cheap `Arc` handle,
//! two editors bound to the same `OpenDoc` share one live document.
//!
//! [`OpenDocsStore`] keeps one `Rc<OpenDoc>` per open item id, reference-counted:
//! [`open`](OpenDocsStore::open) builds-or-reuses (and refs) it, [`release`](OpenDocsStore::release)
//! unrefs and — on the last reference — flushes + evicts. Registered as
//! `app_state`, so the shared documents are reachable **outside** the editor tabs (a
//! preview pane, a manuscript stream's rows, any future consumer), not only from the
//! `TabWidget`s — which is what makes one item resolve to one live document everywhere.
//! This file is written once (no `#[cfg]` seam): the real/mock
//! difference lives below it in `SingleContent` / `SingleBinderItem`, exactly as
//! for the other Layer-A models.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use teksilo::prelude::{BuildContext, LanguageTag, Signal};
use teksilo::text_document::Color;

use frontend::AppContext;
use frontend::commands::{binder_commands, binder_item_commands, content_commands, work_commands};
use frontend::common::direct_access::binder::BinderRelationshipField;
use frontend::common::direct_access::binder_item::BinderItemRelationshipField;
use frontend::common::direct_access::work::WorkRelationshipField;
use frontend::common::entities::{BinderItem, BinderItemRole, BinderItemSubRole, ContentRole};
use frontend::common::event::{DirectAccessEntity, EntityEvent, Event, Origin};
use frontend::direct_access::ContentDto;

use crate::comments::binding::CommentBinding;
use crate::comments::session::CommentHighlightSession;
use crate::settings::TextReplacementRulesViewModel;
use crate::singles::SingleBinderItem;
use crate::spellcheck::{SpellSession, SpellcheckService};
use crate::tabs::{
    ProseField, ProseKind, TitleField, TitlePart, prose_field, prose_kind_for, title_field,
};
use crate::text_replacement::TextReplacementSession;
use crate::text_replacement::typography::SmartPunctuationFlags;

/// One open item's live editing state, shared by every view showing that item.
pub struct OpenDoc {
    pub item_id: u64,
    pub role: BinderItemRole,
    pub sub_role: BinderItemSubRole,
    pub kind: Option<ProseKind>,
    pub title: Option<TitleField>,
    pub subtitle: Option<TitleField>,
    pub main: Option<ProseField>,
    pub synopsis: Option<ProseField>,
    /// The epigraph — the quotation set at the head of a book, part or chapter, with its
    /// attribution. Present only on the six headed combinations the matrix allows it on,
    /// so a scene or a note never has one.
    ///
    /// A third prose field rather than a structured pair of rows: the attribution is
    /// free text inside the same blockquote (CMOS asks only for a name and usually a
    /// title, never a citation), and several quotations live in *one* row as several
    /// blockquotes. That last part is forced, not stylistic — every consumer of a
    /// `Content` row finds it by `.find(|c| c.role == role)`, first match wins, so a
    /// second row of the same role would be invisible to all of them forever.
    pub epigraph: Option<ProseField>,
    /// The item's private scratchpad (`ContentRole::ScratchpadText`): the writer's notes
    /// beside the item, never part of the work.
    ///
    /// **Built lazily**, unlike every field above, by [`OpenDocsStore::ensure_scratchpad`]
    /// when a surface asks to show it. An `OpenDoc` is built for every stream row and every
    /// corkboard card, and none of them shows a scratchpad, so building one in
    /// [`build_in`](Self::build_in) would parse a document per row for nothing. `None`
    /// until then, and always for the two content-free markers the matrix gives none.
    /// An `Rc` so a caller can hold the field without holding a borrow of this cell.
    scratchpad: RefCell<Option<Rc<ProseField>>>,
    /// `true` once any editor bound to this doc edited a field since the last
    /// save. Cleared by [`flush`](Self::flush).
    pub dirty: Signal<bool>,
    /// `true` while this item is in the trash (`!BinderItem.activated`). Seeded
    /// on open and flipped live by `EditorsViewModel::items_updated` when the item
    /// is trashed/restored — drives the tab's warning accent + the in-editor
    /// "this item is in the Trash" banner. Shared, so both split panes react.
    pub trashed: Signal<bool>,
    /// `true` while one of this item's texts is stored in part as its words alone
    /// ([`ProseField::stored_plain`]): any of them, since the tab's banner is one for
    /// the item. Brought up to date by [`flush`](Self::flush) and by a reload.
    pub stored_plain: Signal<bool>,
    /// The item's tag ids — the editor subtitle's dot row. Lives on the doc rather than in
    /// a per-pane probe because `panes.rs` builds from `&ContentTab` with no context of its
    /// own, and `items_updated` already fetches the DTO this reads.
    pub tags: Signal<Vec<u64>>,
    /// Writer for [`tags`](Self::tags). Tags are a *relationship*, so they cannot ride the
    /// scalar DTO update the title fields use; this probe issues the relationship command.
    /// Held here because the panes compose from `&ContentTab` and have no `AppContext`.
    pub tag_probe: SingleBinderItem,
    /// The store's aggregate "an edit happened" counter — bumped by every edit,
    /// observed by the debounced autosave timer.
    edited: Signal<u64>,
    /// Per-doc edit generation — bumped only when **this** item is edited.
    /// Cast live-overlay (and anything else that must not wake on a side tab)
    /// binds here instead of [`OpenDocsStore::edited_any`].
    pub edit_gen: Signal<u64>,
    /// The caret-aware spell-check range session on the main / synopsis document, if that field
    /// exists. Created once in [`build`](Self::build); `attach_spell` sets its checker (dictionary
    /// install/remove, mute, language change) and the editor feeds it the focused view's caret.
    /// `Rc` so the editor build can hold a clone to drive it.
    spell_main: Option<Rc<SpellSession>>,
    spell_synopsis: Option<Rc<SpellSession>>,
    spell_epigraph: Option<Rc<SpellSession>>,
    /// The scratchpad's spell session, created with the field by
    /// [`OpenDocsStore::ensure_scratchpad`]. Asleep while nobody shows the scratchpad:
    /// see [`acquire_scratchpad_viewer`](Self::acquire_scratchpad_viewer).
    spell_scratchpad: RefCell<Option<Rc<SpellSession>>>,
    /// The comment highlight layer on each prose document, if that field exists.
    ///
    /// It hangs here rather than on a tab or an editor widget for the same reason
    /// the spell sessions do: an `OpenDoc` is shared by every simultaneous view of
    /// one item (its own tab, a split pane, a stream row, a corkboard card), so a
    /// session owned by a widget would paint in whichever view happened to create
    /// it and nowhere else.
    comments_main: Option<Rc<CommentHighlightSession>>,
    comments_synopsis: Option<Rc<CommentHighlightSession>>,
    /// Where this doc's editors fetch an image they meet but do not have —
    /// see [`crate::shared::images::ImageSource`].
    images: Option<crate::shared::images::ImageSource>,
    /// The comment feature's view-model, installed by `App` once a project is
    /// open (mirroring `attach_spell`). `None` in the widget tests and in any
    /// build with no comment store behind it, which is what makes the whole
    /// feature degrade to "no comment affordances" rather than to a panic.
    comments_vm: RefCell<Option<crate::comments::CommentsViewModel>>,
    /// The footnote feature's view-model, on exactly the same footing as
    /// `comments_vm` and installed the same way. `None` degrades the feature to
    /// "no footnote affordances in this document" rather than to a panic.
    /// The window's footnotes door. Strong, and safe to be: the view-model holds
    /// this store through a [`WeakOpenDocsStore`], so the ring is already open.
    footnotes: RefCell<Option<crate::footnotes::FootnotesViewModel>>,
    /// The replace-while-typing state machine for each prose document, if the
    /// lexicon view-model was installed on the store. Set by
    /// [`attach_replacements`](Self::attach_replacements) on open, and living as
    /// long as the `OpenDoc` — its pending backspace-revert has to outlive a tab
    /// rebuild, which is exactly why it hangs here and not on the widget.
    replacement_main: RefCell<Option<Rc<TextReplacementSession>>>,
    replacement_synopsis: RefCell<Option<Rc<TextReplacementSession>>>,
    /// The epigraph gets one too, and it is the field that needs it most: an epigraph is
    /// almost entirely quotation marks, dashes and ellipses, which is exactly what the
    /// smart-punctuation engine exists for — and the locale-aware quote pairs matter more
    /// here than anywhere else in the manuscript.
    replacement_epigraph: RefCell<Option<Rc<TextReplacementSession>>>,
    /// The scratchpad's replace-while-typing session, once the scratchpad is built. Its
    /// notes are typed like any other text, so they get the lexicon and the punctuation
    /// rules of the project too.
    replacement_scratchpad: RefCell<Option<Rc<TextReplacementSession>>>,
    /// The language this item is written in, for every editor that shows it: its
    /// own dictionary language, else the project's. `None` until the store first
    /// resolves it, and for a project that names no language.
    ///
    /// Declared on the editors with `content_language`, so a screen reader can read
    /// the prose in its language rather than the interface's, the text engine shapes
    /// it in that language, and an empty paragraph falls back on its direction.
    /// Pushed by [`OpenDocsStore::attach_all`] and on open, the same two doors that
    /// tell the spell checker and the replacement engine, so the three cannot
    /// disagree about what language a document is in.
    language: Signal<Option<LanguageTag>>,
    /// How many mounted views are currently *showing* this doc's synopsis.
    ///
    /// Visibility stopped being one global answer once the synopsis could be
    /// hidden per tab (folded away under Side placement) and per window (the
    /// distraction-free toggle). One document can be on screen several times at
    /// once — both panes of a split, plus the distraction-free surface — so the
    /// question "may this spell session sleep?" is genuinely "is *nobody*
    /// showing it?", which is a count, not a flag.
    ///
    /// Maintained through [`acquire_synopsis_viewer`](Self::acquire_synopsis_viewer)
    /// and its guard, mirroring the store's own open/release refcount above.
    synopsis_viewers: Cell<u32>,
    /// How many mounted views currently show this doc's scratchpad: the same count as
    /// [`synopsis_viewers`](Self::synopsis_viewers), for the scratchpad's spell session.
    scratchpad_viewers: Cell<u32>,
}

/// Keeps a doc's synopsis spell session awake for as long as it is held.
///
/// A guard rather than paired calls because the *unbalanced* path is the common
/// one: a tab can be closed, retyped by a Promote, or torn down with its window
/// while its synopsis is on screen, and none of those run a tidy "now hide it"
/// step. Dropping the widget that owns the guard is the one event all of them
/// share.
pub struct SynopsisViewerGuard {
    doc: Rc<OpenDoc>,
}

impl Drop for SynopsisViewerGuard {
    fn drop(&mut self) {
        self.doc.release_synopsis_viewer();
    }
}

/// Keeps a doc's scratchpad spell session awake for as long as it is held, for the
/// reason [`SynopsisViewerGuard`] exists: the view showing a scratchpad can go away by
/// a close, a Promote or a window teardown, and dropping the guard is what all of them
/// share.
pub struct ScratchpadViewerGuard {
    doc: Rc<OpenDoc>,
}

impl Drop for ScratchpadViewerGuard {
    fn drop(&mut self) {
        self.doc.release_scratchpad_viewer();
    }
}

impl OpenDoc {
    /// Build an item's editing state from its already-fetched `Content` rows,
    /// loading each allowed role into the right field. `edited` is the store's
    /// shared edit counter.
    ///
    /// An `OpenDoc` is a **leaf**: it owns documents, nothing else. The container
    /// tabs' `StreamViewModel` deliberately does *not* live here — it holds the
    /// `OpenDocsStore` (to open its rows), and the store owns this `OpenDoc`, so
    /// hanging it here would close an `Rc` cycle. Worse, `OpenDocsStore::clear()`
    /// drops its `OpenDoc`s *while* holding the map's `RefCell` borrow, so a `Drop`
    /// that released row refs would re-enter `borrow_mut()` and panic. It lives on
    /// `ContentTab` instead, which nothing in the store points back at.
    ///
    /// This overload gives the document set a **backend of its own**: it is for a
    /// caller that owns exactly one `OpenDoc` and has no project to share a
    /// backend with. Every real tab and every stream row goes through
    /// [`build_in`](Self::build_in) instead, so the project pays one event pump
    /// rather than one per document. The backend is kept alive by the documents
    /// built in it.
    pub fn build(
        ctx: &Rc<AppContext>,
        item_id: u64,
        role: &BinderItemRole,
        sub_role: &BinderItemSubRole,
        contents: &[ContentDto],
        edited: Signal<u64>,
        media_dir: &std::path::Path,
    ) -> Self {
        Self::build_in(
            ctx,
            &teksilo::text_document::DocumentBackend::new(),
            item_id,
            role,
            sub_role,
            contents,
            edited,
            crate::shared::images::ImageSource::at(media_dir.to_path_buf()),
        )
    }

    /// Build a document set inside a shared backend, which is what every
    /// document of one open project uses.
    #[allow(clippy::too_many_arguments)]
    pub fn build_in(
        ctx: &Rc<AppContext>,
        backend: &teksilo::text_document::DocumentBackend,
        item_id: u64,
        role: &BinderItemRole,
        sub_role: &BinderItemSubRole,
        contents: &[ContentDto],
        edited: Signal<u64>,
        images: crate::shared::images::ImageSource,
    ) -> Self {
        let mut doc = OpenDoc {
            item_id,
            role: role.clone(),
            sub_role: sub_role.clone(),
            kind: prose_kind_for(role, sub_role),
            title: None,
            subtitle: None,
            main: None,
            synopsis: None,
            epigraph: None,
            scratchpad: RefCell::new(None),
            dirty: Signal::new(false),
            trashed: Signal::new(false),
            stored_plain: Signal::new(false),
            tags: Signal::new(Vec::new()),
            tag_probe: {
                let p = SingleBinderItem::new(ctx.clone());
                p.set_id(Some(item_id));
                p
            },
            edited,
            edit_gen: Signal::new(0),
            spell_main: None,
            spell_synopsis: None,
            spell_epigraph: None,
            spell_scratchpad: RefCell::new(None),
            comments_main: None,
            comments_synopsis: None,
            images: None,
            comments_vm: RefCell::new(None),
            footnotes: RefCell::new(None),
            replacement_main: RefCell::new(None),
            replacement_synopsis: RefCell::new(None),
            replacement_epigraph: RefCell::new(None),
            replacement_scratchpad: RefCell::new(None),
            language: Signal::new(None),
            synopsis_viewers: Cell::new(0),
            scratchpad_viewers: Cell::new(0),
        };
        for cr in skribisto_model::allowed_content(role, sub_role) {
            let existing = contents.iter().find(|c| &c.role == cr);
            match cr {
                ContentRole::SynopsisText => {
                    doc.synopsis = Some(prose_field(ctx, backend, item_id, cr.clone(), existing))
                }
                ContentRole::SceneText | ContentRole::NoteText => {
                    doc.main = Some(prose_field(ctx, backend, item_id, cr.clone(), existing))
                }
                ContentRole::EpigraphText => {
                    doc.epigraph = Some(prose_field(ctx, backend, item_id, cr.clone(), existing))
                }
                // A paratext's prose is the page's whole content, so it takes the main
                // slot — the same surface a scene writes into, with the same sessions.
                ContentRole::ParatextText => {
                    doc.main = Some(prose_field(ctx, backend, item_id, cr.clone(), existing))
                }
                // The two *names*. They are edited as the item's title/subtitle (what the
                // outline tree and the tab show) and mirrored into these content rows on
                // save — see `TitleField`.
                ContentRole::BookSubtitle => {
                    doc.subtitle = Some(title_field(ctx, item_id, TitlePart::SubTitle))
                }
                ContentRole::BookTitle | ContentRole::ChapterTitle | ContentRole::PartTitle => {
                    doc.title = Some(title_field(ctx, item_id, TitlePart::Title))
                }
                // Never here: built on demand by `OpenDocsStore::ensure_scratchpad`, so a
                // stream row or a corkboard card never parses one. See `scratchpad`.
                ContentRole::ScratchpadText => {}
            }
        }
        // Give each present prose document its caret-aware spell-check range session. Empty until
        // `attach_spell` sets a checker; it lives as long as the `OpenDoc` (its `Drop` retires the
        // highlight layer).
        doc.spell_main = doc.main.as_ref().map(|f| SpellSession::new(&f.doc));
        doc.spell_synopsis = doc.synopsis.as_ref().map(|f| SpellSession::new(&f.doc));
        doc.spell_epigraph = doc.epigraph.as_ref().map(|f| SpellSession::new(&f.doc));
        // Empty until the comments view-model seeds it with a re-anchor pass; the
        // layer itself lives as long as the `OpenDoc` (its `Drop` retires it).
        // No comment layer on the epigraph, deliberately. A comment anchors to a quote of
        // the *manuscript* — the two docks are scoped to the streams — and an epigraph is
        // quoted matter that is not the author's own text to annotate in place.
        doc.comments_main = doc
            .main
            .as_ref()
            .map(|f| CommentHighlightSession::new(&f.doc));
        doc.comments_synopsis = doc
            .synopsis
            .as_ref()
            .map(|f| CommentHighlightSession::new(&f.doc));
        // Resolve every image the prose names, before the first paint. After a
        // reload the anchors exist but the document's resource table is empty,
        // so without this a reopened project shows correctly-sized blanks.
        for field in [
            doc.main.as_ref(),
            doc.synopsis.as_ref(),
            doc.epigraph.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            let djot = field.doc.to_djot().unwrap_or_default();
            crate::shared::images::register_referenced(&field.doc, &djot, &images.media_dir());
        }
        // …and stand by for the ones that arrive later. An image pasted in from
        // another editor brings its reference and not its pixels, so the editor
        // asks for them the first time it tries to paint one it does not know.
        doc.images = Some(images);

        doc
    }

    /// The `on_change` hook for this doc's editors: mark it dirty and bump the
    /// store's aggregate edit counter (drives autosave) plus this doc's
    /// [`edit_gen`](Self::edit_gen) (per-item observers such as cast live-overlay).
    pub fn mark_dirty_fn(&self) -> impl Fn() + 'static {
        let dirty = self.dirty.clone();
        let edited = self.edited.clone();
        let edit_gen = self.edit_gen.clone();
        move || {
            dirty.set(true);
            edited.set(edited.get().wrapping_add(1));
            edit_gen.set(edit_gen.get().wrapping_add(1));
        }
    }

    /// The `on_change` hook for the scratchpad's editor: mark the doc dirty and bump the
    /// store's aggregate edit counter, so autosave runs and the window reads as unsaved,
    /// but **not** [`edit_gen`](Self::edit_gen). That one wakes the observers of this
    /// item's own text (the cast overlay, the gallery), and a note jotted beside the
    /// scene changes nothing they show.
    pub fn mark_scratchpad_dirty_fn(&self) -> impl Fn() + 'static {
        let dirty = self.dirty.clone();
        let edited = self.edited.clone();
        move || {
            dirty.set(true);
            edited.set(edited.get().wrapping_add(1));
        }
    }

    /// Persist every changed field back to its `Content` row (creating the row on
    /// first save) via each field's `SingleContent`. Idempotent (clean fields are
    /// a no-op). Routes through the undo `stack`.
    ///
    /// Each prose field records the `content_revision` it flushed at as it goes
    /// (see [`ProseField::flush`]) — [`Self::is_stale`] compares against it for
    /// an exact per-document staleness check, sharper than the `dirty` flag this
    /// method clears unconditionally below.
    pub fn flush(&self, stack: Option<u64>) -> anyhow::Result<()> {
        // The two name fields stay on the history and the three prose fields
        // leave it, and that asymmetry is the point. A committed rename **is**
        // a user action — it fires once, on blur, and is exactly the "Undo
        // renaming «Chapter 3»" a writer reaches for. A prose flush is a timer
        // going off; its undo lives in the document's own word-level history.
        //
        // Every field is attempted even after one fails: a title the store
        // refused must not keep the prose beside it from reaching the store.
        // `dirty` is cleared only once all six landed, so the next flush
        // retries the one that did not; the first error is the one reported.
        //
        // The scratchpad flushes like the prose, and only once it is built: a
        // scratchpad nobody opened has nothing in it to write, and one opened and
        // left untouched is not stale, so neither creates a row.
        let scratchpad = self.scratchpad();
        let outcomes = [
            self.title.as_ref().map(|f| f.flush(stack)),
            self.subtitle.as_ref().map(|f| f.flush(stack)),
            self.main.as_ref().map(|f| f.flush()),
            self.synopsis.as_ref().map(|f| f.flush()),
            self.epigraph.as_ref().map(|f| f.flush()),
            scratchpad.as_deref().map(ProseField::flush),
        ];
        let mut first_error = None;
        for outcome in outcomes.into_iter().flatten() {
            if let Err(e) = outcome {
                first_error.get_or_insert(e);
            }
        }
        self.note_stored_plain();
        // The comments go with the text they are on: where each is now, and what it
        // is on now, as the fields were just stored.
        if let Some(binding) = self.comment_binding_main() {
            binding.persist();
        }
        if let Some(binding) = self.comment_binding_synopsis() {
            binding.persist();
        }
        match first_error {
            None => {
                self.dirty.set(false);
                Ok(())
            }
            Some(e) => Err(e),
        }
    }

    /// Bring [`stored_plain`](Self::stored_plain) up to date with the fields.
    fn note_stored_plain(&self) {
        let any = self
            .prose_fields()
            .into_iter()
            .any(|f| f.stored_plain().get());
        if any != self.stored_plain.get() {
            self.stored_plain.set(any);
        }
    }

    /// Exact "has any prose field changed since it was last flushed" check,
    /// across whichever of `main`/`synopsis` this doc has — see
    /// [`ProseField::is_stale`]'s doc for why this is more precise than the
    /// aggregate [`dirty`](Self::dirty) flag above (which `title`/`subtitle`
    /// still rely on; their own edit detection — diffing the live signal
    /// against the value loaded at open, see `TitleField::edited_probe` — has
    /// no such imprecision to begin with, since it holds no intermediate flag
    /// to go stale).
    ///
    /// No caller yet — folded in as a primitive per the migration design doc
    /// (§3), not wired into autosave/save-indicator behaviour this phase (that
    /// would be a visible behaviour change, out of scope here). See
    /// `ProseField`'s own test for the property this proves.
    #[allow(dead_code)]
    pub fn is_stale(&self) -> bool {
        self.prose_fields().into_iter().any(|f| f.is_stale())
    }

    /// Every prose field this doc has: the three built with it, and the scratchpad once
    /// it is built. The one list the per-field passes below walk, so a pass cannot leave
    /// the scratchpad out by accident; the passes that must (footnote markers, comment
    /// layers) name their fields instead.
    fn prose_fields(&self) -> Vec<FieldRef<'_>> {
        let mut out: Vec<FieldRef<'_>> = [&self.main, &self.synopsis, &self.epigraph]
            .into_iter()
            .flatten()
            .map(FieldRef::Owned)
            .collect();
        if let Some(pad) = self.scratchpad() {
            out.push(FieldRef::Lazy(pad));
        }
        out
    }

    /// Discard the live edits and re-read every present field from its persisted
    /// `Content` row — for a doc another use case rewrote out from under us (a merge
    /// absorbing a neighbour, a split cutting the source in two). Both writing roles
    /// are reloaded, not just the prose: a merge concatenates the synopses too.
    ///
    /// The caller flushes first, so nothing unsaved is lost; it must also pump a
    /// frame afterwards, since `set_djot` only queues a document event.
    /// The `Content` row ids this doc's prose fields read and write.
    pub fn content_ids(&self) -> Vec<u64> {
        self.prose_fields()
            .iter()
            .filter_map(|f| f.content_id())
            .collect()
    }

    /// Whether a prose field of this doc has no `Content` row yet: one nobody has
    /// typed into, whose row its first flush will create.
    ///
    /// Such a field is invisible to [`content_ids`](Self::content_ids), so a command
    /// that creates the row for it (a merge folding a scratchpad or a synopsis into a
    /// target that had none) cannot be traced back to it by id. The store asks this
    /// instead, to know which docs to re-read when a row is created.
    pub fn has_rowless_field(&self) -> bool {
        self.prose_fields().iter().any(|f| f.content_id().is_none())
    }

    /// Re-read, by `(item, role)`, the prose fields that have no `Content` row yet, and
    /// only those: a command created the row one of them was waiting for (a merge folding
    /// a scratchpad into a target that had none). Returns whether any reloaded.
    ///
    /// A field that already has a row is never touched here. Its row changing is the
    /// `Content(Updated)` path's to handle, and that path says so when it resets a
    /// typing history; reloading it from here would reset one in silence.
    pub fn reload_rowless_fields(&self) -> bool {
        let mut any = false;
        for f in self.prose_fields() {
            if f.content_id().is_none() {
                any |= f.reload_if_diverged();
            }
        }
        self.note_stored_plain();
        any
    }

    /// Re-read, by `(item, role)`, the prose fields whose `Content` row is among
    /// `removed`: a command took the row away (an undo removing a row made since, a
    /// redo folding it into the row it brings back). Each is bound to whatever row of its
    /// role the item holds now, or to none, and shows its text. Returns whether any
    /// reloaded.
    pub fn reload_fields_of_removed_rows(&self, removed: &[u64]) -> bool {
        let mut any = false;
        for f in self.prose_fields() {
            if f.content_id().is_some_and(|id| removed.contains(&id)) {
                any |= f.reload_if_diverged();
            }
        }
        self.note_stored_plain();
        any
    }

    /// Does every prose field still agree with its stored row?
    ///
    /// Asked before a remembered document is handed back to a reopened tab: if
    /// anything rewrote the prose while the tab was closed — a Replace All, an
    /// undo, another window — the remembered buffer *and its history* describe
    /// text that no longer exists, and restoring them would quietly resurrect
    /// it. See [`crate::models::OpenDocsStore::release`].
    pub fn agrees_with_store(&self) -> bool {
        self.prose_fields().iter().all(|f| f.agrees_with_store())
    }

    /// Has anything been typed into this document that could still be undone?
    ///
    /// Remembering a document nobody edited would spend memory to preserve an
    /// empty history.
    pub fn has_history(&self) -> bool {
        self.prose_fields().iter().any(|f| f.has_history())
    }

    /// Re-read only the prose fields that have genuinely diverged. Returns
    /// whether anything did — see [`ProseField::reload_if_diverged`].
    ///
    /// The name fields are deliberately not included: they are `TitleField`s,
    /// whose value is a `Signal<String>` the tree and the tab bar are already
    /// bound to, and which follow their entity's own `Updated` event.
    pub fn reload_if_diverged(&self) -> bool {
        let mut any = false;
        for f in self.prose_fields() {
            any |= f.reload_if_diverged();
        }
        self.note_stored_plain();
        any
    }

    pub fn reload(&self) {
        if let Some(f) = &self.title {
            f.reload();
        }
        if let Some(f) = &self.subtitle {
            f.reload();
        }
        if let Some(f) = &self.main {
            f.reload();
        }
        if let Some(f) = &self.synopsis {
            f.reload();
        }
        if let Some(f) = &self.epigraph {
            f.reload();
        }
        // By `(item, role)`, like the others: a merge may have created the row the
        // scratchpad had none of, and the folded text has to show. But only when the
        // stored text moved: a merge or a split calls this on the scene that stays,
        // whose scratchpad the command most often leaves as it was, and an unconditional
        // reload cleared the typing history of a scratchpad nobody had touched.
        if let Some(f) = self.scratchpad() {
            f.reload_if_diverged();
        }
        self.note_stored_plain();
        self.dirty.set(false);
    }

    /// Point this doc's spell sessions at the effective language list `tags`, in the squiggle
    /// `color`. Builds one [`SpellChecker`](crate::spellcheck) and hands it to each present prose
    /// session, which recomputes immediately; `None` (nothing installed/active) clears the
    /// squiggles — the degrade path. Only the two prose fields carry a session; the title/subtitle
    /// are plain `Signal<String>`.
    pub fn attach_spell(
        &self,
        spell: &SpellcheckService,
        tags: &[String],
        color: Color,
        work_id: Option<u64>,
    ) {
        let checker = spell.build_checker(tags, work_id);
        if let Some(s) = &self.spell_main {
            s.set_checker(checker.clone(), color);
        }
        if let Some(s) = &self.spell_synopsis {
            s.set_checker(checker.clone(), color);
        }
        if let Some(s) = &self.spell_epigraph {
            s.set_checker(checker.clone(), color);
        }
        if let Some(s) = self.spell_scratchpad() {
            s.set_checker(checker, color);
        }
    }

    /// Point the scratchpad's spell session alone at `tags`: what a scratchpad built
    /// after the doc was opened needs, without making every other field recompute.
    pub fn attach_spell_scratchpad(
        &self,
        spell: &SpellcheckService,
        tags: &[String],
        color: Color,
        work_id: Option<u64>,
    ) {
        if let Some(s) = self.spell_scratchpad() {
            s.set_checker(spell.build_checker(tags, work_id), color);
        }
    }

    /// The caret-aware spell session on the main prose document, if any — the editor build feeds it
    /// the focused view's caret. `None` for a doc with no main prose (a pure container).
    pub fn spell_main(&self) -> Option<Rc<SpellSession>> {
        self.spell_main.clone()
    }

    /// The caret-aware spell session on the synopsis document, if any.
    pub fn spell_synopsis(&self) -> Option<Rc<SpellSession>> {
        self.spell_synopsis.clone()
    }

    /// The comment highlight layer on the main prose document, if any.
    pub fn comments_main(&self) -> Option<Rc<CommentHighlightSession>> {
        self.comments_main.clone()
    }

    /// The comment highlight layer on the synopsis document, if any.
    /// Where this doc's editors fetch an image they meet but do not have.
    pub fn images(&self) -> Option<crate::shared::images::ImageSource> {
        self.images.clone()
    }

    pub fn comments_synopsis(&self) -> Option<Rc<CommentHighlightSession>> {
        self.comments_synopsis.clone()
    }

    /// Install the comment view-model and seed both documents' highlight layers.
    ///
    /// Mirrors [`attach_spell`](Self::attach_spell): called once per open, so an
    /// item reopened after an external edit re-anchors from its stored quotes
    /// rather than trusting offsets that may have rotted.
    pub fn attach_comments(&self, vm: crate::comments::CommentsViewModel) {
        *self.comments_vm.borrow_mut() = Some(vm);
        if let Some(b) = self.comment_binding_main() {
            b.push_live();
        }
        if let Some(b) = self.comment_binding_synopsis() {
            b.push_live();
        }
    }

    /// This item's main prose editor's door to the comment feature, if the
    /// document, its highlight layer, its `Content` row and the view-model are all
    /// present. `None` collapses every comment affordance in that editor, which is
    /// the correct degrade for a container with no prose or a test with no app.
    pub fn comment_binding_main(&self) -> Option<CommentBinding> {
        Some(CommentBinding::new(
            self.comments_vm.borrow().clone()?,
            self.main.as_ref()?.doc.clone(),
            self.comments_main.clone()?,
            self.main_content_id()?,
        ))
    }

    /// The synopsis editor's binding — a *different* `Content` row than the body's,
    /// so the two never merge.
    pub fn comment_binding_synopsis(&self) -> Option<CommentBinding> {
        Some(CommentBinding::new(
            self.comments_vm.borrow().clone()?,
            self.synopsis.as_ref()?.doc.clone(),
            self.comments_synopsis.clone()?,
            self.synopsis_content_id()?,
        ))
    }

    /// This doc's main-prose footnote door, if the store has a view-model wired.
    ///
    /// Minted here, beside `comment_binding_main`, for the same reason: only the
    /// `OpenDoc` knows which `Content` row each of its documents came from, and an
    /// editor handed the bare view-model could act on the wrong one.
    /// Deliberately **not** gated on the row existing yet, unlike
    /// `comment_binding_main`: a `Content` is created on first write, so a
    /// chapter folder or a fresh Note nobody has typed into has none — and
    /// adding a footnote is an ordinary first thing to do there. See
    /// [`ProseField::content`](crate::tabs::ProseField::content).
    pub fn footnote_binding_main(&self) -> Option<crate::footnotes::FootnoteBinding> {
        Some(
            self.footnotes
                .borrow()
                .clone()?
                .binding(self.main.as_ref()?.content()),
        )
    }

    /// Install the footnotes view-model on this doc (on open, and on the
    /// back-fill when `App` wires one after documents are already open).
    pub fn attach_footnotes(&self, vm: crate::footnotes::FootnotesViewModel) {
        *self.footnotes.borrow_mut() = Some(vm);
    }

    /// Tell each of this doc's prose documents what a footnote marker prints.
    ///
    /// Every field, not just the main prose: a reference can sit in a synopsis or
    /// an epigraph as readily as in a scene, and a document left without the map
    /// falls back to drawing the raw label.
    ///
    /// Not the scratchpad: a footnote belongs to the book, and the scratchpad refuses
    /// one, so there is no marker in it to print.
    pub fn set_footnote_markers(&self, markers: &std::collections::HashMap<String, String>) {
        for field in [&self.main, &self.synopsis, &self.epigraph]
            .into_iter()
            .flatten()
        {
            field.doc.set_footnote_markers(markers.clone());
        }
    }

    /// The `Content` row id behind the main prose document, if any — what a
    /// comment created in that editor anchors to.
    pub fn main_content_id(&self) -> Option<u64> {
        self.main.as_ref().and_then(|f| f.content_id())
    }

    /// The `Content` row id behind the synopsis document, if any.
    ///
    /// Separate from [`main_content_id`](Self::main_content_id) because a
    /// `BinderItem` owns several `Content` rows — up to four, on a chapter carrying a
    /// title, an epigraph, its prose and a synopsis — and a comment on the synopsis is a
    /// comment on a *different row* than one on the body; anchoring both to "the item"
    /// would silently merge them.
    pub fn synopsis_content_id(&self) -> Option<u64> {
        self.synopsis.as_ref().and_then(|f| f.content_id())
    }

    /// The `Content` row id behind the scratchpad, if it is built and has a row.
    pub fn scratchpad_content_id(&self) -> Option<u64> {
        self.scratchpad().and_then(|f| f.content_id())
    }

    /// The scratchpad field, if [`OpenDocsStore::ensure_scratchpad`] has built it.
    pub fn scratchpad(&self) -> Option<Rc<ProseField>> {
        self.scratchpad.borrow().clone()
    }

    /// Whether this item's type has a scratchpad at all: every type that carries any
    /// content, so not the two content-free markers.
    pub fn carries_scratchpad(&self) -> bool {
        skribisto_model::content_allowed(&self.role, &self.sub_role, &ContentRole::ScratchpadText)
    }

    /// The scratchpad's spell session, once the scratchpad is built.
    pub fn spell_scratchpad(&self) -> Option<Rc<SpellSession>> {
        self.spell_scratchpad.borrow().clone()
    }

    /// The scratchpad's replace-while-typing session, once the scratchpad is built and
    /// the store has a lexicon to give it.
    pub fn replacement_scratchpad(&self) -> Option<Rc<TextReplacementSession>> {
        self.replacement_scratchpad.borrow().clone()
    }

    /// Install a freshly built scratchpad field with its spell session. Only
    /// [`OpenDocsStore::ensure_scratchpad`] builds one; a second install keeps the first.
    fn install_scratchpad(&self, field: ProseField) -> Rc<ProseField> {
        if let Some(existing) = self.scratchpad() {
            return existing;
        }
        let spell = SpellSession::new(&field.doc);
        // Asleep until a view shows it, as the synopsis is: see
        // `acquire_scratchpad_viewer`.
        spell.set_active(self.scratchpad_viewers.get() > 0);
        *self.spell_scratchpad.borrow_mut() = Some(spell);
        let field = Rc::new(field);
        *self.scratchpad.borrow_mut() = Some(field.clone());
        field
    }

    /// Register a mounted view as showing this doc's scratchpad, waking its spell session
    /// on the first. Release by dropping the guard. The scratchpad twin of
    /// [`acquire_synopsis_viewer`](Self::acquire_synopsis_viewer).
    pub fn acquire_scratchpad_viewer(self: &Rc<Self>) -> ScratchpadViewerGuard {
        let next = self.scratchpad_viewers.get() + 1;
        self.scratchpad_viewers.set(next);
        if next == 1
            && let Some(s) = self.spell_scratchpad()
        {
            s.set_active(true);
        }
        ScratchpadViewerGuard { doc: self.clone() }
    }

    /// The 1→0 edge, reached only by dropping a [`ScratchpadViewerGuard`].
    fn release_scratchpad_viewer(&self) {
        let next = self.scratchpad_viewers.get().saturating_sub(1);
        self.scratchpad_viewers.set(next);
        if next == 0
            && let Some(s) = self.spell_scratchpad()
        {
            s.set_active(false);
        }
    }

    /// How many mounted views currently show this doc's scratchpad.
    #[cfg(test)]
    pub fn scratchpad_viewers(&self) -> u32 {
        self.scratchpad_viewers.get()
    }

    /// Register a mounted view as *showing* this doc's synopsis, waking its spell
    /// session if it was the first. Release by dropping the returned guard.
    ///
    /// Only the 0→1 edge does any work: a synopsis shown in two panes at once is
    /// already awake, and waking it twice would buy a second catch-up rebuild of
    /// the same text.
    pub fn acquire_synopsis_viewer(self: &Rc<Self>) -> SynopsisViewerGuard {
        let next = self.synopsis_viewers.get() + 1;
        self.synopsis_viewers.set(next);
        if next == 1
            && let Some(s) = &self.spell_synopsis
        {
            s.set_active(true);
        }
        SynopsisViewerGuard { doc: self.clone() }
    }

    /// The 1→0 edge: the last view showing this synopsis has gone, so the session
    /// stops paying for re-attaches it cannot display. Private — reached only by
    /// dropping a [`SynopsisViewerGuard`], so the count cannot be driven negative
    /// or left unbalanced by an early return.
    fn release_synopsis_viewer(&self) {
        let next = self.synopsis_viewers.get().saturating_sub(1);
        self.synopsis_viewers.set(next);
        if next == 0
            && let Some(s) = &self.spell_synopsis
        {
            s.set_active(false);
        }
    }

    /// How many mounted views currently show this doc's synopsis.
    #[cfg(test)]
    pub fn synopsis_viewers(&self) -> u32 {
        self.synopsis_viewers.get()
    }

    /// Give each present prose document its replace-while-typing session.
    ///
    /// Idempotent: a doc already carrying sessions keeps them, so re-opening an
    /// already-open item cannot discard a pending backspace-revert mid-keystroke.
    pub fn attach_replacements(&self, vm: &TextReplacementRulesViewModel) {
        if self.main.is_some() && self.replacement_main.borrow().is_none() {
            *self.replacement_main.borrow_mut() = Some(TextReplacementSession::new(vm.clone()));
        }
        if self.synopsis.is_some() && self.replacement_synopsis.borrow().is_none() {
            *self.replacement_synopsis.borrow_mut() = Some(TextReplacementSession::new(vm.clone()));
        }
        if self.epigraph.is_some() && self.replacement_epigraph.borrow().is_none() {
            *self.replacement_epigraph.borrow_mut() = Some(TextReplacementSession::new(vm.clone()));
        }
        if self.scratchpad.borrow().is_some() && self.replacement_scratchpad.borrow().is_none() {
            *self.replacement_scratchpad.borrow_mut() =
                Some(TextReplacementSession::new(vm.clone()));
        }
    }

    /// The language this item is written in, for its editors' `content_language`.
    pub fn content_language(&self) -> Signal<Option<LanguageTag>> {
        self.language.clone()
    }

    /// Point [`content_language`](Self::content_language) at the item's effective
    /// language list. Idempotent: an unchanged language does not notify, so the
    /// editors bound to it are not laid out again for nothing.
    pub fn set_language(&self, languages: &[String]) {
        let tag = content_language_of(languages);
        if self.language.get() != tag {
            self.language.set(tag);
        }
    }

    /// Tell both replace-while-typing sessions what language this document is
    /// written in. Idempotent; a real change makes the next keystroke recompile.
    ///
    /// Separate from [`attach_replacements`](Self::attach_replacements), which
    /// only *creates* the sessions and is deliberately a no-op once they exist:
    /// the language of an item can change long after it was opened, and that has
    /// to reach the engine — a Turkish trigger folds differently from an English
    /// one, so a stale locale means the rule silently stops matching.
    pub fn set_replacement_locale(&self, languages: &[String]) {
        let tag = skribisto_model::language::primary(languages);
        for session in [
            &self.replacement_main,
            &self.replacement_synopsis,
            &self.replacement_epigraph,
            &self.replacement_scratchpad,
        ] {
            if let Some(s) = session.borrow().as_ref() {
                s.set_locale(tag);
            }
        }
    }

    /// Tell both sessions which punctuation rules this project wants.
    ///
    /// Pushed for the same reason the locale is: the row can change while the
    /// document is open (the settings pane is right there), and a stale flag set
    /// means the writer flips a switch and nothing happens until they reopen the
    /// scene.
    ///
    /// `None` means "not resolved yet" and substitutes nothing — see
    /// [`TextReplacementSession::set_punctuation`].
    pub fn set_punctuation(&self, flags: Option<SmartPunctuationFlags>) {
        for session in [
            &self.replacement_main,
            &self.replacement_synopsis,
            &self.replacement_epigraph,
            &self.replacement_scratchpad,
        ] {
            if let Some(s) = session.borrow().as_ref() {
                s.set_punctuation(flags.clone());
            }
        }
    }

    /// Tell every session which story bible names to set in italics. Idempotent.
    pub fn set_italic_names(&self, names: &crate::mentions::ItalicNamesSource) {
        for session in [
            &self.replacement_main,
            &self.replacement_synopsis,
            &self.replacement_epigraph,
            &self.replacement_scratchpad,
        ] {
            if let Some(s) = session.borrow().as_ref() {
                s.set_italic_names(names.clone());
            }
        }
    }

    /// The replace-while-typing session on the main prose document, if any.
    pub fn replacement_main(&self) -> Option<Rc<TextReplacementSession>> {
        self.replacement_main.borrow().clone()
    }

    /// The replace-while-typing session on the synopsis document, if any.
    pub fn replacement_synopsis(&self) -> Option<Rc<TextReplacementSession>> {
        self.replacement_synopsis.borrow().clone()
    }

    /// The replace-while-typing session on the epigraph document, if any.
    pub fn replacement_epigraph(&self) -> Option<Rc<TextReplacementSession>> {
        self.replacement_epigraph.borrow().clone()
    }

    /// The caret-aware spell session on the epigraph document, if any.
    pub fn spell_epigraph(&self) -> Option<Rc<SpellSession>> {
        self.spell_epigraph.clone()
    }
}

/// One of an [`OpenDoc`]'s prose fields, as [`OpenDoc::prose_fields`] hands them out:
/// borrowed for the three built with the doc, shared for the scratchpad, which lives in
/// a cell and cannot be lent past its borrow.
enum FieldRef<'a> {
    Owned(&'a ProseField),
    Lazy(Rc<ProseField>),
}

impl std::ops::Deref for FieldRef<'_> {
    type Target = ProseField;

    fn deref(&self) -> &ProseField {
        match self {
            FieldRef::Owned(f) => f,
            FieldRef::Lazy(f) => f,
        }
    }
}

/// The language a text is written in, from an effective language list: its first
/// tag, when that is a language tag teksilo accepts.
///
/// A list names every dictionary a text is checked against, first the one it is
/// written in. A legacy or malformed tag declares nothing rather than a wrong
/// language: the editor then reads in the interface's, as it did before any
/// declaration existed.
///
/// An entry still holding several tags separated by spaces declares its first, as
/// `skribisto_model::language::primary` reads it, when every one of them is
/// well formed. An entry with a word that cannot be a tag ("not a tag!") declares
/// nothing, whatever its first word is.
///
/// Well formed is all that can be asked: two or three letters are a language code
/// more often than not ("red" is Redi and "fox" the Formosan languages), so words
/// that happen to be shaped like tags are read as the tags they are, here as by
/// every other reader of the list. Nothing in the app writes such an entry: the
/// language field stores one tag an entry, and a list kept in one string by an
/// older file is split when it is loaded.
pub fn content_language_of(languages: &[String]) -> Option<LanguageTag> {
    let entry = languages.iter().find(|t| !t.trim().is_empty())?;
    let mut tags = entry.split_whitespace().map(LanguageTag::parse);
    let first = tags.next()?.ok()?;
    tags.all(|t| t.is_ok()).then_some(first)
}

struct Entry {
    doc: Rc<OpenDoc>,
    refs: usize,
}

/// Every open item's resolved language tags, valid for one structural
/// fingerprint — recomputed whenever that fingerprint moves.
type LangCache = (LangFingerprint, HashMap<u64, Vec<String>>);

/// How many closed documents keep their typing history.
///
/// Obsidian's precedent — it remembers "the last 20 files" — and VS Code's is a
/// 20 MB budget rather than a count. A count is the honest unit here: what is
/// retained is a whole `OpenDoc`, whose cost is dominated by its rope and its
/// own undo stack, and neither is something this layer can measure cheaply.
///
/// Not a setting. The number nobody would tune is a worse knob than the one
/// switch that matters, which is whether to remember at all.
const REMEMBERED_CAPACITY: usize = 20;

struct Inner {
    open: RefCell<HashMap<u64, Entry>>,
    /// Documents whose last tab closed, newest first, kept so reopening one
    /// restores the typing history that was in it.
    ///
    /// The alternative — dropping the document with its tab — is what Bear does,
    /// and its forum is the loudest source of data-loss reports in this market:
    /// *"if you accidentally back out of the note and return to it, there's no
    /// way for you to undo whatever changes you made"*. VS Code and Obsidian both
    /// switched to remembering, and the reasoning VS Code gave is exactly this
    /// application's case — it is *"very useful if you limit the number of open
    /// editors"*, and closing a tab here is casual navigation rather than the
    /// deliberate "I am done with this document" of a word processor.
    ///
    /// Handing one back is gated on the stored prose still being what the
    /// document last wrote; see [`OpenDocsStore::open`].
    remembered: RefCell<std::collections::VecDeque<(u64, Rc<OpenDoc>)>>,
    /// Whether to remember at all — `editor.restore_undo_on_reopen`.
    ///
    /// VS Code shipped this feature without a switch and added one a month
    /// later, *"because not everyone wanted this new feature"*. Taking that
    /// lesson rather than re-learning it.
    remember_history: Cell<bool>,
    app_ctx: Rc<AppContext>,
    /// Reactive read handle re-pointed at an item to fetch its `(role, sub_role)`.
    item_probe: SingleBinderItem,
    /// Aggregate "an edit happened" counter shared by every open doc.
    edited: Signal<u64>,
    /// Bumped each time [`OpenDocsStore::rebuild`] replaces a document, after the swap,
    /// so a holder of an id (the Scratchpad dock) re-peeks it then rather than polling.
    rebuilt: Signal<u64>,
    /// The spell-check engine, set once by `App`. `None` until then (headless tests, or before
    /// the first project loads) — every attach is then a no-op, so opening still works.
    spell: RefCell<Option<SpellcheckService>>,
    /// The custom replacement lexicon, set once by `App` on the same footing as
    /// `spell`. `None` until then, and then every attach is a no-op — a headless
    /// test opens documents that simply never expand anything.
    text_replacements: RefCell<Option<TextReplacementRulesViewModel>>,
    /// The project's story bible names to set in italics, handed to every session
    /// beside the lexicon. `None` until the session installs it.
    italic_names: RefCell<Option<crate::mentions::ItalicNamesSource>>,
    /// The comments view-model, installed once per window and handed to every
    /// document as it opens (mirroring `text_replacements`).
    comments: RefCell<Option<crate::comments::CommentsViewModel>>,
    /// The footnotes view-model, installed once per window and handed to every
    /// document as it opens (mirroring `comments`).
    /// The installed footnotes view-model, owned here on purpose: it must outlive
    /// any single window, or closing the second window on a `Work` would take the
    /// first one's footnotes with it. What keeps that from being a leak is the
    /// other edge — see [`WeakOpenDocsStore`].
    footnotes: RefCell<Option<crate::footnotes::FootnotesViewModel>>,
    /// What each footnote label's marker prints, project-wide.
    ///
    /// Held here rather than resolved per document because the number is a fact
    /// about the **manuscript**: a scene citing a note first introduced two
    /// chapters earlier must draw that note's number, which nothing inside the
    /// scene's own document knows. Remembered so a document opened later is seeded
    /// on the way in — without that a tab opened mid-session would print raw
    /// labels (`fn7`) into the writer's prose while the tabs opened at load time
    /// showed proper numbers.
    footnote_markers: RefCell<std::collections::HashMap<String, String>>,
    /// The squiggle colour, resolved from a theme role by `App` (updated on theme change).
    squiggle: Cell<Color>,
    /// The open project, for resolving each item's effective language (its own tag, else
    /// the Work's). Set by `App` on `LoadWork`/`NewWork`.
    work_id: Cell<Option<u64>>,
    work_lang: RefCell<Vec<String>>,
    /// Where this project's image bytes live, resolved afresh at each ask, since it moves
    /// with the project ([`OpenDocsStore::set_media_dir_resolver`]). Tier 2, beside
    /// `work_id`: two Works open at once have different media directories, and a document
    /// loaded against the wrong one shows blanks.
    media_dir_resolver: RefCell<Option<Rc<dyn Fn() -> std::path::PathBuf>>>,
    /// The open project's punctuation rules, pushed down to every session on
    /// change and to each newly-opened document. `None` until resolved.
    punctuation: RefCell<Option<SmartPunctuationFlags>>,
    /// The document backend every document of this project is built in.
    ///
    /// One event hub and one thread for the whole project, instead of one of
    /// each per document. A container stream opens a document per prose field of
    /// every row, so on a book-length manuscript that was more than a hundred
    /// OS threads to display one book. Tier 2 by construction: the store is
    /// per open `Work`, so its backend is too, and every document in it dies
    /// with the project.
    doc_backend: teksilo::text_document::DocumentBackend,
    /// The memoised [`language_map`](OpenDocsStore::with_language_map), with the binder
    /// [fingerprint](LangFingerprint) it was built from.
    ///
    /// The uncached call fetched and cloned every `BinderItem` in the project to build
    /// the whole map at once. `open()` attaches spell-check to each
    /// freshly-built doc, so a container stream opening one document per row paid that
    /// whole-project walk once per row — O(rows × items). Cached, the walk happens once
    /// per structural change instead.
    lang_cache: RefCell<Option<LangCache>>,
}

/// What the cached language map is keyed on: the open work, its default language, and
/// every binder item id.
///
/// Creates and removals change the id sequence, so both drop the cache. Order is folded in
/// too, which is now *conservative* rather than load-bearing: an item's language no longer
/// depends on its neighbours (`skribisto_model::language::tags_in_binder` resolves an item's
/// own tag, else the Work's), so a pure reorder cannot change any answer. It stays in the
/// hash because a reorder is rare and cheap to over-invalidate, and because dropping it
/// would buy a subtle dependency on the resolver never regaining a positional rule.
///
/// Deliberately *not* covered: an item's own `dict_language` changing in place, which leaves
/// the id sequence identical. Detecting that here would mean re-reading every item — exactly
/// the cost this exists to avoid — so it is caught from the other side instead, by
/// [`OpenDocsStore::wire`]'s subscription to the `BinderItem::Updated` event. Shape is
/// fingerprinted; in-place fields are pushed. Between them the cache has no blind spot —
/// including "Apply to children", which writes `dict_language` on every descendant through
/// that same event.
type LangFingerprint = u64;

/// Fingerprint the inputs the language map is derived from that are cheap to read:
/// the work, its default language, and the ordered item ids of every binder.
fn fingerprint_of(
    work_id: Option<u64>,
    work_lang: &[String],
    shape: &[Vec<u64>],
) -> LangFingerprint {
    let mut hasher = DefaultHasher::new();
    work_id.hash(&mut hasher);
    work_lang.hash(&mut hasher);
    shape.hash(&mut hasher);
    hasher.finish()
}

/// The app-wide store of open documents (cheap `Rc` handle, shared by clone).
#[derive(Clone)]
pub struct OpenDocsStore {
    inner: Rc<Inner>,
}

/// An [`OpenDocsStore`] handle that does not keep the store alive.
///
/// **For a view-model the store installs on itself.** The store is Tier 2, one per
/// open `Work`, and it holds the feature view-models a window hands it so that
/// every document it opens can be given a door to them. A view-model that held the
/// store back closed an `Rc` ring nothing could break: the store, its
/// `DocumentBackend` (and that backend's event-pump thread), its comment and spell
/// handles and everything left in its map stayed resident for the life of the
/// process, once per project the writer opened.
///
/// The store owns; the view-model borrows. Which way round matters, and the other
/// way was tried: giving the *store* the weak handle broke a second window, because
/// the view-model is per window and closing either one took the installed handle
/// with it, leaving the surviving window's documents without a door.
///
/// [`upgrade`](Self::upgrade) answers `None` once the `Work` is closed, which every
/// caller already had to handle for the frames before a window installs anything.
#[derive(Clone)]
pub struct WeakOpenDocsStore {
    inner: std::rc::Weak<Inner>,
}

impl WeakOpenDocsStore {
    /// The store, if its `Work` is still open.
    pub fn upgrade(&self) -> Option<OpenDocsStore> {
        self.inner.upgrade().map(|inner| OpenDocsStore { inner })
    }
}

impl OpenDocsStore {
    /// The project's shared document backend.
    ///
    /// **Every document this project opens belongs in it.** A bare
    /// `TextDocument::new()` mints its own event hub and its own OS thread to
    /// drain it, and keeps both for as long as the document lives — which for a
    /// comment or footnote body is the life of the project. Documents built here
    /// share one hub and one thread, and keep their own store and undo stack.
    pub fn backend(&self) -> teksilo::text_document::DocumentBackend {
        self.inner.doc_backend.clone()
    }

    /// A handle that does not keep this store alive. See [`WeakOpenDocsStore`].
    pub fn downgrade(&self) -> WeakOpenDocsStore {
        WeakOpenDocsStore {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// Resolve the open project's media directory with `resolve` each time it is asked for,
    /// rather than once.
    ///
    /// Set when a Work opens, before any document is built: an image's bytes are resolved
    /// as its document loads, so a document created before this is known shows every
    /// picture as a correctly-sized blank.
    ///
    /// The directory moves with the project: a new folder project's first save makes the
    /// folder whose `assets/` it lives in from then on, and a Save As can move it again.
    /// Resolved once when the Work opened, it kept naming the directory the project had
    /// then, so a picture inserted or imported afterwards was written where no save reads
    /// and dropped by the next one (`crate::media_paths::project_media_dir`).
    pub fn set_media_dir_resolver(&self, resolve: impl Fn() -> std::path::PathBuf + 'static) {
        *self.inner.media_dir_resolver.borrow_mut() = Some(Rc::new(resolve));
    }

    /// The open project's media directory, or an empty path until a Work has set its
    /// resolver.
    pub fn media_dir(&self) -> std::path::PathBuf {
        // Cloned out before it runs: the resolver reads the store, and holding this borrow
        // across it would make any path back into this store a double borrow.
        let resolver = self.inner.media_dir_resolver.borrow().clone();
        resolver.map(|resolve| resolve()).unwrap_or_default()
    }

    /// Where a document this store builds fetches its pictures: the resolver itself, so
    /// the document follows the project wherever it moves while it is open.
    fn image_source(&self) -> crate::shared::images::ImageSource {
        match self.inner.media_dir_resolver.borrow().clone() {
            Some(resolve) => crate::shared::images::ImageSource::following(resolve),
            None => crate::shared::images::ImageSource::at(std::path::PathBuf::new()),
        }
    }

    pub fn new(app_ctx: Rc<AppContext>) -> Self {
        Self {
            inner: Rc::new(Inner {
                open: RefCell::new(HashMap::new()),
                doc_backend: teksilo::text_document::DocumentBackend::new(),
                remembered: RefCell::new(std::collections::VecDeque::new()),
                remember_history: Cell::new(true),
                item_probe: SingleBinderItem::new(app_ctx.clone()),
                app_ctx,
                edited: Signal::new(0),
                rebuilt: Signal::new(0),
                spell: RefCell::new(None),
                text_replacements: RefCell::new(None),
                italic_names: RefCell::new(None),
                comments: RefCell::new(None),
                footnotes: RefCell::new(None),
                footnote_markers: RefCell::new(std::collections::HashMap::new()),
                // A sensible default until `App` resolves the theme's error role.
                squiggle: Cell::new(Color::rgb(202, 66, 60)),
                work_id: Cell::new(None),
                work_lang: RefCell::new(Vec::new()),
                media_dir_resolver: RefCell::new(None),
                punctuation: RefCell::new(None),
                lang_cache: RefCell::new(None),
            }),
        }
    }

    /// Install the spell-check engine (once, from `App`). Until this is set, spell attaches are
    /// no-ops and the app behaves exactly as before spell-check existed.
    pub fn set_spellcheck(&self, spell: SpellcheckService) {
        *self.inner.spell.borrow_mut() = Some(spell);
    }

    /// Install the comments view-model and seed every already-open document.
    ///
    /// Seeding the open ones matters: the store is populated before `App` finishes
    /// wiring, so a document opened by workspace restore would otherwise show no
    /// comment highlights until it was closed and reopened.
    pub fn set_comments(&self, vm: crate::comments::CommentsViewModel) {
        // Hand it the way back, weakly, so the bodies it opens go into this
        // project's backend rather than each minting a hub and a thread of its own.
        vm.attach_docs(self.downgrade());
        *self.inner.comments.borrow_mut() = Some(vm.clone());
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        for doc in docs {
            doc.attach_comments(vm.clone());
        }
    }

    /// Install the footnotes view-model and seed every already-open document.
    ///
    /// The back-fill matters for the same reason `set_comments`' does: a project
    /// restoring its remembered tabs has documents open before `App` finishes
    /// wiring, and one built before this would carry no footnote door at all —
    /// no insertion, no navigation — until it was closed and reopened.
    pub fn set_footnotes(&self, vm: crate::footnotes::FootnotesViewModel) {
        *self.inner.footnotes.borrow_mut() = Some(vm.clone());
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        for doc in docs {
            doc.attach_footnotes(vm.clone());
        }
    }

    /// The installed footnotes view-model, if `App` has wired one.
    ///
    /// The project-wide handle, reachable **without an open document** — which is
    /// what the insert command needs: it has to tell "no project" apart from "no
    /// caret", and resolving through some document's binding collapses the two.
    pub fn footnotes(&self) -> Option<crate::footnotes::FootnotesViewModel> {
        self.inner.footnotes.borrow().clone()
    }

    /// Tell every open document what each footnote label's marker prints, and
    /// remember it for the documents opened next.
    ///
    /// Presentation only and never serialised: the number lives nowhere on disk
    /// because it is derived from where the reference sits, and a stored number
    /// would be wrong the first time a chapter moved.
    pub fn set_footnote_markers(&self, markers: std::collections::HashMap<String, String>) {
        *self.inner.footnote_markers.borrow_mut() = markers.clone();
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        for doc in docs {
            doc.set_footnote_markers(&markers);
        }
    }

    /// Every item id with a document currently open.
    ///
    /// For the footnotes model's live-edit gate, which asks each open document
    /// which notes it references before deciding whether the whole manuscript
    /// needs renumbering.
    pub fn open_item_ids(&self) -> Vec<u64> {
        self.inner.open.borrow().keys().copied().collect()
    }

    /// The installed comments view-model, if `App` has wired one.
    ///
    /// The project-wide handle, reachable **without an open document**. Callers that
    /// need to watch the comment store for a page that currently has no commentable
    /// surface — an empty container's stream, before any row exists — must come
    /// through here: resolving the view-model via some row's binding answers `None`
    /// on exactly the pages that need it most, and a caller that gives up at that
    /// point never subscribes at all.
    pub fn comments(&self) -> Option<crate::comments::CommentsViewModel> {
        self.inner.comments.borrow().clone()
    }

    /// Install the custom replacement lexicon (once, from `App`), and give it to
    /// every document already open.
    ///
    /// The back-fill matters: `App::build` installs this after the store exists,
    /// and a project restoring its remembered tabs can have opened documents by
    /// then. Without it those tabs would silently never expand anything until
    /// they were closed and reopened.
    pub fn set_text_replacements(&self, vm: TextReplacementRulesViewModel) {
        *self.inner.text_replacements.borrow_mut() = Some(vm.clone());
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        let italic = self.inner.italic_names.borrow().clone();
        for doc in docs {
            doc.attach_replacements(&vm);
            if let Some(names) = &italic {
                doc.set_italic_names(names);
            }
        }
    }

    /// Install the story bible's names to set in italics (once, from the Work's
    /// session), and give them to every document already open, as
    /// [`set_text_replacements`](Self::set_text_replacements) does for the lexicon.
    pub fn set_italic_names(&self, names: crate::mentions::ItalicNamesSource) {
        *self.inner.italic_names.borrow_mut() = Some(names.clone());
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        for doc in docs {
            doc.set_italic_names(&names);
        }
    }

    /// Subscribe the cached language map to the edits its
    /// [fingerprint](LangFingerprint) cannot see.
    ///
    /// The fingerprint covers the binder's *shape*, so a create, a removal or a move
    /// invalidates the map on its own. An item's own `dict_language` or `sub_role`
    /// changing in place leaves that shape byte-for-byte identical, and re-reading every
    /// item to notice is the very cost the cache exists to avoid — so the entity event
    /// pushes it instead. `BinderItem::Updated` covers both: the Inspector's language
    /// pill writes `dict_language` through it, and a Promote rewrites `sub_role` through
    /// it.
    ///
    /// Call from `build`, on **every** build. `BuildContext::subscribe_event` scopes a
    /// subscription to the widget's current build and drops it on the next, so a
    /// "subscribe once" guard would make the store go deaf the first time `App` rebuilt;
    /// re-subscribing cannot duplicate, because the old callback is already gone.
    ///
    /// The closure may hold the store by value — unlike the stream view-model's, this
    /// subscription is owned by the widget tree, not by the thing it captures, so there
    /// is no `Rc` cycle to close.
    pub fn wire(&self, ctx: &mut BuildContext) {
        let me = self.clone();
        ctx.subscribe_event(
            Origin::DirectAccess(DirectAccessEntity::BinderItem(EntityEvent::Updated)),
            move |_event: &Event| me.invalidate_language_cache(),
        );
    }

    /// Set the squiggle colour (a theme error role, resolved by `App`). Re-attaches only when
    /// the colour actually changed (a theme switch) — `App` calls this on every rebuild, so an
    /// unconditional re-attach would be needless churn.
    pub fn set_squiggle_color(&self, color: Color) {
        if self.inner.squiggle.get() != color {
            self.inner.squiggle.set(color);
            self.attach_all();
        }
    }

    /// Show or hide anchored comments across every open document — Tools ▸ Comments.
    ///
    /// Writes the view-model's own flag first (the margin binds it and rebuilds), then
    /// walks the open documents' highlight layers so the marks in the prose go with it.
    /// One door for both halves: two callers setting them separately is how a margin
    /// with no cards ends up beside prose that is still washed ochre.
    ///
    /// The layers are deactivated, never dropped — they keep folding edits into their
    /// anchors while hidden, so showing again does not resurrect stale offsets.
    pub fn set_comments_visible(&self, visible: bool) {
        if let Some(vm) = self.inner.comments.borrow().clone() {
            vm.set_visible(visible);
        }
        for entry in self.inner.open.borrow().values() {
            if let Some(s) = entry.doc.comments_main() {
                s.set_active(visible);
            }
            if let Some(s) = entry.doc.comments_synopsis() {
                s.set_active(visible);
            }
        }
    }

    // There is no `set_synopsis_visible` here any more. It used to mirror one
    // global "is the synopsis pane shown" setting into every open doc's spell
    // session; that stopped being the right question once the synopsis could
    // also be folded away per tab (Side placement) and toggled per window
    // (distraction-free). "May this session sleep?" is now answered by counting
    // the views that actually show it — see `OpenDoc::acquire_synopsis_viewer`,
    // held by the mounted pane itself.
    /// Point the store at the open project's default language, for the effective-language
    /// resolution. Called on `LoadWork`/`NewWork`; does not itself re-attach (the caller pairs
    /// it with [`attach_all`](Self::attach_all) once personal words are also loaded).
    pub fn set_project_language(&self, work_id: Option<u64>, work_lang: Vec<String>) {
        self.inner.work_id.set(work_id);
        *self.inner.work_lang.borrow_mut() = work_lang;
        // A different project (or default language) resolves every item differently.
        self.invalidate_language_cache();
    }

    /// This store's own open Work, if any — the `work_id` `set_project_language` last set.
    /// Exposed so a caller holding only an `OpenDocsStore` (e.g. [`LanguagePillField`](crate::spellcheck::language_pill_field::LanguagePillField))
    /// can scope its own `SpellcheckService` calls (`is_muted`/`set_muted`/`build_checker`) to
    /// *this* window's Work rather than guessing or reaching for a process-wide fallback.
    pub fn work_id(&self) -> Option<u64> {
        self.inner.work_id.get()
    }

    /// Set the open project's punctuation rules and push them to every open
    /// document at once.
    ///
    /// Called from an effect over the project's `SmartPunctuation` row, so a
    /// switch flipped in Settings reaches the scene the writer is looking at
    /// without reopening it. Idempotent — each session compares before
    /// recompiling.
    pub fn set_punctuation(&self, flags: Option<SmartPunctuationFlags>) {
        *self.inner.punctuation.borrow_mut() = flags.clone();
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        // Collected first, then pushed outside the borrow: a session recompile
        // must not run while the map is borrowed.
        for doc in docs {
            doc.set_punctuation(flags.clone());
        }
    }

    /// Re-attach the spell-checker to **every** open document — the single path for install,
    /// remove, mute, language-change, focus-regain, and theme change. Recomputes each item's
    /// effective language through the same resolver search uses.
    pub fn attach_all(&self) {
        let color = self.inner.squiggle.get();
        // Belt and braces. [`wire`](Self::wire) already drops the map when an item's
        // language changes, but every language edit also funnels through here, and
        // `attach_all` is rare enough that re-resolving costs nothing. It also keeps a
        // store that was never wired (a headless test) correct.
        self.invalidate_language_cache();
        let work_lang = self.inner.work_lang.borrow().clone();
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        // Resolve every doc's tags under one borrow of the map, then attach outside it.
        let attachments: Vec<(Rc<OpenDoc>, Vec<String>)> = self.with_language_map(|map| {
            docs.into_iter()
                .map(|doc| {
                    let tags = map
                        .get(&doc.item_id)
                        .cloned()
                        .unwrap_or_else(|| work_lang.clone());
                    (doc, tags)
                })
                .collect()
        });
        let work_id = self.inner.work_id.get();
        // Language first, and NOT behind the spell check below: replace-while-typing
        // folds case through the document's language, and a writer with no
        // dictionary installed still gets their lexicon. Spell-check is the
        // feature that needs an engine; this one only needs the tag.
        let punctuation = self.inner.punctuation.borrow().clone();
        for (doc, tags) in &attachments {
            doc.set_language(tags);
            doc.set_replacement_locale(tags);
            // Pushed here too, not only from `set_punctuation`: a document
            // opened after the settings resolved would otherwise never hear
            // about them and would silently substitute nothing.
            doc.set_punctuation(punctuation.clone());
        }
        let Some(spell) = self.inner.spell.borrow().clone() else {
            return;
        };
        for (doc, tags) in attachments {
            doc.attach_spell(&spell, &tags, color, work_id);
        }
    }

    /// Attach the spell-checker to one freshly-built doc (on open / rebuild).
    fn attach_one(&self, doc: &Rc<OpenDoc>) {
        // The language first and unconditionally: it needs neither an engine nor a
        // lexicon, and an editor built from this doc reads it on its first layout.
        doc.set_language(&self.language_for(doc.item_id));
        // Comments first and unconditionally: unlike spell-check it needs no
        // engine and no installed dictionary, so a freshly-opened document must
        // re-anchor its threads even in a project with nothing else configured.
        if let Some(vm) = self.inner.comments.borrow().clone() {
            doc.attach_comments(vm);
        }
        // Footnotes on the same footing, and before the markers below: the door
        // is what an editor built from this doc reaches for when the writer asks
        // to insert one.
        if let Some(vm) = self.footnotes() {
            doc.attach_footnotes(vm);
        }
        // Before anything can paint: a marker map that does not yet know this
        // document's labels renders each one as its raw label, and the writer sees
        // `fn7` in their prose until something else forces a relayout.
        doc.set_footnote_markers(&self.inner.footnote_markers.borrow());
        // The replacement lexicon first, and outside the spell early-return: the
        // two features are independent, and a project with no dictionary
        // installed must still expand its own shorthand.
        if let Some(vm) = self.inner.text_replacements.borrow().clone() {
            doc.attach_replacements(&vm);
            if let Some(names) = self.inner.italic_names.borrow().as_ref() {
                doc.set_italic_names(names);
            }
            doc.set_replacement_locale(&self.language_for(doc.item_id));
            // The project's punctuation rules too, and for the same reason the
            // locale is set here: this is the path a doc opened *after* the
            // project loaded takes, and it does not go through `attach_all`.
            // Without this a scene opened mid-session substituted nothing at
            // all, while the scenes already open when the project loaded did —
            // the kind of split behaviour that reads as the feature being flaky.
            doc.set_punctuation(self.inner.punctuation.borrow().clone());
        }
        let Some(spell) = self.inner.spell.borrow().clone() else {
            return;
        };
        // A freshly opened doc has no viewer yet, so its synopsis session starts
        // asleep and never eagerly tokenises a (possibly huge) synopsis nobody is
        // looking at. The first mounted view that shows it wakes it — see
        // `OpenDoc::acquire_synopsis_viewer`.
        if let Some(s) = doc.spell_synopsis() {
            s.set_active(doc.synopsis_viewers.get() > 0);
        }
        // The scratchpad the same way, when a remembered doc comes back with one built.
        if let Some(s) = doc.spell_scratchpad() {
            s.set_active(doc.scratchpad_viewers.get() > 0);
        }
        let tags = self.language_for(doc.item_id);
        doc.attach_spell(
            &spell,
            &tags,
            self.inner.squiggle.get(),
            self.inner.work_id.get(),
        );
    }

    /// Every distinct language tag the open project actually uses — the union across every
    /// item's effective list plus the Work's default. Drives the post-open missing-dictionary
    /// scan (Step 10).
    pub fn project_languages(&self) -> std::collections::BTreeSet<String> {
        let mut out: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        self.with_language_map(|map| {
            for list in map.values() {
                out.extend(skribisto_model::language::all(list).map(str::to_string));
            }
        });
        out.extend(
            skribisto_model::language::all(&self.inner.work_lang.borrow()).map(str::to_string),
        );
        out
    }

    /// The language one item is written in, for a surface that shows its text
    /// without an [`OpenDoc`]: a comment card, a footnote, an earlier version. The
    /// same resolution as [`OpenDoc::content_language`], read once.
    pub fn item_language(&self, item_id: u64) -> Option<LanguageTag> {
        content_language_of(&self.language_for(item_id))
    }

    /// The project's own language, for text whose item no longer exists (a removed
    /// row read back on the Timeline).
    pub fn project_language(&self) -> Option<LanguageTag> {
        content_language_of(&self.inner.work_lang.borrow())
    }

    /// The effective language list of one item (its own tag, else the Work's), for the
    /// Inspector's placeholder. Falls back to the Work's default.
    pub fn effective_language(&self, item_id: u64) -> Vec<String> {
        self.language_for(item_id)
    }

    /// One item's effective language list, read through the cached map.
    /// [`language_for`](Self::language_for), for tests.
    #[cfg(test)]
    pub(crate) fn language_for_test(&self, item_id: u64) -> Vec<String> {
        self.language_for(item_id)
    }

    fn language_for(&self, item_id: u64) -> Vec<String> {
        self.with_language_map(|map| map.get(&item_id).cloned())
            .unwrap_or_else(|| self.inner.work_lang.borrow().clone())
    }

    /// Drop the cached language map, forcing the next read to re-resolve from the items.
    ///
    /// For the edits the fingerprint cannot see — an item's own `dict_language` or
    /// `sub_role` changing in place. See [`LangFingerprint`].
    fn invalidate_language_cache(&self) {
        *self.inner.lang_cache.borrow_mut() = None;
    }

    /// Run `f` against the project's language map, rebuilding it first if the binder's
    /// shape changed since it was cached.
    ///
    /// Passes the map by reference rather than returning it: a clone would be one
    /// `String` allocation per item on every call, which is most of what the cache is
    /// here to avoid.
    fn with_language_map<R>(&self, f: impl FnOnce(&HashMap<u64, Vec<String>>) -> R) -> R {
        let shape = self.binder_shape();
        let fingerprint = fingerprint_of(
            self.inner.work_id.get(),
            &self.inner.work_lang.borrow(),
            &shape,
        );
        let fresh = matches!(&*self.inner.lang_cache.borrow(), Some((fp, _)) if *fp == fingerprint);
        if !fresh {
            // Build before taking the cache's mutable borrow — the build reads the
            // backend, never the cache.
            let map = self.build_language_map(&shape);
            *self.inner.lang_cache.borrow_mut() = Some((fingerprint, map));
        }
        let cache = self.inner.lang_cache.borrow();
        match &*cache {
            Some((_, map)) => f(map),
            // Unreachable: just filled above. Total rather than `expect`.
            None => f(&HashMap::new()),
        }
    }

    /// The open project's binder item ids, per binder, in document order.
    ///
    /// The cheap half of language resolution: ids only — no `BinderItem` is fetched or
    /// cloned — which is what makes it affordable to check on every read.
    fn binder_shape(&self) -> Vec<Vec<u64>> {
        let Some(work_id) = self.inner.work_id.get() else {
            return Vec::new();
        };
        let ctx = &*self.inner.app_ctx;
        work_commands::get_work_relationship(ctx, &work_id, &WorkRelationshipField::Binders)
            .unwrap_or_default()
            .into_iter()
            .map(|binder_id| {
                binder_commands::get_binder_relationship(
                    ctx,
                    &binder_id,
                    &BinderRelationshipField::BinderItems,
                )
                .unwrap_or_default()
            })
            .collect()
    }

    /// The effective language tag list of every item in the open project, resolved through the
    /// **shared** `skribisto_model::language` rule (an item's own tag, else the Work's) so
    /// spell-check and search never disagree about what language a scene is in.
    ///
    /// The expensive half: one `BinderItem` fetched and cloned per item. Called only when
    /// [`binder_shape`](Self::binder_shape) says the project changed.
    fn build_language_map(&self, shape: &[Vec<u64>]) -> HashMap<u64, Vec<String>> {
        let mut map = HashMap::new();
        if self.inner.work_id.get().is_none() {
            return map;
        }
        let work_lang = self.inner.work_lang.borrow().clone();
        let ctx = &*self.inner.app_ctx;
        for item_ids in shape {
            // Only the fields the resolver reads. Order is irrelevant to the resolver now
            // (each item answers for itself), but relationship order is what we get anyway.
            let items: Vec<BinderItem> = binder_item_commands::get_binder_item_multi(ctx, item_ids)
                .unwrap_or_default()
                .into_iter()
                .flatten()
                .map(|dto| BinderItem {
                    id: dto.id,
                    sub_role: dto.sub_role.clone(),
                    dict_language: dto.dict_language.clone(),
                    ..Default::default()
                })
                .collect();
            skribisto_model::language::tags_in_binder(&work_lang, &items, &mut map);
        }
        map
    }

    /// The aggregate edit signal — bind the debounced autosave to it.
    pub fn edited_any(&self) -> Signal<u64> {
        self.inner.edited.clone()
    }

    /// Look up an **already-open** doc without changing its reference count — for a
    /// read-only consumer (the status-bar word count) that must not perturb the
    /// open/release lifecycle the editor panes own. `None` if the item isn't open.
    pub fn peek(&self, item_id: u64) -> Option<Rc<OpenDoc>> {
        self.inner
            .open
            .borrow()
            .get(&item_id)
            .map(|e| e.doc.clone())
    }

    /// Open item `item_id`, building its [`OpenDoc`] the first time and reusing it
    /// (bumping the refcount) thereafter. `None` if the item can't be read.
    pub fn open(&self, item_id: u64) -> Option<Rc<OpenDoc>> {
        if let Some(entry) = self.inner.open.borrow_mut().get_mut(&item_id) {
            entry.refs += 1;
            return Some(entry.doc.clone());
        }
        // Resolve `(role, sub_role)` via the reactive single (Layer A), then load
        // the allowed content rows.
        self.inner.item_probe.set_id(Some(item_id));
        let item = self.inner.item_probe.dto()?;

        // A remembered document comes back only if it still describes the text
        // that is actually stored, and only if the item is still the same shape.
        //
        // Both halves matter. Prose can move while a tab is closed — an undo, a
        // Replace All, another window — and handing back the old buffer would
        // resurrect text the writer had already taken away, with its history
        // intact to make it look deliberate. And `promote` retypes an item in
        // place, so a document built for the old `(role, sub_role)` may hold a
        // field the new type has no room for.
        if let Some(doc) = self.take_remembered(item_id)
            && doc.role == item.role
            && doc.sub_role == item.sub_role
            && doc.agrees_with_store()
        {
            doc.trashed.set(!item.activated);
            doc.tags.set(item.tags.clone());
            self.inner.open.borrow_mut().insert(
                item_id,
                Entry {
                    doc: doc.clone(),
                    refs: 1,
                },
            );
            self.attach_one(&doc);
            return Some(doc);
        }
        // A remembered document that failed either check has already been taken
        // out of the pool by the `if let` above and is dropped here — deliberately.
        // Rebuilding from the rows below is the right answer, and putting it back
        // would only offer the same wrong document again next time.

        let contents = self.load_contents(item_id, &item.role, &item.sub_role);
        let doc = Rc::new(OpenDoc::build_in(
            &self.inner.app_ctx,
            &self.inner.doc_backend,
            item_id,
            &item.role,
            &item.sub_role,
            &contents,
            self.inner.edited.clone(),
            self.image_source(),
        ));
        // Seed the trash state (a trashed item can be opened from the trash dock).
        doc.trashed.set(!item.activated);
        doc.tags.set(item.tags.clone());
        self.inner.open.borrow_mut().insert(
            item_id,
            Entry {
                doc: doc.clone(),
                refs: 1,
            },
        );
        self.attach_one(&doc);
        Some(doc)
    }

    /// Build `doc`'s scratchpad if it has none yet, and hand it back. `None` for an item
    /// whose type carries no scratchpad.
    ///
    /// The one door to a scratchpad: [`OpenDoc::build_in`] never builds it, so a stream
    /// row or a corkboard card does not pay for a document nobody shows there. It re-reads
    /// the row by `(item, role)` rather than trusting what the doc was opened with, since
    /// the scratchpad may have been written (a merge folding one in, another window)
    /// after the doc was built. The field gets what every other prose field gets on open:
    /// its images registered, a spell session in the item's language (asleep until a view
    /// shows it), and a replace-while-typing session with the project's locale and
    /// punctuation rules. Not a comment layer and not the footnote markers: a scratchpad
    /// is the writer's own notes, not the text either of them belongs to.
    pub fn ensure_scratchpad(&self, doc: &Rc<OpenDoc>) -> Option<Rc<ProseField>> {
        if let Some(field) = doc.scratchpad() {
            return Some(field);
        }
        if !doc.carries_scratchpad() {
            return None;
        }
        let existing = self
            .load_contents(doc.item_id, &doc.role, &doc.sub_role)
            .into_iter()
            .find(|c| c.role == ContentRole::ScratchpadText);
        let field = prose_field(
            &self.inner.app_ctx,
            &self.inner.doc_backend,
            doc.item_id,
            ContentRole::ScratchpadText,
            existing.as_ref(),
        );
        let media_dir = doc
            .images()
            .map(|images| images.media_dir())
            .unwrap_or_else(|| self.media_dir());
        let djot = field.doc.to_djot().unwrap_or_default();
        crate::shared::images::register_referenced(&field.doc, &djot, &media_dir);
        let field = doc.install_scratchpad(field);

        let tags = self.language_for(doc.item_id);
        if let Some(vm) = self.inner.text_replacements.borrow().clone() {
            // Idempotent for the fields that already have theirs.
            doc.attach_replacements(&vm);
            if let Some(names) = self.inner.italic_names.borrow().as_ref() {
                doc.set_italic_names(names);
            }
        }
        doc.set_replacement_locale(&tags);
        doc.set_punctuation(self.inner.punctuation.borrow().clone());
        if let Some(spell) = self.inner.spell.borrow().clone() {
            doc.attach_spell_scratchpad(
                &spell,
                &tags,
                self.inner.squiggle.get(),
                self.inner.work_id.get(),
            );
        }
        Some(field)
    }

    /// Rebuild `item_id`'s document **in place**, keeping its reference count.
    ///
    /// An `OpenDoc`'s fields are decided once, at construction, from the constraint
    /// matrix for the item's `(role, sub_role)`. A Promote rewrites that type, so every
    /// cached doc for it is now wrong — it may hold a prose field the new type has no
    /// room for, or be missing one it now has. Releasing is not enough: while any other
    /// holder still references the entry, the stale doc stays in the map and the next
    /// `open()` hands it straight back.
    ///
    /// Returns the fresh doc, or `None` if the item isn't open (or can't be read).
    pub fn rebuild(&self, item_id: u64, stack: Option<u64>) -> Option<Rc<OpenDoc>> {
        // The item has been retyped; any remembered copy is built for the shape
        // it no longer has.
        self.forget(item_id);
        let old = self
            .inner
            .open
            .borrow()
            .get(&item_id)
            .map(|e| e.doc.clone())?;
        // A failed flush here is worse silently ignored than logged: the fresh doc
        // built below re-reads from the persisted `Content` rows, so whatever
        // didn't make it out of `old` is gone the moment this function returns —
        // there is no later retry. We still proceed with the rebuild regardless:
        // `old` is typed for the *previous* (role, sub_role), and a Promote already
        // committed the new one at the backend, so keeping the stale-typed doc
        // around is the worse of the two outcomes documented above.
        if let Err(e) = old.flush(stack) {
            eprintln!("open docs: rebuild flush failed for item {item_id}: {e}");
        }

        self.inner.item_probe.set_id(Some(item_id));
        let item = self.inner.item_probe.dto()?;
        let contents = self.load_contents(item_id, &item.role, &item.sub_role);
        let fresh = Rc::new(OpenDoc::build_in(
            &self.inner.app_ctx,
            &self.inner.doc_backend,
            item_id,
            &item.role,
            &item.sub_role,
            &contents,
            self.inner.edited.clone(),
            self.image_source(),
        ));
        if let Some(entry) = self.inner.open.borrow_mut().get_mut(&item_id) {
            entry.doc = fresh.clone();
        }
        self.attach_one(&fresh);
        // After the swap and the attach, so whoever re-peeks on it gets the fresh doc,
        // fully set up.
        self.inner
            .rebuilt
            .set(self.inner.rebuilt.get().wrapping_add(1));
        Some(fresh)
    }

    /// Bumped each time [`Self::rebuild`] has replaced a document (a Promote retyped its
    /// item). A view that holds an item's id rather than its `Rc<OpenDoc>` observes it
    /// to re-peek the document and notice the swap.
    pub fn rebuilt(&self) -> Signal<u64> {
        self.inner.rebuilt.clone()
    }

    /// Release one reference to `item_id`. On the **last** reference, flush the
    /// doc (persisting any unsaved edits) and evict it — unless the item is no
    /// longer in the store, in which case there is nothing to write back to and
    /// the doc is simply dropped (see [`Self::item_is_live`]).
    pub fn release(&self, item_id: u64, stack: Option<u64>) {
        let evicted = {
            let mut map = self.inner.open.borrow_mut();
            let Some(entry) = map.get_mut(&item_id) else {
                return;
            };
            entry.refs = entry.refs.saturating_sub(1);
            if entry.refs == 0 {
                map.remove(&item_id).map(|e| e.doc)
            } else {
                None
            }
        };
        if let Some(doc) = evicted {
            if !self.item_is_live(item_id) {
                return;
            }
            // The entry is already gone from `open` by this point (`map.remove`
            // above), so a failed flush here is a genuine, unrecoverable loss of
            // whatever was still unsaved — there is no live entry left to retry
            // against. Logging at least turns a silent loss into a diagnosable
            // one; see `flush_all`'s own note for the same trade-off at shutdown.
            if let Err(e) = doc.flush(stack) {
                eprintln!("open docs: release flush failed for item {item_id}: {e}");
            }
            self.remember(item_id, doc);
        }
    }

    /// Is `item_id` still a row in the store — i.e. is there anything for a
    /// write-back to land in?
    ///
    /// A released document is normally flushed on its way out, because the
    /// writer's last keystrokes may not have reached their `Content` rows yet.
    /// Two paths release a document whose rows are already **gone**, and for
    /// both of them a flush is not a rescue but an impossible write:
    ///
    /// * **Closing the project.** `close_work` tears the whole `Work` subtree
    ///   out of the store and only *queues* its `CloseWork` event; the window is
    ///   force-closed in the same dispatch, so that window's own `CloseWork`
    ///   subscriber (which would have dropped these documents un-flushed, the
    ///   close flow having already saved or discarded them) never runs. Its
    ///   `WindowTeardown` then releases every tab it held — against a `Work`
    ///   that no longer exists. Every field's `update_content` failed, one
    ///   `open docs: release flush failed for item N: updating content` per open
    ///   tab, on a *discard* the writer had explicitly asked for.
    /// * **Delete Forever.** `close_tab` already special-cases the hard-removal
    ///   path with a `flush: false`; this is the same fact, checked rather than
    ///   passed down, so a release that arrives by any other route is safe too.
    ///
    /// A store read, not a guess: the item table is an in-memory `HashMap`, so
    /// this costs a lookup, and "the row is gone" is exactly the question a
    /// write-back has to answer before attempting one.
    fn item_is_live(&self, item_id: u64) -> bool {
        matches!(
            binder_item_commands::get_binder_item(&self.inner.app_ctx, &item_id),
            Ok(Some(_))
        )
    }

    /// Keep a just-closed document's typing history, in case its tab comes back.
    ///
    /// Flushed first by the caller, so what is retained agrees with the store —
    /// which is the precondition [`open`](Self::open) re-checks before handing
    /// it back.
    fn remember(&self, item_id: u64, doc: Rc<OpenDoc>) {
        if !self.inner.remember_history.get() || !doc.has_history() {
            return;
        }
        let mut pool = self.inner.remembered.borrow_mut();
        pool.retain(|(id, _)| *id != item_id);
        pool.push_front((item_id, doc));
        // Oldest first: the far end of a session is the part nobody reaches for.
        while pool.len() > REMEMBERED_CAPACITY {
            pool.pop_back();
        }
    }

    /// Take `item_id`'s remembered document, if one is being kept.
    fn take_remembered(&self, item_id: u64) -> Option<Rc<OpenDoc>> {
        let mut pool = self.inner.remembered.borrow_mut();
        let i = pool.iter().position(|(id, _)| *id == item_id)?;
        pool.remove(i).map(|(_, doc)| doc)
    }

    /// Stop remembering `item_id` — its document describes text that has moved on.
    fn forget(&self, item_id: u64) {
        self.inner
            .remembered
            .borrow_mut()
            .retain(|(id, _)| *id != item_id);
    }

    /// Whether a closed tab's typing history is kept for its return
    /// (`editor.restore_undo_on_reopen`). Turning it off also drops whatever is
    /// already held, so the setting takes effect immediately rather than at the
    /// next close.
    pub fn set_remember_history(&self, remember: bool) {
        self.inner.remember_history.set(remember);
        if !remember {
            self.inner.remembered.borrow_mut().clear();
        }
    }

    /// How many closed documents are currently being remembered — for tests and
    /// diagnostics.
    pub fn remembered_count(&self) -> usize {
        self.inner.remembered.borrow().len()
    }

    /// Flush every open doc once (changed fields only). Returns the documents
    /// that could not be flushed — every other one is still flushed, since one
    /// bad write must not stop the rest from being saved — so the caller asking
    /// for the save can refuse to credit it with text that never arrived.
    pub fn flush_all(&self, stack: Option<u64>) -> Vec<FlushFailure> {
        let mut failures = Vec::new();
        let docs: Vec<Rc<OpenDoc>> = self
            .inner
            .open
            .borrow()
            .values()
            .map(|e| e.doc.clone())
            .collect();
        for doc in docs {
            // Keep flushing the rest even if one document fails — one bad write
            // must not stop every other open document from being saved too.
            if let Err(e) = doc.flush(stack) {
                eprintln!("open docs: flush_all failed for item {}: {e}", doc.item_id);
                failures.push(FlushFailure {
                    item_id: doc.item_id,
                    title: doc
                        .title
                        .as_ref()
                        .map(|t| t.value.get())
                        .unwrap_or_default(),
                    error: e.to_string(),
                });
            }
        }
        failures
    }

    /// Drop **all** open docs without flushing — for a project switch, where the
    /// outgoing work is already saved (or discarded) by the close/load flow.
    pub fn clear(&self) {
        self.inner.open.borrow_mut().clear();
        // A different project's items are addressed by the same `EntityId`s —
        // `load_work` re-mints them — so a remembered document from the outgoing
        // Work would be handed to whatever happens to share its id.
        self.inner.remembered.borrow_mut().clear();
        // The incoming project re-resolves from scratch; don't hold the old map's
        // strings until then.
        self.invalidate_language_cache();
    }

    /// Reload only the docs among `item_ids` that are **currently open**, discarding
    /// their live edits and re-reading each present field from disk.
    ///
    /// For a use case that rewrote a `Content` row out from under a live editor — a
    /// project-wide replace being the case here: `replace_in_project` edits the
    /// persisted prose directly, so any open tab of a touched item now shows the
    /// old text until it is re-read. Unlike [`open`](Self::open)+`reload`+`release`,
    /// this never *builds* a doc that wasn't already open (that would parse the
    /// whole item only to evict it a line later), and unlike [`rebuild`](Self::rebuild)
    /// it keeps the same `Rc<OpenDoc>` (the `(role, sub_role)` didn't change, only
    /// the text) so live tab views stay bound. The caller must pump a frame after
    /// (`set_djot` only queues a document event).
    /// Which **open** items own any of these `Content` rows.
    ///
    /// Answered from the open documents themselves rather than by asking the
    /// backend: the docs already hold the row ids they read and write, and a
    /// subscriber that fires on every content change should not issue a query
    /// per event to discover that none of them is open.
    pub fn items_owning_contents(&self, content_ids: &[u64]) -> Vec<u64> {
        self.inner
            .open
            .borrow()
            .iter()
            .filter(|(_, entry)| {
                entry
                    .doc
                    .content_ids()
                    .iter()
                    .any(|c| content_ids.contains(c))
            })
            .map(|(item, _)| *item)
            .collect()
    }

    /// Which **open** items have a prose field with no `Content` row yet (see
    /// [`OpenDoc::has_rowless_field`]).
    ///
    /// When a command creates a row, its id names no open field, so
    /// [`items_owning_contents`](Self::items_owning_contents) cannot find the doc it
    /// belongs to. These are the only docs it can belong to.
    pub fn items_with_rowless_fields(&self) -> Vec<u64> {
        self.inner
            .open
            .borrow()
            .iter()
            .filter(|(_, entry)| entry.doc.has_rowless_field())
            .map(|(item, _)| *item)
            .collect()
    }

    /// Which **open** items a command just gave one of the `created` rows to, among
    /// those with a field still waiting for its row: the item's stored contents now list
    /// it. Asked of the store per candidate, so a row created for an item that is not
    /// open, or for one whose fields all have their rows, reloads nothing.
    pub fn items_given_rows(&self, created: &[u64]) -> Vec<u64> {
        if created.is_empty() {
            return Vec::new();
        }
        let ctx = &*self.inner.app_ctx;
        self.items_with_rowless_fields()
            .into_iter()
            .filter(|item| {
                binder_item_commands::get_binder_item_relationship(
                    ctx,
                    item,
                    &BinderItemRelationshipField::Contents,
                )
                .unwrap_or_default()
                .iter()
                .any(|c| created.contains(c))
            })
            .collect()
    }

    /// Bind the open fields waiting for a row to the rows a command just `created` for
    /// them, and show their text: only the docs of the items given one
    /// ([`Self::items_given_rows`]), and in those only the fields with no row
    /// ([`OpenDoc::reload_rowless_fields`]). Returns the items that reloaded.
    ///
    /// No typing history is lost: a field with no row has had nothing saved, and every
    /// field that has a row is left as it is.
    pub fn bind_created_rows(&self, created: &[u64]) -> Vec<u64> {
        let given = self.items_given_rows(created);
        if given.is_empty() {
            return Vec::new();
        }
        let map = self.inner.open.borrow();
        given
            .into_iter()
            .filter(|id| map.get(id).is_some_and(|e| e.doc.reload_rowless_fields()))
            .collect()
    }

    /// Re-read the open fields whose row a command just `removed`, binding each to the
    /// row of its role its item holds now (see [`OpenDoc::reload_fields_of_removed_rows`]).
    /// An item that is gone with its rows is left alone: its tabs are closing. Returns
    /// the items that reloaded.
    pub fn rebind_removed_rows(&self, removed: &[u64]) -> Vec<u64> {
        let touched = self.items_owning_contents(removed);
        let live: Vec<u64> = touched
            .into_iter()
            .filter(|id| self.item_is_live(*id))
            .collect();
        let map = self.inner.open.borrow();
        live.into_iter()
            .filter(|id| {
                map.get(id)
                    .is_some_and(|e| e.doc.reload_fields_of_removed_rows(removed))
            })
            .collect()
    }

    /// Re-read only the fields whose stored prose has genuinely diverged from
    /// what this window last wrote, for the items among `item_ids` that are
    /// open. Returns the items that actually reloaded.
    ///
    /// The difference from [`reload_open`](Self::reload_open) is the whole
    /// point: that one reloads unconditionally, and `set_djot` clears the
    /// document's undo history. Called from a subscriber on *every*
    /// `Content(Updated)` — including this window's own autosave — it would
    /// wipe the writer's typing history every few seconds.
    pub fn reload_if_diverged(&self, item_ids: &[u64]) -> Vec<u64> {
        let map = self.inner.open.borrow();
        item_ids
            .iter()
            .filter(|id| {
                map.get(id)
                    .is_some_and(|entry| entry.doc.reload_if_diverged())
            })
            .copied()
            .collect()
    }

    pub fn reload_open(&self, item_ids: &[u64]) {
        let map = self.inner.open.borrow();
        for id in item_ids {
            if let Some(entry) = map.get(id) {
                entry.doc.reload();
            }
        }
    }

    /// Read an item's content rows, keeping only the roles the constraint matrix
    /// allows for its `(role, sub_role)`. `Content.data` is Djot.
    fn load_contents(
        &self,
        item_id: u64,
        role: &BinderItemRole,
        sub_role: &BinderItemSubRole,
    ) -> Vec<ContentDto> {
        let ctx = &*self.inner.app_ctx;
        let allowed = skribisto_model::allowed_content(role, sub_role);
        let content_ids = binder_item_commands::get_binder_item_relationship(
            ctx,
            &item_id,
            &BinderItemRelationshipField::Contents,
        )
        .unwrap_or_default();
        content_commands::get_content_multi(ctx, &content_ids)
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .filter(|c| allowed.contains(&c.role))
            .collect()
    }
}

#[cfg(test)]
impl OpenDocsStore {
    /// Seed one entry directly (bypassing the backend probe) at one reference, so
    /// the refcount/eviction lifecycle is testable without a loaded project.
    ///
    /// `pub(crate)`, not private: `editors::editors_vm`'s own tests use this to
    /// model two windows sharing one `OpenDocsStore` (Tier 2), each opening
    /// different items, for `EditorsViewModel::release_own_open_docs`'s
    /// "releases only this window's own items" contract.
    pub(crate) fn insert_for_test(&self, doc: Rc<OpenDoc>) {
        let id = doc.item_id;
        self.inner
            .open
            .borrow_mut()
            .insert(id, Entry { doc, refs: 1 });
    }

    /// The current reference count for `item_id`, or `None` if not open.
    pub(crate) fn refs_for_test(&self, item_id: u64) -> Option<usize> {
        self.inner.open.borrow().get(&item_id).map(|e| e.refs)
    }
}

/// One document [`OpenDocsStore::flush_all`] could not hand to the store: its
/// text is still in its editor and nowhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlushFailure {
    pub item_id: u64,
    /// The row's own title — empty for an untitled scene.
    pub title: String,
    pub error: String,
}

#[cfg(test)]
mod tests {
    /// Space-separated in the tests, a list in storage — one parser, shared.
    use skribisto_model::language::parse_legacy_list as tags;

    use super::*;

    /// The language cache is only as good as what its fingerprint distinguishes. It is
    /// the *shape* half of the contract on [`LangFingerprint`]: every structural change
    /// that can move an item under a different Book — and so change the language it
    /// inherits — must change the fingerprint.
    #[test]
    fn fingerprint_distinguishes_every_structural_change() {
        let base = fingerprint_of(Some(1), &tags("en-US"), &[vec![10, 11, 12]]);

        assert_eq!(
            base,
            fingerprint_of(Some(1), &tags("en-US"), &[vec![10, 11, 12]]),
            "same shape must reuse the cache"
        );
        assert_ne!(
            base,
            fingerprint_of(Some(2), &tags("en-US"), &[vec![10, 11, 12]]),
            "a different work resolves every item differently"
        );
        assert_ne!(
            base,
            fingerprint_of(Some(1), &tags("fr-FR"), &[vec![10, 11, 12]]),
            "the work's default language is the fallback for every item"
        );
        assert_ne!(
            base,
            fingerprint_of(Some(1), &tags("en-US"), &[vec![10, 11, 12, 13]]),
            "a created item"
        );
        assert_ne!(
            base,
            fingerprint_of(Some(1), &tags("en-US"), &[vec![10, 12]]),
            "a removed item"
        );
        // The load-bearing one: a move keeps the same ids, so only *order* betrays it —
        // and order is exactly what decides which Book an item inherits from.
        assert_ne!(
            base,
            fingerprint_of(Some(1), &tags("en-US"), &[vec![12, 11, 10]]),
            "a reorder can change which Book an item sits under"
        );
        assert_ne!(
            base,
            fingerprint_of(Some(1), &tags("en-US"), &[vec![10, 11], vec![12]]),
            "the same ids split across two binders is a different shape"
        );
        assert_ne!(
            base,
            fingerprint_of(None, &tags("en-US"), &[vec![10, 11, 12]]),
            "no open project"
        );
    }

    /// `open()` reuses an already-open doc (bumping refs), `release()` decrements
    /// and keeps it while other references remain, and evicts only at zero — the
    /// lifecycle both split panes rely on for the same item.
    #[test]
    fn refcount_reuses_releases_and_evicts() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        // Seed one open doc (as `open()` would for the first consumer).
        let doc = Rc::new(OpenDoc::build(
            &ctx,
            1,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            store.edited_any(),
            std::path::Path::new(""),
        ));
        store.insert_for_test(doc);
        assert_eq!(store.refs_for_test(1), Some(1));

        // A second consumer (e.g. the other pane) reuses the entry — refs 1 -> 2.
        let reused = store.open(1).expect("an already-open doc is reused");
        assert_eq!(store.refs_for_test(1), Some(2));
        assert_eq!(reused.item_id, 1);

        // Releasing once keeps the entry (still referenced by the first consumer).
        store.release(1, None);
        assert_eq!(store.refs_for_test(1), Some(1));

        // Releasing the last reference evicts it.
        store.release(1, None);
        assert_eq!(store.refs_for_test(1), None, "evicted at zero references");

        // Releasing an unknown / already-evicted id is a no-op.
        store.release(1, None);
        assert_eq!(store.refs_for_test(1), None);
    }

    /// `flush_all` must visit **every** open doc, not stop at the first awkward
    /// one — the property the discarded `let _ = doc.flush(stack)` made
    /// unobservable, since a failure there produced no error, no log and no
    /// visible difference.
    ///
    /// It deliberately does **not** try to force a flush failure. The only seam
    /// a unit test can reach is `SingleContent::save`, which short-circuits on
    /// its own `dirty` flag before it ever calls `update_content`, so seeding a
    /// `Content` row with an id that was never created does not actually fail —
    /// asserting against such a doc would be asserting on a stand-in that
    /// silently succeeds. The real "a failed flush never marks a document
    /// clean" guarantee is structural and lives in
    /// [`ProseField::flush`](crate::tabs::ProseField): `set_modified(false)`
    /// sits *after* `content.save(stack)?`, so an `Err` returns before it.
    #[test]
    fn flush_all_visits_every_open_doc() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());

        // Seed the doc with an "existing" `Content` row whose id was never
        // actually created in the store. `flush` then routes its edit through
        // `update_content` on a missing id, which Qleany's generated
        // `UndoableUpdateUseCase` rejects outright ("Entity with id … does not
        // exist") — a small, deterministic stand-in for the real-world case this
        // whole audit is about: the row this tab was editing is gone by the time
        // the write reaches the store (trashed and purged, in the real app).
        let stale_row = ContentDto {
            id: 999_999,
            role: ContentRole::SceneText,
            ..Default::default()
        };
        let doomed = Rc::new(OpenDoc::build(
            &ctx,
            2, // distinct from the healthy doc's item id below
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[stale_row],
            store.edited_any(),
            std::path::Path::new(""),
        ));
        let doomed_main = doomed
            .main
            .as_ref()
            .expect("a Scene owns a main text document");
        // Loaded as the app loads a document (`prose_field`), not as a long operation.
        // A long operation on a document in a shared backend lets the backend's event
        // pump hold the last reference to it, and text-document 1.12.3 deadlocks that
        // pump when the document is destroyed there: the next sibling dropped in the
        // backend then waits forever. That hung this test on CI for over an hour; the
        // operation was never what the test is about.
        doomed_main
            .doc
            .set_djot_sync("doomed edit")
            .expect("staging the edit itself must succeed");
        store.insert_for_test(doomed.clone());

        // A second, healthy doc for a real item — flush_all must still reach it.
        let healthy = Rc::new(OpenDoc::build(
            &ctx,
            1,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            store.edited_any(),
            std::path::Path::new(""),
        ));
        healthy.dirty.set(true); // pretend an editor touched it
        store.insert_for_test(healthy.clone());

        // Must not panic, and must not bail out at the first doc.
        store.flush_all(None);

        assert!(
            !doomed_main.doc.is_modified(),
            "the first doc must have been flushed, not skipped"
        );
        assert!(
            !healthy.dirty.get(),
            "flush_all must still reach the doc after the first one"
        );
    }

    /// **A released document whose item is gone is dropped, not written back.**
    ///
    /// The close flow tears the whole `Work` subtree out of the store and then
    /// force-closes the window in the same dispatch, so the window's own
    /// `CloseWork` subscriber — the one that would have dropped these documents
    /// un-flushed — never runs; its `WindowTeardown` releases every tab it held
    /// against a `Work` that no longer exists. Each field's `update_content` then
    /// failed with `open docs: release flush failed for item N: updating
    /// content`, once per open tab, on a discard the writer had asked for.
    ///
    /// Modelled here the way the real thing happens: the row the field was
    /// editing outlives the item (an orphan row stands in for "the write would
    /// have landed somewhere"), so a write-back that *did* run would be visible
    /// in it. It must not have run.
    ///
    /// Real backend only, like its sibling below: under `mocks` a `SingleContent`
    /// write never reaches the store, so the row reads `"before"` whether the
    /// guard fired or not and the test would pass without testing anything.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn releasing_a_doc_whose_item_is_gone_writes_nothing() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        let (item_id, row) = live_scene(&ctx, "before");

        let doc = open_edited(&ctx, &store, item_id, row.clone(), "after");
        // Exactly what `close_work` does to every item in the subtree.
        binder_item_commands::remove_binder_item(&ctx, None, &item_id).expect("removing the item");

        store.release(item_id, None);

        assert_eq!(
            stored_data(&ctx, row.id).as_deref(),
            Some("before"),
            "nothing may be written back through an item that is gone"
        );
        assert!(
            doc.main
                .as_ref()
                .expect("a Scene owns a main text document")
                .doc
                .is_modified(),
            "the edit is dropped with the doc, not silently marked flushed"
        );
    }

    /// …and the release of a doc whose item is **still there** flushes as it
    /// always did — the other half of the guard above, so it cannot be widened
    /// into "releases never write" without a test saying so.
    ///
    /// Real backend only: this asserts that a write **landed**, and the `mocks`
    /// `SingleContent` deliberately writes nowhere.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn releasing_a_doc_whose_item_is_live_still_flushes() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        let (item_id, row) = live_scene(&ctx, "before");

        open_edited(&ctx, &store, item_id, row.clone(), "after");
        store.release(item_id, None);

        assert_eq!(
            stored_data(&ctx, row.id).as_deref(),
            Some("after"),
            "a live item's last keystrokes must still reach its row"
        );
    }

    /// A real `BinderItem` plus the `Content` row a Scene tab would be editing.
    ///
    /// The row is created **orphan** on purpose: removing the item cascades its
    /// own children away, and a row that vanished with the item could not show
    /// whether a write-back was attempted.
    #[cfg(not(feature = "mocks"))]
    fn live_scene(ctx: &Rc<AppContext>, data: &str) -> (u64, ContentDto) {
        let item = binder_item_commands::create_orphan_binder_item(
            ctx,
            None,
            &frontend::direct_access::CreateBinderItemDto {
                role: BinderItemRole::Item,
                sub_role: BinderItemSubRole::Scene,
                ..Default::default()
            },
        )
        .expect("creating the item");
        let row = content_commands::create_orphan_content(
            ctx,
            None,
            &frontend::direct_access::CreateContentDto {
                role: ContentRole::SceneText,
                data: data.to_string(),
                ..Default::default()
            },
        )
        .expect("creating the row");
        (item.id, row)
    }

    /// Open `row` as `item_id`'s Scene document, type `text` into it and hand it
    /// to the store with one reference — the state a tab is in when its window
    /// goes away.
    #[cfg(not(feature = "mocks"))]
    fn open_edited(
        ctx: &Rc<AppContext>,
        store: &OpenDocsStore,
        item_id: u64,
        row: ContentDto,
        text: &str,
    ) -> Rc<OpenDoc> {
        let doc = Rc::new(OpenDoc::build(
            ctx,
            item_id,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[row],
            store.edited_any(),
            std::path::Path::new(""),
        ));
        let main = doc
            .main
            .as_ref()
            .expect("a Scene owns a main text document");
        // Staged the way a keystroke stages it, and that matters: `ProseField::
        // flush` gates on `is_stale`, and the whole-document setters
        // (`set_djot_sync`, `set_plain_text`) *reset* a document rather than
        // edit it — they move neither `content_revision` nor `is_modified`, so
        // the flush declines to write text no edit produced.
        // `remove_selected_text` + `insert_text` are the primitives live typing
        // goes through.
        //
        // Selected to the end of the text by moving there: `character_count()` counts
        // no paragraph break, so a selection ending at it left the loaded text's last
        // characters behind, one per paragraph break in it.
        let cursor = main.doc.cursor_at(0);
        cursor.move_position(
            teksilo::text_document::MoveOperation::End,
            teksilo::text_document::MoveMode::KeepAnchor,
            1,
        );
        cursor
            .remove_selected_text()
            .expect("clearing the loaded text must succeed");
        cursor
            .insert_text(text)
            .expect("staging the edit itself must succeed");
        store.insert_for_test(doc.clone());
        doc
    }

    #[cfg(not(feature = "mocks"))]
    fn stored_data(ctx: &Rc<AppContext>, content_id: u64) -> Option<String> {
        content_commands::get_content(ctx, &content_id)
            .expect("reading the row back")
            .map(|c| c.data)
    }

    /// Changing the project's default language must reach an item that has no
    /// language of its own.
    ///
    /// The store caches the Work language, and the cache fingerprint is computed
    /// *from* that cached value — so a stale cache looks fresh to itself and no
    /// invalidation can rescue it. Before `App` grew an effect over the Work's
    /// `dict_language`, only project load wrote this, and a language edit in
    /// Settings re-resolved every document against the previous language.
    /// Spell-check inherited the same staleness; punctuation only made it
    /// visible.
    #[test]
    fn changing_the_project_language_reaches_an_inheriting_item() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx);
        store.set_project_language(Some(1), vec!["en-US".to_string()]);
        assert_eq!(
            store.language_for_test(42),
            vec!["en-US".to_string()],
            "an item with no tag of its own inherits the project's"
        );

        store.set_project_language(Some(1), vec!["es-ES".to_string()]);
        assert_eq!(
            store.language_for_test(42),
            vec!["es-ES".to_string()],
            "…and follows it when the writer changes it"
        );
    }

    /// A language pushed at a document reaches its replace-while-typing session.
    ///
    /// This is the last link in "I set the project to Spanish and `¿` did not
    /// fire": the session-level tests prove a session *with* an `es` locale
    /// fires Spanish, and `language_for` resolution is proven above, but nothing
    /// pinned that `set_replacement_locale` — the call `attach_all` makes after a
    /// language change — actually reaches the session. It does.
    #[cfg(feature = "mocks")]
    #[test]
    fn a_pushed_language_reaches_the_replacement_session() {
        use crate::app_ids::AppIds;
        use crate::models::TextReplacementRuleListModel;
        use crate::settings::TextReplacementRulesViewModel;
        use crate::singles::SingleWork;

        let ctx = Rc::new(AppContext::new());
        let doc = Rc::new(OpenDoc::build(
            &ctx,
            1,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            Signal::new(0),
            std::path::Path::new(""),
        ));

        let work = SingleWork::new(ctx.clone());
        let ids = AppIds::new();
        let vm = TextReplacementRulesViewModel::new(
            TextReplacementRuleListModel::new(ctx, ids.clone()),
            work,
            ids,
        );
        doc.attach_replacements(&vm);
        doc.set_replacement_locale(&["es-ES".to_string()]);

        let session = doc.replacement_main().expect("a scene has a main session");
        assert_eq!(
            session.locale_for_test(),
            "es-ES",
            "the locale the store pushes must land on the session the editor drives"
        );
    }

    /// The store's document is a live, shareable resource **independent of any
    /// `TabWidget`**: two handles to one `OpenDoc`'s main text are the *same* live
    /// document (an edit in one is seen by the other). This is the exact mechanism
    /// the split view's two panes rely on to show one item side-by-side.
    #[test]
    fn open_doc_shares_one_live_document() {
        let ctx = Rc::new(AppContext::new());
        let doc = OpenDoc::build(
            &ctx,
            1,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            Signal::new(0),
            std::path::Path::new(""),
        );
        let main = doc
            .main
            .as_ref()
            .expect("a Scene owns a main text document");
        // No `TabWidget` anywhere: two bare handles to the shared document.
        let a = main.doc.clone();
        let b = main.doc.clone();
        // Synchronous, for the reason given in `flush_all_visits_every_open_doc`: an
        // import run as a long operation could leave the backend's pump holding the
        // last reference to this document, and with text-document 1.12.3 dropping `doc`
        // below then hung the test for good.
        a.set_djot_sync("shared edit")
            .expect("the edit through the first handle must land");
        assert!(
            b.to_djot().unwrap().contains("shared edit"),
            "an edit through one handle must be visible through the other"
        );
    }

    /// Tools ▸ Comments reaches **both** halves of the hide from one call.
    ///
    /// The failure this guards is a half-applied toggle: the margin's cards gone
    /// while the prose is still washed ochre, or the reverse. Two callers setting
    /// the view-model flag and the documents' layers separately is exactly how that
    /// happens, which is why `set_comments_visible` is the single door.
    ///
    /// Mocks-only because it needs a document with real content behind it, which is
    /// what the fabricated binder supplies without a project on disk.
    #[cfg(feature = "mocks")]
    #[test]
    fn hiding_comments_reaches_the_view_model_and_every_open_document() {
        use crate::app_ids::AppIds;
        use crate::comments::CommentsViewModel;
        use crate::models::CommentsListModel;

        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        let vm = CommentsViewModel::new(
            CommentsListModel::new(ctx.clone(), AppIds::new()),
            ctx,
            Signal::new(None),
        );
        store.set_comments(vm.clone());
        let doc = store.open(201).expect("the mock binder's Scene 1");
        let main = doc.comments_main().expect("a prose highlight layer");

        store.set_comments_visible(false);
        assert!(!vm.is_visible(), "the margin's own flag was left showing");
        assert!(!main.is_active(), "the prose layer was left painting");

        store.set_comments_visible(true);
        assert!(vm.is_visible());
        assert!(
            main.is_active(),
            "showing again must wake the layer back up"
        );
    }

    /// `mark_dirty_fn` flips the doc's dirty flag and bumps the store's aggregate
    /// edit counter (what the autosave timer observes) and this doc's edit_gen.
    #[test]
    fn mark_dirty_sets_dirty_and_bumps_edited() {
        let ctx = Rc::new(AppContext::new());
        let edited = Signal::new(0u64);
        let doc = OpenDoc::build(
            &ctx,
            1,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            edited.clone(),
            std::path::Path::new(""),
        );
        assert!(!doc.dirty.get());
        let before = edited.get();
        let gen_before = doc.edit_gen.get();
        doc.mark_dirty_fn()();
        assert!(doc.dirty.get());
        assert_eq!(edited.get(), before + 1);
        assert_eq!(doc.edit_gen.get(), gen_before + 1);
    }
}

/// Which way round the store and a window's view-models hold each other.
#[cfg(all(test, not(feature = "mocks")))]
mod installed_view_model_tests {
    use super::*;

    fn a_view_model(
        ctx: &Rc<AppContext>,
        store: &OpenDocsStore,
    ) -> crate::footnotes::FootnotesViewModel {
        let ids = crate::app_ids::AppIds::new();
        crate::footnotes::FootnotesViewModel::new(
            crate::models::FootnotesListModel::new(ctx.clone(), ids.clone(), store.clone()),
            store.clone(),
            ids.stack_id.clone(),
        )
    }

    /// **The view-model does not keep the store alive.**
    ///
    /// It holds the store — directly, and again through its list model — and the
    /// store holds it. That ring was unbreakable: the store, its `DocumentBackend`
    /// (and that backend's event-pump thread), the comment and spell handles it
    /// carries and everything left in its map stayed resident for the life of the
    /// process, once per project opened. The weak edge is the view-model's.
    #[test]
    fn the_footnotes_view_model_does_not_keep_the_store_alive() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        let watch = store.downgrade();

        let vm = a_view_model(&ctx, &store);
        store.set_footnotes(vm.clone());
        assert!(watch.upgrade().is_some(), "alive while the Work is open");

        drop(store);
        assert!(
            watch.upgrade().is_none(),
            "the view-model and its list model must hold the store weakly"
        );
        // And the view-model survives its store, answering with nothing rather
        // than reaching into a `Work` that is gone.
        vm.push_markers();
    }

    /// **A comment body is a document, and a document used to be a thread.**
    ///
    /// `TextDocument::new()` mints an event hub and spawns an OS thread to drain
    /// it, and a body document is cached for as long as the project stays open, so
    /// a manuscript with a hundred comments carried a hundred threads that never
    /// had anything to deliver. They belong in the project's own backend, and
    /// footnote bodies with them.
    ///
    /// Asked of each document rather than counted from `/proc`: the thread count is
    /// process-global, so a test asserting a delta on it fails whenever a sibling
    /// test happens to open a document on another thread.
    #[test]
    fn comment_bodies_are_built_in_the_project_backend() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        let ids = crate::app_ids::AppIds::new();
        let comments = crate::comments::CommentsViewModel::new(
            crate::models::CommentsListModel::new(ctx.clone(), ids.clone()),
            ctx.clone(),
            ids.stack_id.clone(),
        );
        store.set_comments(comments.clone());

        for n in 0..8 {
            let body = comments.body_doc(crate::comments::ThreadEntry::Comment(n), "body");
            assert!(
                body.shares_a_backend(),
                "comment body {n} brought an event hub and a thread of its own"
            );
        }
    }

    /// The same for a footnote's body, which reaches the store the other way — it
    /// is the view-model that holds the (weak) handle, not the store that hands
    /// one over.
    #[test]
    fn footnote_bodies_are_built_in_the_project_backend() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());
        let vm = a_view_model(&ctx, &store);

        assert!(
            vm.body_doc(1, "body").shares_a_backend(),
            "footnote body brought an event hub and a thread of its own"
        );
    }

    /// **And the store does keep the view-model alive**, which is the half that
    /// cannot be weak.
    ///
    /// A `Work` can carry several windows and each installs its own view-model, so
    /// a weak handle here was cleared by whichever window closed first — including
    /// one that was not the window still showing the project. Closing the second
    /// window took the first one's footnotes with it: no insertion, no navigation,
    /// and markers drawn as raw labels.
    #[test]
    fn a_window_closing_does_not_take_the_installed_view_model_with_it() {
        let ctx = Rc::new(AppContext::new());
        let store = OpenDocsStore::new(ctx.clone());

        let first = a_view_model(&ctx, &store);
        store.set_footnotes(first);
        let second = a_view_model(&ctx, &store);
        store.set_footnotes(second.clone());

        drop(second);
        assert!(
            store.footnotes().is_some(),
            "a second window closing must leave the first one's door open"
        );
    }
}

#[cfg(all(test, not(feature = "mocks")))]
mod remembered_history_tests {
    use super::*;
    use frontend::commands::content_commands;
    use frontend::common::entities::{BinderItemRole, BinderItemSubRole};
    use frontend::direct_access::{
        CreateBinderDto, CreateBinderItemDto, CreateWorkDto, UpdateContentDto,
    };

    /// A real store over a real project holding `count` scenes.
    fn store_with_scenes(count: usize) -> (Rc<AppContext>, OpenDocsStore, Vec<u64>) {
        let ctx = Rc::new(AppContext::new());
        let work = frontend::commands::work_commands::create_orphan_work(
            &ctx,
            None,
            &CreateWorkDto::default(),
        )
        .unwrap();
        let binder = frontend::commands::binder_commands::create_binder(
            &ctx,
            None,
            &CreateBinderDto {
                name: "B".into(),
                activated: true,
                ..Default::default()
            },
            work.id,
            0,
        )
        .unwrap();
        let items = (0..count)
            .map(|i| {
                frontend::commands::binder_item_commands::create_binder_item(
                    &ctx,
                    None,
                    &CreateBinderItemDto {
                        status: None,
                        title: format!("Scene {i}"),
                        role: BinderItemRole::Item,
                        sub_role: BinderItemSubRole::Scene,
                        activated: true,
                        ..Default::default()
                    },
                    binder.id,
                    -1,
                )
                .unwrap()
                .id
            })
            .collect();
        let store = OpenDocsStore::new(ctx.clone());
        (ctx, store, items)
    }

    /// Type into an open doc's prose, the way live typing does — `insert_text`
    /// bumps `content_revision` and records an undo entry, where `set_djot` would
    /// only reset the document.
    fn type_into(doc: &OpenDoc, text: &str) {
        doc.main
            .as_ref()
            .expect("a scene has prose")
            .doc
            .cursor_at(0)
            .insert_text(text)
            .unwrap();
    }

    /// A document the store opens has the bytes of the pictures its prose names, read from
    /// where the resolver says the project is now, and so does one it rebuilds. The
    /// resolver is the only way a running app sets the directory: when the store read
    /// anything else, every picture of an opened document was a correctly-sized blank,
    /// while an export, which finds the directory on its own, still had them.
    #[test]
    fn an_opened_document_has_the_pictures_its_prose_names() {
        let (ctx, store, items) = store_with_scenes(1);
        let media = tempfile::tempdir().unwrap();
        std::fs::write(media.path().join("x.png"), b"the bytes").unwrap();
        let dir = media.path().to_path_buf();
        store.set_media_dir_resolver(move || dir.clone());
        content_commands::create_content(
            &ctx,
            None,
            &frontend::direct_access::CreateContentDto {
                role: frontend::common::entities::ContentRole::SceneText,
                activated: true,
                data: "![](assets/x.png){width=10 height=10}".to_string(),
                ..Default::default()
            },
            items[0],
            -1,
        )
        .unwrap();
        let picture = |doc: &OpenDoc| {
            doc.main
                .as_ref()
                .expect("a scene has prose")
                .doc
                .resource("assets/x.png")
                .ok()
                .flatten()
        };

        let doc = store.open(items[0]).expect("the scene opens");
        assert!(picture(&doc).is_some(), "opened");
        let rebuilt = store.rebuild(items[0], None).expect("the scene is open");
        assert!(picture(&rebuilt).is_some(), "rebuilt");
    }

    /// A document open while its project moves still finds a picture added after the move,
    /// which exists only in the new place. So does one edited, closed and opened again:
    /// that is the same document, handed back from the remembered ones.
    #[test]
    fn a_document_follows_its_project_when_the_project_moves() {
        let (_ctx, store, items) = store_with_scenes(1);
        let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let now = Rc::new(RefCell::new(old.path().to_path_buf()));
        {
            let now = now.clone();
            store.set_media_dir_resolver(move || now.borrow().clone());
        }
        let doc = store.open(items[0]).expect("the scene opens");

        *now.borrow_mut() = new.path().to_path_buf();
        std::fs::write(new.path().join("x.png"), b"the bytes").unwrap();
        let fetch = |doc: &OpenDoc| doc.images().expect("a source").resolver()("assets/x.png");
        assert!(fetch(&doc).is_some(), "open across the move");

        type_into(&doc, "typed. ");
        store.release(items[0], None);
        let again = store.open(items[0]).expect("the scene opens again");
        assert!(Rc::ptr_eq(&doc, &again), "the remembered document");
        assert!(fetch(&again).is_some(), "edited, closed and opened again");
    }

    #[test]
    fn a_reopened_tab_gets_its_typing_history_back() {
        let (_ctx, store, items) = store_with_scenes(1);
        let id = items[0];

        let doc = store.open(id).expect("open");
        type_into(&doc, "First draft.");
        assert!(doc.has_history());
        drop(doc);
        store.release(id, None);
        assert_eq!(store.remembered_count(), 1);

        let doc = store.open(id).expect("reopen");
        let prose = doc.main.as_ref().unwrap();
        assert!(
            prose.doc.can_undo(),
            "the typing history must come back with the tab — losing it is the \
             single most-reported undo failure in this market"
        );
        prose.doc.undo().unwrap();
        assert_eq!(
            prose.doc.to_plain_text().unwrap().trim(),
            "",
            "and it must actually work, not merely report that it could"
        );
        assert_eq!(
            store.remembered_count(),
            0,
            "taken out of the pool, not copied"
        );
    }

    #[test]
    fn a_document_rewritten_while_closed_is_not_restored() {
        let (ctx, store, items) = store_with_scenes(1);
        let id = items[0];

        let doc = store.open(id).expect("open");
        type_into(&doc, "First draft.");
        drop(doc);
        // After the release, not before: a `Content` row is created on the first
        // flush, so an untouched scene has no row to name yet.
        store.release(id, None);
        assert_eq!(store.remembered_count(), 1);
        let content_id = store
            .open(id)
            .expect("peek")
            .main
            .as_ref()
            .unwrap()
            .content_id()
            .expect("flushing created the row");
        store.release(id, None);

        // Something else rewrites the row while the tab is closed — an undo, a
        // Replace All, another window.
        let stored = content_commands::get_content(&ctx, &content_id)
            .unwrap()
            .unwrap();
        content_commands::update_content(
            &ctx,
            None,
            &UpdateContentDto {
                uid: stored.uid,
                id: content_id,
                created_at: stored.created_at,
                updated_at: chrono::Utc::now(),
                activated: true,
                role: stored.role,
                data: "Someone else's words.".into(),
            },
        )
        .unwrap();

        let doc = store.open(id).expect("reopen");
        let prose = doc.main.as_ref().unwrap();
        assert!(
            prose.doc.to_plain_text().unwrap().contains("Someone else"),
            "the reopened tab must show what is actually stored"
        );
        assert!(
            !prose.doc.can_undo(),
            "and must not carry a history describing words that are no longer \
             in the file — restoring it would resurrect them, with the history \
             making it look deliberate"
        );
    }

    #[test]
    fn a_document_nobody_edited_is_not_remembered() {
        let (_ctx, store, items) = store_with_scenes(1);
        let doc = store.open(items[0]).expect("open");
        drop(doc);
        store.release(items[0], None);
        assert_eq!(
            store.remembered_count(),
            0,
            "keeping an empty history would spend memory on nothing"
        );
    }

    #[test]
    fn the_pool_is_bounded_and_drops_the_oldest() {
        let n = REMEMBERED_CAPACITY + 5;
        let (_ctx, store, items) = store_with_scenes(n);
        for id in &items {
            let doc = store.open(*id).expect("open");
            type_into(&doc, "words");
            drop(doc);
            store.release(*id, None);
        }
        assert_eq!(store.remembered_count(), REMEMBERED_CAPACITY);

        // The five oldest were dropped; the newest are still there.
        let doc = store.open(items[0]).expect("reopen the oldest");
        assert!(
            !doc.main.as_ref().unwrap().doc.can_undo(),
            "the oldest closed document is the one to forget first"
        );
        let doc = store
            .open(*items.last().unwrap())
            .expect("reopen the newest");
        assert!(doc.main.as_ref().unwrap().doc.can_undo());
    }

    #[test]
    fn the_off_switch_forgets_what_is_already_held() {
        let (_ctx, store, items) = store_with_scenes(1);
        let doc = store.open(items[0]).expect("open");
        type_into(&doc, "words");
        drop(doc);
        store.release(items[0], None);
        assert_eq!(store.remembered_count(), 1);

        store.set_remember_history(false);
        assert_eq!(
            store.remembered_count(),
            0,
            "the switch must take effect now, not at the next close"
        );

        let doc = store.open(items[0]).expect("reopen");
        assert!(!doc.main.as_ref().unwrap().doc.can_undo());
    }

    #[test]
    fn closing_a_project_forgets_every_remembered_document() {
        let (_ctx, store, items) = store_with_scenes(1);
        let doc = store.open(items[0]).expect("open");
        type_into(&doc, "words");
        drop(doc);
        store.release(items[0], None);
        assert_eq!(store.remembered_count(), 1);

        // `EntityId`s are re-minted by the next `load_work`, so a document held
        // across a project switch would be handed to whatever inherits its id.
        store.clear();
        assert_eq!(store.remembered_count(), 0);
    }
}

/// The language a document's editors declare: resolved by the same door the spell
/// checker and the replacement engine use, and kept in step with it.
#[cfg(all(test, not(feature = "mocks")))]
mod content_language_tests {
    use super::*;
    use frontend::common::entities::{BinderItemRole, BinderItemSubRole};
    use frontend::direct_access::{CreateBinderDto, CreateBinderItemDto, CreateWorkDto};

    fn tag(s: &str) -> Option<LanguageTag> {
        LanguageTag::parse(s).ok()
    }

    /// A project with two scenes: the first with no language of its own, the second
    /// written in Japanese.
    fn project() -> (OpenDocsStore, u64, u64, u64) {
        let ctx = Rc::new(AppContext::new());
        let work = work_commands::create_orphan_work(&ctx, None, &CreateWorkDto::default())
            .expect("a work");
        let binder = binder_commands::create_binder(
            &ctx,
            None,
            &CreateBinderDto {
                name: "B".into(),
                activated: true,
                ..Default::default()
            },
            work.id,
            0,
        )
        .expect("a binder");
        let scene = |title: &str, languages: Vec<String>| {
            binder_item_commands::create_binder_item(
                &ctx,
                None,
                &CreateBinderItemDto {
                    title: title.into(),
                    role: BinderItemRole::Item,
                    sub_role: BinderItemSubRole::Scene,
                    activated: true,
                    dict_language: languages,
                    ..Default::default()
                },
                binder.id,
                -1,
            )
            .expect("a scene")
            .id
        };
        let inheriting = scene("Inherits", Vec::new());
        let japanese = scene("Japanese", vec!["ja-JP".into()]);
        let store = OpenDocsStore::new(ctx);
        (store, work.id, inheriting, japanese)
    }

    #[test]
    fn an_open_document_declares_its_items_language_else_the_projects() {
        let (store, work, inheriting, japanese) = project();
        store.set_project_language(Some(work), vec!["en-GB".into()]);
        let a = store.open(inheriting).expect("opens");
        let b = store.open(japanese).expect("opens");
        assert_eq!(a.content_language().get(), tag("en-GB"), "the project's");
        assert_eq!(b.content_language().get(), tag("ja-JP"), "its own");
        assert_eq!(store.item_language(inheriting), tag("en-GB"));
        assert_eq!(store.item_language(japanese), tag("ja-JP"));
        assert_eq!(store.project_language(), tag("en-GB"));
    }

    /// The project's language changing reaches an open document through the same
    /// re-attach that re-points its spell checker: the editors bound to the signal
    /// follow without being rebuilt.
    #[test]
    fn a_new_project_language_reaches_an_open_document() {
        let (store, work, inheriting, japanese) = project();
        store.set_project_language(Some(work), vec!["en-GB".into()]);
        let a = store.open(inheriting).expect("opens");
        let b = store.open(japanese).expect("opens");
        store.set_project_language(Some(work), vec!["fr-FR".into()]);
        store.attach_all();
        assert_eq!(a.content_language().get(), tag("fr-FR"));
        assert_eq!(
            b.content_language().get(),
            tag("ja-JP"),
            "its own still wins"
        );
    }

    /// A project that names no language declares none: its editors read in the
    /// interface's language, exactly as before there was anything to declare.
    #[test]
    fn a_project_with_no_language_declares_none() {
        let (store, work, inheriting, _) = project();
        store.set_project_language(Some(work), Vec::new());
        let a = store.open(inheriting).expect("opens");
        assert_eq!(a.content_language().get(), None);
        assert_eq!(store.item_language(inheriting), None);
    }

    #[test]
    fn a_language_list_declares_its_first_usable_tag() {
        let list = |tags: &[&str]| tags.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(
            content_language_of(&list(&["de-DE", "en-US"])),
            tag("de-DE")
        );
        assert_eq!(
            content_language_of(&list(&["", " ", "it-IT"])),
            tag("it-IT")
        );
        assert_eq!(
            content_language_of(&list(&["fr_FR"])),
            tag("fr-FR"),
            "legacy"
        );
        assert_eq!(content_language_of(&list(&["not a tag!"])), None);
        // Words shaped like tags are tags: there is no telling them apart, and
        // every reader of the list reads the same first one.
        assert_eq!(content_language_of(&list(&["red fox"])), tag("red"));
        assert_eq!(
            skribisto_model::language::primary(&list(&["red fox"])),
            "red"
        );
        assert_eq!(
            content_language_of(&list(&["ja fr"])),
            tag("ja"),
            "a list kept in one entry"
        );
        assert_eq!(content_language_of(&[]), None);
    }
}

#[cfg(all(test, not(feature = "mocks")))]
mod scratchpad_tests {
    use super::*;
    use frontend::commands::{binder_item_management_commands, content_commands, work_commands};
    use frontend::direct_access::{
        CreateBinderDto, CreateBinderItemDto, CreateContentDto, CreateWorkDto,
    };

    /// A real store over a real project holding `count` scenes, and the Work's id.
    fn project(count: usize) -> (Rc<AppContext>, OpenDocsStore, u64, Vec<u64>) {
        let ctx = Rc::new(AppContext::new());
        let work = work_commands::create_orphan_work(&ctx, None, &CreateWorkDto::default())
            .unwrap()
            .id;
        let binder = binder_commands::create_binder(
            &ctx,
            None,
            &CreateBinderDto {
                name: "B".into(),
                activated: true,
                ..Default::default()
            },
            work,
            0,
        )
        .unwrap();
        let items = (0..count)
            .map(|i| {
                binder_item_commands::create_binder_item(
                    &ctx,
                    None,
                    &CreateBinderItemDto {
                        status: None,
                        title: format!("Scene {i}"),
                        role: BinderItemRole::Item,
                        sub_role: BinderItemSubRole::Scene,
                        activated: true,
                        is_exportable: true,
                        ..Default::default()
                    },
                    binder.id,
                    -1,
                )
                .unwrap()
                .id
            })
            .collect();
        let store = OpenDocsStore::new(ctx.clone());
        (ctx, store, work, items)
    }

    fn add_row(ctx: &AppContext, item: u64, role: ContentRole, data: &str) -> u64 {
        content_commands::create_content(
            ctx,
            None,
            &CreateContentDto {
                role,
                activated: true,
                data: data.to_string(),
                ..Default::default()
            },
            item,
            -1,
        )
        .unwrap()
        .id
    }

    /// The item's stored row of `role`, as (id, text).
    fn stored(ctx: &AppContext, item: u64, role: ContentRole) -> Option<(u64, String)> {
        let ids = binder_item_commands::get_binder_item_relationship(
            ctx,
            &item,
            &BinderItemRelationshipField::Contents,
        )
        .unwrap();
        content_commands::get_content_multi(ctx, &ids)
            .unwrap()
            .into_iter()
            .flatten()
            .find(|c| c.role == role)
            .map(|c| (c.id, c.data))
    }

    fn type_into(field: &ProseField, text: &str) {
        field.doc.cursor_at(0).insert_text(text).unwrap();
    }

    fn text_of(field: &ProseField) -> String {
        field.doc.to_plain_text().unwrap().trim().to_string()
    }

    /// Opening an item never builds its scratchpad, even when it has one stored: a stream
    /// opens a document per row and none of them shows it. The stored row is left alone.
    #[test]
    fn opening_an_item_never_builds_its_scratchpad() {
        let (ctx, store, _, items) = project(1);
        add_row(&ctx, items[0], ContentRole::SceneText, "The lamp.");
        let pad = add_row(
            &ctx,
            items[0],
            ContentRole::ScratchpadText,
            "Check the oil.",
        );

        let doc = store.open(items[0]).expect("opens");
        assert!(doc.carries_scratchpad());
        assert!(doc.scratchpad().is_none(), "not built on open");
        assert!(doc.spell_scratchpad().is_none());
        assert!(!doc.content_ids().contains(&pad));
        doc.flush(None).unwrap();
        assert_eq!(
            stored(&ctx, items[0], ContentRole::ScratchpadText),
            Some((pad, "Check the oil.".to_string()))
        );
    }

    /// `ensure_scratchpad` reads the stored row, and a second call hands back the same
    /// field rather than building another.
    #[test]
    fn ensuring_the_scratchpad_reads_its_row_once() {
        let (ctx, store, _, items) = project(1);
        let pad = add_row(
            &ctx,
            items[0],
            ContentRole::ScratchpadText,
            "Check the oil.",
        );
        let doc = store.open(items[0]).expect("opens");

        let field = store.ensure_scratchpad(&doc).expect("a scene has one");
        assert_eq!(text_of(&field), "Check the oil.");
        assert_eq!(doc.scratchpad_content_id(), Some(pad));
        assert!(doc.content_ids().contains(&pad));
        assert!(doc.spell_scratchpad().is_some(), "with its spell session");
        let again = store.ensure_scratchpad(&doc).expect("still there");
        assert!(Rc::ptr_eq(&field, &again), "built once");
    }

    /// The two content-free markers have no scratchpad to build.
    #[test]
    fn a_book_end_marker_has_no_scratchpad() {
        let (ctx, store, _, items) = project(1);
        let mut dto = binder_item_commands::get_binder_item(&ctx, &items[0])
            .unwrap()
            .unwrap();
        dto.sub_role = BinderItemSubRole::BookEnd;
        binder_item_commands::update_binder_item(&ctx, None, &dto.into()).unwrap();

        let doc = store.open(items[0]).expect("opens");
        assert!(!doc.carries_scratchpad());
        assert!(store.ensure_scratchpad(&doc).is_none());
    }

    /// A scratchpad shown and left untouched writes no row and marks nothing: the
    /// project is not unsaved, and a save has nothing to write for it.
    #[test]
    fn an_untouched_scratchpad_writes_no_row_and_marks_nothing() {
        let (ctx, store, _, items) = project(1);
        let doc = store.open(items[0]).expect("opens");
        let edited = store.edited_any().get();

        let field = store.ensure_scratchpad(&doc).expect("built");
        assert_eq!(text_of(&field), "");
        assert!(!doc.is_stale());
        doc.flush(None).unwrap();
        assert_eq!(stored(&ctx, items[0], ContentRole::ScratchpadText), None);
        assert!(!doc.dirty.get());
        assert_eq!(store.edited_any().get(), edited, "nothing to autosave");
        assert!(doc.has_rowless_field());
    }

    /// The first flush of a typed scratchpad creates its row. Typing marks the doc
    /// dirty and bumps the store's edit counter, but never the doc's own `edit_gen`:
    /// the cast overlay and the gallery watch the item's text, not its notes.
    #[test]
    fn typing_marks_the_doc_and_the_first_flush_creates_the_row() {
        let (ctx, store, _, items) = project(1);
        let doc = store.open(items[0]).expect("opens");
        let field = store.ensure_scratchpad(&doc).expect("built");
        let edited = store.edited_any().get();
        let gen_before = doc.edit_gen.get();

        type_into(&field, "Ask about the keeper.");
        (doc.mark_scratchpad_dirty_fn())();
        assert!(doc.dirty.get());
        assert_eq!(store.edited_any().get(), edited.wrapping_add(1));
        assert_eq!(doc.edit_gen.get(), gen_before, "edit_gen untouched");
        assert!(doc.is_stale());

        doc.flush(None).unwrap();
        let (id, text) =
            stored(&ctx, items[0], ContentRole::ScratchpadText).expect("the row now exists");
        assert_eq!(text.trim(), "Ask about the keeper.");
        assert_eq!(doc.scratchpad_content_id(), Some(id));
        assert!(
            doc.has_rowless_field(),
            "the scene text, never typed into, still has none"
        );
        assert!(
            stored(&ctx, items[0], ContentRole::SceneText).is_none(),
            "the scene text was not typed into, so it writes nothing"
        );
    }

    /// A document closed after only its scratchpad was typed into is remembered, and
    /// comes back with the scratchpad built and its typing history in it.
    #[test]
    fn the_remembered_pool_keeps_the_scratchpads_history() {
        let (_ctx, store, _, items) = project(1);
        let id = items[0];
        let doc = store.open(id).expect("opens");
        let field = store.ensure_scratchpad(&doc).expect("built");
        type_into(&field, "First thought.");
        assert!(doc.has_history(), "the scratchpad's history counts");
        drop(field);
        drop(doc);
        store.release(id, None);
        assert_eq!(store.remembered_count(), 1);

        let doc = store.open(id).expect("reopens");
        let field = doc.scratchpad().expect("handed back built");
        assert!(field.doc.can_undo(), "with its history");
        field.doc.undo().unwrap();
        assert_eq!(text_of(&field), "");
    }

    /// A merge folds the source's scratchpad into the target's. The target's scratchpad,
    /// built with no row, re-reads by `(item, role)` and shows the folded text, bound to
    /// the row the merge created, so its next flush updates that row instead of creating
    /// a second one. `reload` does it, and so does the `Content(Created)` path, which
    /// finds the doc through the new row's owner (`bind_created_rows`).
    #[test]
    fn a_reload_after_a_merge_picks_up_the_folded_scratchpad() {
        for through_created_event in [false, true] {
            let (ctx, store, work, items) = project(2);
            let (target, source) = (items[0], items[1]);
            add_row(&ctx, target, ContentRole::SceneText, "Alpha.");
            add_row(&ctx, source, ContentRole::SceneText, "Bravo.");
            add_row(
                &ctx,
                source,
                ContentRole::ScratchpadText,
                "Reread the join.",
            );
            let doc = store.open(target).expect("opens");
            let field = store.ensure_scratchpad(&doc).expect("built");
            assert_eq!(text_of(&field), "");

            binder_item_management_commands::merge_two_scenes(
                &ctx,
                None,
                &frontend::binder_item_management::MergeTwoScenesDto {
                    work_id: work,
                    target_id: target,
                    source_id: source,
                },
            )
            .expect("merge");

            if through_created_event {
                let (created, _) =
                    stored(&ctx, target, ContentRole::ScratchpadText).expect("the merge made it");
                assert_eq!(store.bind_created_rows(&[created]), vec![target]);
            } else {
                doc.reload();
            }
            assert_eq!(text_of(&field), "Reread the join.");
            let (row, _) = stored(&ctx, target, ContentRole::ScratchpadText).expect("created");
            assert_eq!(doc.scratchpad_content_id(), Some(row));

            type_into(&field, "Merged. ");
            doc.flush(None).unwrap();
            let rows = binder_item_commands::get_binder_item_relationship(
                &ctx,
                &target,
                &BinderItemRelationshipField::Contents,
            )
            .unwrap();
            let pads = content_commands::get_content_multi(&ctx, &rows)
                .unwrap()
                .into_iter()
                .flatten()
                .filter(|c| c.role == ContentRole::ScratchpadText)
                .count();
            assert_eq!(pads, 1, "one scratchpad row, never a second");
        }
    }

    /// A row created for one open item reloads that item's fields that were waiting for
    /// a row, and nothing else: not another open doc that also has a field waiting, and
    /// not a field of its own item that already has a row, even one whose stored text
    /// moved under it. Re-reading every field of every open doc on each created row, as
    /// this path did, reset typing histories in silence.
    #[test]
    fn a_created_row_reloads_only_its_owners_fields_without_a_row() {
        let (ctx, store, _, items) = project(2);
        let (owner, other) = (items[0], items[1]);
        let owner_text = add_row(&ctx, owner, ContentRole::SceneText, "Low tide.");
        add_row(&ctx, other, ContentRole::SceneText, "Fog.");
        let owner_doc = store.open(owner).expect("opens");
        let other_doc = store.open(other).expect("opens");
        let owner_pad = store.ensure_scratchpad(&owner_doc).expect("built");
        let other_pad = store.ensure_scratchpad(&other_doc).expect("built");
        assert!(owner_doc.has_rowless_field() && other_doc.has_rowless_field());

        // The owner's scene text moves under its editor (another writer), and then a
        // command gives the owner a scratchpad row.
        let mut row = content_commands::get_content(&ctx, &owner_text)
            .unwrap()
            .unwrap();
        row.data = "Low tide, rewritten elsewhere.".into();
        content_commands::update_content(&ctx, None, &row.into()).unwrap();
        let created = add_row(
            &ctx,
            owner,
            ContentRole::ScratchpadText,
            "Check the tide tables.",
        );

        assert_eq!(store.items_given_rows(&[created]), vec![owner]);
        assert_eq!(store.bind_created_rows(&[created]), vec![owner]);
        assert_eq!(text_of(&owner_pad), "Check the tide tables.");
        assert_eq!(owner_doc.scratchpad_content_id(), Some(created));
        let main = owner_doc.main.as_ref().expect("a scene text field");
        assert_eq!(
            main.doc.to_plain_text().unwrap_or_default().trim(),
            "Low tide.",
            "a field with a row is the Updated path's, never reloaded here"
        );
        assert_eq!(text_of(&other_pad), "", "the other doc is not touched");
        assert!(store.bind_created_rows(&[created + 10_000]).is_empty());
    }

    /// A command that takes away the row a field writes to (here, removed outright)
    /// leaves the field bound to whatever row of its role the item holds now: none, so
    /// it shows nothing and its next flush creates the row again rather than writing to
    /// one that is gone.
    #[test]
    fn a_removed_row_rebinds_the_field_that_wrote_to_it() {
        let (ctx, store, _, items) = project(1);
        let doc = store.open(items[0]).expect("opens");
        let field = store.ensure_scratchpad(&doc).expect("built");
        type_into(&field, "Ask about the keeper.");
        doc.flush(None).unwrap();
        let (row, _) = stored(&ctx, items[0], ContentRole::ScratchpadText).expect("written");

        content_commands::remove_content(&ctx, None, &row).unwrap();
        assert_eq!(store.rebind_removed_rows(&[row]), vec![items[0]]);
        assert_eq!(doc.scratchpad_content_id(), None);
        assert_eq!(text_of(&field), "");

        type_into(&field, "Again.");
        doc.flush(None).unwrap();
        let (again, text) =
            stored(&ctx, items[0], ContentRole::ScratchpadText).expect("created again");
        assert_ne!(again, row);
        assert_eq!(text.trim(), "Again.");
    }

    /// A merge folds the source's scratchpad into a target that had none; undone, the
    /// writer starts one on the target; the redo brings the merged one back and joins the
    /// new note onto its end (`common::prose_keep`). The open scratchpad was bound to the
    /// row the redo took away: the `Content(Removed)` path binds it to the merged row and
    /// shows the joined text.
    #[test]
    fn a_merge_redo_shows_the_note_typed_while_it_was_undone() {
        let (ctx, store, work, items) = project(2);
        let (target, source) = (items[0], items[1]);
        add_row(&ctx, target, ContentRole::SceneText, "Alpha.");
        add_row(&ctx, source, ContentRole::SceneText, "Bravo.");
        add_row(
            &ctx,
            source,
            ContentRole::ScratchpadText,
            "Ask Marthe about the lighthouse.",
        );
        let stack = Some(frontend::commands::undo_redo_commands::create_new_stack(
            &ctx,
        ));
        binder_item_management_commands::merge_two_scenes(
            &ctx,
            stack,
            &frontend::binder_item_management::MergeTwoScenesDto {
                work_id: work,
                target_id: target,
                source_id: source,
            },
        )
        .expect("merge");
        frontend::commands::undo_redo_commands::undo(&ctx, stack).expect("undo");

        let doc = store.open(target).expect("opens");
        let field = store.ensure_scratchpad(&doc).expect("built");
        type_into(&field, "The tide turns at four.");
        doc.flush(None).unwrap();
        let typed = doc.scratchpad_content_id().expect("its own row");

        frontend::commands::undo_redo_commands::redo(&ctx, stack).expect("redo");
        assert_eq!(store.rebind_removed_rows(&[typed]), vec![target]);
        let shown: Vec<String> = text_of(&field)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect();
        assert_eq!(
            shown,
            [
                "Ask Marthe about the lighthouse.",
                "The tide turns at four."
            ],
            "the merged note, then the one typed while the merge was undone"
        );
        let (merged, _) = stored(&ctx, target, ContentRole::ScratchpadText).expect("one row");
        assert_eq!(doc.scratchpad_content_id(), Some(merged));
    }

    /// A merge reloads the scene that stays (`OpenDoc::reload`). A scratchpad the merge
    /// left as it was keeps its typing history: only a scratchpad whose stored text moved
    /// is re-read.
    #[test]
    fn a_merge_keeps_the_history_of_a_scratchpad_it_did_not_change() {
        let (ctx, store, work, items) = project(2);
        let (target, source) = (items[0], items[1]);
        add_row(&ctx, target, ContentRole::SceneText, "Alpha.");
        add_row(&ctx, source, ContentRole::SceneText, "Bravo.");
        let doc = store.open(target).expect("opens");
        let field = store.ensure_scratchpad(&doc).expect("built");
        type_into(&field, "Reread the join.");
        doc.flush(None).unwrap();
        assert!(field.doc.can_undo(), "precondition: a history to keep");

        binder_item_management_commands::merge_two_scenes(
            &ctx,
            None,
            &frontend::binder_item_management::MergeTwoScenesDto {
                work_id: work,
                target_id: target,
                source_id: source,
            },
        )
        .expect("merge");
        doc.reload();
        assert!(field.doc.can_undo(), "the history is still there");
        assert_eq!(text_of(&field), "Reread the join.");
    }

    /// Restoring a recorded scratchpad into a row whose scratchpad nobody has opened
    /// builds it, writes the past into it and stores it.
    #[test]
    fn a_version_restore_reaches_an_unbuilt_scratchpad() {
        let (ctx, store, _, items) = project(1);
        let outcome = crate::versions::version_restore::apply(
            &store,
            items[0],
            &ContentRole::ScratchpadText,
            "What the notes said in March.",
            None,
            None,
        );
        assert_eq!(outcome, Ok(()));
        let (_, text) =
            stored(&ctx, items[0], ContentRole::ScratchpadText).expect("written to the store");
        assert_eq!(text.trim(), "What the notes said in March.");
        assert!(
            stored(&ctx, items[0], ContentRole::SceneText).is_none(),
            "nothing else of the row was written"
        );
    }

    /// The scratchpad's spell session sleeps until a view shows it, and goes back to
    /// sleep when the last one goes.
    #[test]
    fn the_scratchpad_viewer_count_follows_its_guards() {
        let (_ctx, store, _, items) = project(1);
        let doc = store.open(items[0]).expect("opens");
        store.ensure_scratchpad(&doc).expect("built");
        assert_eq!(doc.scratchpad_viewers(), 0);
        let a = doc.acquire_scratchpad_viewer();
        let b = doc.acquire_scratchpad_viewer();
        assert_eq!(doc.scratchpad_viewers(), 2);
        drop(a);
        assert_eq!(doc.scratchpad_viewers(), 1);
        drop(b);
        assert_eq!(doc.scratchpad_viewers(), 0);
    }
}
