// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The review shown before a copy and the project are brought together, and
//! one text of it side by side.
//!
//! Thin: both dialogs show a [`ReviewSession`] and call [`CopiesViewModel`].
//! The review is a card of a fixed preferred size whose body scrolls, like the
//! report of an import (`import_scrivener::report_panel`): a plan lists every
//! difference between two files, so the lists grow and the dialog does not.
//!
//! * **What it is measured against comes first**, then what the writer is told
//!   and does not decide, then the questions, then what needs no answer.
//! * **A question is a single-choice control**, with the default selected when
//!   the plan gave one. A text that both changed has none: nothing is selected
//!   and **Bring together** stays disabled until every question has an answer.
//!   The line beside the buttons says how many remain.
//! * **A text opens in a dialog of its own**, over the review: this project's
//!   version and the copy's side by side, the version both started from when
//!   there is one, and what the answer leaves. All four are the app's
//!   read-only prose view over a document of their own, on the page, so the
//!   writer reads prose and never markup.
//! * **Cancel and Escape write nothing.** Focus opens on Cancel: an Enter
//!   pressed too early closes the review.

use std::cell::RefCell;
use std::rc::Rc;

use teksilo::core::accesskit::{Live, Role};
use teksilo::core::modal::{ModalCloseBehavior, ModalPresentation, ModalRequest};
use teksilo::core::styles::PanelVariant;
use teksilo::i18n::{LocalizedString, localized};
use teksilo::prelude::*;
use teksilo::text_document::TextDocument;
use teksilo::widgets::rich_text::{RichTextEditor, ScrollPolicy};
use teksilo::widgets::{
    Accordion, Button, ButtonVariant, Divider, Expand, FixedSize, HStack, Padding, Panel,
    ScrollArea, Segment, SegmentedControl, Spacer, TextWidget, VStack,
};

use super::CopiesViewModel;
use super::file_name;
use super::merge::{self, Answer, Conflict, ConflictKind, Group, Row};
use super::merge_flow::{Reading, ReviewSession, Texts, answer_of, segment_of};

/// The review's preferred size, and the floor it does not shrink past in a
/// smaller window.
const REVIEW_W: f32 = 680.0;
const REVIEW_H: f32 = 580.0;
const MIN_REVIEW_W: f32 = 460.0;
const MIN_REVIEW_H: f32 = 340.0;
/// The gutter left between a shrunk dialog and the window's edge.
const VIEWPORT_MARGIN: f32 = 24.0;

/// The size of one text side by side.
const TEXT_W: f32 = 760.0;
const TEXT_H: f32 = 580.0;

/// The review's size in a slot of `slot_w` × `slot_h`: the preferred size when
/// it fits, else the slot less the gutter, never under the floor nor over the
/// slot.
fn review_size(slot_w: f32, slot_h: f32) -> (f32, f32) {
    fn fit(slot: f32, preferred: f32, floor: f32) -> f32 {
        if slot >= preferred {
            preferred
        } else {
            (slot - VIEWPORT_MARGIN).max(floor).min(slot)
        }
    }
    (
        fit(slot_w, REVIEW_W, MIN_REVIEW_W),
        fit(slot_h, REVIEW_H, MIN_REVIEW_H),
    )
}

/// Show the review `session` holds over the window that asked for it.
pub(super) fn present_merge_review(
    ctx: &mut EventContext,
    vm: CopiesViewModel,
    session: ReviewSession,
) {
    ctx.present_modal(
        ModalRequest::deferred(move |t| t.add(MergeReviewPanel::new(vm.clone(), session.clone())))
            .presentation(ModalPresentation::InTree)
            // Not a click outside: the answers given would go with it.
            .close_behavior(ModalCloseBehavior::EscapeKey)
            .title(tr!(copies_merge_title()))
            .size(REVIEW_W as u32, REVIEW_H as u32),
    );
}

pub(super) struct MergeReviewPanel {
    vm: CopiesViewModel,
    session: ReviewSession,
    root_child: Option<WidgetId>,
    /// **Cancel**, where focus opens ([`Widget::initial_focus_hint`]).
    cancel_button: Option<WidgetId>,
    w: Signal<f32>,
    h: Signal<f32>,
}

impl MergeReviewPanel {
    pub(super) fn new(vm: CopiesViewModel, session: ReviewSession) -> Self {
        Self {
            vm,
            session,
            root_child: None,
            cancel_button: None,
            w: Signal::new(REVIEW_W),
            h: Signal::new(REVIEW_H),
        }
    }
}

impl std::fmt::Debug for MergeReviewPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeReviewPanel").finish()
    }
}

impl Widget for MergeReviewPanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let body = review_body(&self.vm, &self.session);
        let cancel = ctx.add(
            Button::new(tr!(copies_merge_cancel()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(|c| c.dismiss_modal()),
        );
        self.cancel_button = Some(cancel);
        let footer = footer(&self.vm, &self.session, cancel);
        let root = teksu!(ctx => FixedSize {
            width: self.w.clone()
            height: self.h.clone()
            Panel {
                variant: PanelVariant::Raised
                corner_radius: 10.0
                padding: 0.0
                VStack {
                    spacing: 0.0
                    // `Expand::horizontal` around each bar: a height-only `FixedSize`
                    // reports its child's own width, and the bar would not span the card.
                    Expand::horizontal {
                        FixedSize {
                            height: 44.0
                            Padding::symmetric(8.0, 18.0) {
                                TextWidget::new(tr!(copies_merge_title())) {
                                    style: TextStyleRole::BodyBold
                                    color: TextRole::Primary
                                }
                            }
                        }
                    }
                    Expand::horizontal {
                        Divider
                    }
                    Expand::vertical {
                        ScrollArea {
                            Padding::symmetric(16.0, 20.0) {
                                child: body
                            }
                        }
                    }
                    Expand::horizontal {
                        Divider
                    }
                    Expand::horizontal {
                        FixedSize {
                            height: 52.0
                            Padding::symmetric(10.0, 18.0) {
                                child: footer
                            }
                        }
                    }
                }
            }
        });
        self.root_child = Some(root);
        vec![root]
    }

    /// Focus opens on **Cancel**: left to the modal's own fallback, the first
    /// focus stop in tree order, it would open on the first question, where an
    /// arrow key pressed too early changes an answer.
    fn initial_focus_hint(&self) -> Option<WidgetId> {
        self.cancel_button
    }

    /// Announce the dialog by its title: `present_modal` does not wrap a
    /// hand-drawn panel in a container that would.
    fn accessibility(&self, builder: &mut teksilo::core::accessibility::AccessNodeBuilder) {
        builder.set_role(Role::Dialog);
        builder.set_name(tr!(copies_merge_title()).resolve_now());
    }

    /// Always the preferred size, so the slot the overlay hands back is
    /// `min(preferred, window)` on every pass; the dialog then takes what fits
    /// of it.
    fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
        if let (Some(slot_w), Some(slot_h)) = (proposal.width, proposal.height) {
            let (w, h) = review_size(slot_w, slot_h);
            self.w.set_if_changed(w);
            self.h.set_if_changed(h);
        }
        Size::new(REVIEW_W, REVIEW_H).into()
    }

    /// Centre the dialog in its slot, at the size that fits.
    fn place_children(
        &self,
        bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [teksilo::core::widget::WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        let (w, h) = review_size(bounds.width, bounds.height);
        let origin = Point::new(
            bounds.x + ((bounds.width - w) / 2.0).max(0.0),
            bounds.y + ((bounds.height - h) / 2.0).max(0.0),
        );
        for child in children.iter_mut() {
            child.origin = origin;
            child.size = Size::new(w, h);
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root_child.into_iter().collect()
    }
}

/// A line of small text that wraps.
fn small(text: LocalizedString, color: TextRole) -> TextWidget {
    TextWidget::new(text)
        .style(TextStyleRole::Small)
        .color(color)
}

/// The title of a part of the review.
fn heading(text: LocalizedString) -> TextWidget {
    TextWidget::new(text)
        .style(TextStyleRole::SmallBold)
        .color(TextRole::Primary)
}

/// What the merge is measured against, the notices, the questions, then what
/// needs no answer.
fn review_body(vm: &CopiesViewModel, session: &ReviewSession) -> VStack {
    let review = session.review();
    let mut body = VStack::new().spacing(14.0).child(
        VStack::new()
            .spacing(4.0)
            .child(small(
                tr!(copies_merge_intro(name = file_name(&review.other))),
                TextRole::Primary,
            ))
            .child(small(merge::base_line(&review.base), TextRole::Secondary)),
    );

    let notices = review.notice_lines();
    if !notices.is_empty() {
        let mut lines = VStack::new().spacing(4.0);
        for notice in notices {
            lines = lines.child(small(notice, TextRole::Secondary));
        }
        body = body.child(lines);
    }

    let mut decide = VStack::new()
        .spacing(10.0)
        .child(heading(tr!(copies_merge_section_decide())));
    let groups = review.groups();
    if groups.is_empty() {
        decide = decide.child(small(
            tr!(copies_merge_nothing_to_decide()),
            TextRole::Secondary,
        ));
    }
    for group in &groups {
        decide = decide.child(group_view(vm, session, group));
    }
    body = body.child(decide);

    let merged = review.merged_rows();
    if !merged.is_empty() {
        let mut rows = VStack::new().spacing(4.0);
        for row in &merged {
            rows = rows.child(merged_row_view(vm, session, row));
        }
        body = body.child(section(
            tr!(copies_merge_section_merged(count = merged.len() as i64)),
            rows,
        ));
    }

    let taken = review.taken_rows();
    if !taken.is_empty() {
        let mut rows = VStack::new().spacing(4.0);
        for row in &taken {
            rows = rows.child(small(row.label(), TextRole::Secondary));
        }
        body = body.child(section(
            tr!(copies_merge_section_taken(count = taken.len() as i64)),
            rows,
        ));
    }

    body.child(small(
        tr!(copies_merge_kept_count(count = review.kept_count() as i64)),
        TextRole::Secondary,
    ))
}

/// A list under a title that folds it away. Open at first: the writer is
/// shown everything the merge does before agreeing to it.
fn section(title: LocalizedString, rows: VStack) -> Accordion {
    Accordion::new(title, Signal::new(true))
        .title_style(TextStyleRole::SmallBold)
        .title_color(TextRole::Primary)
        .content(Padding::new(4.0, 0.0, 4.0, 20.0).child(rows))
}

/// A row to decide: what it is, then its questions.
fn group_view(vm: &CopiesViewModel, session: &ReviewSession, group: &Group) -> VStack {
    let mut questions = VStack::new().spacing(10.0);
    for conflict in &group.conflicts {
        questions = questions.child(conflict_view(vm, session, &group.row, conflict));
    }
    VStack::new()
        .spacing(6.0)
        .child(small(group.row.label(), TextRole::Primary))
        .child(Padding::new(0.0, 0.0, 0.0, 14.0).child(questions))
}

/// What a screen reader hears on the control answering `conflict`: which row
/// and which question, not "which to keep" once per question.
fn answer_name(row: &Row, conflict: &Conflict) -> LocalizedString {
    let (row, question) = (row.label(), conflict.sentence());
    localized(move || {
        tr!(copies_merge_answer_for(
            row = row.resolve_now(),
            question = question.resolve_now()
        ))
        .resolve_now()
    })
}

/// The single-choice control of `conflict`: its allowed answers, the one in
/// force selected. Shared by the list and by the text opened from it, over
/// the session's one signal for that conflict.
fn answer_control(
    vm: &CopiesViewModel,
    session: &ReviewSession,
    row: &Row,
    conflict: &Conflict,
) -> SegmentedControl {
    let mut control =
        SegmentedControl::new(session.selection(&conflict.key)).label(answer_name(row, conflict));
    for answer in &conflict.allowed {
        control = control.segment(Segment::new(answer.label()).id(segment_of(*answer)));
    }
    let (vm, session, key) = (vm.clone(), session.clone(), conflict.key.clone());
    control.on_change(move |segment, _| {
        if let Some(answer) = answer_of(segment) {
            vm.answer_conflict(&session, &key, answer);
        }
    })
}

/// The button that opens the text of `row` side by side.
fn open_text_button(
    vm: &CopiesViewModel,
    session: &ReviewSession,
    row: &Row,
) -> impl Widget + use<> {
    let label = row.label();
    let named = localized(move || {
        tr!(copies_merge_open_text_named(row = label.resolve_now())).resolve_now()
    });
    let (vm, session, row) = (vm.clone(), session.clone(), row.clone());
    Button::new(tr!(copies_merge_open_text()))
        .variant(ButtonVariant::Plain)
        .on_activate_fn(move |c| present_merge_text(c, &vm, &session, &row))
        .access_label(named)
}

/// One question: what disagrees, the two versions when they are values, and
/// the answers.
fn conflict_view(
    vm: &CopiesViewModel,
    session: &ReviewSession,
    row: &Row,
    conflict: &Conflict,
) -> VStack {
    let mut view = VStack::new()
        .spacing(4.0)
        .child(small(conflict.sentence(), TextRole::Primary));
    for line in conflict.value_lines() {
        view = view.child(small(line, TextRole::Secondary));
    }
    let mut answers = HStack::new()
        .spacing(8.0)
        .child(answer_control(vm, session, row, conflict));
    if conflict.kind == ConflictKind::Text && row.is_text() {
        answers = answers.child(open_text_button(vm, session, row));
    }
    view.child(answers.child(Spacer::new()))
}

/// A row that merged without a question. A text can be opened, to read what
/// the merge made of it.
fn merged_row_view(vm: &CopiesViewModel, session: &ReviewSession, row: &Row) -> HStack {
    let line = HStack::new()
        .spacing(8.0)
        .child(Expand::horizontal().child(small(row.label(), TextRole::Secondary)));
    if row.is_text() {
        line.child(open_text_button(vm, session, row))
    } else {
        line
    }
}

/// The footer: **Keep both for all**, how many answers are still needed, then
/// **Cancel** (`cancel`) and **Bring together**.
fn footer(vm: &CopiesViewModel, session: &ReviewSession, cancel: WidgetId) -> HStack {
    let remaining = session
        .unanswered()
        .map(|count| tr!(copies_merge_remaining(count = *count as i64)).resolve_now());
    let (both_vm, both_session) = (vm.clone(), session.clone());
    let (apply_vm, apply_session) = (vm.clone(), session.clone());
    HStack::new()
        .spacing(8.0)
        .child(
            Button::new(tr!(copies_merge_keep_both_all()))
                .variant(ButtonVariant::Plain)
                .tooltip(tr!(copies_merge_keep_both_all_tooltip()))
                .enabled(session.can_keep_both())
                .on_activate_fn(move |_| both_vm.keep_both_for_all(&both_session)),
        )
        .child(
            Expand::horizontal().child(
                TextWidget::new(lit!(""))
                    .text(remaining)
                    .style(TextStyleRole::Small)
                    .color(TextRole::Secondary)
                    .single_line()
                    .access_live(Live::Polite),
            ),
        )
        .child(cancel)
        .child(
            Button::new(tr!(copies_merge_apply()))
                .variant(ButtonVariant::Filled)
                .enabled(session.unanswered().map(|count| *count == 0))
                // The review closes only once the merge has started: a refusal
                // (something unsaved, a save running) leaves it open with its
                // answers.
                .on_activate_fn(move |c| {
                    if apply_vm.begin_merge(c, &apply_session) {
                        c.dismiss_modal();
                    }
                }),
        )
}

// ── One text, side by side ──────────────────────────────────────────────────

/// Open the text of `row` over the review: it is read from the two files now.
fn present_merge_text(
    ctx: &mut EventContext,
    vm: &CopiesViewModel,
    session: &ReviewSession,
    row: &Row,
) {
    vm.load_texts(session, &row.key);
    let (vm, session, row) = (vm.clone(), session.clone(), row.clone());
    let title = row.label();
    ctx.present_modal(
        ModalRequest::deferred(move |t| {
            t.add(MergeTextPanel::new(
                vm.clone(),
                session.clone(),
                row.clone(),
            ))
        })
        .presentation(ModalPresentation::InTree)
        .title(title)
        .size(TEXT_W as u32, TEXT_H as u32)
        .close_behavior(ModalCloseBehavior::EscapeOrClickOutside),
    );
}

/// The four documents of one text: this project's, the copy's, the common
/// version, and what the answer leaves.
///
/// Owned by the panel so they survive a rebuild, and loaded only when what
/// they show changed: a fresh load resets where the writer had scrolled to.
struct TextPanes {
    docs: [TextDocument; 4],
    loaded: RefCell<[String; 4]>,
}

impl TextPanes {
    fn new() -> Self {
        Self {
            docs: std::array::from_fn(|_| TextDocument::new()),
            loaded: RefCell::new(std::array::from_fn(|_| String::new())),
        }
    }

    fn show(&self, texts: &Texts) {
        let wanted = [
            texts.mine.as_str(),
            texts.other.as_str(),
            if texts.has_base { &texts.base } else { "" },
            texts.merged.as_deref().unwrap_or_default(),
        ];
        let mut loaded = self.loaded.borrow_mut();
        for ((doc, wanted), loaded) in self.docs.iter().zip(wanted).zip(loaded.iter_mut()) {
            if loaded == wanted {
                continue;
            }
            // A text that does not load leaves the pane empty, never showing
            // the one that was there before.
            if doc.set_djot_sync(wanted).is_err() {
                let _ = doc.set_djot_sync("");
            }
            *loaded = wanted.to_string();
        }
    }
}

struct MergeTextPanel {
    vm: CopiesViewModel,
    session: ReviewSession,
    row: Row,
    panes: Rc<TextPanes>,
    root_child: Option<WidgetId>,
    close_button: Option<WidgetId>,
}

impl MergeTextPanel {
    fn new(vm: CopiesViewModel, session: ReviewSession, row: Row) -> Self {
        Self {
            vm,
            session,
            row,
            panes: Rc::new(TextPanes::new()),
            root_child: None,
            close_button: None,
        }
    }

    /// One version: what it is, over the text on the page.
    fn pane(&self, index: usize, label: Signal<String>) -> Expand {
        // The text is manuscript text: it is shown on the page.
        let editor = RichTextEditor::read_only(self.panes.docs[index].clone())
            .background(crate::shared::page::PAGE)
            .content_padding_symmetric(6.0, 8.0)
            .h_scroll_policy(ScrollPolicy::AlwaysOff)
            .access_label(label.get());
        Expand::new().child(
            VStack::new()
                .spacing(4.0)
                .child(
                    TextWidget::new(lit!(""))
                        .text(label)
                        .style(TextStyleRole::SmallBold)
                        .color(TextRole::Primary)
                        .single_line(),
                )
                .child(Expand::vertical().child(editor)),
        )
    }
}

impl std::fmt::Debug for MergeTextPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeTextPanel").finish()
    }
}

/// What the line over the texts says while they are read, or when they could
/// not be.
fn reading_line(texts: &Texts) -> String {
    match texts.reading {
        Reading::Loading => tr!(copies_merge_text_loading()).resolve_now(),
        Reading::Missing => texts
            .why
            .clone()
            .unwrap_or_else(|| tr!(copies_merge_text_missing()).resolve_now()),
        Reading::Ready => String::new(),
    }
}

/// The title of the common version's pane: said plainly when the two files
/// record none.
fn base_title(texts: &Texts) -> String {
    if texts.reading == Reading::Ready && !texts.has_base {
        tr!(copies_merge_text_no_base()).resolve_now()
    } else {
        tr!(copies_merge_text_base()).resolve_now()
    }
}

/// The title of the result's pane: a question without an answer has no result
/// yet.
fn result_title(texts: &Texts) -> String {
    if texts.reading == Reading::Ready && texts.merged.is_none() {
        tr!(copies_merge_text_result_unanswered()).resolve_now()
    } else {
        tr!(copies_merge_text_result()).resolve_now()
    }
}

impl Widget for MergeTextPanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let texts = self.session.texts(&self.row.key);
        self.panes.show(&texts.get());
        let panes = self.panes.clone();
        ctx.effect(&texts, move |texts| panes.show(texts));

        // A text that is a question carries its answers here too.
        let question = self
            .session
            .review()
            .conflict(&self.row.key)
            .cloned()
            .map(|conflict| {
                let mut answers = VStack::new()
                    .spacing(4.0)
                    .child(small(conflict.sentence(), TextRole::Primary))
                    .child(
                        HStack::new()
                            .spacing(8.0)
                            .child(answer_control(
                                &self.vm,
                                &self.session,
                                &self.row,
                                &conflict,
                            ))
                            .child(Spacer::new()),
                    );
                if conflict.allowed.contains(&Answer::Both) {
                    answers = answers.child(small(
                        tr!(copies_merge_text_both_hint()),
                        TextRole::Secondary,
                    ));
                }
                answers
            });

        let top = HStack::new()
            .spacing(10.0)
            .child(self.pane(0, Signal::new(tr!(copies_merge_text_mine()).resolve_now())))
            .child(self.pane(1, Signal::new(tr!(copies_merge_text_other()).resolve_now())));
        let bottom = HStack::new()
            .spacing(10.0)
            .child(self.pane(2, texts.map(base_title)))
            .child(self.pane(3, texts.map(result_title)));
        let close = ctx
            .add(Button::new(tr!(copies_merge_text_close())).on_activate_fn(|c| c.dismiss_modal()));
        self.close_button = Some(close);

        let root = teksu!(ctx => FixedSize {
            width: TEXT_W
            height: TEXT_H
            Panel {
                variant: PanelVariant::Raised
                corner_radius: 10.0
                padding: 14.0
                VStack {
                    spacing: 8.0
                    TextWidget::new(self.row.label()) {
                        style: TextStyleRole::BodyBold
                        color: TextRole::Primary
                    }
                    child_opt: question
                    TextWidget::new(lit!("")) {
                        text: texts.map(reading_line)
                        style: TextStyleRole::Small
                        color: TextRole::Secondary
                        access_live: Live::Polite
                    }
                    Expand::vertical {
                        child: top
                    }
                    Expand::vertical {
                        child: bottom
                    }
                    HStack {
                        Spacer
                        child: close
                    }
                }
            }
        });
        self.root_child = Some(root);
        vec![root]
    }

    /// Focus opens on **Close**, not in the first text.
    fn initial_focus_hint(&self) -> Option<WidgetId> {
        self.close_button
    }

    /// Announce the dialog by the text it shows: `present_modal` does not wrap
    /// a hand-drawn panel in a container that would.
    fn accessibility(&self, builder: &mut teksilo::core::accessibility::AccessNodeBuilder) {
        builder.set_role(Role::Dialog);
        builder.set_name(self.row.label().resolve_now());
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root_child.into_iter().collect()
    }
}

#[cfg(test)]
mod reading_tests {
    use super::*;

    /// A text that could not be read says why when the failure said it in words
    /// the writer can act on, and the general sentence otherwise.
    #[test]
    fn a_text_that_could_not_be_read_says_why_when_it_is_known() {
        let missing = Texts {
            reading: Reading::Missing,
            ..Texts::default()
        };
        assert_eq!(
            reading_line(&missing),
            tr!(copies_merge_text_missing()).resolve_now()
        );
        let said = tr!(copies_project_unreadable(path = "/books/Novel".to_string())).resolve_now();
        let unreadable = Texts {
            why: Some(said.clone()),
            ..missing
        };
        assert_eq!(reading_line(&unreadable), said);
    }
}
