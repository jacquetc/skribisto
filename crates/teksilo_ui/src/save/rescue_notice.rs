// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The notice a project gives when it opens while a rescue copy of it has not
//! been announced: changes made here in an earlier session were not saved into
//! the project, because it had changed on disk, and are in a copy beside the
//! backups.
//!
//! Three sessions end that way: a quit nobody could answer (the session's text
//! went into a rescue copy and the other version was left alone), a close
//! without saving while the banner was up, and "Use the version on disk", which
//! reopens the project at once and so is told at once where its own text went.
//!
//! Not a view-model: one look at a folder, one toast.

use std::path::Path;

use teksilo::prelude::*;
use teksilo::widgets::{Toast, ToastAction, ToastDismissCause};

use crate::save::kept_copies;
use crate::toast_scope::ToastWorkExt;

/// Dedup id (Work-scoped) of the notice.
const NOTICE_TOAST_ID: &str = "save.rescue_notice";

/// Tell the writer, once, of the newest unannounced rescue copy of the project
/// at `project`. Nothing when there is none.
///
/// It stays until answered: it is about text the writer may believe lost. The
/// copy is marked as announced only by an answer of the writer's (opening it,
/// closing the notice), never by the window going away under it.
pub fn show(c: &mut EventContext, project: &Path, work_id: Option<u64>) {
    let folders = kept_copies::folders();
    let Some(copy) = kept_copies::unseen_rescue(project, &folders) else {
        return;
    };
    let taken: chrono::DateTime<chrono::Utc> = copy.taken.into();
    let open = {
        let path = copy.path.to_string_lossy().into_owned();
        move |c: &mut EventContext| {
            crate::shell::windows::open_or_focus_project(c, &path);
        }
    };
    let seen = {
        let project = project.to_path_buf();
        move |cause: ToastDismissCause, _: &mut EventContext| {
            if told(cause) {
                kept_copies::mark_rescues_seen(&project, &kept_copies::folders());
            }
        }
    };
    c.show_toast(
        Toast::warning(tr!(rescue_notice_title(
            date = crate::shared::stamps::stamp(taken)
        )))
        .body(tr!(rescue_notice_body()))
        .persistent()
        .action(ToastAction::primary(tr!(rescue_notice_open()), open))
        .on_dismiss(seen)
        .scoped_id(NOTICE_TOAST_ID, work_id)
        .target_work(work_id),
    );
}

/// Whether a notice dismissed for `cause` was answered by the writer, as against
/// taken away from under them (the window closing, another toast pushing it out).
fn told(cause: ToastDismissCause) -> bool {
    matches!(
        cause,
        ToastDismissCause::ActionInvoked
            | ToastDismissCause::CloseClicked
            | ToastDismissCause::EscapePressed
            | ToastDismissCause::SwipeDismissed
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_writer_s_own_answer_counts_as_told() {
        assert!(told(ToastDismissCause::ActionInvoked));
        assert!(told(ToastDismissCause::CloseClicked));
        assert!(told(ToastDismissCause::EscapePressed));
        assert!(told(ToastDismissCause::SwipeDismissed));
        assert!(!told(ToastDismissCause::SlotPoolFull));
        assert!(!told(ToastDismissCause::HostShutdown));
        assert!(!told(ToastDismissCause::Timeout));
        assert!(!told(ToastDismissCause::Programmatic));
    }
}
