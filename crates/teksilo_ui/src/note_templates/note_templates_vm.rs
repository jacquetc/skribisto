// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `NoteTemplatesViewModel` — the template feature's business logic, shared by the
//! Settings ▸ Work ▸ Templates pane, the Document menu's insert submenu, and the
//! Save-as-template dialog.
//!
//! The entity is still called `NoteTemplate` — templates began as a Note-only feature and
//! the name is on disk, in `templates.ron`, in every project already saved. Renaming it
//! would be a format migration for a word. They apply to any editor now.
//!
//! It owns no state of its own beyond the Layer-A handles it composes: the reactive
//! [`WorkNoteTemplatesListModel`] and
//! [`AppIds`] (the owner `Work` and the undo stack every mutation
//! needs).
//!
//! Plain Rust, no `#[cfg]`: the real/mock seam lives in the model below it, so this is
//! unit-testable headless and identical in both builds.

use std::path::Path;

use anyhow::{Context, Result, bail};
use teksilo::data::ListModel;
use teksilo::prelude::*;

use crate::app_ids::{AppIds, HasWorkId};
use crate::models::{TemplateRow, WorkNoteTemplatesListModel, starred_first};

/// Refuse a single template file larger than this.
///
/// A template is a page or two of scaffolding. A file this size is far likelier the wrong
/// file than a template, and accepting it would be costly for the whole life of the
/// project rather than just at import: the body lives in the `WorkBundle`, which
/// `content_fingerprint` clones and RON-serialises **in full on every save, save-as and
/// backup**. `import_tags` caps its own row count for the same class of reason.
pub const MAX_TEMPLATE_BYTES: usize = 512 * 1024;

/// Refuse an import of more files than this in one go, matching the tag importer's posture.
pub const MAX_IMPORT_FILES: usize = 100;

/// What an import did, for the confirmation toast.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TemplateImportSummary {
    /// Templates actually created.
    pub added: usize,
    /// Names that collided and were given a numeric suffix. Never dropped — see
    /// `import_note_templates_uc`'s own note on why this differs from tag import.
    pub renamed: Vec<String>,
    /// Files that could not be read, were empty, or were too big.
    pub skipped_files: Vec<String>,
}

#[derive(Clone)]
pub struct NoteTemplatesViewModel {
    list: WorkNoteTemplatesListModel,
    ids: AppIds,
}

impl NoteTemplatesViewModel {
    pub fn new(list: WorkNoteTemplatesListModel, ids: AppIds) -> Self {
        Self { list, ids }
    }

    pub fn wire(&self, ctx: &mut BuildContext) {
        self.list.wire(ctx);
    }

    pub fn refresh(&self) {
        self.list.refresh();
    }

    /// The reactive model the settings pane's `ListView` binds to.
    pub fn list_model(&self) -> ListModel<TemplateRow> {
        self.list.list_model()
    }

    /// Bumped on every refresh — for the insert menu, which observes rather than binds.
    pub fn changed_signal(&self) -> Signal<u64> {
        self.list.version_signal()
    }

    /// Rows in the writer's own order (the settings pane's order).
    pub fn rows(&self) -> Vec<TemplateRow> {
        self.list.rows()
    }

    /// Rows in the **insert menu's** order: starred first, each group keeping the writer's
    /// arrangement.
    pub fn menu_rows(&self) -> Vec<TemplateRow> {
        starred_first(&self.rows())
    }

    pub fn is_empty(&self) -> bool {
        self.list.len() == 0
    }

    /// One template by id, for the insert command.
    pub fn body_of(&self, id: u64) -> Option<String> {
        self.rows().into_iter().find(|r| r.id == id).map(|r| r.body)
    }

    /// The name a candidate collides with, ignoring case and surrounding space, or `None`.
    ///
    /// Unlike the tag palette — where a duplicate is a *warning* because two tags may
    /// legitimately share a name for a moment mid-rename — a template name is what the
    /// insert menu is picked by, so two identical entries are genuinely ambiguous. The
    /// Save-as-template dialog therefore **refuses** on a collision; inline rename in the
    /// pane still only warns, for the same transient-state reason tags give.
    pub fn duplicate_name(&self, candidate: &str, exclude: Option<u64>) -> Option<String> {
        self.list.colliding_name(candidate, exclude)
    }

    fn stack(&self) -> Option<u64> {
        self.ids.stack_id.get()
    }

    /// Create one template. `None` when no project is open or the name is blank.
    ///
    /// **Private on purpose.** It performs no uniqueness check, and a template name is
    /// what the insert menu is picked by — two identical rows there are genuinely
    /// ambiguous (see [`Self::duplicate_name`]). Every route into this therefore has to
    /// pass [`Self::save_as_template`], which refuses a collision. Making it `pub` again
    /// would mean a future quick-create control could silently mint the duplicate the
    /// dialog exists to prevent, with nothing to notice it by.
    ///
    /// Bulk creation (importing a file, applying a preset) deliberately does **not** come
    /// through here — it goes to [`WorkNoteTemplatesListModel::import`], so the whole
    /// batch is one undo step rather than N.
    fn create(&self, name: &str, body: &str, starred: bool) -> Option<u64> {
        if name.trim().is_empty() {
            return None;
        }
        self.list
            .create(name, body, starred, self.ids.work_id.get(), self.stack())
    }

    /// Capture the given prose as a new template — the **only** way to create one
    /// singly, which is what makes the uniqueness rule below unconditional rather than
    /// a convention callers have to remember.
    ///
    /// The caller has already validated the name against [`Self::duplicate_name`]; this
    /// re-checks so a race between the dialog's last keystroke and its OK cannot create a
    /// duplicate.
    pub fn save_as_template(&self, name: &str, body: &str) -> Result<u64> {
        let name = name.trim();
        if name.is_empty() {
            bail!("a template needs a name");
        }
        if let Some(clash) = self.duplicate_name(name, None) {
            bail!("a template called '{clash}' already exists");
        }
        if body.len() > MAX_TEMPLATE_BYTES {
            bail!("this note is too large to save as a template");
        }
        // The editor's own text, which can hold more than a load accepts: a template
        // stored as written then kept the whole project from opening.
        let Some(body) = crate::shared::storable::body("templates", body) else {
            bail!("this note is nested too deeply for a template");
        };
        self.create(name, &body, false)
            .ok_or_else(|| anyhow::anyhow!("no project is open"))
    }

    /// Each field is a separate undo step, which is what a writer editing a settings row
    /// expects.
    pub fn rename(&self, id: u64, name: &str) {
        self.patch(id, |r| r.name = name.trim().to_string());
    }

    pub fn set_body(&self, id: u64, body: &str) {
        self.patch(id, |r| r.body = body.to_string());
    }

    pub fn set_starred(&self, id: u64, on: bool) {
        self.patch(id, |r| r.starred = on);
    }

    fn patch(&self, id: u64, f: impl FnOnce(&mut TemplateRow)) {
        let Some(mut row) = self.rows().into_iter().find(|r| r.id == id) else {
            return;
        };
        f(&mut row);
        self.list
            .update(id, &row.name, &row.body, row.starred, self.stack());
    }

    pub fn delete(&self, ids: &[u64]) {
        self.list.remove_all(ids, self.stack());
    }

    /// Nudge a row one place up (`-1`) or down (`+1`) in the writer's arrangement.
    pub fn move_by(&self, id: u64, delta: isize) {
        self.list.move_by(id, delta, self.stack());
    }

    /// Whether a row can move in the given direction — drives the button's enabled state,
    /// so the writer never gets a button that silently does nothing.
    pub fn can_move(&self, id: u64, delta: isize) -> bool {
        let rows = self.rows();
        rows.iter()
            .position(|r| r.id == id)
            .and_then(|from| crate::models::moved_index(rows.len(), from, delta))
            .is_some()
    }

    fn import_rows(&self, rows: Vec<TemplateRow>) -> TemplateImportSummary {
        // No open project ⇒ nowhere for the templates to live — the same silent no-op
        // `create` gives by returning `None`.
        let (Some(work_id), false) = (self.ids.work_id.get(), rows.is_empty()) else {
            return TemplateImportSummary::default();
        };
        // `added` is what the backend *created*, never what it was handed: the use case
        // drops a blank name (a file stem of only punctuation tidies to one), so reporting
        // the request count would tell the writer a file imported that did not.
        let outcome = self.list.import(&rows, work_id, self.stack());
        TemplateImportSummary {
            added: outcome.created,
            renamed: outcome.renamed,
            skipped_files: Vec::new(),
        }
    }

    // --- files -------------------------------------------------------------

    /// Import one or more `.md` / `.djot` files as templates, in one undo step.
    ///
    /// The template **name** comes from the file stem, tidied — a writer picking
    /// `character-sheet.md` means "Character sheet", not "character-sheet". A file that
    /// cannot be read, is empty, or is over [`MAX_TEMPLATE_BYTES`] is reported in the
    /// summary rather than failing the whole batch: one bad file among five should not
    /// cost the other four.
    pub fn import_files(&self, paths: &[std::path::PathBuf]) -> Result<TemplateImportSummary> {
        if paths.len() > MAX_IMPORT_FILES {
            bail!(
                "that is {} files — more than the {MAX_IMPORT_FILES} this can import at once",
                paths.len()
            );
        }
        let mut rows = Vec::new();
        let mut skipped_files = Vec::new();
        for path in paths {
            match read_template_file(path) {
                Ok(row) => rows.push(row),
                Err(_) => skipped_files.push(file_label(path)),
            }
        }
        let mut summary = self.import_rows(rows);
        summary.skipped_files = skipped_files;
        Ok(summary)
    }

    /// Export every template as one `.djot` file per row into `dir`.
    ///
    /// Per-file rather than a single blob because templates *are* documents — this is the
    /// exact shape `import_files` reads back, so export→import round-trips. File names go
    /// through `slugify`, so a name containing a slash or a reserved stem still lands on
    /// one safe segment.
    ///
    /// **Every name is made unique before it is written.** `slugify` is many-to-one —
    /// "Character Sheet" and "character-sheet!" both reduce to `character-sheet` — and two
    /// templates can legitimately reach here with names that collide, because the pane's
    /// inline rename only *warns* on a duplicate and still commits it. Writing both to one
    /// path would silently drop the first while the toast reported them all exported. The
    /// bundle writer avoids this by prefixing the row's `file_id`; that would be an ugly
    /// name for a file the writer is about to look at, so a `-2` suffix is appended only
    /// where one is actually needed.
    pub fn export_to_dir(&self, dir: &Path) -> Result<usize> {
        let rows = self.rows();
        let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
        for r in &rows {
            let stem = unique_stem(&skrib_format::slug::slugify(&r.name), &mut used);
            let path = dir.join(format!("{stem}.djot"));
            std::fs::write(&path, &r.body)
                .with_context(|| format!("writing {}", path.display()))?;
        }
        Ok(rows.len())
    }

    /// Apply a built-in preset, as ONE undo step.
    pub fn apply_preset(&self, preset: crate::note_templates::Preset) -> TemplateImportSummary {
        self.import_rows(preset.rows())
    }

    /// Apply a whole starter set — what a project created from the New Work wizard begins
    /// with — as ONE undo step, for the same reason a preset is one.
    pub fn apply_starter_set(
        &self,
        set: crate::note_templates::StarterSet,
    ) -> TemplateImportSummary {
        self.import_rows(set.rows())
    }
}

/// The open Work these templates belong to — the pane's toast call sites use this to route
/// feedback to the Work it is actually about.
impl HasWorkId for NoteTemplatesViewModel {
    fn app_ids(&self) -> &AppIds {
        &self.ids
    }
}

/// The first free `<base>`, `<base>-2`, `<base>-3`… for a stem, recording what it took.
///
/// `slugify` can return an empty string (a name of only punctuation), which would write to
/// a bare `.djot` — a hidden file on Unix. `template` stands in for that.
fn unique_stem(base: &str, used: &mut std::collections::HashSet<String>) -> String {
    let base = if base.is_empty() { "template" } else { base };
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}-{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

/// A file stem turned into a human template name: separators become spaces, and the first
/// letter is capitalised. `character-sheet.md` → `Character sheet`.
///
/// Deliberately gentle — it does **not** title-case every word, which would turn
/// `notes on the antagonist` into a headline nobody typed.
pub fn name_from_stem(stem: &str) -> String {
    let spaced: String = stem
        .chars()
        .map(|c| if c == '-' || c == '_' { ' ' } else { c })
        .collect();
    let trimmed = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// What to show for a file that could not be imported.
fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Read one template file into a row.
///
/// `.md` is converted to Djot up front rather than stored as Markdown: `Content.data` is
/// Djot end to end, so converting at import means the stored body is exactly what
/// `insert_djot` will paste, with no per-insert conversion and no chance of the two
/// dialects diverging later. Anything that is not `.md` is taken as Djot verbatim.
///
/// A file nested deeper than a project may hold (`skrib_format::MAX_DJOT_DEPTH`) is
/// refused, and so reported among the files skipped. Stored, its body would make the next
/// load of the project refuse to open it at all; and a Markdown file converted as its
/// words alone would be a template without the structure that made it one.
fn read_template_file(path: &Path) -> Result<TemplateRow> {
    let meta = std::fs::metadata(path).with_context(|| format!("reading {}", path.display()))?;
    if meta.len() as usize > MAX_TEMPLATE_BYTES {
        bail!("{} is too large for a template", path.display());
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    if text.trim().is_empty() {
        bail!("{} is empty", path.display());
    }
    let is_markdown = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
    let body = if is_markdown {
        let converted = skrib_format::markdown_to_djot_and_text(&text)?;
        if converted.flattened {
            bail!("{} is nested too deeply for a template", path.display());
        }
        converted.djot
    } else {
        match skrib_format::djot_depth::admit(text) {
            Ok(text) => text,
            Err(_) => bail!("{} is nested too deeply for a template", path.display()),
        }
    };
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Template");
    // A file's text and its name are typed text, stored composed like what is typed
    // in the app (a name comes back from some file systems with its accents apart).
    Ok(TemplateRow {
        id: 0,
        name: crate::shared::storable::typed(&name_from_stem(stem)),
        body: skrib_format::convert::typed_text_in_nfc(body),
        starred: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `slugify` is many-to-one, and two templates can legitimately reach export with
    /// names that collide — the pane's inline rename only warns. Writing both to one path
    /// would drop the first silently while the toast claimed both were exported.
    #[test]
    fn export_stems_are_disambiguated() {
        let mut used = std::collections::HashSet::new();
        assert_eq!(unique_stem("character-sheet", &mut used), "character-sheet");
        assert_eq!(
            unique_stem("character-sheet", &mut used),
            "character-sheet-2"
        );
        assert_eq!(
            unique_stem("character-sheet", &mut used),
            "character-sheet-3"
        );
        assert_eq!(unique_stem("location", &mut used), "location");
    }

    /// A name of only punctuation slugifies to nothing, which would write a bare `.djot`
    /// — a hidden file on Unix, and invisible to the importer that reads the folder back.
    #[test]
    fn an_empty_slug_gets_a_real_name() {
        let mut used = std::collections::HashSet::new();
        assert_eq!(unique_stem("", &mut used), "template");
        assert_eq!(unique_stem("", &mut used), "template-2");
    }

    /// Export writes one file per row even when every name collides — the count the toast
    /// reports must match what is actually on disk.
    #[test]
    fn exporting_colliding_names_writes_one_file_each() {
        let dir = tempfile::tempdir().unwrap();
        let mut used = std::collections::HashSet::new();
        // Three names that all reduce to the same slug.
        for name in ["Character Sheet", "character-sheet", "CHARACTER SHEET!"] {
            let stem = unique_stem(&skrib_format::slug::slugify(name), &mut used);
            std::fs::write(dir.path().join(format!("{stem}.djot")), name).unwrap();
        }
        let written: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            written.len(),
            3,
            "three templates must produce three files, got {written:?}"
        );
    }

    #[test]
    fn a_file_stem_becomes_a_readable_name() {
        assert_eq!(name_from_stem("character-sheet"), "Character sheet");
        assert_eq!(name_from_stem("character_sheet"), "Character sheet");
        assert_eq!(name_from_stem("Location"), "Location");
        assert_eq!(
            name_from_stem("notes  on   the antagonist"),
            "Notes on the antagonist"
        );
    }

    /// Only the first letter is raised — a stem is not a headline.
    #[test]
    fn a_stem_is_not_title_cased() {
        assert_eq!(
            name_from_stem("notes-on-the-antagonist"),
            "Notes on the antagonist"
        );
    }

    #[test]
    fn an_empty_stem_yields_an_empty_name() {
        assert_eq!(name_from_stem(""), "");
        assert_eq!(name_from_stem("   "), "");
    }

    #[test]
    fn markdown_becomes_djot_with_its_structure_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("outline.md");
        std::fs::write(&path, "# Title\n\nSome **bold** text.\n\n- one\n- two\n").unwrap();
        let djot = read_template_file(&path).expect("read").body;
        assert!(djot.contains("# Title"), "heading survives: {djot}");
        assert!(djot.contains("*bold*"), "strong survives: {djot}");
        assert!(
            djot.contains("- one") && djot.contains("- two"),
            "list survives: {djot}"
        );
    }

    /// A file nested deeper than a project may hold is refused, whichever way it is
    /// written. Stored, it would stop the project from opening on its next load.
    #[test]
    fn a_file_nested_past_what_a_project_holds_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let deep = format!("{}Deep words.\n", "> ".repeat(150));
        for name in ["deep.djot", "deep.md"] {
            let path = dir.path().join(name);
            std::fs::write(&path, &deep).unwrap();
            assert!(read_template_file(&path).is_err(), "{name} must be refused");
        }
        // Nesting a project holds is imported as it is.
        let path = dir.path().join("quoted.djot");
        std::fs::write(&path, "> > A quotation within a quotation.\n").unwrap();
        assert!(read_template_file(&path).is_ok());
    }

    /// A file's name and its text are typed text: stored composed, the code in it
    /// left as written.
    #[test]
    fn a_file_is_imported_composed_whichever_way_it_was_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sce\u{300}ne.djot");
        std::fs::write(&path, "Une sce\u{300}ne, `e\u{301}`.\n").unwrap();
        let row = read_template_file(&path).expect("read");
        assert_eq!(row.name, name_from_stem("sc\u{e8}ne"));
        assert_eq!(row.body, "Une sc\u{e8}ne, `e\u{301}`.\n");
    }

    /// Read `name` holding `text` on a thread with the 2 MiB stack a long operation
    /// gets, and parse whatever it would store as the editor would. A stack overflow
    /// aborts the test binary rather than failing the test, which is the failure
    /// this rules out.
    fn read_on_a_long_operation_stack(name: &'static str, text: String) -> Result<String> {
        std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || {
                let dir = tempfile::tempdir()?;
                let path = dir.path().join(name);
                std::fs::write(&path, text)?;
                let body = read_template_file(&path)?.body;
                let doc = teksilo::text_document::TextDocument::new();
                doc.set_djot_sync(&body)?;
                Ok(body)
            })
            .expect("spawn the read thread")
            .join()
            .expect("the read must not unwind")
    }

    /// Nesting that crashed the parser, whichever container it is built from, is
    /// refused on the way in and never stored: 5,000 nested quotations aborted the
    /// Markdown conversion, and a line of 700 list markers, footnote definitions or
    /// divs opened inside a quotation passed the Djot guard and aborted the first
    /// parse of the template. At the ceiling each is read as it is.
    #[test]
    fn a_file_nested_past_the_parsers_limit_is_refused_from_a_long_operation_stack() {
        let past = [
            ("deep.md", format!("{}Deep words.\n", "> ".repeat(5_000))),
            ("bullets.djot", format!("{}Deep words.\n", "- ".repeat(700))),
            (
                "notes.djot",
                format!("{}Deep words.\n", "[^a]: ".repeat(700)),
            ),
            ("divs.djot", "> ::: note\n".repeat(700)),
        ];
        for (name, text) in past {
            let refused = read_on_a_long_operation_stack(name, text)
                .expect_err(&format!("{name} must be refused"));
            assert!(
                refused.to_string().contains("nested too deeply"),
                "{name}: {refused:#}"
            );
        }

        let at = skrib_format::MAX_MARKDOWN_DEPTH;
        let quoted = format!("{}Deep words.\n", "> ".repeat(at));
        let body = read_on_a_long_operation_stack("quoted.md", quoted).expect("at the ceiling");
        // text-document keeps this many quotation levels and folds deeper ones into the
        // last, every word kept.
        let kept = skrib_format::MARKUP_QUOTE_LEVELS_KEPT.min(at);
        assert!(body.contains(&"> ".repeat(kept)), "{body:.200}");
        assert!(body.contains("Deep words."), "{body:.200}");
        let listed = format!("{}Deep words.\n", "- ".repeat(skrib_format::MAX_DJOT_DEPTH));
        read_on_a_long_operation_stack("listed.djot", listed).expect("at the ceiling");
    }

    /// Save as template takes the editor's own text, which can hold more than a load
    /// accepts. Stored as written, the template kept the whole project from opening: it
    /// is stored as a body the next load accepts.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_text_a_load_would_refuse_is_saved_as_a_template_it_accepts() {
        use frontend::commands::{work_commands, work_management_commands};
        use frontend::work_management::LoadWorkDto;

        let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
        let ids = crate::app_ids::AppIds::new();
        work_management_commands::load_work(
            &app_ctx,
            &LoadWorkDto {
                media_root: crate::media_paths::media_root_string(),
                file_name: format!(
                    "{}/../../resources/test/skribisto_test_project.skrib",
                    env!("CARGO_MANIFEST_DIR")
                ),
            },
        )
        .expect("load fixture");
        let work_id = work_commands::get_all_work(&app_ctx)
            .expect("work")
            .first()
            .expect("one work")
            .id;
        ids.seed(&app_ctx, work_id);
        ids.open_stack(&app_ctx);
        let vm = NoteTemplatesViewModel::new(
            crate::models::WorkNoteTemplatesListModel::new(app_ctx.clone(), ids.clone()),
            ids,
        );

        let deep = format!(
            "# Sheet\n\n- Goal:\n\n{}the deepest words",
            "> ".repeat(skrib_format::MAX_DJOT_DEPTH + 4)
        );
        assert!(skrib_format::djot_depth::check(&deep).is_err());
        let id = vm.save_as_template("Deep sheet", &deep).expect("saved");

        let stored = frontend::commands::note_template_commands::get_note_template(&app_ctx, &id)
            .expect("read")
            .expect("the template")
            .body;
        assert_eq!(stored, "# Sheet\n\n- Goal:\n\nthe deepest words");
        assert_eq!(skrib_format::djot_depth::check(&stored), Ok(()));
    }

    /// Every write of a template's body goes through the same rule, whoever asks: a
    /// body changed afterwards, and one created through the list itself. A body no
    /// project can hold is refused, and the template keeps what it held.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_template_body_changed_afterwards_is_stored_as_a_load_accepts() {
        use frontend::commands::{note_template_commands, work_commands, work_management_commands};
        use frontend::work_management::LoadWorkDto;

        let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
        let ids = crate::app_ids::AppIds::new();
        work_management_commands::load_work(
            &app_ctx,
            &LoadWorkDto {
                media_root: crate::media_paths::media_root_string(),
                file_name: format!(
                    "{}/../../resources/test/skribisto_test_project.skrib",
                    env!("CARGO_MANIFEST_DIR")
                ),
            },
        )
        .expect("load fixture");
        let work_id = work_commands::get_all_work(&app_ctx)
            .expect("work")
            .first()
            .expect("one work")
            .id;
        ids.seed(&app_ctx, work_id);
        ids.open_stack(&app_ctx);
        let list = crate::models::WorkNoteTemplatesListModel::new(app_ctx.clone(), ids.clone());
        let body_of = |id: u64| {
            note_template_commands::get_note_template(&app_ctx, &id)
                .expect("read")
                .expect("the template")
                .body
        };
        let id = list
            .create("Sheet", "# Sheet", false, Some(work_id), None)
            .expect("created");

        let deep = format!(
            "# Sheet\n\n- Goal:\n\n{}the deepest words",
            "> ".repeat(skrib_format::MAX_DJOT_DEPTH + 4)
        );
        list.update(id, "Sheet", &deep, false, None);
        assert_eq!(body_of(id), "# Sheet\n\n- Goal:\n\nthe deepest words");
        assert_eq!(skrib_format::djot_depth::check(&body_of(id)), Ok(()));

        let past_any_rule = format!("{}Lost?\n", "> ".repeat(1200));
        let _ = crate::shared::storable::take_notice();
        list.update(id, "Renamed", &past_any_rule, true, None);
        let kept = note_template_commands::get_note_template(&app_ctx, &id)
            .expect("read")
            .expect("the template");
        assert_eq!(
            (kept.name.as_str(), kept.body.as_str(), kept.starred),
            ("Sheet", "# Sheet\n\n- Goal:\n\nthe deepest words", false),
            "nothing of a refused write is stored"
        );
        assert_eq!(
            crate::shared::storable::take_notice(),
            Some(crate::shared::storable::Notice::NotStored)
        );
        assert_eq!(
            list.create("Other", &past_any_rule, false, Some(work_id), None),
            None
        );

        // A change that leaves the body alone writes it back as it is held.
        list.update(id, "Renamed", &body_of(id), true, None);
        let renamed = note_template_commands::get_note_template(&app_ctx, &id)
            .expect("read")
            .expect("the template");
        assert_eq!((renamed.name.as_str(), renamed.starred), ("Renamed", true));
        assert_eq!(renamed.body, "# Sheet\n\n- Goal:\n\nthe deepest words");
    }

    /// `.djot` input is stored verbatim — no conversion, no normalisation.
    #[test]
    fn a_djot_file_is_read_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("beat-sheet.djot");
        let body = "# Beat sheet\n\n- Goal:\n- Conflict:\n";
        std::fs::write(&path, body).unwrap();

        let row = read_template_file(&path).expect("read");
        assert_eq!(row.body, body);
        assert_eq!(row.name, "Beat sheet");
        assert!(!row.starred);
    }

    #[test]
    fn an_empty_file_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blank.djot");
        std::fs::write(&path, "   \n\n").unwrap();
        assert!(read_template_file(&path).is_err());
    }

    #[test]
    fn an_oversized_file_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.djot");
        std::fs::write(&path, "x".repeat(MAX_TEMPLATE_BYTES + 1)).unwrap();
        assert!(read_template_file(&path).is_err());
    }

    #[test]
    fn a_markdown_file_is_converted_on_the_way_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("character-sheet.md");
        std::fs::write(&path, "# Character sheet\n\n- Name:\n").unwrap();

        let row = read_template_file(&path).expect("read");
        assert_eq!(row.name, "Character sheet");
        assert!(row.body.contains("Character sheet"));
    }
}
