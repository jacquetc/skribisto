// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Bringing a copy and the project together, step by step: the two files are
//! read into a plan, the writer reviews it and answers, and the merge is
//! written with those answers.
//!
//! The steps are [`CopiesViewModel`]'s, like the comparison and the
//! replacement, and run through the same gate before anything is read or
//! written ([`super::replace_step`]). [`ReviewSession`] is one review while it
//! is open: the plan and its answers ([`Review`]), and the signals the dialog
//! is bound to.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use teksilo::i18n::localized;
use teksilo::prelude::*;
use teksilo::widgets::{SegmentId, Toast, ToastAction};

use frontend::copy_management::{
    AnalyzeCopyMergeDto, ApplyCopyMergeDto, CopyMergeOutcome, CopyMergePlanDto, CopyMergeResultDto,
    MergeRowTextsDto, MergeRowTextsResultDto,
};

use super::merge::{self, Answer, Review};
use super::{COPIES_TOAST_ID, CopiesViewModel, CopyNow, Pending, commands, file_name, tagged};
use crate::shared::long_op::TrackedOp;
use crate::toast_scope::ToastWorkExt;

/// The segment that stands for an answer in a single-choice control.
pub(crate) fn segment_of(answer: Answer) -> SegmentId {
    SegmentId::from_u64(match answer {
        Answer::Mine => 1,
        Answer::Other => 2,
        Answer::Both => 3,
    })
}

/// The answer a segment stands for.
pub(crate) fn answer_of(segment: SegmentId) -> Option<Answer> {
    match segment.get() {
        1 => Some(Answer::Mine),
        2 => Some(Answer::Other),
        3 => Some(Answer::Both),
        _ => None,
    }
}

/// How far the reading of one text has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Reading {
    #[default]
    Loading,
    /// The two files no longer gave this text.
    Missing,
    Ready,
}

/// One text of a review, as the two files hold it. Djot source.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Texts {
    pub(crate) reading: Reading,
    pub(crate) has_base: bool,
    pub(crate) base: String,
    pub(crate) mine: String,
    pub(crate) other: String,
    /// What the answer in force leaves in the project. `None` while the text
    /// is a question without an answer: nothing is decided, so nothing is
    /// shown as the result.
    pub(crate) merged: Option<String>,
    /// Why the text could not be read, when the reading said it in words the
    /// writer can act on (the project itself does not read); `None` otherwise.
    pub(crate) why: Option<String>,
}

/// One review while it is open. Cheap to clone; clones share the review.
#[derive(Clone)]
pub(crate) struct ReviewSession {
    review: Rc<RefCell<Review>>,
    /// How many questions have no answer yet.
    unanswered: Signal<usize>,
    /// Whether "keep both for all" would answer anything.
    can_keep_both: Signal<bool>,
    /// The selected segment of each conflict's control, by conflict key. The
    /// list and an opened text show the same control over the same signal.
    selected: Rc<HashMap<String, Signal<Option<SegmentId>>>>,
    /// The texts opened so far, by row key.
    texts: Rc<RefCell<HashMap<String, Signal<Texts>>>>,
    /// What keeps the folder of a copy that came while the review is open and
    /// its operations read it.
    guard: Rc<RefCell<Option<super::Guard>>>,
}

impl ReviewSession {
    pub(crate) fn new(review: Review) -> Self {
        let selected = review
            .conflicts()
            .iter()
            .map(|c| {
                (
                    c.key.clone(),
                    Signal::new(review.answer(&c.key).map(segment_of)),
                )
            })
            .collect();
        Self {
            unanswered: Signal::new(review.unanswered()),
            can_keep_both: Signal::new(review.can_keep_both()),
            selected: Rc::new(selected),
            texts: Rc::new(RefCell::new(HashMap::new())),
            review: Rc::new(RefCell::new(review)),
            guard: Rc::new(RefCell::new(None)),
        }
    }

    /// Keep `guard` (a copy's folder) as long as the review is.
    pub(crate) fn hold(&self, guard: Option<super::Guard>) {
        *self.guard.borrow_mut() = guard;
    }

    /// What keeps the folder of the copy reviewed, if one does.
    pub(crate) fn guard(&self) -> Option<super::Guard> {
        self.guard.borrow().clone()
    }

    /// The plan and its answers, as they are now.
    pub(crate) fn review(&self) -> std::cell::Ref<'_, Review> {
        self.review.borrow()
    }

    pub(crate) fn unanswered(&self) -> Signal<usize> {
        self.unanswered.clone()
    }

    pub(crate) fn can_keep_both(&self) -> Signal<bool> {
        self.can_keep_both.clone()
    }

    /// The signal the control of the conflict `key` is bound to.
    pub(crate) fn selection(&self, key: &str) -> Signal<Option<SegmentId>> {
        self.selected
            .get(key)
            .cloned()
            .unwrap_or_else(|| Signal::new(None))
    }

    fn refresh(&self) {
        let (unanswered, can_keep_both) = {
            let review = self.review.borrow();
            (review.unanswered(), review.can_keep_both())
        };
        self.unanswered.set_if_changed(unanswered);
        self.can_keep_both.set_if_changed(can_keep_both);
    }

    /// The writer answered the conflict `key`.
    pub(crate) fn set_answer(&self, key: &str, answer: Answer) {
        if !self.review.borrow_mut().set_answer(key, answer) {
            return;
        }
        if let Some(selected) = self.selected.get(key) {
            selected.set_if_changed(Some(segment_of(answer)));
        }
        self.refresh();
    }

    /// Answer Both wherever nothing is chosen yet and both can be kept.
    /// Returns the keys answered.
    pub(crate) fn keep_both_for_all(&self) -> Vec<String> {
        let keys = self.review.borrow_mut().keep_both_for_all();
        for key in &keys {
            if let Some(selected) = self.selected.get(key) {
                selected.set_if_changed(Some(segment_of(Answer::Both)));
            }
        }
        self.refresh();
        keys
    }

    /// The text of the row `row_key`, as read so far: loading until it is.
    pub(crate) fn texts(&self, row_key: &str) -> Signal<Texts> {
        self.texts
            .borrow_mut()
            .entry(row_key.to_string())
            .or_insert_with(|| Signal::new(Texts::default()))
            .clone()
    }

    /// Whether the text of `row_key` was opened in this review.
    fn opened(&self, row_key: &str) -> bool {
        self.texts.borrow().contains_key(row_key)
    }

    /// The answer in force for the question the text `row_key` is, when it is
    /// one: a text conflict has the key of its row.
    fn text_answer(&self, row_key: &str) -> (bool, Option<Answer>) {
        let review = self.review.borrow();
        (review.conflict(row_key).is_some(), review.answer(row_key))
    }

    /// A reading of the text `row_key` came back, asked for the answer
    /// `choice`; `None` when it failed. A result for an answer the writer has
    /// since changed is dropped: the one asked for the new answer follows.
    pub(crate) fn texts_read(
        &self,
        row_key: &str,
        choice: Option<Answer>,
        read: Option<MergeRowTextsResultDto>,
    ) {
        let (is_question, answer) = self.text_answer(row_key);
        if answer != choice {
            return;
        }
        let texts = self.texts(row_key);
        texts.set(match read {
            Some(read) if read.found => Texts {
                reading: Reading::Ready,
                has_base: read.has_base,
                base: read.base,
                mine: read.mine,
                other: read.other,
                merged: (!is_question || answer.is_some()).then_some(read.merged),
                why: None,
            },
            _ => Texts {
                reading: Reading::Missing,
                ..Texts::default()
            },
        });
    }

    /// The reading of the text `row_key`, asked for with the answer `choice`,
    /// failed, and `why` words the failure when it can.
    pub(crate) fn texts_failed(&self, row_key: &str, choice: Option<Answer>, why: Option<String>) {
        let (_, answer) = self.text_answer(row_key);
        if answer != choice {
            return;
        }
        self.texts(row_key).set(Texts {
            reading: Reading::Missing,
            why,
            ..Texts::default()
        });
    }
}

/// Whether what a merge kept of the project is where Backups lists it: the
/// versions went to the app's own folder (`backups`, when there is one), and
/// the project's own version (`kept_mine`) is in it. A project kept as a
/// folder whose backups are on another drive may have been kept beside the
/// project instead, when it could not be copied there whole: it is then
/// named by its path, never said to be in Backups.
pub(super) fn kept_in_backups(backups: Option<&Path>, aside: &Path, kept_mine: &str) -> bool {
    backups == Some(aside) && (kept_mine.is_empty() || Path::new(kept_mine).starts_with(aside))
}

/// What is said when bringing the two together failed: with the place of the
/// file that was the project, when the error names one
/// (`frontend::copy_management::copies::KEPT_AT_TAG`), or with the place of the
/// copy that was brought in, when nothing was replaced and the error names
/// where that copy is kept (`INCOMING_KEPT_AT_TAG`): the project is then as it
/// was, and is not said to have changed. `now`: see [`CopyNow`].
pub(super) fn merge_failed(error: &str, now: CopyNow) -> LocalizedString {
    use frontend::copy_management::copies::{INCOMING_KEPT_AT_TAG, KEPT_AT_TAG};
    if let Some(kept) = tagged(error, INCOMING_KEPT_AT_TAG).filter(|kept| !kept.is_empty()) {
        return tr!(copies_merge_incoming_kept(path = kept));
    }
    match tagged(error, KEPT_AT_TAG) {
        Some(kept) if !kept.is_empty() => tr!(copies_merge_failed_kept(path = kept)),
        _ => super::folder_refusal(error, now)
            .or_else(|| super::failure_said(error))
            .or_else(|| super::request_refused(error, now))
            .unwrap_or_else(|| tr!(copies_merge_failed(error = super::reason_shown(error)))),
    }
}

impl CopiesViewModel {
    fn merge_toast(&self, toast: Toast, tracked: &TrackedOp) -> Toast {
        toast
            .scoped_op_id(COPIES_TOAST_ID, tracked.work_id(), tracked.op_id())
            .target_work(tracked.work_id())
    }

    // ── Read what bringing the two together would do ────────────────────────

    /// For tests: [`Self::begin_analyze_held`], with what keeps the copy's folder
    /// for the exchange that handed it over, if it came from one.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn begin_analyze(&self, ctx: &mut EventContext, mine: &str, other: &str) {
        let guard = self.guard_of(other);
        self.begin_analyze_held(ctx, mine, other, guard);
    }

    /// Read the project at `mine` and the copy at `other` into a plan, and
    /// show it for review. Nothing is written.
    ///
    /// The plan is of two files, so the window goes through the same gate as
    /// before a replacement: what is not in the project's file would be
    /// neither in the plan nor in what is written from it.
    ///
    /// `guard` keeps the folder of a copy that came while the plan is read.
    pub(crate) fn begin_analyze_held(
        &self,
        ctx: &mut EventContext,
        mine: &str,
        other: &str,
        guard: Option<super::Guard>,
    ) {
        // The answer stayed open for a while: this is still the project that
        // was compared, or nothing is done.
        if self.project_path().as_deref() != Some(mine) {
            return;
        }
        let now = self.left_behind(other, &guard);
        if !self.may_replace_now(ctx, now) {
            return;
        }
        let started = commands::analyze_copy_merge(
            &self.app_ctx,
            &AnalyzeCopyMergeDto {
                mine_path: mine.to_string(),
                other_path: other.to_string(),
            },
        );
        match started {
            Ok(op_id) => {
                self.hold_guard(&op_id, guard.or_else(|| self.guard_of(other)));
                let tracked = TrackedOp::start(&self.ids, op_id.clone());
                let shown = self.info(
                    ctx,
                    &tracked,
                    tr!(copies_merge_analyzing(name = file_name(other))),
                );
                self.pending.borrow_mut().insert(
                    op_id,
                    Pending::Analyze {
                        tracked,
                        mine: mine.to_string(),
                        other: other.to_string(),
                        shown,
                    },
                );
            }
            // Nothing started: a copy left in the exchange goes with the answer
            // that asked for this, and the notice says so.
            //
            // No test reaches this: the start of a long operation only queues
            // its use case and answers `Ok` with the operation's id
            // (`copy_management_controller::analyze_copy_merge`), and every
            // refusal comes later, as the operation's own ending. The branch
            // stands for a start that would one day refuse.
            Err(e) => self.refuse(
                ctx,
                Self::told(
                    true,
                    now,
                    None,
                    tr!(copies_merge_analyze_failed(error = e.to_string())),
                ),
            ),
        }
    }

    /// The plan is read: open the review, or say why there is none.
    pub(super) fn after_analyzed(
        &self,
        ctx: &mut EventContext,
        tracked: &TrackedOp,
        plan: CopyMergePlanDto,
        mine: &str,
        other: &str,
        guard: Option<super::Guard>,
    ) {
        if plan.outcome != frontend::copy_management::CopyMergeAnalysis::Ready {
            // No review opens: what kept the copy's folder for the reading lets
            // go before anything is said. A copy the writer left in the exchange
            // meanwhile is gone by then, and the notice says that, not what to
            // do before bringing it in again.
            let now = self.copy_after(other, guard);
            if let Some(refusal) = merge::analysis_refusal(&plan.outcome, &file_name(other), now) {
                self.show(
                    ctx,
                    self.merge_toast(Self::told(false, now, None, refusal), tracked),
                );
            }
            return;
        }
        // The window moved to another project while the two were read: a
        // review of the one it left is not shown over it.
        if self.project_path().as_deref() != Some(mine) {
            return;
        }
        let session = ReviewSession::new(Review::of(&plan, mine, other));
        session.hold(guard.or_else(|| self.guard_of(other)));
        super::merge_view::present_merge_review(ctx, self.clone(), session);
    }

    // ── One text, side by side ──────────────────────────────────────────────

    /// Read the text of the row `row_key` from the two files, and what the
    /// answer in force leaves of it. Asked when the writer opens the text, and
    /// again when they change its answer.
    pub(crate) fn load_texts(&self, session: &ReviewSession, row_key: &str) {
        let (_, choice) = session.text_answer(row_key);
        let texts = session.texts(row_key);
        // What was read stays on screen while it is read again.
        if texts.get().reading != Reading::Ready {
            texts.set(Texts::default());
        }
        let (mine, other) = {
            let review = session.review();
            (review.mine.clone(), review.other.clone())
        };
        let started = commands::merge_row_texts(
            &self.app_ctx,
            &MergeRowTextsDto {
                mine_path: mine,
                other_path: other.clone(),
                row_key: row_key.to_string(),
                choice: choice.map(Answer::name).unwrap_or_default().to_string(),
            },
        );
        match started {
            Ok(op_id) => {
                self.hold_guard(&op_id, session.guard().or_else(|| self.guard_of(&other)));
                let tracked = TrackedOp::start(&self.ids, op_id.clone());
                self.pending.borrow_mut().insert(
                    op_id,
                    Pending::Texts {
                        tracked,
                        session: session.clone(),
                        row_key: row_key.to_string(),
                        choice,
                    },
                );
            }
            Err(_) => session.texts_read(row_key, choice, None),
        }
    }

    /// The writer answered the conflict `key` in the review: record it, and
    /// read again what it leaves when that text is open.
    pub(crate) fn answer_conflict(&self, session: &ReviewSession, key: &str, answer: Answer) {
        session.set_answer(key, answer);
        if session.opened(key) {
            self.load_texts(session, key);
        }
    }

    /// "Keep both for all", and the texts it answered that are open read
    /// again.
    pub(crate) fn keep_both_for_all(&self, session: &ReviewSession) {
        for key in session.keep_both_for_all() {
            if session.opened(&key) {
                self.load_texts(session, &key);
            }
        }
    }

    // ── Bring the two together ──────────────────────────────────────────────

    /// Write the merge the review `session` describes, with its answers.
    /// Returns whether it started: when it did not, the writer was told why,
    /// and the review stays open with its answers.
    ///
    /// The review stayed open for a while, so everything is asked again: this
    /// is still the window's project, every question has an answer, and the
    /// window passes the gate of a replacement. The command then reads both
    /// files again and writes only if they still give the plan reviewed.
    pub(crate) fn begin_merge(&self, ctx: &mut EventContext, session: &ReviewSession) -> bool {
        let (mine, other, fingerprint, (choice_keys, choices), unanswered) = {
            let review = session.review();
            (
                review.mine.clone(),
                review.other.clone(),
                review.fingerprint.clone(),
                review.choices_for_apply(),
                review.unanswered(),
            )
        };
        if unanswered > 0 || self.project_path().as_deref() != Some(mine.as_str()) {
            return false;
        }
        // The review stays open on a refusal and keeps the copy: it can be
        // tried again from there.
        if !self.may_replace_now(ctx, CopyNow::Here) {
            return false;
        }
        let aside = self.aside_for(&mine);
        let started = commands::apply_copy_merge(
            &self.app_ctx,
            &ApplyCopyMergeDto {
                mine_path: mine.clone(),
                other_path: other.clone(),
                plan_fingerprint: fingerprint,
                choice_keys,
                choices,
                aside_dir: aside.to_string_lossy().into_owned(),
                replace: String::new(),
            },
        );
        match started {
            Ok(op_id) => {
                self.hold_guard(&op_id, session.guard().or_else(|| self.guard_of(&other)));
                let tracked = TrackedOp::start(&self.ids, op_id.clone());
                let _ = self.info(ctx, &tracked, tr!(copies_merging()));
                self.pending.borrow_mut().insert(
                    op_id,
                    Pending::Merge {
                        tracked,
                        target: mine,
                        other: other.clone(),
                        aside,
                        session: session.clone(),
                    },
                );
                self.tell_merge(&other, super::MergeNews::Started);
                true
            }
            Err(e) => {
                self.refuse(
                    ctx,
                    Toast::error(merge_failed(&e.to_string(), CopyNow::Here)),
                );
                false
            }
        }
    }

    /// The merged project is in place on disk: show it, unless the window has
    /// moved on, and say what was done and where the two versions from before
    /// are. Returns whether the window shows it.
    pub(super) fn after_merged(
        &self,
        ctx: &mut EventContext,
        tracked: &TrackedOp,
        target: &str,
        aside: &Path,
        done: &CopyMergeResultDto,
        session: &ReviewSession,
    ) -> bool {
        let shown = self.show_from_disk(ctx, tracked, target, aside);
        // Backups lists the app's own folder, not the project's: only what is
        // kept there can be said to be in Backups.
        let in_backups = kept_in_backups(self.aside_dir.as_deref(), aside, &done.mine_aside_path);
        // The binder shows the merged project by now, where an untitled scene may have
        // another number than when the review was made: the texts to reread are named as
        // it names them.
        let names = shown.then(|| self.names_shown(target)).flatten();
        let reread: Vec<String> = session
            .review()
            .texts_kept_both()
            .into_iter()
            .map(|row| {
                names
                    .as_ref()
                    .and_then(|names| names.shown_name(row.item_uid()?))
                    .unwrap_or_else(|| row.title.clone())
            })
            .collect();
        let details = merge::merged_details(done, in_backups, &reread);
        let body = localized(move || {
            details
                .iter()
                .map(LocalizedString::resolve_now)
                .collect::<Vec<_>>()
                .join(" ")
        });
        let mut toast = if shown {
            Toast::success(tr!(copies_merge_done()))
        } else {
            Toast::warning(tr!(copies_merge_done_unsaved()))
        }
        .body(body)
        // It names the way back and the texts to reread: it stays until the
        // writer closes it.
        .persistent();
        // The way back is the one Backups offers: the version set aside opens
        // in a window of its own, whose Restore puts it back as the project,
        // keeping the merged file first.
        if !done.mine_aside_path.is_empty() {
            let kept = done.mine_aside_path.clone();
            toast = toast.action(
                ToastAction::new(tr!(copies_merge_put_back()), move |c| {
                    crate::shell::windows::open_or_focus_project(c, &kept);
                })
                .tooltip(tr!(copies_merge_put_back_tooltip())),
            );
        }
        ctx.show_toast(self.merge_toast(toast, tracked));
        shown
    }

    /// What the binder calls the items of the project just opened from `target`.
    fn names_shown(&self, target: &str) -> Option<crate::models::NameContext> {
        let open = frontend::commands::work_info_commands::get_all_work_info(&self.app_ctx).ok()?;
        let work = open
            .iter()
            .find(|info| info.file_name.as_deref() == Some(target))?
            .work?;
        Some(crate::models::NameContext::read(&self.app_ctx, work))
    }

    /// The merge ended with nothing brought together: say which way, and offer
    /// to read the two again when one of them changed meanwhile.
    ///
    /// `guard` is what kept the copy's folder for the merge. The offer to read
    /// the two again keeps it, as long as its notice stays. Every other ending
    /// lets it go before anything is said: a copy the writer left in the
    /// exchange meanwhile is gone by then, and the notice says that, not what to
    /// do before bringing it in again.
    pub(super) fn not_merged(
        &self,
        ctx: &mut EventContext,
        tracked: &TrackedOp,
        done: &CopyMergeResultDto,
        mine: &str,
        other: &str,
        guard: Option<super::Guard>,
    ) {
        let toast = if done.outcome == CopyMergeOutcome::PlanChanged {
            let Some(said) = merge::not_merged(done, &file_name(other), CopyNow::Here) else {
                return;
            };
            let (vm, mine, other) = (self.clone(), mine.to_string(), other.to_string());
            Toast::warning(said)
                .persistent()
                .action(ToastAction::primary(
                    tr!(copies_merge_look_again()),
                    move |c| vm.begin_analyze_held(c, &mine, &other, guard.clone()),
                ))
        } else {
            let now = self.copy_after(other, guard);
            let Some(said) = merge::not_merged(done, &file_name(other), now) else {
                return;
            };
            // A merge that kept the copy brought in (it was no longer where
            // it came from, or the project's file was replaced by somebody
            // else after the merge wrote) names where in its result: that
            // copy is on this computer, and is not said to be gone from it.
            Self::told(
                false,
                now.unless_kept(!done.other_aside_path.is_empty()),
                None,
                said,
            )
        };
        self.show(ctx, self.merge_toast(toast, tracked));
    }
}
