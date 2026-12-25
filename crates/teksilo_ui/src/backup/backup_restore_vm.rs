// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `BackupRestoreViewModel` — "restore this project to this backup".
//!
//! A backup is opened read-only-file in its own window (see [`crate::backup`]).
//! Restoring writes the restored content — this window's store, the backup's
//! content plus any in-session edits — over the **original** project
//! (`backup_of`), reusing the existing `save_as` command. Before overwriting,
//! the current on-disk original is copied aside as a safety backup (and
//! promoted to a *real*, prunable backup, see [`mark_existing_as_backup`]
//! below), so a restore is always reversible. If the original is open in
//! another window, the user is asked to close it there first (with a "Focus
//! that window" shortcut); restore never force-closes a peer.
//!
//! **Crash-safe for folder-shape projects.** `save_as` writes to a
//! **temp sibling** path next to the original, never in place. Only once that
//! write fully succeeds does [`BackupRestoreViewModel::on_long_op_completed`] swap it over the
//! real target — a same-filesystem `rename`, atomic for a zip file, and a
//! 3-step rename-aside/rename-in/remove-old dance for a folder bundle (`rename`
//! refuses to replace a non-empty directory directly). A mid-write failure
//! therefore never touches the original at all — it's still sitting untouched
//! at `target` while the (now-abandoned) temp holds whatever got written — so
//! `on_long_op_failed`'s "state unchanged" is now literally true for both
//! shapes, not just the zip one.
//!
//! Self-contained: it triggers `save_as` directly (not via `SaveAsViewModel`,
//! whose completion would repoint `WorkInfo` at the *temp* path) and handles that
//! op's completion itself — recording the new path/shape into `WorkInfo`, then
//! clearing backup mode so the window becomes the live restored project in place
//! (no reload).
//!
//! Because it bypasses `SaveAsViewModel::begin`, it owns the same
//! flush-before-serialize invariant itself: [`BackupRestoreViewModel::set_flush_hook`] installs
//! `editors.flush_all()`, and [`BackupRestoreViewModel::do_restore`] runs it before the read-only
//! background op reads the store. Typing only marks a doc dirty until an explicit
//! flush, so without it a restore would write the *pre-edit* prose — silently
//! dropping everything typed in the backup window since the last flush boundary,
//! which is exactly the content the user is restoring *in order to keep*.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use teksilo::prelude::*;
use teksilo::widgets::{MessageBox, MessageBoxButton, MessageBoxButtons, StandardButton, Toast};

use frontend::AppContext;
use frontend::commands::work_info_commands;
use frontend::common::entities::WorkShape;
use frontend::common::event::Event;
use frontend::direct_access::UpdateWorkInfoDto;
use frontend::work_management::SaveAsDto;
use frontend::work_management::folder_swap::rename as folder_rename;
use skrib_format::mark_existing_as_backup;

use crate::app_ids::AppIds;
use crate::backup::BackupContext;
use crate::singles::SingleWork;
use crate::toast_scope::ToastWorkExt;

use crate::shared::import_destination::{OpenRefusal, refuse_if_importing};
use crate::shared::long_op::{TrackedOp, event_id, parse_payload};

/// The refusal of a restore over an original an import is writing. Not the words the
/// other doors use: a restore cannot pick another name, it can only wait.
static RESTORE_IMPORTING: OpenRefusal = OpenRefusal {
    title: || tr!(target_importing_title()),
    text: |name| tr!(backup_restore_importing_text(name = name)),
};

struct BackupRestorePending {
    /// The long-operation id bundled with the Work it was captured for (F4)
    /// — see `long_op::TrackedOp`'s doc: this view-model is long-lived per
    /// window, and an in-place project switch reseeds the SAME `ids.work_id`
    /// mid-flight, so `on_long_op_completed`/`on_long_op_failed` must route
    /// their toast on `tracked.work_id()`, never a live re-read that could
    /// now name a different Work than the one whose backup is actually being
    /// restored.
    tracked: TrackedOp,
    /// The real project path being restored over.
    target: String,
    /// Where `save_as` actually wrote: a temp sibling of `target`, never
    /// `target` itself — swapped in atomically once the write is confirmed done.
    temp_target: String,
    as_folder: bool,
    work_info_id: Option<u64>,
    safety_backup_path: Option<String>,
    /// What was at `target` when its safety copy was taken: the swap goes ahead
    /// only if that is still what is there.
    expected: frontend::work_management::disk_baseline::Expect,
}

#[derive(Clone)]
pub struct BackupRestoreViewModel {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    single_work: SingleWork,
    backup_mode: Signal<bool>,
    backup_context: Signal<Option<BackupContext>>,
    pending: Rc<RefCell<Option<BackupRestorePending>>>,
    /// Pushes the live editor buffers into the store (`editors.flush_all()`),
    /// installed by `App::build`. See the module docs: a restore serializes the
    /// store, so it must flush first. Shared cell → visible on every clone.
    flush_hook: Rc<RefCell<Rc<dyn Fn()>>>,
}

impl BackupRestoreViewModel {
    pub fn new(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        single_work: SingleWork,
        backup_mode: Signal<bool>,
        backup_context: Signal<Option<BackupContext>>,
    ) -> Self {
        Self {
            app_ctx,
            ids,
            single_work,
            backup_mode,
            backup_context,
            pending: Rc::new(RefCell::new(None)),
            flush_hook: Rc::new(RefCell::new(Rc::new(|| {}) as Rc<dyn Fn()>)),
        }
    }

    /// Install the real flush hook (`editors.flush_all()`). Called once from
    /// `App::build`; visible on every existing clone.
    pub fn set_flush_hook(&self, hook: Rc<dyn Fn()>) {
        *self.flush_hook.borrow_mut() = hook;
    }

    /// Copy the live editor buffers into the store. Cheap when nothing is dirty.
    fn flush(&self) {
        let hook = self.flush_hook.borrow().clone();
        hook();
    }

    /// Begin the restore flow (from the choice modal or the banner button).
    pub fn begin(&self, ctx: &mut EventContext) {
        let Some(bc) = self.backup_context.get() else {
            return;
        };
        // Resolve the original. If it can't be located, the user's escape hatch is
        // Save As (still available in backup mode) — say so rather than guessing.
        let Some(target) = bc.backup_of.clone().filter(|p| Path::new(p).exists()) else {
            ctx.show_toast(
                Toast::error(tr!(backup_restore_original_missing()))
                    .target_work(self.ids.work_id.get()),
            );
            return;
        };
        if let Some(why) = not_a_project_to_replace(&target) {
            ctx.show_toast(Toast::error(why).target_work(self.ids.work_id.get()));
            return;
        }
        self.check_open_elsewhere(ctx, target);
    }

    /// Refuse to overwrite an original that some *other window* has open; ask the
    /// user to close it there (offering to focus that window), then retry.
    ///
    /// **Matched on path alone, not on `pid != my_pid()`.** Two windows of one
    /// process is the usual way to have two projects open, so a pid filter would
    /// wave through the exact case it exists to catch — a sibling window holding
    /// the original while this one overwrites it (the same class of bug
    /// `project_switcher::sections` guards against).
    ///
    /// There is no risk of matching *ourselves*: this window is in backup mode, so
    /// its own open-registry claim is on the backup, and `target` is the original
    /// the backup was made from.
    ///
    /// An original an import is still writing is refused first, and outright: the
    /// import replaces it when it finishes, and this window, which would by then
    /// claim it, would write the restored project back over the import at its next
    /// save.
    fn check_open_elsewhere(&self, ctx: &mut EventContext, target: String) {
        if refuse_if_importing(ctx, &target, &RESTORE_IMPORTING) {
            return;
        }
        let peer = crate::shell::open_registry::scan_open()
            .into_iter()
            .find(|e| crate::shell::open_registry::same_project(&e.path, &target));
        let Some(entry) = peer else {
            return self.confirm(ctx, target);
        };
        let pid = entry.pid;
        let raise_path = entry.path.clone();
        let me = self.clone();
        MessageBox::warning(tr!(backup_restore_close_elsewhere_title()))
            .text(tr!(backup_restore_close_elsewhere_text()))
            .buttons(MessageBoxButtons::Custom(vec![
                MessageBoxButton::standard(StandardButton::Open)
                    .label(tr!(backup_restore_focus_window())),
                MessageBoxButton::standard(StandardButton::Retry),
                MessageBoxButton::standard(StandardButton::Cancel),
            ]))
            .default_button(StandardButton::Retry)
            .escape_button(StandardButton::Cancel)
            .on_result(move |r, c| match r.button {
                // Focus the other window (best-effort raise), then let the user
                // retry once they've closed it there.
                StandardButton::Open => {
                    crate::project::project_switcher::raise_instance(c, pid, &raise_path);
                }
                StandardButton::Retry => me.check_open_elsewhere(c, target.clone()),
                _ => {}
            })
            .present(ctx);
    }

    /// Final confirmation — the current on-disk version will be safety-copied first.
    fn confirm(&self, ctx: &mut EventContext, target: String) {
        let me = self.clone();
        MessageBox::question(tr!(backup_restore_confirm_title()))
            .text(tr!(backup_restore_confirm_text()))
            .buttons(MessageBoxButtons::Custom(vec![
                MessageBoxButton::standard(StandardButton::Ok)
                    .label(tr!(backup_restore_confirm_ok())),
                MessageBoxButton::standard(StandardButton::Cancel),
            ]))
            .default_button(StandardButton::Ok)
            .escape_button(StandardButton::Cancel)
            .on_result(move |r, c| {
                if r.button == StandardButton::Ok {
                    me.do_restore(c, target.clone());
                }
            })
            .present(ctx);
    }

    /// Safety-copy the original, then write the restored content to a temp
    /// sibling — never in place.
    fn do_restore(&self, ctx: &mut EventContext, target: String) {
        // The background `save_as` below is read-only: it serializes the store as
        // it finds it. Push the live editor buffers in first, or the restored file
        // is written from the *pre-edit* prose (see the module docs). Cheap when
        // nothing is dirty; must happen on the UI thread, before the op starts.
        self.flush();

        // Re-check the import and the peer race just before writing (advisory,
        // best-effort): the confirmation may have waited a long time.
        if refuse_if_importing(ctx, &target, &RESTORE_IMPORTING) {
            return;
        }
        if crate::shell::open_registry::scan_open()
            .into_iter()
            .any(|e| {
                e.pid != crate::shell::open_registry::my_pid()
                    && crate::shell::open_registry::same_project(&e.path, &target)
            })
        {
            return self.check_open_elsewhere(ctx, target);
        }

        // Asked again: the confirmation may have waited a long time.
        if let Some(why) = not_a_project_to_replace(&target) {
            ctx.show_toast(Toast::error(why).target_work(self.ids.work_id.get()));
            return;
        }

        // 1) Copy the current on-disk original aside (completes before any write).
        let (safety_backup_path, expected) = match put_in_safety(&target) {
            Ok(done) => done,
            Err(e) => {
                ctx.show_toast(
                    Toast::error(tr!(backup_restore_error(error = e.to_string())))
                        .target_work(self.ids.work_id.get()),
                );
                return;
            }
        };
        // The safety copy is a raw byte copy, so as written it still carries
        // `kind: Regular` — retention would never prune it and the backups
        // list would never show it, a permanent invisible orphan on every
        // restore. Mark it as a real backup of `target` in place.
        //
        // Only for a copy made beside the project. One kept in the app's own
        // set-aside folder is left exactly as copied: its place says what it is,
        // and rewriting it is what a copy of a file in doubt must not undergo.
        if let Some(path) = &safety_backup_path
            && crate::save::kept_copies::kind_of(Path::new(path)).is_none()
        {
            let when = chrono::Utc::now();
            if let Err(e) = mark_existing_as_backup(path, &target, when) {
                eprintln!("restore: could not mark the safety copy '{path}' as a backup: {e:#}");
            }
        }

        // 2) Write the restored content to a TEMP SIBLING of the original,
        // preserving its shape — never in place. A mid-write failure
        // therefore can't touch `target` at all; the swap happens only once
        // this write is confirmed done (`on_long_op_completed`).
        let as_folder = matches!(
            skrib_format::detect_shape(&target),
            Ok(skrib_format::SkribShape::ExplodedFolder)
        );
        let temp_target = temp_sibling_path(Path::new(&target), "restore-tmp");
        // What is written is put back as the project: a version kept of a copy
        // brought in stops saying it is that copy. The intent goes with this one
        // Save As, and ends with it.
        match frontend::work_management::save_as_putting_back(
            &self.app_ctx.db_context,
            &self.app_ctx.event_hub,
            &mut frontend::common::long_operation::lock_or_recover(
                &self.app_ctx.long_operation_manager,
            ),
            &SaveAsDto {
                media_root: crate::media_paths::media_root_string(),
                work_id: self.ids.work_id.get().unwrap_or_default(),
                file_name: temp_target.to_string_lossy().into_owned(),
                as_folder,
                replace: String::new(),
            },
        ) {
            Ok(op_id) => {
                *self.pending.borrow_mut() = Some(BackupRestorePending {
                    // Captured NOW, bundled with the op id — see
                    // `long_op::TrackedOp`'s doc.
                    tracked: TrackedOp::start(&self.ids, op_id),
                    target,
                    temp_target: temp_target.to_string_lossy().into_owned(),
                    as_folder,
                    work_info_id: self.ids.work_info_id.get(),
                    safety_backup_path,
                    expected,
                });
            }
            Err(e) => {
                ctx.show_toast(
                    Toast::error(tr!(backup_restore_error(error = e.to_string())))
                        .target_work(self.ids.work_id.get()),
                );
            }
        }
    }

    /// The write to the temp sibling finished: swap it over the real target
    /// (a rename, never an in-place overwrite), then record the new
    /// path/shape into `WorkInfo` and leave backup mode — this window becomes
    /// the live restored project in place.
    pub fn on_long_op_completed(&self, ctx: &mut EventContext, event: &Event) {
        let Some(op_id) = event_id(event) else {
            return;
        };
        let pending = {
            let mut slot = self.pending.borrow_mut();
            if !slot.as_ref().is_some_and(|p| p.tracked.matches(&op_id)) {
                return; // not our restore op
            }
            match slot.take() {
                Some(p) => p,
                None => return,
            }
        };

        // The write into the temp sibling succeeded — swap it over the
        // original now. A rename (or, for a non-empty folder, a 3-step
        // rename-aside/rename-in/remove-old dance), so a crash here can never
        // leave a torn tree: either the swap didn't happen (original intact,
        // temp still holds the full write) or it did.
        //
        // And only over the project that was put in safety: the write took a
        // while, and a version a sync service brought meanwhile was copied
        // nowhere.
        let swapped = frontend::work_management::disk_baseline::replace_checked(
            Path::new(&pending.target),
            &pending.expected,
            || {
                atomic_replace(
                    Path::new(&pending.temp_target),
                    Path::new(&pending.target),
                    pending.as_folder,
                )
            },
        );
        if let Err(e) = swapped {
            if e.downcast_ref::<frontend::work_management::disk_baseline::Refused>()
                .is_some()
            {
                // Nothing was replaced. The restored content is not needed: the
                // backup it came from is still open in this window.
                let temp = Path::new(&pending.temp_target);
                let _ = if pending.as_folder {
                    std::fs::remove_dir_all(temp)
                } else {
                    std::fs::remove_file(temp)
                };
                ctx.show_toast(
                    Toast::error(tr!(backup_restore_target_changed()))
                        .target_work(pending.tracked.work_id()),
                );
                return;
            }
            // The restored content is safe on disk at `temp_target` — only the
            // swap failed, so nothing has been lost. Leave it in place (don't
            // delete it) so the user can retry or recover it manually, and
            // leave the original untouched — still viewing the backup here.
            ctx.show_toast(
                Toast::error(tr!(backup_restore_error(error = e.to_string())))
                    .target_work(pending.tracked.work_id()),
            );
            return;
        }

        // Update WorkInfo (mirrors SaveAsViewModel) so the window points at the
        // restored file with the right shape. `cur.file_name`, read here before
        // this update overwrites it, is THIS window's own previous claim — the
        // backup's path (or an earlier restored path) — captured for the
        // release-then-claim pair below. See the Phase-3 fix note there.
        let mut previous_path: Option<String> = None;
        if let Some(id) = pending.work_info_id
            && let Ok(Some(cur)) = work_info_commands::get_work_info(&self.app_ctx, &id)
        {
            previous_path = cur.file_name.clone();
            let dto = UpdateWorkInfoDto {
                id,
                created_at: cur.created_at,
                updated_at: chrono::Utc::now(),
                file_name: Some(pending.target.clone()),
                shape: if pending.as_folder {
                    WorkShape::Folder
                } else {
                    WorkShape::Zip
                },
            };
            let _ = work_info_commands::update_work_info(&self.app_ctx, &dto);
        }

        // Leave backup mode: this window is now the live restored project. It
        // was holding a claim on the *backup's* path (or an earlier restored
        // path) with no `LoadWork`/`CloseWork` in between, so release THIS
        // window's own previous claim (`previous_path`, captured above) and
        // claim the new one. NOT `replace_claim`/`release_all()`: with a second
        // Work open in a second window, dropping every claim the whole
        // *process* holds would silently un-claim that sibling's untouched,
        // still-open project too — see `project_lifecycle::claim`'s doc for
        // the identical fix.
        // From here on this window saves into the restored project: what it
        // expects there is the file the swap just put in place.
        if let Some(work) = self.ids.open_work(&self.app_ctx) {
            frontend::work_management::disk_baseline::set_from_disk(
                work,
                Path::new(&pending.target),
            );
        }
        self.backup_mode.set(false);
        self.backup_context.set(None);
        if let Some(prev) = previous_path.as_deref() {
            crate::shell::open_registry::release(prev);
        }
        crate::shell::open_registry::claim(&pending.target, &self.single_work.title().get());
        // The restored project is the one this window now shows, so it goes first
        // in the recents list, as an open would put it. `previous_path` is the
        // backup's, which the list never holds.
        crate::models::RecentWorkListModel::record_relocation(
            &self.app_ctx,
            pending.tracked.work_id().into(),
            previous_path.as_deref(),
            &pending.target,
        );

        let msg = match &pending.safety_backup_path {
            Some(p) => tr!(backup_restored_with_safety(path = p.clone())),
            None => tr!(backup_restored_ok()),
        };
        ctx.show_toast(Toast::success(msg).target_work(pending.tracked.work_id()));
    }

    pub fn on_long_op_failed(&self, ctx: &mut EventContext, event: &Event) {
        let Some(op_id) = event_id(event) else {
            return;
        };
        let pending = {
            let mut slot = self.pending.borrow_mut();
            match slot.as_ref() {
                Some(p) if p.tracked.matches(&op_id) => slot.take(),
                _ => return,
            }
        };
        // The write into the temp sibling failed before it could reach the
        // swap — the original was never touched. Best-effort clean up
        // whatever partial temp content the failed write left behind.
        if let Some(p) = &pending {
            if p.as_folder {
                let _ = std::fs::remove_dir_all(&p.temp_target);
            } else {
                let _ = std::fs::remove_file(&p.temp_target);
            }
        }
        let error = parse_payload(event)
            .and_then(|p| p.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_default();
        // `pending` (captured above, before this block) carries the Work this
        // restore started for — see `BackupRestorePending::tracked`'s doc.
        let work_id: Option<u64> = pending.as_ref().and_then(|p| p.tracked.work_id().into());
        ctx.show_toast(Toast::error(tr!(backup_restore_error(error = error))).target_work(work_id));
        // State unchanged — still viewing the backup in backup mode.
    }
}

/// Why the folder at `target` is not to be replaced by a restore, in words, or `None`
/// when it holds a folder project, and for a file.
///
/// A backup of a project kept as one file called `project.skrib` records the folder
/// around it, the writer's own, perhaps all their documents. Whether that file is still
/// there, has been renamed since, or is not on this computer to be told from a list,
/// the folder is neither copied nor replaced. Nor when it no longer reads, as one file
/// cut short does not: unless the folder holds binders, and so is a project whose list
/// is damaged, which is what a backup is for.
fn not_a_project_to_replace(target: &str) -> Option<LocalizedString> {
    if !Path::new(target).is_dir() {
        return None;
    }
    if let Some(file) = skrib_format::one_file_named_as_a_manifest(target) {
        return Some(crate::project::one_file_named_as_list(&file));
    }
    match std::fs::metadata(Path::new(target).join(skrib_format::MANIFEST_NAME)) {
        Ok(md) if skrib_format::disk_state::is_dataless(&md) => Some(tr!(backup_restore_error(
            error = "the project is in the cloud, not on this computer".to_string()
        ))),
        Ok(md)
            if md.is_file()
                && (skrib_format::peek_manifest(target).is_ok()
                    || skrib_format::holds_a_binder(Path::new(target))) =>
        {
            None
        }
        _ => Some(tr!(backup_restore_original_missing())),
    }
}

/// Put the project at `target` in safety before a restore replaces it, and say
/// what the restore may then replace.
///
/// A single file is copied raw into the app's set-aside folder, verified against
/// the digest taken first, and the restore may replace exactly that file. Not
/// beside the project: there a sync service carries the copy to the other
/// computer. With no data directory, and for a folder project, the copy is made
/// beside the project as before ([`safety_copy`]).
fn put_in_safety(
    target: &str,
) -> std::io::Result<(
    Option<String>,
    frontend::work_management::disk_baseline::Expect,
)> {
    use frontend::work_management::disk_baseline::{Expect, set_aside};
    use skrib_format::disk_state::{DiskState, probe};
    let path = Path::new(target);
    match probe(path)? {
        DiskState::Missing => Ok((None, Expect::Nothing)),
        DiskState::NotDownloaded => Err(std::io::Error::other(
            "the project is in the cloud, not on this computer",
        )),
        DiskState::Folder => {
            // What the folder holds, taken before the copy is made: the swap
            // goes ahead only into the folder that was copied.
            let expect = Expect::from_state(path, &DiskState::Folder);
            Ok((safety_copy(target)?, expect))
        }
        DiskState::File { digest, .. } => {
            let kept = match crate::backup_paths::set_aside_dir() {
                Some(dir) => {
                    let kept = set_aside(path, &dir, &digest)
                        .map_err(|e| std::io::Error::other(format!("{e:#}")))?;
                    crate::save::kept_copies::prune_set_aside(path, &dir);
                    Some(kept.to_string_lossy().into_owned())
                }
                None => safety_copy(target)?,
            };
            Ok((kept, Expect::File(digest)))
        }
    }
}

/// Copy the current on-disk project at `path` to a timestamped safety backup
/// beside it, returning the new path (or `None` if `path` doesn't exist).
fn safety_copy(path: &str) -> std::io::Result<Option<String>> {
    let src = Path::new(path);
    if !src.exists() {
        return Ok(None);
    }
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let mut dst = dir.join(format!("{stem}-{stamp}.skrib"));
    for n in 2u32..=u32::MAX {
        if !dst.exists() {
            break;
        }
        dst = dir.join(format!("{stem}-{stamp}-{n}.skrib"));
    }
    if src.is_dir() {
        copy_dir_recursive(src, &dst)?;
    } else {
        std::fs::copy(src, &dst)?;
    }
    Ok(Some(dst.to_string_lossy().into_owned()))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// A sibling path next to `path`, tagged and disambiguated by this process's
/// pid (two restores in two windows never collide) — used both for the temp
/// write target and the atomic-replace "old" aside.
fn temp_sibling_path(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    dir.join(format!("{name}.{tag}-{}", std::process::id()))
}

/// Atomically replace `target` with the freshly-written `temp` (same directory
/// ⇒ same filesystem, so `rename` is atomic).
///
/// A zip bundle is a single `rename`: POSIX `rename()` replaces an existing
/// destination *file* in one atomic step, so this is the whole operation.
///
/// A folder bundle needs a 3-step swap, because `rename()` refuses to replace
/// a non-empty destination *directory*: move the current folder aside, rename
/// the new one into `target`, then remove the old one. If the second rename
/// fails, the first is rolled back (the original folder moves right back to
/// `target`) before the error is returned — so the only failure window is a
/// single `rename` syscall, never a half-written tree. A file another program
/// put at `target` meanwhile stops both, on every system: the original then stays
/// aside, whole, and the error says where.
fn atomic_replace(temp: &Path, target: &Path, as_folder: bool) -> std::io::Result<()> {
    if as_folder && target.exists() {
        let aside = temp_sibling_path(target, "restore-old");
        folder_rename(target, &aside)?;
        put_in_place(temp, target, &aside)?;
        let _ = std::fs::remove_dir_all(&aside); // best-effort cleanup
        Ok(())
    } else {
        std::fs::rename(temp, target)
    }
}

/// The second step of a folder's [`atomic_replace`], and its way back.
fn put_in_place(temp: &Path, target: &Path, aside: &Path) -> std::io::Result<()> {
    let Err(e) = folder_rename(temp, target) else {
        return Ok(());
    };
    match folder_rename(aside, target) {
        Ok(()) => Err(e),
        Err(back) => Err(std::io::Error::new(
            e.kind(),
            format!(
                "{e}; the project could not be put back either ({back}): it is whole at {}",
                aside.display()
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    // ── Phase 3: cross-Work isolation ────────────────────────────────────────
    //
    // `BackupRestoreViewModel` is minted fresh per window from that window's
    // own `WorkSession` (see `shell::windows::ProjectWindowFactory::window_config`),
    // sourcing `ids`/`single_work`/`backup_mode`/`backup_context` off the
    // session instead of a shared, process-wide signal (see `WorkSession`'s
    // module doc). These tests prove the seam that would silently leak if
    // that fix were ever reverted: a restore vm built for one Work can never
    // resolve a different Work's id/title, and a Work that never opened a
    // backup never sees another Work's `backup_context`.

    fn restore_vm_for(
        session: &crate::sessions::WorkSession,
        work_id: u64,
    ) -> BackupRestoreViewModel {
        session.ids.work_id.set(Some(work_id));
        BackupRestoreViewModel::new(
            Rc::new(AppContext::new()),
            session.ids.clone(),
            session.single_work.clone(),
            session.backup_mode.clone(),
            session.backup_context.clone(),
        )
    }

    /// A restore over an original an import is still writing is refused, in words
    /// that say to wait, both when it is asked for and when it is confirmed: nothing is
    /// copied aside and nothing starts. Once the import lets go, the restore goes on to
    /// its confirmation.
    #[test]
    fn a_restore_over_an_original_an_import_is_writing_is_refused() {
        use crate::test_support::{drain_dialog_titles, press};
        let _registry = crate::test_support::IsolatedOpenRegistry::new();
        let dir = tempdir().unwrap();
        let original = dir.path().join("Tidewrack.skrib");
        std::fs::write(&original, b"PK").unwrap();
        let original = original.to_string_lossy().into_owned();
        let session = crate::sessions::WorkSession::for_test();
        let restore = restore_vm_for(&session, 1);
        session.backup_context.set(Some(BackupContext {
            path: dir
                .path()
                .join("backup.skrib")
                .to_string_lossy()
                .into_owned(),
            backup_of: Some(original.clone()),
            backup_created_at: None,
            authoritative: true,
            origin: Default::default(),
        }));
        let mut tree = crate::test_support::tree_with_events(&restore.app_ctx);
        let refused = vec![tr!(target_importing_title()).resolve_now()];
        let claim = crate::shell::open_registry::claim_import(&original);

        let asking = restore.clone();
        press(&mut tree, move |c| asking.begin(c));
        assert_eq!(drain_dialog_titles(&mut tree), refused, "asked for");

        let confirmed = (restore.clone(), original.clone());
        press(&mut tree, move |c| {
            confirmed.0.do_restore(c, confirmed.1.clone())
        });
        assert_eq!(drain_dialog_titles(&mut tree), refused, "confirmed");
        assert!(restore.pending.borrow().is_none(), "nothing started");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "nothing was copied aside"
        );

        drop(claim);
        let asking = restore.clone();
        press(&mut tree, move |c| asking.begin(c));
        assert_eq!(
            drain_dialog_titles(&mut tree),
            vec![tr!(backup_restore_confirm_title()).resolve_now()]
        );
    }

    /// An original recorded as a folder that is no folder project (one file called
    /// `project.skrib` was the project, whether still there or renamed since) is never
    /// replaced: that would take the writer's other files in it. Nothing is asked,
    /// copied aside, written or replaced.
    #[test]
    fn a_restore_never_replaces_a_folder_that_is_no_project() {
        for (name, content) in [
            ("project.skrib", &b"PK\x03\x04rest"[..]),
            ("project-1.skrib", b"PK\x03\x04rest"),
            // The one file, damaged: it no longer says what it was.
            ("project.skrib", b"PK"),
            ("project.skrib", b""),
            ("project.skrib", b"\0\0\0\0\0\0\0\0"),
        ] {
            let dir = tempdir().unwrap();
            let folder = dir.path().join("Documents");
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join(name), content).unwrap();
            assert_restore_refused(dir.path(), &folder);
        }
    }

    /// Nor one whose `project.skrib` is not on this computer: what it is cannot be told
    /// without fetching it.
    #[cfg(unix)]
    #[test]
    fn a_restore_never_replaces_a_folder_whose_list_is_in_the_cloud() {
        let dir = tempdir().unwrap();
        let folder = dir.path().join("Documents");
        std::fs::create_dir(&folder).unwrap();
        let list = folder.join("project.skrib");
        std::fs::write(&list, b"(format_version: 1)").unwrap();
        let _in_the_cloud = skrib_format::disk_state::pretend_placeholder(&list).unwrap();
        assert_restore_refused(dir.path(), &folder);
    }

    /// A project kept as a folder whose list is damaged is restored: its binders say it
    /// was one.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_folder_project_whose_list_is_damaged_is_restored() {
        use crate::test_support::{RealProject, press};
        let _registry = crate::test_support::IsolatedOpenRegistry::new();
        for damaged in [&b"(format_ver"[..], b""] {
            let project = RealProject::folder_novel();
            project.save();
            let target = project.path.to_string_lossy().into_owned();
            std::fs::write(project.path.join("project.skrib"), damaged).unwrap();
            assert!(skrib_format::read_bundle(&target).is_err());

            let session = project.session();
            let restore = BackupRestoreViewModel::new(
                project.app_ctx.clone(),
                session.ids.clone(),
                session.single_work.clone(),
                session.backup_mode.clone(),
                session.backup_context.clone(),
            );
            let mut tree = crate::test_support::tree_with_events(&project.app_ctx);
            let (confirmed, to) = (restore.clone(), target.clone());
            press(&mut tree, move |c| confirmed.do_restore(c, to.clone()));
            let op_id = restore
                .pending
                .borrow()
                .as_ref()
                .map(|p| p.tracked.op_id().to_string())
                .expect("the restore started");
            let completion = project
                .app_ctx
                .long_operation_manager
                .lock()
                .unwrap()
                .completion_signal();
            assert!(completion.wait_for(&op_id, Some(std::time::Duration::from_secs(60))));
            let completed = Event {
                origin: frontend::common::event::Origin::LongOperation(
                    frontend::common::event::LongOperationEvent::Completed,
                ),
                ids: vec![],
                data: Some(format!(r#"{{"id":"{op_id}"}}"#)),
            };
            press(&mut tree, move |c| {
                restore.on_long_op_completed(c, &completed)
            });
            skrib_format::read_bundle(&target).expect("restored");
        }
    }

    fn assert_restore_refused(around: &Path, folder: &Path) {
        use crate::test_support::{drain_dialog_titles, press};
        let _registry = crate::test_support::IsolatedOpenRegistry::new();
        std::fs::write(folder.join("taxes.ods"), b"mine").unwrap();
        let target = folder.to_string_lossy().into_owned();
        let session = crate::sessions::WorkSession::for_test();
        let restore = restore_vm_for(&session, 1);
        session.backup_context.set(Some(BackupContext {
            path: "/tmp/backup.skrib".to_string(),
            backup_of: Some(target.clone()),
            backup_created_at: None,
            authoritative: true,
            origin: Default::default(),
        }));
        let mut tree = crate::test_support::tree_with_events(&restore.app_ctx);
        let asking = restore.clone();
        press(&mut tree, move |c| asking.begin(c));
        assert!(
            drain_dialog_titles(&mut tree).is_empty(),
            "nothing is asked"
        );
        let confirmed = restore.clone();
        press(&mut tree, move |c| confirmed.do_restore(c, target.clone()));
        assert!(restore.pending.borrow().is_none(), "nothing started");
        assert_eq!(std::fs::read(folder.join("taxes.ods")).unwrap(), b"mine");
        assert_eq!(
            std::fs::read_dir(around).unwrap().count(),
            1,
            "nothing was copied beside it"
        );
    }

    #[test]
    fn a_restore_vm_never_resolves_a_different_works_id_or_backup_context() {
        let session_a = crate::sessions::WorkSession::for_test();
        let session_b = crate::sessions::WorkSession::for_test();
        let restore_a = restore_vm_for(&session_a, 1);
        let restore_b = restore_vm_for(&session_b, 2);

        // Work A opened a backup; Work B never did.
        session_a.backup_context.set(Some(BackupContext {
            path: "/tmp/a.skrib".to_string(),
            backup_of: Some("/tmp/a-original.skrib".to_string()),
            backup_created_at: None,
            authoritative: true,
            origin: Default::default(),
        }));

        assert!(
            restore_a.backup_context.get().is_some(),
            "Work A's own restore vm must see the backup it opened"
        );
        assert!(
            restore_b.backup_context.get().is_none(),
            "Work B's restore vm must never see Work A's backup_context — it never opened one, \
             so its own `begin()` returns immediately and can never write over Work A's original"
        );
        assert_ne!(
            restore_a.ids.work_id.get(),
            restore_b.ids.work_id.get(),
            "each restore vm must resolve its own Work's id, never a sibling's — this is what \
             `do_restore` puts into the SaveAsDto that ultimately names the write target"
        );
    }

    #[test]
    fn flipping_one_works_backup_mode_never_flips_a_siblings() {
        let session_a = crate::sessions::WorkSession::for_test();
        let session_b = crate::sessions::WorkSession::for_test();
        let restore_a = restore_vm_for(&session_a, 1);
        let restore_b = restore_vm_for(&session_b, 2);

        restore_a.backup_mode.set(true);

        assert!(restore_a.backup_mode.get());
        assert!(
            !restore_b.backup_mode.get(),
            "Work B must stay writable (Save enabled, no banner) while only Work A is in \
             backup mode — the exact regression a shared, process-wide backup_mode caused"
        );
    }

    // ── F4: the Work a restore started for must survive a later in-place switch ─
    //
    // `BackupRestoreViewModel` is minted once per window and outlives any one
    // restore. Before this fix, `on_long_op_completed`/`on_long_op_failed`
    // re-read `self.ids.work_id.get()` live, so a window that started a
    // restore, then switched to a different Work before the write finished,
    // would route the completion/error toast to the NEW Work. This pins the
    // fix: `BackupRestorePending::tracked`'s `work_id()`, captured once in
    // `do_restore`, must stay pinned even after the window's live
    // `ids.work_id` moves on.

    #[test]
    fn a_restores_captured_work_id_survives_a_later_in_place_switch() {
        let session = crate::sessions::WorkSession::for_test();
        let restore = restore_vm_for(&session, 1);

        // Simulate what `do_restore` does the instant `save_as` starts: snapshot
        // the window's current Work into the pending restore.
        *restore.pending.borrow_mut() = Some(BackupRestorePending {
            tracked: TrackedOp::start(&restore.ids, "fake-restore-op".to_string()),
            target: "/tmp/original.skrib".to_string(),
            temp_target: "/tmp/original.skrib.restore-tmp-x".to_string(),
            as_folder: false,
            work_info_id: restore.ids.work_info_id.get(),
            safety_backup_path: None,
            expected: frontend::work_management::disk_baseline::Expect::Nothing,
        });
        let captured = restore.pending.borrow().as_ref().unwrap().tracked.work_id();
        assert_eq!(captured, Some(1));

        // An in-place project switch reseeds `ids.work_id` on the SAME `AppIds`
        // this long-lived view-model holds.
        restore.ids.work_id.set(Some(2));

        assert_eq!(
            restore.pending.borrow().as_ref().unwrap().tracked.work_id(),
            captured,
            "the in-flight restore's own Work must stay pinned to what `do_restore` \
             captured, even after this window switches to a different Work"
        );
        assert_ne!(
            restore.pending.borrow().as_ref().unwrap().tracked.work_id(),
            restore.ids.work_id.get(),
            "the captured Work must now differ from the window's live `ids.work_id` — \
             proving a handler reading `pending.tracked.work_id()` cannot silently be reading the \
             same live value `ids.work_id` would give it"
        );
    }

    #[test]
    fn safety_copy_duplicates_a_zip_file_beside_it() {
        let d = tempdir().unwrap();
        let proj = d.path().join("novel.skrib");
        std::fs::write(&proj, b"zip-bytes").unwrap();
        let out = safety_copy(proj.to_str().unwrap()).unwrap().unwrap();
        assert!(Path::new(&out).exists());
        assert!(out.contains("novel-"));
        assert_eq!(std::fs::read(&out).unwrap(), b"zip-bytes");
    }

    #[test]
    fn safety_copy_none_when_missing() {
        assert!(safety_copy("/no/such/path.skrib").unwrap().is_none());
    }

    #[test]
    fn safety_copy_recurses_a_folder_project() {
        let d = tempdir().unwrap();
        let proj = d.path().join("folder-proj");
        std::fs::create_dir_all(proj.join("binders")).unwrap();
        std::fs::write(proj.join("project.skrib"), b"m").unwrap();
        std::fs::write(proj.join("binders/items.ron"), b"i").unwrap();
        let out = safety_copy(proj.to_str().unwrap()).unwrap().unwrap();
        assert!(Path::new(&out).join("binders/items.ron").exists());
    }

    // ── T2-6: crash-safe atomic replace ──────────────────────────────────────

    #[test]
    fn temp_sibling_path_is_next_to_the_original_and_tagged() {
        let d = tempdir().unwrap();
        let proj = d.path().join("novel.skrib");
        let tmp = temp_sibling_path(&proj, "restore-tmp");
        assert_eq!(tmp.parent(), Some(d.path()));
        assert!(
            tmp.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("novel.skrib.restore-tmp-")
        );
    }

    #[test]
    fn atomic_replace_swaps_a_zip_file_in_one_rename() {
        let d = tempdir().unwrap();
        let target = d.path().join("novel.skrib");
        std::fs::write(&target, b"old").unwrap();
        let temp = d.path().join("novel.skrib.restore-tmp-x");
        std::fs::write(&temp, b"new").unwrap();

        atomic_replace(&temp, &target, false).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(!temp.exists());
    }

    /// Something put a file at the project's name between the two renames: it is not
    /// replaced, and the project stays aside, whole, where the error says.
    #[test]
    fn a_file_in_the_way_of_a_restored_folder_is_not_replaced() {
        let d = tempdir().unwrap();
        let (temp, target, aside) = (
            d.path().join("new"),
            d.path().join("proj"),
            d.path().join("old"),
        );
        for (folder, text) in [(&temp, "restored"), (&aside, "original")] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("project.skrib"), text).unwrap();
        }
        std::fs::write(&target, "in the way").unwrap();
        let e = put_in_place(&temp, &target, &aside).unwrap_err();
        assert!(e.to_string().contains(&*aside.to_string_lossy()), "{e}");
        assert_eq!(std::fs::read(&target).unwrap(), b"in the way");
        assert_eq!(
            std::fs::read(aside.join("project.skrib")).unwrap(),
            b"original"
        );
    }

    #[test]
    fn atomic_replace_swaps_a_non_empty_folder_and_cleans_up_the_old_one() {
        let d = tempdir().unwrap();
        let target = d.path().join("proj");
        std::fs::create_dir_all(target.join("binders")).unwrap();
        std::fs::write(target.join("project.skrib"), b"old-manifest").unwrap();
        std::fs::write(target.join("binders/items.ron"), b"old-items").unwrap();

        let temp = d.path().join("proj.restore-tmp-x");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(temp.join("project.skrib"), b"new-manifest").unwrap();

        atomic_replace(&temp, &target, true).unwrap();

        assert_eq!(
            std::fs::read(target.join("project.skrib")).unwrap(),
            b"new-manifest"
        );
        assert!(
            !target.join("binders").exists(),
            "the old folder's content must be fully replaced, not merged"
        );
        assert!(!temp.exists(), "the temp folder was consumed by the swap");
        // No leftover "-restore-old-" sibling — cleaned up on success.
        let leftovers: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("restore-old"))
            .collect();
        assert!(leftovers.is_empty(), "leftovers: {leftovers:?}");
    }

    #[test]
    fn atomic_replace_writes_a_fresh_folder_when_target_does_not_exist_yet() {
        let d = tempdir().unwrap();
        let target = d.path().join("brand-new-proj");
        let temp = d.path().join("brand-new-proj.restore-tmp-x");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(temp.join("project.skrib"), b"m").unwrap();

        atomic_replace(&temp, &target, true).unwrap();

        assert!(target.join("project.skrib").exists());
        assert!(!temp.exists());
    }

    /// A restore leaves this window on the project it put back, with no `LoadWork`
    /// in between: that project goes first in the recents list, as an open would put
    /// it, and the backup the window showed until then is not added.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_restored_project_goes_first_in_the_recents() {
        use frontend::common::event::{LongOperationEvent, Origin};

        let _registry = crate::test_support::IsolatedOpenRegistry::new();
        let recents = crate::models::TestRecents::new();
        let project = crate::test_support::RealProject::empty_novel();
        let d = tempdir().unwrap();
        let target = d.path().join("Tidewrack.skrib");
        let temp = d.path().join("Tidewrack.skrib.restore-tmp-x");
        let backup = d.path().join("Tidewrack-20261108-101500.skrib");
        std::fs::write(&target, b"the project as it was").unwrap();
        std::fs::write(&temp, b"the backup's content").unwrap();
        let target = target.to_string_lossy().into_owned();
        recents.opened(&target, "Novel");
        recents.opened("/elsewhere/Other.skrib", "Other");

        // The window shows the backup, as a restore always starts from one.
        let work_info_id = project.ids.work_info_id.get();
        let Some(Ok(Some(info))) =
            work_info_id.map(|id| work_info_commands::get_work_info(&project.app_ctx, &id))
        else {
            panic!("the project has its WorkInfo");
        };
        work_info_commands::update_work_info(
            &project.app_ctx,
            &UpdateWorkInfoDto {
                id: info.id,
                created_at: info.created_at,
                updated_at: info.updated_at,
                file_name: Some(backup.to_string_lossy().into_owned()),
                shape: info.shape,
            },
        )
        .expect("the window shows the backup");

        let vm = BackupRestoreViewModel::new(
            project.app_ctx.clone(),
            project.ids.clone(),
            SingleWork::new(project.app_ctx.clone()),
            Signal::new(true),
            Signal::new(None),
        );
        *vm.pending.borrow_mut() = Some(BackupRestorePending {
            tracked: TrackedOp::start(&project.ids, "restore-op".to_string()),
            target: target.clone(),
            temp_target: temp.to_string_lossy().into_owned(),
            as_folder: false,
            work_info_id,
            safety_backup_path: None,
            expected: skrib_format::disk_state::probe(Path::new(&target))
                .map(|state| {
                    frontend::work_management::disk_baseline::Expect::from_state(
                        Path::new(&target),
                        &state,
                    )
                })
                .expect("the target is read"),
        });
        let mut tree = crate::test_support::tree_with_events(&project.app_ctx);
        let completed = Event {
            origin: Origin::LongOperation(LongOperationEvent::Completed),
            ids: vec![],
            data: Some(r#"{"id":"restore-op"}"#.to_string()),
        };
        crate::test_support::press(&mut tree, move |c| vm.on_long_op_completed(c, &completed));

        assert_eq!(
            recents.paths(),
            vec![target, "/elsewhere/Other.skrib".to_string()],
            "the project the window now shows comes first, and the backup is not listed"
        );
    }
}
