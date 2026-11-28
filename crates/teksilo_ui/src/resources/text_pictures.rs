// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The pictures of a text handed to another application, and what comes back from it.
//!
//! A picture of the text is stored under the blake3 of its bytes, `assets/<hash>.<ext>`
//! (see [`crate::shared::images`]), and a good deal leans on that name never lying:
//! inserting the same photograph again finds its file already there and writes nothing,
//! a thumbnail cached under the hash is never stale, a text registers each picture's
//! bytes once, when it opens. Open in another application used to hand the application
//! that file itself, so what the writer saved there went into it under the old name.
//! The text went on showing the picture as it was, since it already had its bytes, and
//! the name stopped saying what the file held.
//!
//! So the application gets a copy, `<data>/open/<key>/<uid>/<name>`, watched by the
//! same [`OpenedFiles`] a single-file project's resources open through, and the
//! project's own file is never written. When the writer comes back (a window regains
//! focus, a save or a close asks what changed outside, see
//! [`ResourcesSession::pickup_changes`](super::ResourcesSession::pickup_changes)), a
//! copy whose bytes moved is taken in as a new picture: checked and decoded as an
//! inserted one is, stored under its own hash, recorded as an `Asset`, and every
//! reference to the picture it was opened as, in the text it was opened from, is
//! pointed at it, its shown size following the new picture's proportions. That rewrite
//! is an edit of the text like any other: the text is unsaved, and Undo in it puts the
//! previous picture back, whose file and row are still there. The copy is then settled
//! on the new bytes, so the next save in the other application is a new change, taken
//! in the same way, and it replaces whichever version the text shows by then: the
//! latest, or an earlier one Undo brought back.
//!
//! Only the text it was opened from changes. The same picture placed in another text is
//! a placement of its own, and stays as it was.
//!
//! The text is the item's, reached through the project's [`OpenDocsStore`], so it is
//! the one every view of the item shows, and a text whose tab was closed meanwhile is
//! opened for the rewrite and released after it, which writes it back. A text with no
//! item known (the scratchpad dock's editor is registered with none) is reached
//! through the editor it was opened from, while that editor is there.
//!
//! A change that cannot be taken in (the bytes are not a picture the editor paints, the
//! text is in the Trash or no longer holds the picture) stays unseen: it is tried again
//! at the next pickup, and the close keeps its copy rather than deleting the only place
//! the edit is (see [`OpenedFiles::close`]). The copy is read and decoded on the
//! interface thread, as an edited resource is: the pickup runs where there is no
//! context to hand work to a worker from.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use teksilo::text_document::{FragmentContent, MoveMode, ResourceType, TextDocument};
use teksilo::widgets::rich_text::{EditorHandle, WeakEditorHandle};

use frontend::AppContext;

use crate::app_ids::AppIds;
use crate::models::{OpenDoc, OpenDocsStore, WeakOpenDocsStore};
use crate::resources::opened_files::{self, OpenCopy, OpenedFiles, OpenedWhere};
use crate::shared::images::{self, PendingImage};

/// The text a picture handed over came from, and the versions of it the text has shown.
#[derive(Clone, Debug)]
pub(super) struct PictureText {
    /// Every reference the copy's bytes have been taken in as, oldest first: the picture
    /// it was opened as, then each version taken in since. The last is the one the copy
    /// was last settled on. All of them are kept because Undo in the text brings an
    /// earlier one back, and the next save in the other application is still an edit of
    /// that picture.
    versions: Vec<String>,
    /// The binder item whose text it is.
    item: Option<u64>,
    /// The editor it was opened from, for a text with no item known.
    editor: Option<WeakEditorHandle>,
}

/// The pictures of a text this project handed to other applications.
#[derive(Default)]
pub(super) struct TextPictures {
    docs: RefCell<Option<WeakOpenDocsStore>>,
    texts: RefCell<HashMap<uuid::Uuid, PictureText>>,
}

impl TextPictures {
    pub(super) fn attach_open_docs(&self, docs: &OpenDocsStore) {
        *self.docs.borrow_mut() = Some(docs.downgrade());
    }

    fn docs(&self) -> Option<OpenDocsStore> {
        self.docs
            .borrow()
            .as_ref()
            .and_then(WeakOpenDocsStore::upgrade)
    }

    /// The project's file of the picture `src`, if it is one of the project's pictures
    /// and its file is there. Only ever a project picture's own file, never a path the
    /// prose names: nothing typed into a document can make it hand an arbitrary file to
    /// the desktop.
    fn stored_file(&self, src: &str) -> Option<PathBuf> {
        let media_dir = self.docs()?.media_dir();
        crate::shared::picture_cache::asset_path(&media_dir, src).filter(|p| p.is_file())
    }

    /// Whether the picture `src` is one of the project's, with its file there.
    pub(super) fn has_file(&self, src: &str) -> bool {
        self.stored_file(src).is_some()
    }

    /// The text the file handed over for `uid` came from, if it is a picture of a text.
    pub(super) fn text(&self, uid: uuid::Uuid) -> Option<PictureText> {
        self.texts.borrow().get(&uid).cloned()
    }

    /// The copy the picture `src` of a text opens through, made under `data_dir` and the
    /// project's folder `key` there, and remembered in `opened`. The same picture of the
    /// same item opened again goes through the same copy, and an edit in it not yet
    /// taken in is left as it is, for the next pickup.
    pub(super) fn open_copy(
        &self,
        app_ctx: &AppContext,
        opened: &OpenedFiles,
        picture: (&str, Option<u64>, Option<&EditorHandle>),
        data_dir: &Path,
        key: &str,
    ) -> std::io::Result<PathBuf> {
        let (src, item, editor) = picture;
        let stored = self
            .stored_file(src)
            .ok_or_else(|| std::io::Error::other("the picture's file is not in the project"))?;
        let again = item.and_then(|item| {
            self.texts
                .borrow()
                .iter()
                .find(|(_, t)| t.item == Some(item) && t.versions.last().is_some_and(|v| v == src))
                .map(|(uid, _)| *uid)
        });
        let uid = again.unwrap_or_else(uuid::Uuid::new_v4);
        let name = copy_name(original_name(app_ctx, src).as_deref(), src);
        // Hashed rather than read off the name: a build that handed the file over in
        // place may have left other bytes under it.
        let (_, held) = opened_files::hash_file(&stored)?;
        let copy = match opened_files::write_open_copy(&stored, data_dir, key, uid, &name)? {
            OpenCopy::Fresh(copy) => {
                opened.remember(uid, &copy, OpenedWhere::Copy, &held);
                copy
            }
            OpenCopy::Pending(copy) => {
                opened.remember_unsettled(uid, &copy, OpenedWhere::Copy, &held);
                copy
            }
        };
        self.texts.borrow_mut().insert(
            uid,
            PictureText {
                versions: vec![src.to_string()],
                item,
                editor: editor.map(EditorHandle::downgrade),
            },
        );
        Ok(copy)
    }

    /// Take in the copy at `copy`, changed, as the new version of `text`'s picture (see
    /// the module docs). The hash of the bytes read, for the caller to settle the copy
    /// on, and whether the text changed.
    pub(super) fn take(
        &self,
        app_ctx: &AppContext,
        ids: &AppIds,
        uid: uuid::Uuid,
        text: &PictureText,
        copy: &Path,
    ) -> Result<(String, bool), String> {
        let image = images::examine(copy).map_err(|e| e.to_string())?;
        let new = image.relative_path();
        let docs = self.docs().ok_or("no project is open")?;
        let target = Target::find(&docs, text, ids.stack_id.get())?;
        let shown: Vec<&String> = text
            .versions
            .iter()
            .filter(|v| **v != new && target.holds(v))
            .collect();
        if shown.is_empty() {
            return if target.holds(&new) {
                // Back to the bytes the text shows: nothing to rewrite.
                Ok((image.content_hash, false))
            } else {
                Err("the text no longer holds the picture".into())
            };
        }
        images::store(&image, &docs.media_dir()).map_err(|e| e.to_string())?;
        images::record(app_ctx, ids, &image).map_err(|e| e.to_string())?;
        let rewritten: usize = shown.iter().map(|old| target.rewrite(old, &image)).sum();
        if rewritten == 0 {
            return Err("the text no longer holds the picture".into());
        }
        if let Some(t) = self.texts.borrow_mut().get_mut(&uid) {
            t.versions.retain(|v| *v != new);
            t.versions.push(new);
        }
        Ok((image.content_hash, true))
    }
}

/// Where a picture's text is, found before anything is stored.
enum Target {
    /// The item's open documents; `borrowed` when opened for this rewrite only.
    Item {
        docs: OpenDocsStore,
        doc: Rc<OpenDoc>,
        borrowed: bool,
        stack: Option<u64>,
    },
    Editor(EditorHandle),
}

impl Target {
    fn find(docs: &OpenDocsStore, text: &PictureText, stack: Option<u64>) -> Result<Self, String> {
        if let Some(item) = text.item {
            let (doc, borrowed) = match docs.peek(item) {
                Some(doc) => (doc, false),
                None => (docs.open(item).ok_or("the text is gone")?, true),
            };
            let trashed = doc.trashed.get();
            // Built before the refusal, so a text opened here is released either way.
            let target = Self::Item {
                docs: docs.clone(),
                doc,
                borrowed,
                stack,
            };
            return if trashed {
                Err("the text is in the Trash".into())
            } else {
                Ok(target)
            };
        }
        let handle = text
            .editor
            .as_ref()
            .and_then(WeakEditorHandle::upgrade)
            .ok_or("the text it was opened from is closed")?;
        if !crate::shared::editor_writes::accepts_writes(&handle) {
            return Err("the text takes no writes".into());
        }
        Ok(Self::Editor(handle))
    }

    /// Whether the text shows the picture `name` anywhere.
    fn holds(&self, name: &str) -> bool {
        match self {
            Self::Item { doc, .. } => texts_of(doc).any(|d| !pictures_named(d, name).is_empty()),
            Self::Editor(handle) => images::parse_images(&handle.to_djot())
                .iter()
                .any(|r| r.src == name),
        }
    }

    /// Point every reference to `old` at `image`. How many it rewrote.
    fn rewrite(&self, old: &str, image: &PendingImage) -> usize {
        match self {
            Self::Item { doc, .. } => {
                let n: usize = texts_of(doc).map(|d| rewrite_document(d, old, image)).sum();
                if n > 0 {
                    // What an edit in its editor does: unsaved, and autosaved.
                    (doc.mark_dirty_fn())();
                }
                n
            }
            Self::Editor(handle) => rewrite_editor(handle, old, image),
        }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // A text opened for the rewrite is released, which writes it back.
        if let Self::Item {
            docs,
            doc,
            borrowed: true,
            stack,
        } = self
        {
            docs.release(doc.item_id, *stack);
        }
    }
}

/// The texts of `doc` a picture opened from an item can be in: its main text, synopsis
/// and epigraph. Never the scratchpad, whose editor names no item.
fn texts_of(doc: &OpenDoc) -> impl Iterator<Item = &TextDocument> {
    [&doc.main, &doc.synopsis, &doc.epigraph]
        .into_iter()
        .flatten()
        .map(|field| &field.doc)
}

/// The pictures of `doc` named `name`: where each is, its description and its shown size.
fn pictures_named(doc: &TextDocument, name: &str) -> Vec<(usize, String, (u32, u32))> {
    let mut out = Vec::new();
    for block in doc.blocks() {
        let start = block.position();
        for fragment in block.fragments() {
            if let FragmentContent::Image {
                name: n,
                alt,
                width,
                height,
                offset,
                ..
            } = fragment
                && n == name
            {
                out.push((start + offset, alt, (width, height)));
            }
        }
    }
    out
}

/// Point every picture of `doc` named `old` at `image`, registered on it first.
fn rewrite_document(doc: &TextDocument, old: &str, image: &PendingImage) -> usize {
    let places = pictures_named(doc, old);
    if places.is_empty() {
        return 0;
    }
    let previous = doc
        .resource(old)
        .ok()
        .flatten()
        .and_then(|bytes| document_ingest::pictures::displayable_size(&bytes).ok());
    let name = image.relative_path();
    if doc
        .add_resource(ResourceType::Image, &name, &image.mime_type, &image.bytes)
        .is_err()
    {
        return 0;
    }
    let mut done = 0;
    // One character for one: the places after each stay where they were.
    for (at, alt, shown) in places {
        let (width, height) = rescaled(shown, previous, (image.width, image.height));
        let cursor = doc.cursor_at(at);
        cursor.set_position(at + 1, MoveMode::KeepAnchor);
        if cursor.insert_image(&name, &alt, width, height).is_ok() {
            done += 1;
        }
    }
    done
}

/// [`rewrite_document`], through an editor: what a text with no item known is reached
/// by. Its pictures are found as the image commands find the one clicked, by counting
/// `U+FFFC` in the addressable text, and the writer's selection is put back after.
fn rewrite_editor(handle: &EditorHandle, old: &str, image: &PendingImage) -> usize {
    let anchors = handle
        .to_plain_text()
        .chars()
        .enumerate()
        .filter(|(_, c)| *c == '\u{FFFC}')
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let places: Vec<_> = anchors
        .into_iter()
        .zip(images::parse_images(&handle.to_djot()))
        .filter(|(_, r)| r.src == old)
        .collect();
    if places.is_empty() {
        return 0;
    }
    let previous = handle.image_resource_size(old);
    let name = image.relative_path();
    if !handle.add_image_resource(&name, &image.mime_type, &image.bytes) {
        return 0;
    }
    let (anchor, position) = handle.selection();
    for (at, r) in &places {
        let size = r
            .size
            .map(|shown| rescaled(shown, previous, (image.width, image.height)));
        let mut djot = format!(
            "![{}]({name})",
            skrib_format::media::escape_djot_alt(&r.alt)
        );
        if let Some((w, h)) = size {
            djot.push_str(&format!("{{width={w} height={h}}}"));
        }
        handle.select_range(*at, at + 1);
        handle.insert_djot(&djot);
    }
    handle.select_range(anchor, position);
    places.len()
}

/// The size a picture shown at `shown` is shown at once its file, `previous` pixels,
/// became `new` pixels: at the same scale, so a crop shows what is left as it was and a
/// picture enlarged shows larger. Without the previous size, the same width at the new
/// proportions. A picture with no size of its own (`0 × 0`) keeps none.
fn rescaled(shown: (u32, u32), previous: Option<(u32, u32)>, new: (u32, u32)) -> (u32, u32) {
    let (sw, sh) = shown;
    let (nw, nh) = new;
    if sw == 0 || sh == 0 || nw == 0 || nh == 0 {
        return shown;
    }
    let scale = |value: u32, num: u32, den: u32| -> u32 {
        let den = u64::from(den.max(1));
        let v = (u64::from(value) * u64::from(num) + den / 2) / den;
        u32::try_from(v.max(1)).unwrap_or(u32::MAX)
    };
    match previous {
        Some((pw, ph)) if pw > 0 && ph > 0 => (scale(sw, nw, pw), scale(sh, nh, ph)),
        _ => (sw, scale(sw, nh, nw)),
    }
}

/// The name the picture `src` came into the project with, read from its `Asset` row.
fn original_name(app_ctx: &AppContext, src: &str) -> Option<String> {
    let hash = crate::shared::picture_cache::asset_hash(src)?;
    frontend::commands::asset_commands::get_all_asset(app_ctx)
        .ok()?
        .into_iter()
        .find(|a| a.content_hash == hash)
        .map(|a| a.file_name)
        .filter(|n| !n.trim().is_empty())
}

/// The name the copy of the picture `src` is handed over under: the name it came in
/// with, else its stored name, always with the extension of what it is now (a picture
/// shrunk at insertion is a PNG whatever it was called).
fn copy_name(original: Option<&str>, src: &str) -> String {
    let stored = Path::new(src);
    let ext = stored.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let stem_of = |path: &Path| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
    };
    let stem = original
        .and_then(|n| stem_of(Path::new(n)))
        .or_else(|| stem_of(stored))
        .unwrap_or_else(|| "picture".to_owned());
    format!("{stem}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with one scene, its session, the scene's id, the project's media folder
    /// and the app's data folder.
    #[cfg(not(feature = "mocks"))]
    struct Fixture {
        project: crate::test_support::RealProject,
        session: crate::sessions::WorkSession,
        scene: u64,
        media: PathBuf,
        data: PathBuf,
        _dirs: (tempfile::TempDir, tempfile::TempDir),
    }

    #[cfg(not(feature = "mocks"))]
    fn fixture() -> Fixture {
        let project = crate::test_support::RealProject::empty_novel();
        let session = project.session();
        let (media, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let dir = media.path().to_path_buf();
        session
            .open_docs
            .set_media_dir_resolver(move || dir.clone());
        Fixture {
            scene: project.scenes()[0].0,
            media: media.path().to_path_buf(),
            data: data.path().to_path_buf(),
            project,
            session,
            _dirs: (media, data),
        }
    }

    /// A PNG of `w` by `h` pixels of one colour.
    #[cfg(not(feature = "mocks"))]
    fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer
                .write_image_data(&[shade, 20, 30, 255].repeat((w * h) as usize))
                .unwrap();
        }
        out
    }

    /// Store `bytes` as a picture of the project, named `file_name`, the way an insertion
    /// does.
    #[cfg(not(feature = "mocks"))]
    fn insert_picture(fx: &Fixture, bytes: Vec<u8>, file_name: &str) -> PendingImage {
        let image = images::examine_bytes(bytes, file_name.into()).expect("a picture");
        images::store(&image, &fx.media).expect("stored");
        images::record(&fx.project.app_ctx, &fx.project.ids, &image).expect("recorded");
        image
    }

    #[cfg(not(feature = "mocks"))]
    fn main_text(doc: &OpenDoc) -> &TextDocument {
        &doc.main.as_ref().expect("a scene has prose").doc
    }

    /// Replace the copy's bytes, as the other application's save does, a little later
    /// than the copy was made so the test does not lean on the clock's resolution.
    #[cfg(not(feature = "mocks"))]
    fn save_in_other_app(copy: &Path, bytes: &[u8]) {
        std::fs::write(copy, bytes).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(copy)
            .and_then(|f| f.set_modified(later))
            .unwrap();
    }

    /// The whole round: the other application gets a copy and never the project's file;
    /// what it saves becomes a new picture the text points at, at the same scale; the
    /// previous picture is still there for Undo; and a second save is taken in from the
    /// version the text now shows.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_picture_edited_in_another_application_comes_back_into_its_text() {
        let fx = fixture();
        let first = insert_picture(&fx, png(8, 6, 10), "Map of the bay.png");
        let doc = fx
            .session
            .open_docs
            .open(fx.scene)
            .expect("the scene opens");
        let text = main_text(&doc);
        text.add_resource(
            ResourceType::Image,
            &first.relative_path(),
            "image/png",
            &first.bytes,
        )
        .unwrap();
        text.cursor_at(0)
            .insert_djot(&first.djot("The bay", 4, 3))
            .unwrap();
        doc.dirty.set(false);
        let resources = &fx.session.resources;

        let copy = resources
            .open_picture_copy(&first.relative_path(), Some(fx.scene), None, &fx.data)
            .expect("a copy");
        assert!(copy.starts_with(fx.data.join("open")), "{}", copy.display());
        assert_eq!(copy.file_name().unwrap(), "Map of the bay.png");
        assert!(!resources.pickup_changes(), "nothing saved yet");

        // Twice as wide: a crop the other way round, shown at the same half scale.
        let second = png(16, 6, 200);
        save_in_other_app(&copy, &second);
        assert!(resources.pickup_changes(), "the edit is taken in");

        let second_src = images::examine_bytes(second.clone(), String::new())
            .unwrap()
            .relative_path();
        let djot = text.to_djot().unwrap();
        assert!(
            djot.contains(&format!("![The bay]({second_src}){{width=8 height=3}}")),
            "{djot}"
        );
        assert!(!djot.contains(&first.relative_path()), "{djot}");
        assert!(doc.dirty.get(), "the text is unsaved");
        assert!(
            text.resource(&second_src).unwrap().is_some(),
            "painted at once"
        );
        assert_eq!(
            std::fs::read(fx.media.join(Path::new(&second_src).file_name().unwrap())).unwrap(),
            second,
            "stored under its own hash"
        );
        assert_eq!(
            std::fs::read(
                fx.media
                    .join(Path::new(&first.relative_path()).file_name().unwrap())
            )
            .unwrap(),
            first.bytes,
            "the previous picture's file is never written"
        );
        assert_eq!(
            original_name(&fx.project.app_ctx, &second_src).as_deref(),
            Some("Map of the bay.png"),
            "recorded, under the name the copy had"
        );
        assert!(!resources.pickup_changes(), "taken in once");

        // A second save in the other application starts from what the text shows now.
        let third = png(16, 12, 90);
        save_in_other_app(&copy, &third);
        assert!(resources.pickup_changes());
        let third_src = images::examine_bytes(third, String::new())
            .unwrap()
            .relative_path();
        let djot = text.to_djot().unwrap();
        assert!(
            djot.contains(&format!("({third_src}){{width=8 height=6}}")),
            "{djot}"
        );

        // Undo in the text walks back through the versions.
        text.undo().unwrap();
        assert!(text.to_djot().unwrap().contains(&second_src));
        while text.to_djot().unwrap().contains(&second_src) {
            text.undo().unwrap();
        }
        assert!(
            text.to_djot().unwrap().contains(&first.relative_path()),
            "{}",
            text.to_djot().unwrap()
        );
    }

    /// A text whose tab was closed before the writer came back is opened for the rewrite
    /// and written back to its row when let go.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_text_closed_meanwhile_still_gets_the_edit() {
        use frontend::common::direct_access::binder_item::BinderItemRelationshipField;

        let fx = fixture();
        let first = insert_picture(&fx, png(4, 4, 10), "Portrait.png");
        let docs = &fx.session.open_docs;
        let doc = docs.open(fx.scene).expect("the scene opens");
        main_text(&doc)
            .cursor_at(0)
            .insert_djot(&first.djot("", 4, 4))
            .unwrap();
        let copy = fx
            .session
            .resources
            .open_picture_copy(&first.relative_path(), Some(fx.scene), None, &fx.data)
            .expect("a copy");
        drop(doc);
        docs.release(fx.scene, None);
        assert!(docs.peek(fx.scene).is_none(), "closed");

        let second = png(4, 4, 250);
        save_in_other_app(&copy, &second);
        assert!(fx.session.resources.pickup_changes());
        assert!(docs.peek(fx.scene).is_none(), "let go again");

        let second_src = images::examine_bytes(second, String::new())
            .unwrap()
            .relative_path();
        let contents = frontend::commands::binder_item_commands::get_binder_item_relationship(
            &fx.project.app_ctx,
            &fx.scene,
            &BinderItemRelationshipField::Contents,
        )
        .unwrap();
        let stored: String =
            frontend::commands::content_commands::get_content_multi(&fx.project.app_ctx, &contents)
                .unwrap()
                .into_iter()
                .flatten()
                .map(|c| c.data)
                .collect();
        assert!(stored.contains(&second_src), "{stored}");
    }

    /// The writer takes an edit back with Undo, then saves again in the other application:
    /// that save replaces the picture the text shows again, the one it was opened as.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn a_save_after_undo_replaces_the_picture_undo_brought_back() {
        let fx = fixture();
        let first = insert_picture(&fx, png(4, 4, 10), "Portrait.png");
        let doc = fx
            .session
            .open_docs
            .open(fx.scene)
            .expect("the scene opens");
        let text = main_text(&doc);
        text.cursor_at(0)
            .insert_djot(&first.djot("", 4, 4))
            .unwrap();
        let resources = &fx.session.resources;
        let copy = resources
            .open_picture_copy(&first.relative_path(), Some(fx.scene), None, &fx.data)
            .expect("a copy");

        save_in_other_app(&copy, &png(4, 4, 100));
        assert!(resources.pickup_changes());
        while !text.to_djot().unwrap().contains(&first.relative_path()) {
            text.undo().unwrap();
        }

        let third = png(4, 4, 200);
        save_in_other_app(&copy, &third);
        assert!(
            resources.pickup_changes(),
            "taken in over the undone version"
        );
        let third_src = images::examine_bytes(third, String::new())
            .unwrap()
            .relative_path();
        let djot = text.to_djot().unwrap();
        assert!(djot.contains(&third_src), "{djot}");
        assert!(!djot.contains(&first.relative_path()), "{djot}");
    }

    /// What the other application saved is not a picture the editor paints: the text is
    /// left as it is, and the change stays reported, so the copy is kept by the close and
    /// a later save that is a picture is still taken in.
    #[cfg(not(feature = "mocks"))]
    #[test]
    fn bytes_that_are_not_a_picture_are_not_taken_in() {
        let fx = fixture();
        let first = insert_picture(&fx, png(4, 4, 10), "Portrait.png");
        let doc = fx
            .session
            .open_docs
            .open(fx.scene)
            .expect("the scene opens");
        let text = main_text(&doc);
        text.cursor_at(0)
            .insert_djot(&first.djot("", 4, 4))
            .unwrap();
        let before = text.to_djot().unwrap();
        let resources = &fx.session.resources;
        let copy = resources
            .open_picture_copy(&first.relative_path(), Some(fx.scene), None, &fx.data)
            .expect("a copy");

        save_in_other_app(&copy, b"GIMP XCF v011 not a png");
        assert!(!resources.pickup_changes());
        assert_eq!(text.to_djot().unwrap(), before);
        assert_eq!(resources.opened().changed().len(), 1, "still reported");

        save_in_other_app(&copy, &png(4, 4, 99));
        assert!(resources.pickup_changes(), "a picture at last");
        assert_ne!(text.to_djot().unwrap(), before);
    }

    #[test]
    fn a_picture_keeps_its_scale_when_its_file_changes() {
        // Shown at half size; cropped to half its width: still half size.
        assert_eq!(
            rescaled((400, 300), Some((800, 600)), (400, 600)),
            (200, 300)
        );
        // Shown at its own size: the new picture's own size.
        assert_eq!(
            rescaled((800, 600), Some((800, 600)), (1000, 500)),
            (1000, 500)
        );
        // Without the previous size: the same width, the new proportions.
        assert_eq!(rescaled((400, 300), None, (1000, 500)), (400, 200));
        // No size of its own: none given.
        assert_eq!(rescaled((0, 0), Some((800, 600)), (10, 10)), (0, 0));
        // Never below a pixel.
        assert_eq!(rescaled((1, 1), Some((1000, 1000)), (1, 1)), (1, 1));
    }

    #[test]
    fn the_copy_is_named_after_the_picture_with_its_real_extension() {
        let src = format!("assets/{}.png", "a".repeat(64));
        assert_eq!(
            copy_name(Some("Map of Paris.jpg"), &src),
            "Map of Paris.png"
        );
        assert_eq!(copy_name(None, &src), format!("{}.png", "a".repeat(64)));
        assert_eq!(
            copy_name(Some("  "), &src),
            format!("{}.png", "a".repeat(64))
        );
    }
}
