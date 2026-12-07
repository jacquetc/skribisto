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
//!   a window of its own), move it to the backups, or leave it where it is.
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

use super::sync_watch_vm::{OtherComputer, SiblingNotice, SyncWatchViewModel};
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

pub struct SyncNoticesBanner {
    watch: SyncWatchViewModel,
    work_id: Signal<Option<u64>>,
    root_child: Option<WidgetId>,
}

impl SyncNoticesBanner {
    pub fn new(watch: SyncWatchViewModel, work_id: Signal<Option<u64>>) -> Self {
        Self {
            watch,
            work_id,
            root_child: None,
        }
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
            Button::new(tr!(sync_sibling_open()))
                .variant(ButtonVariant::Filled)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    let kept = crate::backup_paths::set_aside_dir()
                        .ok_or_else(|| "no folder to keep the other version in".to_string())
                        .and_then(|dir| watch.sibling_to_open(&sibling, &dir));
                    match kept {
                        Ok(kept) => {
                            crate::shell::windows::open_or_focus_project(
                                c,
                                &kept.to_string_lossy(),
                            );
                        }
                        Err(error) => {
                            c.show_toast(
                                Toast::error(tr!(sync_sibling_failed(error = error)))
                                    .scoped_id(SIBLING_TOAST_ID, work)
                                    .target_work(work),
                            );
                        }
                    }
                })
        };
        let move_it = {
            let watch = self.watch.clone();
            let work_id = self.work_id.clone();
            let sibling = notice.sibling.clone();
            Button::new(tr!(sync_sibling_move()))
                .variant(ButtonVariant::Plain)
                .on_activate_fn(move |c| {
                    let work = work_id.get();
                    let kept = crate::backup_paths::set_aside_dir()
                        .ok_or_else(|| "no folder to keep the other version in".to_string())
                        .and_then(|dir| watch.move_sibling_to_backups(&sibling, &dir));
                    let toast = match kept {
                        Ok(kept) => {
                            Toast::info(tr!(sync_sibling_moved(path = kept.display().to_string())))
                        }
                        Err(error) => Toast::error(tr!(sync_sibling_failed(error = error))),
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

        // No `.on_dismiss`: it stays until one of the three is chosen.
        Banner::warning(title).description(description).action(
            HStack::new()
                .spacing(8.0)
                .child(open)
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
