// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `SyncNoticesBanner`: what [`SyncWatchViewModel`] found beside the project,
//! said in strips above the editor.
//!
//! - **Open on another computer.** A notice, never a question and never a lock:
//!   a presence file left behind by a computer that went away cannot be told
//!   from a live one with certainty, and a dialog that blocks on it would block
//!   on nothing. It can be closed; it comes back when what it says changes.
//! - **Another version kept by a sync service.** Stays until answered: it is
//!   about work the writer may believe is in the project. Open it (a copy, in
//!   a window of its own), bring it together with the project (this window's
//!   state is saved first, then a copy of the other version is compared with
//!   the project as Work ▸ Bring in a copy… compares one), move it to the
//!   backups, or leave it where it is.
//! - **The project may have been renamed**, while it is gone from its path.
//!
//! Zero height when there is nothing to say. Every window on the Work shows
//! the same strips: the state is the Work's.
//!
//! Not a view-model: the state is [`SyncWatchViewModel`]'s.

use teksilo::core::BindingLevel;
use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::widgets::*;

use skrib_format::presence::Liveness;

use super::sync_watch_vm::{OtherComputer, SiblingError, SiblingNotice, SyncWatchViewModel};
use crate::toast_scope::ToastWorkExt;

/// Dedup id (Work-scoped) of the toast answering a choice about another version.
const SIBLING_TOAST_ID: &str = "sync.sibling";

/// The line saying a project is, or was left, open on another computer.
pub fn other_title(other: &OtherComputer) -> LocalizedString {
    let name = other.name.clone();
    match (other.liveness, other.opened, other.seen) {
        (Liveness::Open, Some(opened), _) => tr!(sync_open_elsewhere_title(
            name = name,
            time = crate::shared::stamps::stamp(opened)
        )),
        (Liveness::Open, None, _) => tr!(sync_open_elsewhere_title_undated(name = name)),
        (Liveness::LeftOpen, _, Some(seen)) => tr!(sync_left_open_title(
            name = name,
            time = crate::shared::stamps::stamp(seen)
        )),
        (Liveness::LeftOpen, _, None) => tr!(sync_left_open_title_undated(name = name)),
    }
}

/// What it means, under the line.
pub fn other_description(liveness: Liveness) -> LocalizedString {
    match liveness {
        Liveness::Open => tr!(sync_open_elsewhere_description()),
        Liveness::LeftOpen => tr!(sync_left_open_description()),
    }
}

/// What another version is, under its line.
pub fn sibling_description(notice: &SiblingNotice) -> LocalizedString {
    if notice.own_version {
        tr!(sync_sibling_description_own())
    } else {
        tr!(sync_sibling_description())
    }
}

/// Bring another version together with this window's project:
/// `copies::bring_together_action`.
pub type BringTogether = crate::copies::BringTogether;

pub struct SyncNoticesBanner {
    watch: SyncWatchViewModel,
    work_id: Signal<Option<u64>>,
    bring_together: BringTogether,
    /// Where the other version is copied: the app's folder of versions set
    /// aside (`backup_paths::set_aside_dir`). `None` when the platform offers
    /// none.
    set_aside_dir: Option<std::path::PathBuf>,
    root_child: Option<WidgetId>,
}

impl SyncNoticesBanner {
    pub fn new(
        watch: SyncWatchViewModel,
        work_id: Signal<Option<u64>>,
        bring_together: BringTogether,
    ) -> Self {
        Self {
            watch,
            work_id,
            bring_together,
            set_aside_dir: crate::backup_paths::set_aside_dir(),
            root_child: None,
        }
    }

    /// The banner, copying versions into `dir` rather than into the app's own
    /// folder: for a test, which must not write into the writer's data.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn setting_aside_in(mut self, dir: &std::path::Path) -> Self {
        self.set_aside_dir = Some(dir.to_path_buf());
        self
    }

    fn other_strip(&self, other: OtherComputer) -> Banner {
        let watch = self.watch.clone();
        let banner = match other.liveness {
            Liveness::Open => Banner::warning(other_title(&other)),
            Liveness::LeftOpen => Banner::info(other_title(&other)),
        };
        banner
            .description(other_description(other.liveness))
            .on_dismiss(move |_| watch.close_other(&other))
    }

    fn sibling_strip(&self, notice: SiblingNotice) -> Banner {
        let title = tr!(sync_sibling_title(name = notice.sibling.name.clone()));
        let description = sibling_description(&notice);

        let open = {
            let watch = self.watch.clone();
            let work_id = self.work_id.clone();
            let sibling = notice.sibling.clone();
            let set_aside_dir = self.set_aside_dir.clone();
            Button::new(tr!(sync_sibling_open()))
                .variant(ButtonVariant::Filled)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    let kept = set_aside_dir
                        .as_deref()
                        .ok_or(SiblingError::NoFolder)
                        .and_then(|dir| watch.sibling_to_open(&sibling, dir));
                    match kept {
                        Ok(kept) => {
                            crate::shell::windows::open_or_focus_project(
                                c,
                                &kept.to_string_lossy(),
                            );
                        }
                        Err(error) => {
                            c.show_toast(
                                Toast::error(error.said())
                                    .scoped_id(SIBLING_TOAST_ID, work)
                                    .target_work(work),
                            );
                        }
                    }
                })
        };
        // The other version stays where it is: a copy of it is what is read,
        // and the notice is answered afterwards like any other.
        let merge = {
            let watch = self.watch.clone();
            let work_id = self.work_id.clone();
            let sibling = notice.sibling.clone();
            let set_aside_dir = self.set_aside_dir.clone();
            let bring_together = self.bring_together.clone();
            Button::new(tr!(sync_sibling_bring_together()))
                .variant(ButtonVariant::Plain)
                .tooltip(tr!(sync_sibling_bring_together_hint()))
                .on_activate_fn(move |c| {
                    // The copy is made only once nothing would refuse the
                    // comparison.
                    let fetch = |c: &mut EventContext| {
                        let work = work_id.get();
                        let kept = set_aside_dir
                            .as_deref()
                            .ok_or(SiblingError::NoFolder)
                            .and_then(|dir| watch.sibling_to_open(&sibling, dir));
                        match kept {
                            Ok(kept) => Some(kept.to_string_lossy().into_owned()),
                            Err(error) => {
                                c.show_toast(
                                    Toast::error(error.said())
                                        .scoped_id(SIBLING_TOAST_ID, work)
                                        .target_work(work),
                                );
                                None
                            }
                        }
                    };
                    bring_together(c, false, &fetch)
                })
        };
        let move_it = {
            let watch = self.watch.clone();
            let work_id = self.work_id.clone();
            let sibling = notice.sibling.clone();
            let set_aside_dir = self.set_aside_dir.clone();
            Button::new(tr!(sync_sibling_move()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    let kept = set_aside_dir
                        .as_deref()
                        .ok_or(SiblingError::NoFolder)
                        .and_then(|dir| watch.move_sibling_to_backups(&sibling, dir));
                    let toast = match kept {
                        Ok(kept) => {
                            Toast::info(tr!(sync_sibling_moved(path = kept.display().to_string())))
                        }
                        Err(error) => Toast::error(error.said()),
                    };
                    c.show_toast(toast.scoped_id(SIBLING_TOAST_ID, work).target_work(work));
                })
        };
        let leave = {
            let watch = self.watch.clone();
            let sibling = notice.sibling.clone();
            Button::new(tr!(sync_sibling_leave()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |_| watch.leave_sibling(&sibling))
        };

        // No `.on_dismiss`: it stays until it is moved or left.
        Banner::warning(title).description(description).action(
            HStack::new()
                .spacing(8.0)
                .child(open)
                .child(merge)
                .child(move_it)
                .child(leave),
        )
    }

    fn renamed_strip(&self, renamed: std::path::PathBuf) -> Banner {
        let name = renamed
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| renamed.display().to_string());
        Banner::info(tr!(sync_renamed_title(name = name)))
            .description(tr!(sync_renamed_description()))
            .action(
                Button::new(tr!(sync_renamed_open()))
                    .variant(ButtonVariant::Filled)
                    .on_activate_fn(move |c| {
                        crate::shell::windows::open_or_focus_project(c, &renamed.to_string_lossy());
                    }),
            )
    }
}

impl std::fmt::Debug for SyncNoticesBanner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncNoticesBanner").finish()
    }
}

impl Widget for SyncNoticesBanner {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let others = self.watch.others();
        let siblings = self.watch.siblings();
        let renamed = self.watch.renamed();
        others.bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);
        siblings.bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);
        renamed.bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);

        let others = others.get();
        let siblings = siblings.get();
        let renamed = renamed.get();
        if others.is_empty() && siblings.is_empty() && renamed.is_none() {
            // Nothing to say: no strip, no height.
            self.root_child = None;
            return vec![];
        }

        let mut column = VStack::new();
        // The renamed project first: it answers the banner right above it.
        if let Some(renamed) = renamed {
            column = column.child(self.renamed_strip(renamed));
        }
        for notice in siblings {
            column = column.child(self.sibling_strip(notice));
        }
        for other in others {
            column = column.child(self.other_strip(other));
        }
        let id = ctx.add(column);
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use super::*;
    use crate::save::SaveStateViewModel;
    use crate::singles::SingleWork;
    use crate::sync::siblings::Sibling;
    use crate::test_support::RealProject;
    use teksilo::core::widget_tree::WidgetTree;

    /// Another version kept beside the project is answered by opening it,
    /// bringing it together with the project, moving it or leaving it.
    #[test]
    fn another_version_offers_to_be_brought_together_with_the_work() {
        crate::test_support::with_real_messages(|| {
            let project = RealProject::empty_novel();
            let single_work = SingleWork::new(project.app_ctx.clone());
            let watch = SyncWatchViewModel::new(
                project.app_ctx.clone(),
                project.ids.clone(),
                single_work,
                crate::singles::SingleWorkInfo::new(project.app_ctx.clone()),
                SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone()),
                Signal::new(false),
            );
            let banner = |watch: &SyncWatchViewModel| {
                SyncNoticesBanner::new(
                    watch.clone(),
                    project.ids.work_id.clone(),
                    std::rc::Rc::new(|_, _, _| {}),
                )
            };
            let mut tree = WidgetTree::new();
            tree.add(banner(&watch));
            tree.layout(SizeProposal::exact(900.0, 600.0));
            assert!(
                tree.find_by_label("Bring it together with this work…")
                    .is_none()
            );

            watch.siblings().set(vec![SiblingNotice {
                sibling: Sibling {
                    path: project.path.with_file_name("Novel (conflicted copy).skrib"),
                    name: "Novel (conflicted copy).skrib".to_string(),
                    digest: "0".repeat(64),
                    modified: None,
                },
                own_version: false,
            }]);
            let mut tree = WidgetTree::new();
            tree.add(banner(&watch));
            tree.layout(SizeProposal::exact(900.0, 600.0));
            for label in [
                "Open it",
                "Bring it together with this work…",
                "Move it to my backups",
                "Leave it",
            ] {
                assert!(tree.find_by_label(label).is_some(), "offers {label}");
            }
        });
    }
}
