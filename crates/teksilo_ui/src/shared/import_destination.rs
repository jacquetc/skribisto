// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The destination half of the project importers' forms, Plume Creator, Manuskript and
//! Scrivener: a folder and a file name that become `<folder>/<name>.skrib`.
//!
//! Shared because the forms ask the same two questions of the same disk in the
//! same way; each feature supplies only its own words ([`DestinationMessages`]).
//! Besides the path arithmetic, three rules live here:
//!
//! * **A new project goes where the writer keeps new projects**
//!   ([`ImportDestination::proposed_folder`]): the folder remembered for them, else the
//!   documents folder, else home. Never by default beside what it came from. The folder
//!   a source sits in says where another program keeps its projects, which can be its sync
//!   folder, its backups, its templates in application data, a download folder or a USB
//!   key: an import is the last the writer sees of that place, and the new project is
//!   what they go on writing in. A folder the writer chose keeps winning, and Browse
//!   records it for next time ([`destination_picker`]).
//! * **The checks are cached.** The folder check writes a probe file, and a
//!   derived signal would run it on every read (see [`super::form_checks`]).
//!   Both verdicts are worked out when the folder or the name is set,
//!   [`ImportDestination::recheck`] runs them again at the moment of importing,
//!   and [`ImportDestination::retry_refused_folder`] looks at a refused folder
//!   again while the dialog is up.
//! * **An open project is never a destination** ([`refuse_if_open`]). An import
//!   writes a whole new `.skrib` over its target. When that target is a project
//!   open in a window, the window keeps the old project in memory: until its
//!   next save the writer's file on disk is the import rather than what they are
//!   looking at, and that save then writes the old project straight back over
//!   the import. Both halves lose work, so the import refuses and says why. The
//!   same goes the other way for as long as the import runs: it holds its target
//!   ([`crate::shell::open_registry::claim_import`]), and the doors that open a
//!   project refuse one an import is writing.

use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use teksilo::i18n::LocalizedString;
use teksilo::prelude::*;
use teksilo::widgets::{
    FilePickerField, FilePickerKind, MessageBox, MessageBoxButtons, ValidationState,
};

use crate::models::{FolderMemoryService, FolderPurpose};
use crate::sessions::WorkRegistry;
use crate::shared::form_checks::{CachedValidation, FolderMessages, folder_state};
use crate::shell::open_registry;

/// What a destination can say, in the words of the importer that owns it.
pub(crate) struct DestinationMessages {
    pub(crate) folder: FolderMessages,
    pub(crate) name_required: fn() -> LocalizedString,
    /// A warning, not an error: the import proceeds after an overwrite
    /// confirmation.
    pub(crate) name_exists: fn() -> LocalizedString,
    /// An error: a folder (a project kept as a folder, most likely) has the
    /// name, and the one file an import writes cannot replace a folder.
    pub(crate) name_is_folder: fn() -> LocalizedString,
}

/// Build the target `<dir>/<name>.skrib` (empty when the name is blank). A
/// trailing `.skrib` the writer typed is not doubled.
///
/// Joined as the platform joins paths. Put together with a `/`, the target was
/// `C:\Books/Novel.skrib` on Windows, a spelling no file dialog gives, and trimming
/// every separator off the folder turned the root folder into no folder at all and,
/// on Unix, cut a backslash out of a folder's name.
///
/// The name is a name inside the folder: only its ordinary components are joined,
/// since `Path::join` with an absolute or drive-prefixed argument would discard the
/// folder the form shows and checks.
pub(crate) fn build_target(dir: &str, name: &str) -> String {
    let name = name.trim();
    let name = name.strip_suffix(".skrib").unwrap_or(name).trim();
    if name.is_empty() {
        return String::new();
    }
    let file = format!("{name}.skrib");
    let mut target = PathBuf::from(dir.trim());
    for part in Path::new(&file).components() {
        if let Component::Normal(part) = part {
            target.push(part);
        }
    }
    // One file cannot take the name of a folder project's list; the form shows the name
    // it takes instead.
    skrib_format::place_for_one_file(&target)
        .to_string_lossy()
        .into_owned()
}

/// Where one file goes when the writer picked `picked` in a file dialog, and the digest
/// of the file it may replace there (empty: none).
///
/// `agreed` reads that digest at the place picked, which is what the dialog asked
/// about. A file moved beside the name a folder project's list has
/// ([`skrib_format::free_place_for_one_file`]) replaces nothing: nobody was asked about
/// what may appear there meanwhile.
pub(crate) fn picked_file(picked: &str, agreed: impl FnOnce(&Path) -> String) -> (String, String) {
    let place = skrib_format::free_place_for_one_file(Path::new(picked));
    if place == Path::new(picked) {
        (picked.to_string(), agreed(&place))
    } else {
        (place.to_string_lossy().into_owned(), String::new())
    }
}

fn name_state(target: &str, messages: &DestinationMessages) -> ValidationState {
    if target.is_empty() {
        ValidationState::Error((messages.name_required)())
    } else if skrib_format::is_folder_or_its_manifest(Path::new(target)) {
        // Offering to replace a folder would only end, once the whole project had been
        // converted, in a rename no platform performs; replacing the manifest of a
        // project kept as one, in the loss of that project. The importer refuses both.
        ValidationState::Error((messages.name_is_folder)())
    } else if Path::new(target).exists() {
        ValidationState::Warning((messages.name_exists)())
    } else {
        ValidationState::None
    }
}

/// The first of `folders` a new project can go to: one a path string can name, since
/// the form's field holds one, and that `usable` accepts.
fn first_usable(
    folders: impl IntoIterator<Item = Option<PathBuf>>,
    usable: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    folders
        .into_iter()
        .flatten()
        .find(|folder| folder.to_str().is_some() && usable(folder))
}

/// Where a new project goes when no folder is remembered: the writer's documents folder,
/// else their home folder. A test sees neither: it would probe the folders of whoever
/// runs it, and could then write there.
fn standard_folders() -> [Option<PathBuf>; 2] {
    if cfg!(test) {
        return [None, None];
    }
    [dirs::document_dir(), dirs::home_dir()]
}

/// Whether `location` is, or is inside, `folder`: the folders themselves compared,
/// whatever the spelling (a `..`, a link, a case or a Unicode normalisation the filesystem
/// does not tell apart), as the open-project registry compares two projects.
pub(crate) fn is_inside(location: &Path, folder: &Path) -> bool {
    if location.as_os_str().is_empty() || folder.as_os_str().is_empty() {
        return false;
    }
    let key = |path: &Path| open_registry::project_key(&path.to_string_lossy());
    Path::new(&key(location)).starts_with(Path::new(&key(folder))) || location.starts_with(folder)
}

/// The folder the writer last chose for a new project, whichever door they chose it at.
/// Read where a form opens, since a form's view-model has no context of its own.
pub(crate) fn remembered_folder(ctx: &EventContext) -> Option<PathBuf> {
    ctx.app_state::<FolderMemoryService>()
        .and_then(|svc| svc.last(FolderPurpose::NewProjectLocation))
}

/// The folder field of an import form. Browse opens in the folder remembered for new
/// projects (`start`) and records the one chosen, under the purpose New Work uses: one
/// answer to "where do my projects go", whichever door asked. A `FilePickerField` builds
/// its dialog itself, so it has to be told the folder up front, and a wizard's page has
/// no `BuildContext` to read it from.
pub(crate) fn destination_picker(
    location: Signal<String>,
    validation: Signal<ValidationState>,
    start: Option<PathBuf>,
) -> FilePickerField {
    let field = FilePickerField::new(location)
        .kind(FilePickerKind::PickFolder)
        .dialog_title(tr!(project_import_location_title()))
        .validation(validation)
        .on_pick(|res, ctx| {
            crate::models::remember_pick(ctx, FolderPurpose::NewProjectLocation, res);
        });
    match start {
        Some(dir) => field.starting_dir(dir),
        None => field,
    }
}

/// The destination folder and file name of an import form, with their checks.
///
/// Cheap to clone; clones share every signal.
#[derive(Clone)]
pub(crate) struct ImportDestination {
    location: Signal<String>,
    name: Signal<String>,
    location_check: CachedValidation,
    name_check: CachedValidation,
    /// The folder remembered for new projects, the first folder proposed.
    remembered: Rc<RefCell<Option<PathBuf>>>,
    messages: &'static DestinationMessages,
}

impl ImportDestination {
    pub(crate) fn new(messages: &'static DestinationMessages) -> Self {
        let location = Signal::new(String::new());
        let name = Signal::new(String::new());
        let location_check = {
            let dir = location.clone();
            CachedValidation::new(&[&location], move || {
                folder_state(&dir.get(), &messages.folder)
            })
        };
        // Over both fields: the file that may already exist is `<folder>/<name>`,
        // so a new folder can make the same name collide.
        let name_check = {
            let (dir, stem) = (location.clone(), name.clone());
            CachedValidation::new(&[&location, &name], move || {
                name_state(&build_target(&dir.get(), &stem.get()), messages)
            })
        };
        Self {
            location,
            name,
            location_check,
            name_check,
            remembered: Rc::new(RefCell::new(None)),
            messages,
        }
    }

    /// Set the folder remembered for new projects ([`remembered_folder`]), when the form
    /// opens.
    pub(crate) fn set_remembered_folder(&self, folder: Option<PathBuf>) {
        *self.remembered.borrow_mut() = folder;
    }

    /// The folder remembered for new projects, where the folder field's Browse opens.
    pub(crate) fn remembered_folder(&self) -> Option<PathBuf> {
        self.remembered.borrow().clone()
    }

    /// The destination folder, bound by the view's folder picker.
    pub(crate) fn location(&self) -> Signal<String> {
        self.location.clone()
    }

    /// The output base name (a `.skrib` is appended), bound by the view.
    pub(crate) fn name(&self) -> Signal<String> {
        self.name.clone()
    }

    /// Empty both fields, for a form being opened afresh.
    pub(crate) fn clear(&self) {
        self.location.set(String::new());
        self.name.set(String::new());
    }

    /// The folder a new project goes to unless the writer says otherwise: the remembered
    /// one, else the documents folder, else home, skipping one the disk refuses and one
    /// `in_source` says is inside the project being imported. `None` when none will do:
    /// the field then stays as it is and asks.
    ///
    /// Probes each folder it considers, so it runs when a source is picked or read, never
    /// in a derived signal.
    pub(crate) fn proposed_folder(&self, in_source: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
        let [documents, home] = standard_folders();
        first_usable(
            [self.remembered_folder(), documents, home],
            &|folder: &Path| {
                !in_source(folder)
                    && matches!(
                        folder_state(&folder.to_string_lossy(), &self.messages.folder),
                        ValidationState::None
                    )
            },
        )
    }

    /// Fill the form from a picked source: `stem` names the new project, and an empty
    /// folder field gets [`Self::proposed_folder`]. A folder already there stays: it is the
    /// writer's own or the proposal already made, and picking another source changes neither.
    pub(crate) fn default_from(&self, in_source: &dyn Fn(&Path) -> bool, stem: String) {
        if self.location.get().trim().is_empty()
            && let Some(folder) = self.proposed_folder(in_source)
        {
            self.location.set(folder.to_string_lossy().into_owned());
        }
        self.name.set(stem);
    }

    /// The `.skrib` the import would write, as of now.
    pub(crate) fn target(&self) -> String {
        build_target(&self.location.get(), &self.name.get())
    }

    /// The reactive "Will create `…/<name>.skrib`" preview. Pure string work.
    pub(crate) fn target_path(&self) -> Signal<String> {
        self.location
            .zip(&self.name)
            .map(|(dir, name)| build_target(dir, name))
    }

    /// The folder field's cached verdict.
    pub(crate) fn location_validation(&self) -> Signal<ValidationState> {
        self.location_check.signal()
    }

    /// The name field's cached verdict: blank is an error, an existing target a
    /// warning.
    pub(crate) fn name_validation(&self) -> Signal<ValidationState> {
        self.name_check.signal()
    }

    /// Whether both verdicts let the import proceed. Derived from the cached
    /// verdicts only, so reading it touches nothing.
    pub(crate) fn is_ready(&self) -> Signal<bool> {
        self.location_check.passes().and(&self.name_check.passes())
    }

    /// Check both fields against the disk again, now, and report whether the
    /// import may go ahead. The fields show the fresh verdicts either way.
    pub(crate) fn recheck(&self) -> bool {
        let folder_ok = self.location_check.recheck();
        let name_ok = self.name_check.recheck();
        folder_ok && name_ok
    }

    /// Whether the folder field names a folder the disk refused (missing, not
    /// a folder, read-only). The cached verdict only; a blank field is not a
    /// refusal the disk could lift.
    pub(crate) fn folder_refused(&self) -> bool {
        !self.location.get().trim().is_empty() && self.location_check.refuses()
    }

    /// Look at a refused folder again. The name's verdict follows it, since
    /// whether `<folder>/<name>.skrib` already exists depends on the folder.
    pub(crate) fn retry_refused_folder(&self) {
        if self.folder_refused() {
            self.location_check.recheck();
            self.name_check.recheck();
        }
    }
}

/// The target of the import a form is running, held for as long as it runs: see
/// [`open_registry::claim_import`]. Cheap to clone; clones share the hold.
#[derive(Clone, Default)]
pub(crate) struct TargetHold(Rc<RefCell<Option<open_registry::ImportClaim>>>);

impl TargetHold {
    /// Hold `target` for an import about to start, in place of anything held before.
    pub(crate) fn hold(&self, target: &str) {
        // The previous claim goes first: held alongside the new one on the same
        // target, it would read as a second import writing it.
        self.release();
        let claim = open_registry::claim_import(target);
        self.0.replace(Some(claim));
    }

    /// Hold `target` for an import about to start, then look again for another
    /// import writing it, or a window holding it open or opening it: when there is
    /// one, let go, say why in the importers' words, and return `false`.
    ///
    /// The look before (when Import was pressed) cannot see a load or an import
    /// another copy of Skribisto started since, and both claim the project before
    /// they start (`open_registry::claim_for_load`, and this). Claiming first and
    /// looking second, as that load does the other way round, is what guarantees
    /// one of the two sees the other.
    pub(crate) fn hold_unless_open(&self, ctx: &mut EventContext, target: &str) -> bool {
        self.hold(target);
        if open_registry::importing_besides_one_claim(target) {
            self.release();
            present_refusal(ctx, target, &TARGET_IMPORTING);
            return false;
        }
        if open_project_at(ctx, target).is_none() {
            return true;
        }
        self.release();
        present_refusal(ctx, target, &IMPORT_OPEN);
        false
    }

    /// Let go of the target: the import completed, failed, was cancelled or never
    /// started.
    pub(crate) fn release(&self) {
        self.0.replace(None);
    }
}

/// Refuse to start an import while `active`, the operation the same form started last,
/// still runs: tell the writer why and return `true`. Returns `false`, having shown
/// nothing, when it does not.
///
/// A form tracks one import at a time: its progress notice, its Cancel button and the
/// hold on its target ([`TargetHold`]) all belong to that one. A second started beside
/// it would take all three over, and the first import's target would be let go of while
/// that import still meant to replace it. Asked when Import is pressed, and again at the
/// last moment, since an overwrite question can wait while another window starts one.
///
/// `words` are the form's own: a title and a text, the text taking no argument.
pub(crate) fn refuse_if_busy(
    ctx: &mut EventContext,
    active: &Signal<Option<String>>,
    words: &BusyRefusal,
) -> bool {
    if active.get().is_none() {
        return false;
    }
    MessageBox::warning((words.title)())
        .text((words.text)())
        .buttons(MessageBoxButtons::Ok)
        .present(ctx);
    true
}

/// The words [`refuse_if_busy`] is said in, by the form that refuses.
pub(crate) struct BusyRefusal {
    pub(crate) title: fn() -> LocalizedString,
    pub(crate) text: fn() -> LocalizedString,
}

/// The open project sitting at `target`, if any.
///
/// Compared through `open_registry::project_key`, so a folder project named by its
/// `project.skrib`, a path reached through a symlink and, on Windows, a path spelled
/// with the other separator or in another case are still recognised. Two sources,
/// because neither alone is complete: this process's Work registry holds every
/// project open in one of its windows, whether or not its lock file could be
/// written; the open registry's lock files add every other running copy of
/// Skribisto.
///
/// Reads the lock directory, so it runs when the writer presses Import, never in
/// a derived signal.
pub(crate) fn open_project_at(ctx: &EventContext, target: &str) -> Option<String> {
    let here = ctx
        .app_state::<WorkRegistry>()
        .map(open_in_this_process)
        .unwrap_or_default();
    let elsewhere = open_registry::scan_open()
        .into_iter()
        .map(|entry| entry.path);
    matching_open_project(target, here.into_iter().chain(elsewhere))
}

/// The file path of every Work open in a window of this process. An unsaved
/// project has none and is skipped.
fn open_in_this_process(registry: &WorkRegistry) -> Vec<String> {
    registry
        .open_work_ids()
        .into_iter()
        .filter_map(|work_id| registry.session_for(work_id))
        .filter_map(|session| session.single_work_info.file_name().get())
        .collect()
}

/// The first of `open` that names the same project as `target`.
fn matching_open_project(target: &str, open: impl IntoIterator<Item = String>) -> Option<String> {
    let target = target.trim();
    if target.is_empty() {
        return None;
    }
    let wanted = open_registry::project_key(target);
    open.into_iter()
        .filter(|path| !path.trim().is_empty())
        .find(|path| open_registry::project_key(path) == wanted)
}

/// Refuse an import aimed at a project that is open: tell the writer why, and
/// return `true`. Returns `false`, having shown nothing, when `target` is free.
pub(crate) fn refuse_if_open(ctx: &mut EventContext, target: &str) -> bool {
    refuse_if_open_saying(ctx, target, &IMPORT_OPEN)
}

/// The words a refusal of an open target is said in: a title, and a text naming the
/// project by its file name.
pub(crate) struct OpenRefusal {
    pub(crate) title: fn() -> LocalizedString,
    pub(crate) text: fn(String) -> LocalizedString,
}

static IMPORT_OPEN: OpenRefusal = OpenRefusal {
    title: || tr!(import_target_open_title()),
    text: |name| tr!(import_target_open_text(name = name)),
};

/// [`refuse_if_open`], in the words of whatever else would write a whole project over
/// `target`: New Work creating one in its place, for one.
///
/// A target an import is still writing is refused the same way, in words of its own
/// ([`refuse_if_importing`]).
pub(crate) fn refuse_if_open_saying(
    ctx: &mut EventContext,
    target: &str,
    words: &OpenRefusal,
) -> bool {
    if refuse_if_importing(ctx, target, &TARGET_IMPORTING) {
        return true;
    }
    if open_project_at(ctx, target).is_none() {
        return false;
    }
    present_refusal(ctx, target, words);
    true
}

/// Refuse to start writing a project over `target` while an import is writing it
/// ([`open_registry::importing`]): tell the writer why, in `words`, and return `true`.
/// Returns `false`, having shown nothing, when no import is.
///
/// The import replaces its target when it finishes, whatever was written there
/// meanwhile. Every door that writes a whole project to a path the writer chose asks
/// this first: New Work and the importers (through [`refuse_if_open_saying`]), Save As
/// and a backup's restore.
pub(crate) fn refuse_if_importing(
    ctx: &mut EventContext,
    target: &str,
    words: &OpenRefusal,
) -> bool {
    if !open_registry::importing(target) {
        return false;
    }
    present_refusal(ctx, target, words);
    true
}

/// The refusal of a target an import is writing, for a door where the writer can
/// pick another name.
pub(crate) static TARGET_IMPORTING: OpenRefusal = OpenRefusal {
    title: || tr!(target_importing_title()),
    text: |name| tr!(target_importing_text(name = name)),
};

/// Say why `target` is refused, naming it by its file name.
fn present_refusal(ctx: &mut EventContext, target: &str, words: &OpenRefusal) {
    let name = Path::new(target)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| target.to_string());
    MessageBox::warning((words.title)())
        .text((words.text)(name))
        .buttons(MessageBoxButtons::Ok)
        .present(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use teksilo::i18n::lit;

    static MESSAGES: DestinationMessages = DestinationMessages {
        folder: FolderMessages {
            required: || lit!("required"),
            missing: || lit!("missing"),
            not_folder: || lit!("not a folder"),
            readonly: || lit!("read-only"),
        },
        name_required: || lit!("name required"),
        name_exists: || lit!("exists"),
        name_is_folder: || lit!("a folder"),
    };

    #[test]
    fn build_target_appends_skrib_once() {
        let books = Path::new("/books").join("Le Visiteur.skrib");
        let books = books.to_string_lossy();
        assert_eq!(build_target("/books", "Le Visiteur"), books);
        assert_eq!(
            build_target(
                &format!("/books{}", std::path::MAIN_SEPARATOR),
                "Le Visiteur"
            ),
            books
        );
        assert_eq!(build_target("/books", "Le Visiteur.skrib"), books);
        assert_eq!(build_target("/books", "   "), "");
    }

    /// The target is spelled as the platform spells a path, the way a file dialog and
    /// every other door hand it over: on Windows, with a `\` before the name. Built
    /// with a `/` there, an import held `C:\Books/Novel.skrib` while the doors it had
    /// to stop asked about `C:\Books\Novel.skrib`.
    #[test]
    fn the_target_is_the_folder_joined_with_the_file_name() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_string_lossy().into_owned();
        assert_eq!(
            build_target(&folder, "Novel"),
            dir.path().join("Novel.skrib").to_string_lossy()
        );
    }

    /// A name is a name inside the folder the form shows: `Path::join` with an
    /// absolute name would throw the folder away and aim the import elsewhere.
    #[test]
    fn a_name_never_takes_the_target_out_of_its_folder() {
        for name in ["/etc/Novel", "../Novel", "./Novel", r"\Novel", "C:Novel"] {
            let target = build_target("/books", name);
            assert!(Path::new(&target).starts_with("/books"), "{name}: {target}");
            assert!(target.ends_with("Novel.skrib"), "{name}: {target}");
            assert!(!target.contains(".."), "{name}: {target}");
        }
    }

    /// A folder that is the filesystem root keeps its root: trimming the separator
    /// off it left a bare file name, which the process resolves against whatever
    /// folder it happens to be working in.
    #[test]
    fn a_target_in_the_root_folder_stays_in_the_root() {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        assert_eq!(
            build_target(root, "novel"),
            Path::new(root).join("novel.skrib").to_string_lossy()
        );
    }

    /// On Unix a backslash is a character of a folder's name, not a separator, so a
    /// folder whose name ends with one is where the target goes. Trimming it away
    /// aimed the import at a sibling folder the writer never chose.
    #[cfg(unix)]
    #[test]
    fn a_backslash_ending_a_unix_folder_name_is_part_of_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Drafts\\");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(
            build_target(&folder.to_string_lossy(), "novel"),
            folder.join("novel.skrib").to_string_lossy()
        );
    }

    /// The folder remembered first, then documents, then home; one the check refuses is
    /// passed over, and with none left the field is left to ask.
    #[test]
    fn a_new_project_goes_to_the_first_folder_that_will_have_it() {
        let folders = |remembered: Option<&str>| {
            [
                remembered.map(PathBuf::from),
                Some(PathBuf::from("/documents")),
                Some(PathBuf::from("/home/writer")),
            ]
        };
        let all = |_: &Path| true;
        assert_eq!(
            first_usable(folders(Some("/novels")), &all),
            Some(PathBuf::from("/novels"))
        );
        assert_eq!(
            first_usable(folders(None), &all),
            Some(PathBuf::from("/documents"))
        );
        assert_eq!(
            first_usable(folders(Some("/novels")), &|f: &Path| f
                == Path::new("/home/writer")),
            Some(PathBuf::from("/home/writer"))
        );
        assert_eq!(
            first_usable(folders(Some("/novels")), &|_: &Path| false),
            None
        );
    }

    /// A folder gone since it was remembered, or one the caller says is inside the source,
    /// is not proposed: the field then asks.
    #[test]
    fn a_remembered_folder_that_will_not_do_is_not_proposed() {
        let dir = tempfile::tempdir().unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        dest.set_remembered_folder(Some(dir.path().to_path_buf()));
        assert_eq!(
            dest.proposed_folder(&|_| false).as_deref(),
            Some(dir.path())
        );
        assert_eq!(dest.proposed_folder(&|_| true), None);
        dest.set_remembered_folder(Some(dir.path().join("gone")));
        assert_eq!(dest.proposed_folder(&|_| false), None);
    }

    /// The form fills an empty folder field, and leaves one holding a folder alone: picking
    /// another source does not undo what the writer chose.
    #[test]
    fn a_folder_already_in_the_field_stays_when_a_source_is_picked() {
        let remembered = tempfile::tempdir().unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        dest.set_remembered_folder(Some(remembered.path().to_path_buf()));
        dest.default_from(&|_| false, "first".into());
        assert_eq!(dest.location().get(), remembered.path().to_string_lossy());
        assert_eq!(dest.name().get(), "first");

        dest.location().set("/my/own/choice".into());
        dest.default_from(&|_| false, "second".into());
        assert_eq!(dest.location().get(), "/my/own/choice");
        assert_eq!(dest.name().get(), "second", "the name follows the source");
    }

    /// A proposed folder is checked as a chosen one is: the file already there with the
    /// project's name asks before it is replaced.
    #[test]
    fn a_proposed_folder_still_warns_of_a_file_it_would_replace() {
        let remembered = tempfile::tempdir().unwrap();
        std::fs::write(remembered.path().join("novel.skrib"), b"x").unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        dest.set_remembered_folder(Some(remembered.path().to_path_buf()));
        dest.default_from(&|_| false, "novel".into());
        assert!(matches!(
            dest.name_validation().get(),
            ValidationState::Warning(_)
        ));
    }

    /// Every import form's folder field is [`destination_picker`], which is what makes its
    /// Browse remember the folder chosen, and every form reads the remembered folder when
    /// it opens. Read from the sources: the defect is a field built by hand, and no
    /// headless tree can answer a native file dialog.
    #[test]
    fn every_import_form_uses_the_picker_that_remembers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for form in ["import_plume", "import_manuskript", "import_scrivener"] {
            let text = std::fs::read_to_string(root.join(form).join("panel.rs")).unwrap();
            assert!(text.contains("destination_picker("), "{form}");
            assert!(text.contains("remembered_folder(ctx)"), "{form}");
            assert!(
                !text.contains("FilePickerField::new(vm.location())"),
                "{form}"
            );
        }
    }

    /// The name's verdict follows both fields: a name that is free in one folder
    /// collides in the folder that already holds that file.
    #[test]
    fn the_name_verdict_follows_the_folder_too() {
        let empty = tempfile::tempdir().unwrap();
        let full = tempfile::tempdir().unwrap();
        std::fs::write(full.path().join("novel.skrib"), b"x").unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        let verdict = dest.name_validation();

        dest.location()
            .set(empty.path().to_string_lossy().into_owned());
        assert!(matches!(verdict.get(), ValidationState::Error(_)));
        dest.name().set("novel".into());
        assert!(matches!(verdict.get(), ValidationState::None));
        dest.location()
            .set(full.path().to_string_lossy().into_owned());
        assert!(matches!(verdict.get(), ValidationState::Warning(_)));
        assert!(dest.is_ready().get(), "a warning does not block the import");
    }

    /// A folder with the name (a project kept as a folder) is refused outright,
    /// where a file with the name only warns that it will be replaced.
    #[test]
    fn a_folder_with_the_name_is_refused_not_offered_for_replacing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("novel.skrib")).unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        dest.location()
            .set(dir.path().to_string_lossy().into_owned());
        dest.name().set("novel".into());
        assert!(
            matches!(dest.name_validation().get(), ValidationState::Error(m) if m.resolve_now() == "a folder")
        );
        assert!(!dest.is_ready().get(), "Import stays off");
    }

    /// A place moved from under a folder project's name replaces nothing, whatever is
    /// there by then; any other keeps what the writer agreed to.
    #[test]
    fn a_picked_file_that_is_moved_replaces_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let picked = |name: &str| {
            let at = dir.path().join(name).to_string_lossy().into_owned();
            picked_file(&at, |_| "what is there".to_string())
        };
        let at = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        assert_eq!(
            picked("Novel.skrib"),
            (at("Novel.skrib"), "what is there".to_string())
        );
        assert_eq!(
            picked("project.skrib"),
            (at("project-1.skrib"), String::new())
        );
    }

    /// A project named "project" goes beside the `project.skrib` of a project kept as a
    /// folder, and the form shows it; under that name the import would be refused.
    #[test]
    fn a_project_called_project_never_takes_the_name_of_a_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("project.skrib");
        std::fs::write(&manifest, b"(manifest)").unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        dest.location()
            .set(dir.path().to_string_lossy().into_owned());
        dest.name().set("project".into());
        let beside = dir.path().join("project-1.skrib");
        assert_eq!(Path::new(&dest.target_path().get()), beside);
        assert_eq!(Path::new(&dest.target()), beside);
        assert!(dest.is_ready().get());
        assert!(matches!(name_state(&manifest.to_string_lossy(), &MESSAGES),
                ValidationState::Error(m) if m.resolve_now() == "a folder"));
    }

    /// Reading the verdicts never touches the disk: a file created behind the
    /// form's back is not noticed until something is typed or a recheck runs.
    #[test]
    fn reading_the_verdicts_never_touches_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let dest = ImportDestination::new(&MESSAGES);
        dest.location()
            .set(dir.path().to_string_lossy().into_owned());
        dest.name().set("novel".into());
        let name_verdict = dest.name_validation();
        let ready = dest.is_ready();
        assert!(matches!(name_verdict.get(), ValidationState::None));

        std::fs::write(dir.path().join("novel.skrib"), b"x").unwrap();
        std::fs::remove_dir_all(dir.path()).unwrap();
        for _ in 0..10 {
            assert!(matches!(name_verdict.get(), ValidationState::None));
            assert!(ready.get());
        }
        assert!(!dest.recheck(), "the folder is gone");
        assert!(!ready.get());
    }

    /// Canonical comparison: the folder spelling and the `project.skrib`
    /// spelling of one folder project are one project, and a path through a
    /// symlink is the file it points at.
    #[test]
    fn an_open_project_is_recognised_under_any_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("novel.skrib");
        std::fs::write(&zip, b"PK").unwrap();
        let folder = dir.path().join("Folder.skrib");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("project.skrib"), b"(manifest)").unwrap();
        let zip_s = zip.to_string_lossy().into_owned();
        let folder_s = folder.to_string_lossy().into_owned();

        assert_eq!(
            matching_open_project(&zip_s, [String::new(), zip_s.clone()]),
            Some(zip_s.clone())
        );
        assert_eq!(
            matching_open_project(
                &folder_s,
                [folder.join("project.skrib").to_string_lossy().into_owned()]
            ),
            Some(folder.join("project.skrib").to_string_lossy().into_owned()),
            "the manifest spelling is the folder project"
        );
        assert_eq!(
            matching_open_project(
                &format!("{}/./novel.skrib", dir.path().display()),
                [zip_s.clone()]
            ),
            Some(zip_s.clone())
        );
        #[cfg(unix)]
        {
            let link = dir.path().join("link.skrib");
            std::os::unix::fs::symlink(&zip, &link).unwrap();
            assert_eq!(
                matching_open_project(&link.to_string_lossy(), [zip_s.clone()]),
                Some(zip_s.clone())
            );
        }
        assert_eq!(
            matching_open_project(&dir.path().join("other.skrib").to_string_lossy(), [zip_s]),
            None
        );
        assert_eq!(matching_open_project("", [String::new()]), None);
    }
}
