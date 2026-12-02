// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The Gallery against a real, in-memory project: which notes it finds, with which
//! pictures, in which order, under the Overview's own filters.
//!
//! Real backend only: under `mocks` the Overview's rows are fabricated for a Book and name
//! no store row, so there would be nothing for the Gallery to read.

use std::rc::Rc;

use frontend::AppContext;
use frontend::commands::{binder_commands, binder_item_commands, content_commands, work_commands};
use frontend::common::entities::{BinderItemRole, BinderItemSubRole, ContentRole, GoalUnit};
use frontend::direct_access::{
    CreateBinderDto, CreateBinderItemDto, CreateContentDto, CreateWorkDto,
};
use skribisto_model::counting::CountingMethodSetting;
use teksilo::prelude::Signal;

use super::tiles::{GalleryOptions, GalleryTile, build_tiles};
use super::*;
use crate::app_ids::AppIds;

const A: &str = "assets/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.png";
const B: &str = "assets/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.png";
const C: &str = "assets/cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc.jpg";

struct Fixture {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    binder: u64,
    folder: u64,
    next: std::cell::Cell<i32>,
}

impl Fixture {
    fn new() -> Self {
        let app_ctx = Rc::new(AppContext::new());
        let work = work_commands::create_orphan_work(&app_ctx, None, &CreateWorkDto::default())
            .unwrap_or_else(|e| panic!("work: {e}"));
        let binder = binder_commands::create_binder(
            &app_ctx,
            None,
            &CreateBinderDto {
                name: "Notes".into(),
                activated: true,
                ..Default::default()
            },
            work.id,
            0,
        )
        .unwrap_or_else(|e| panic!("binder: {e}"))
        .id;
        let ids = AppIds::new();
        ids.work_id.set(Some(work.id));
        let me = Self {
            app_ctx,
            ids,
            binder,
            folder: 0,
            next: std::cell::Cell::new(0),
        };
        let folder = me.item("Research", BinderItemRole::Folder, 0, true);
        Self { folder, ..me }
    }

    fn item(&self, title: &str, role: BinderItemRole, indent: i64, activated: bool) -> u64 {
        let index = self.next.get();
        self.next.set(index + 1);
        binder_item_commands::create_binder_item(
            &self.app_ctx,
            None,
            &CreateBinderItemDto {
                title: title.into(),
                role,
                sub_role: BinderItemSubRole::Note,
                activated,
                is_exportable: true,
                indent,
                ..Default::default()
            },
            self.binder,
            index,
        )
        .unwrap_or_else(|e| panic!("item: {e}"))
        .id
    }

    /// A note at `indent` whose own text is `djot`.
    fn note(&self, title: &str, indent: i64, djot: &str) -> u64 {
        let id = self.item(title, BinderItemRole::Item, indent, true);
        self.text(id, djot);
        id
    }

    fn text(&self, id: u64, djot: &str) {
        content_commands::create_content(
            &self.app_ctx,
            None,
            &CreateContentDto {
                role: ContentRole::NoteText,
                activated: true,
                data: djot.to_string(),
                ..Default::default()
            },
            id,
            -1,
        )
        .unwrap_or_else(|e| panic!("content: {e}"));
    }

    fn gallery(&self) -> GalleryViewModel {
        let overview = OverviewViewModel::new(
            self.app_ctx.clone(),
            self.ids.clone(),
            self.folder,
            &BinderItemRole::Folder,
            &BinderItemSubRole::Note,
            Signal::new(CountingMethodSetting::default()),
            crate::settings::TreeExpansionViewModel::new(
                self.app_ctx.clone(),
                self.ids.clone(),
                crate::models::TreeExpansionService::in_memory_default(),
            ),
            Signal::new(GoalUnit::default()),
        )
        .unwrap_or_else(|| panic!("a notes folder has an Overview"));
        GalleryViewModel::new(
            self.app_ctx.clone(),
            self.ids.work_id.clone(),
            overview,
            OpenDocsStore::new(self.app_ctx.clone()),
        )
    }
}

fn picture(src: &str) -> String {
    format!("![]({src}){{width=1600 height=900}}")
}

#[test]
fn the_gallery_reads_each_notes_own_pictures_in_binder_order() {
    let f = Fixture::new();
    f.note("Two shots", 1, &format!("{}\n\n{}", picture(A), picture(B)));
    f.note("Typed quote", 1, "Only words here.");
    f.item("Threads", BinderItemRole::Folder, 1, true);
    f.note("Deep shot", 2, &picture(C));
    let notes = f.gallery().notes();
    let shape: Vec<(String, usize, usize, bool)> = notes
        .iter()
        .map(|n| (n.title.clone(), n.depth, n.pictures.len(), n.is_folder))
        .collect();
    assert_eq!(
        shape,
        [
            ("Two shots".to_string(), 0, 2, false),
            ("Typed quote".to_string(), 0, 0, false),
            ("Threads".to_string(), 0, 0, true),
            ("Deep shot".to_string(), 1, 1, false),
        ]
    );
    assert_eq!(notes[0].pictures[1].image.src, B);
    assert_eq!(notes[1].excerpt, "Only words here.");

    let tiles = build_tiles(&notes, GalleryOptions::default());
    assert_eq!(
        tiles.len(),
        2,
        "one note tile and one folder tile: {tiles:?}"
    );
    match &tiles[1] {
        GalleryTile::Folder {
            previews, pictures, ..
        } => {
            assert_eq!(*pictures, 1);
            assert_eq!(previews[0].image.src, C);
        }
        other => panic!("a folder tile, got {other:?}"),
    }
}

#[test]
fn a_search_in_the_overview_narrows_the_gallery() {
    let f = Fixture::new();
    f.note("Gull on a post", 1, &picture(A));
    f.note("Lighthouse", 1, &picture(B));
    let gallery = f.gallery();
    gallery.overview().search_query_signal().set("gull".into());
    let titles: Vec<String> = gallery.notes().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Gull on a post"]);
}

#[test]
fn the_overviews_title_sort_orders_the_gallery() {
    let f = Fixture::new();
    f.note("Zebra", 1, &picture(A));
    f.note("Albatross", 1, &picture(B));
    let gallery = f.gallery();
    gallery.overview().sort_signal().set(Some((
        crate::models::COL_TITLE.to_string(),
        teksilo::data::SortDirection::Ascending,
    )));
    let titles: Vec<String> = gallery.notes().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Albatross", "Zebra"]);
}

#[test]
fn a_trashed_note_is_not_in_the_gallery() {
    let f = Fixture::new();
    f.note("Kept", 1, &picture(A));
    let gone = f.item("Thrown away", BinderItemRole::Item, 1, false);
    f.text(gone, &picture(B));
    let titles: Vec<String> = f.gallery().notes().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Kept"]);
}

#[test]
fn entering_a_subfolder_shows_what_is_inside_it() {
    let f = Fixture::new();
    f.note("Outside", 1, &picture(A));
    let threads = f.item("Threads", BinderItemRole::Folder, 1, true);
    f.note("Inside", 2, &picture(C));
    let gallery = f.gallery();
    gallery.enter(threads, "Threads".into());
    assert_eq!(gallery.current_folder(), threads);
    let notes = gallery.notes();
    assert_eq!(notes.len(), 1);
    assert_eq!((notes[0].title.as_str(), notes[0].depth), ("Inside", 0));
    gallery.leave_to(0);
    assert_eq!(gallery.current_folder(), f.folder);
}

#[test]
fn the_viewer_walks_the_picture_tiles_in_their_order() {
    let f = Fixture::new();
    f.note("Two shots", 1, &format!("{}\n\n{}", picture(A), picture(B)));
    f.note("Words", 1, "No picture.");
    f.note("One shot", 1, &picture(C));
    let gallery = f.gallery();
    let options = GalleryOptions {
        all_images: true,
        nested: true,
        text_notes: true,
        date_order: None,
    };
    let tiles = build_tiles(&gallery.notes(), options);
    let (entries, at) = gallery.viewer_entries(&tiles);
    let srcs: Vec<&str> = entries.iter().map(|e| e.src.as_str()).collect();
    assert_eq!(srcs, [A, B, C]);
    // The text tile opens no picture; the tiles after it still point at theirs.
    assert_eq!(at, [Some(0), Some(1), None, Some(2)]);
    assert_eq!(
        entries[2].item.as_ref().map(|i| i.title.as_str()),
        Some("One shot")
    );
}

// ── Picture resources ────────────────────────────────────────────────────────

/// The project's resources, with stored pictures (and one PDF) attached where asked.
struct Research {
    model: crate::models::ResourcesListModel,
    dir: tempfile::TempDir,
}

impl Research {
    fn new(f: &Fixture) -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tmp: {e}"));
        let model = crate::models::ResourcesListModel::new(f.app_ctx.clone(), f.ids.clone());
        model.set_media_root(dir.path().join("media"));
        Self { model, dir }
    }

    /// Link a real PNG called `name`, written beside the project, to `items`. Returns its
    /// path and the resource's id.
    fn link_picture(&self, items: &[u64], name: &str) -> (std::path::PathBuf, u64) {
        let path = self.dir.path().join(name);
        let icon = teksilo::canvas::RasterIcon::from_raw(vec![120; 8 * 6 * 4], 8, 6);
        let png = crate::shared::images::encode_png(&icon).unwrap_or_default();
        std::fs::write(&path, png).unwrap_or_else(|e| panic!("write: {e}"));
        let id = self
            .model
            .add(items, &Default::default(), std::slice::from_ref(&path), &[])
            .unwrap_or_else(|e| panic!("add: {e}"))[0];
        (path, id)
    }

    /// Attach a stored file called `name` to `items`.
    fn attach(&self, items: &[u64], name: &str) -> u64 {
        let picture = crate::resources::file_kind::is_viewable_picture(name);
        let stored = frontend::resource_management::StoredResourceFilesDto {
            uids: vec![uuid::Uuid::new_v4().hyphenated().to_string()],
            file_names: vec![name.to_string()],
            mime_types: vec![String::new()],
            byte_sizes: vec![1024],
            content_hashes: vec!["d".repeat(64)],
            widths: vec![if picture { 1600 } else { 0 }],
            heights: vec![if picture { 900 } else { 0 }],
            ..Default::default()
        };
        self.model
            .add(items, &stored, &[], &[])
            .unwrap_or_else(|e| panic!("add: {e}"))[0]
    }
}

impl Fixture {
    fn gallery_with(&self, research: &Research) -> GalleryViewModel {
        self.gallery()
            .with_resources(research.model.clone(), Signal::new("Research".into()))
    }
}

/// What each note holds, as `title: picture names`, a resource by its file name.
fn holdings(notes: &[GalleryNote]) -> Vec<String> {
    notes
        .iter()
        .map(|n| {
            let pictures: Vec<String> = n
                .pictures
                .iter()
                .map(|p| match &p.resource {
                    Some(r) => r.file_name.clone(),
                    None => p.image.src[7..9].to_string(),
                })
                .collect();
            format!("{}: {}", n.title, pictures.join(" "))
        })
        .collect()
}

#[test]
fn a_picture_resource_is_a_picture_of_its_note_after_those_of_its_text() {
    let f = Fixture::new();
    let shots = f.note("Two shots", 1, &format!("{}\n\n{}", picture(A), picture(B)));
    let quote = f.note("Typed quote", 1, "Only words here.");
    let threads = f.item("Threads", BinderItemRole::Folder, 1, true);
    f.note("Deep shot", 2, &picture(C));
    let research = Research::new(&f);
    research.attach(&[shots], "Quay.jpg");
    research.attach(&[quote], "Gull.png");
    research.attach(&[quote], "Notes.pdf");
    research.attach(&[threads], "Lamp.jpg");
    research.attach(&[f.folder], "Coast.jpg");
    let notes = f.gallery_with(&research).notes();
    assert_eq!(
        holdings(&notes),
        [
            // The folder's own, first: the folder itself, not a subfolder tile.
            "Research: Coast.jpg",
            "Two shots: aa bb Quay.jpg",
            // A PDF is a resource but not a picture.
            "Typed quote: Gull.png",
            "Threads: Lamp.jpg",
            "Deep shot: cc",
        ]
    );
    assert!(!notes[0].is_folder && notes[3].is_folder);

    // Every mode stays coherent: First image counts the resource; All images shows it.
    let first = build_tiles(&notes, GalleryOptions::default());
    let more: Vec<(u64, usize)> = first
        .iter()
        .filter_map(|t| match t {
            GalleryTile::Picture { item_id, more, .. } => Some((*item_id, *more)),
            _ => None,
        })
        .collect();
    assert_eq!(more, [(f.folder, 0), (shots, 2), (quote, 0)]);
    match &first[3] {
        GalleryTile::Folder {
            pictures, previews, ..
        } => {
            assert_eq!(
                *pictures, 2,
                "the subfolder's own resource and its note's picture"
            );
            assert!(previews[0].is_resource());
        }
        other => panic!("the subfolder's tile, got {other:?}"),
    }
    let all = build_tiles(
        &notes,
        GalleryOptions {
            all_images: true,
            nested: false,
            text_notes: false,
            date_order: None,
        },
    );
    assert_eq!(all.len(), 7, "coast, a, b, quay, gull, lamp, c: {all:?}");
    assert!(
        !tiles::has_text_only_notes(&notes),
        "a note whose picture is a resource is not a text note"
    );
}

#[test]
fn the_viewer_opens_a_resource_from_its_file_in_the_gallerys_order() {
    let f = Fixture::new();
    let shots = f.note("Two shots", 1, &picture(A));
    let research = Research::new(&f);
    let quay = research.attach(&[shots], "Quay.jpg");
    let gallery = f.gallery_with(&research);
    let options = GalleryOptions {
        all_images: true,
        ..GalleryOptions::default()
    };
    let tiles = build_tiles(&gallery.notes(), options);
    let (entries, at) = gallery.viewer_entries(&tiles);
    assert_eq!(at, [Some(0), Some(1)]);
    assert_eq!(entries[0].src, A);
    let row = research
        .model
        .by_id(quay)
        .unwrap_or_else(|| panic!("the resource"));
    assert_eq!(
        entries[1].src,
        crate::resources::links::resource_href(row.uid)
    );
    assert_eq!(entries[1].file_name.as_deref(), Some("Quay.jpg"));
    assert_eq!(
        entries[1].file.as_ref().map(|file| file.path.clone()),
        row.path,
        "the viewer reads the resource's own file"
    );
}

#[test]
fn a_search_leaves_out_the_pictures_it_does_not_name() {
    let f = Fixture::new();
    let gull = f.note("Gull on a post", 1, &picture(A));
    let lamp = f.note("Lighthouse", 1, &picture(B));
    let research = Research::new(&f);
    research.attach(&[f.folder], "Coast.jpg");
    research.attach(&[gull], "Gull.png");
    research.attach(&[lamp], "Lamp.jpg");
    let gallery = f.gallery_with(&research);
    gallery.overview().search_query_signal().set("gull".into());
    assert_eq!(holdings(&gallery.notes()), ["Gull on a post: aa Gull.png"]);
}

/// The Gallery names each picture resource on its tile, so a search finds one by its
/// name: the note carrying it is shown holding that picture alone.
#[test]
fn a_search_finds_a_picture_resource_by_its_name() {
    let f = Fixture::new();
    let lamp = f.note("Lighthouse", 1, &picture(B));
    f.note("Gull on a post", 1, &picture(A));
    let research = Research::new(&f);
    research.attach(&[lamp], "Lamp.jpg");
    research.attach(&[lamp], "Keeper.jpg");
    let gallery = f.gallery_with(&research);
    gallery.overview().search_query_signal().set("LAMP".into());
    assert_eq!(holdings(&gallery.notes()), ["Lighthouse: Lamp.jpg"]);

    // Its description counts too: it is the name a screen reader reads on the tile.
    let row = research
        .model
        .rows_for(lamp)
        .into_iter()
        .find(|r| r.file_name == "Keeper.jpg")
        .unwrap_or_else(|| panic!("the keeper"));
    research
        .model
        .edit_text(row.id, "Keeper", "The old keeper at the lamp room door")
        .unwrap_or_else(|e| panic!("edit: {e}"));
    assert_eq!(
        holdings(&gallery.notes()),
        ["Lighthouse: Keeper.jpg Lamp.jpg"]
    );
}

#[test]
fn a_note_found_by_its_picture_keeps_the_folders_around_it() {
    let f = Fixture::new();
    let threads = f.item("Threads", BinderItemRole::Folder, 1, true);
    let tower = f.note("Tower", 2, &picture(A));
    f.note("Gull on a post", 1, &picture(B));
    let research = Research::new(&f);
    research.attach(&[tower], "Lantern.jpg");
    let gallery = f.gallery_with(&research);
    gallery
        .overview()
        .search_query_signal()
        .set("lantern".into());
    let notes = gallery.notes();
    assert_eq!(holdings(&notes), ["Threads: ", "Tower: Lantern.jpg"]);
    assert_eq!(notes[0].item_id, threads);
    assert!(notes[0].is_folder);
}

#[test]
fn a_tagged_child_does_not_make_its_parents_pictures_match_the_filter() {
    use frontend::common::direct_access::binder_item::BinderItemRelationshipField;
    use frontend::direct_access::BinderItemRelationshipDto;

    let f = Fixture::new();
    let parent = f.item("Ports", BinderItemRole::Folder, 1, true);
    let child = f.note("Tower", 2, "");
    let tag = crate::tags::TagsViewModel::detached(f.app_ctx.clone(), f.ids.clone())
        .create("place", "#123456", "", crate::models::TagFlags::default())
        .unwrap();
    binder_item_commands::set_binder_item_relationship(
        &f.app_ctx,
        None,
        &BinderItemRelationshipDto {
            id: child,
            field: BinderItemRelationshipField::Tags,
            right_ids: vec![tag],
        },
    )
    .unwrap();
    let research = Research::new(&f);
    research.attach(&[parent], "Map.jpg");
    let gallery = f.gallery_with(&research);
    gallery.overview().filters().tag_filter.set(vec![tag]);
    gallery.overview().search_query_signal().set("map".into());
    assert!(gallery.notes().is_empty());

    research.attach(&[child], "Coast map.jpg");
    assert_eq!(
        holdings(&gallery.notes()),
        ["Ports: ", "Tower: Coast map.jpg"]
    );
}

#[test]
fn the_folders_own_pictures_stay_when_a_search_names_them_and_leave_for_a_tag() {
    let f = Fixture::new();
    f.note("Gull on a post", 1, &picture(A));
    let research = Research::new(&f);
    research.attach(&[f.folder], "Coast.jpg");
    research.attach(&[f.folder], "Harbour.jpg");
    let gallery = f.gallery_with(&research);
    gallery.overview().search_query_signal().set("coast".into());
    assert_eq!(holdings(&gallery.notes()), ["Research: Coast.jpg"]);

    // A tag asks about notes; the folder is not one, and a picture has no tags.
    gallery.overview().filters().tag_filter.set(vec![999]);
    assert!(holdings(&gallery.notes()).is_empty());
}

#[test]
fn a_gallery_with_no_resources_model_shows_the_pictures_of_the_text_only() {
    let f = Fixture::new();
    let shots = f.note("Two shots", 1, &picture(A));
    let research = Research::new(&f);
    research.attach(&[shots, f.folder], "Quay.jpg");
    assert_eq!(holdings(&f.gallery().notes()), ["Two shots: aa"]);
}

/// A resource reaches the Gallery, and so the viewer's "Open in another app", by the
/// file it opens: a link named like a picture but pointing at a launcher is not one. An
/// honest one is shown, and its tile has a picture to decode, though a linked file never
/// has a content hash recorded.
#[test]
fn a_link_named_like_a_picture_but_opening_something_else_is_not_shown() {
    use crate::models::{ResourceKind, ResourceRow};
    use crate::shared::picture_cache::{PictureCache, PictureKey, PictureState, file_key_hash};
    let disguised = ResourceRow {
        kind: ResourceKind::LinkedFile,
        file_name: "lighthouse.png".into(),
        path: Some(std::path::PathBuf::from("/home/someone/evil.desktop")),
        ..Default::default()
    };
    assert!(!super::is_picture_resource(&disguised));
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tmp: {e}"));
    let path = dir.path().join("lighthouse.png");
    let icon = teksilo::canvas::RasterIcon::from_raw(vec![120; 4 * 4 * 4], 4, 4);
    std::fs::write(
        &path,
        crate::shared::images::encode_png(&icon).unwrap_or_default(),
    )
    .unwrap_or_else(|e| panic!("write: {e}"));
    let honest = ResourceRow {
        kind: ResourceKind::LinkedFile,
        file_name: "lighthouse.png".into(),
        path: Some(path.clone()),
        ..Default::default()
    };
    assert!(super::is_picture_resource(&honest));
    let hash = file_key_hash(&path, &honest.content_hash)
        .unwrap_or_else(|| panic!("a linked picture has a key"));
    let slot = PictureCache::new(1 << 20, None).request(None, path, PictureKey { hash, edge: 64 });
    assert!(matches!(slot.get(), PictureState::Ready(_)), "it decodes");
}

/// A picture linked rather than stored, as a Scrivener bookmark to a local image is too,
/// has no content hash. The Gallery still decodes its tile, and the viewer opened on it
/// still has a picture to show.
#[test]
fn a_linked_picture_has_a_tile_and_opens_in_the_viewer() {
    use crate::shared::picture_cache::{PictureCache, PictureState};
    let f = Fixture::new();
    let shots = f.note("Harbour", 1, "Words only.");
    let research = Research::new(&f);
    let (path, id) = research.link_picture(&[shots], "Quay.png");
    let row = research
        .model
        .by_id(id)
        .unwrap_or_else(|| panic!("the resource"));
    assert!(row.content_hash.is_empty(), "a linked file is never hashed");
    let gallery = f.gallery_with(&research);
    let tiles = build_tiles(&gallery.notes(), GalleryOptions::default());
    let shown = tiles
        .iter()
        .find_map(GalleryTile::resource)
        .unwrap_or_else(|| panic!("the linked picture has a tile: {tiles:?}"));
    assert_eq!(shown.path.as_deref(), Some(path.as_path()));
    let (entries, at) = gallery.viewer_entries(&tiles);
    let viewer = crate::picture_viewer::PictureViewerViewModel::new(
        entries,
        at.iter().flatten().copied().next().unwrap_or_default(),
        std::path::PathBuf::new(),
    );
    assert_eq!(viewer.current_path(), Some(path.clone()));
    let key = viewer
        .current_key(64)
        .unwrap_or_else(|| panic!("the viewer has a key for it"));
    let slot = PictureCache::new(1 << 20, None).request(None, path, key);
    assert!(
        matches!(slot.get(), PictureState::Ready(_)),
        "and it decodes"
    );
}

/// An item listing one resource twice, apart (`[A, B, A]`), shows it once.
#[test]
fn a_resource_listed_twice_on_an_item_is_one_picture() {
    assert_eq!(super::once_each(&[7, 3, 7, 9, 3]), [7, 3, 9]);
    assert!(super::once_each(&[]).is_empty());
}

// ── The empty Gallery ────────────────────────────────────────────────────────

/// A search that hides every picture must not read as an empty folder: the writer would
/// think their photographs were gone.
#[test]
fn a_search_that_hides_every_picture_says_so_not_that_the_folder_is_empty() {
    let f = Fixture::new();
    f.note("Platform", 1, &picture(A));
    f.note("Ticket hall", 1, &picture(B));
    let gallery = f.gallery();
    assert!(!gallery.is_filtered());
    gallery
        .overview()
        .search_query_signal()
        .set("harbour".into());
    assert!(gallery.is_filtered());
    let notes = gallery.notes();
    assert!(build_tiles(&notes, GalleryOptions::default()).is_empty());
    let reason = gallery.empty_reason(&notes, GalleryOptions::default());
    assert_eq!(reason, GalleryEmpty::NoMatch);
    assert!(!reason.offers_adding(), "the folder may well have pictures");

    gallery.clear_filters();
    assert!(!gallery.is_filtered());
    assert_eq!(gallery.overview().search_query_signal().get(), "");
    let titles: Vec<String> = gallery.notes().into_iter().map(|n| n.title).collect();
    assert_eq!(titles, ["Platform", "Ticket hall"]);
}

/// A tag or a status filter counts as much as the search, and clearing drops them all
/// but leaves the order, which hides nothing.
#[test]
fn clearing_the_filters_drops_the_tags_and_statuses_and_keeps_the_order() {
    let f = Fixture::new();
    f.note("Platform", 1, &picture(A));
    let gallery = f.gallery();
    let filters = gallery.overview().filters();
    let order = Some((
        crate::models::COL_TITLE.to_string(),
        teksilo::data::SortDirection::Descending,
    ));
    filters.sort.set(order.clone());
    assert!(!gallery.is_filtered(), "an order is not a filter");
    // Spaces alone search for nothing, as the Overview reads them.
    filters.query.set("   ".into());
    assert!(!gallery.is_filtered());

    filters.tag_filter.set(vec![999]);
    assert!(gallery.is_filtered());
    assert_eq!(
        gallery.empty_reason(&gallery.notes(), GalleryOptions::default()),
        GalleryEmpty::NoMatch
    );
    filters.tag_filter.set(Vec::new());
    filters.status_filter.set(vec![999]);
    assert!(gallery.is_filtered());

    filters.tag_filter.set(vec![998]);
    gallery.clear_filters();
    assert!(!gallery.is_filtered());
    assert!(filters.tag_filter.get().is_empty());
    assert!(filters.status_filter.get().is_empty());
    assert_eq!(filters.sort.get(), order);
    assert_eq!(gallery.notes().len(), 1);
}

#[test]
fn an_unfiltered_empty_gallery_offers_to_add_pictures() {
    let f = Fixture::new();
    let gallery = f.gallery();
    let reason = gallery.empty_reason(&gallery.notes(), GalleryOptions::default());
    assert_eq!(reason, GalleryEmpty::NoPictures);
    assert!(reason.offers_adding());

    // Only words: the hint about Notes without images comes first, and adding stays.
    f.note("Typed quote", 1, "Only words here.");
    let notes = gallery.notes();
    let reason = gallery.empty_reason(&notes, GalleryOptions::default());
    assert_eq!(reason, GalleryEmpty::TextNotesHidden);
    assert!(reason.offers_adding());
    let with_text = GalleryOptions {
        text_notes: true,
        ..GalleryOptions::default()
    };
    assert!(!build_tiles(&notes, with_text).is_empty());
}

/// What the empty page adds goes on the folder shown, a subfolder once one is entered,
/// and appears there at once: a folder's own pictures are tiles.
#[test]
fn a_picture_added_to_the_folder_shown_appears_in_its_gallery() {
    let f = Fixture::new();
    f.note("Outside", 1, &picture(A));
    let threads = f.item("Threads", BinderItemRole::Folder, 1, true);
    let research = Research::new(&f);
    let gallery = f.gallery_with(&research);
    gallery.enter(threads, "Threads".into());
    let notes = gallery.notes();
    assert_eq!(
        gallery.empty_reason(&notes, GalleryOptions::default()),
        GalleryEmpty::NoPictures
    );

    research.link_picture(&[gallery.current_folder()], "Street entrance.png");
    let notes = gallery.notes();
    assert_eq!(holdings(&notes), ["Threads: Street entrance.png"]);
    assert_eq!(build_tiles(&notes, GalleryOptions::default()).len(), 1);
}

/// Only the files the Gallery can show are attached by a drop on it, whatever the case
/// of their extension.
#[test]
fn a_drop_keeps_only_the_pictures_the_gallery_draws() {
    use std::path::PathBuf;
    let dropped: Vec<PathBuf> = [
        "/r/platform.PNG",
        "/r/interview.pdf",
        "/r/hall.jpeg",
        "/r/README",
        "/r/plan.heic",
        "/r/entrance.webp",
        "/r/.png",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();
    assert_eq!(
        super::pictures_among(dropped),
        [
            PathBuf::from("/r/platform.PNG"),
            PathBuf::from("/r/hall.jpeg"),
            PathBuf::from("/r/entrance.webp"),
        ]
    );
}

// ── by date added ───────────────────────────────────────────────────────────

/// Noon on the `n`th day of November 2026.
fn day(n: u32) -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone;
    chrono::Utc
        .with_ymd_and_hms(2026, 11, n, 12, 0, 0)
        .single()
        .unwrap_or_default()
}

impl Fixture {
    /// Record the stored file of the picture `src`, added to the project at `added`.
    ///
    /// The empty date is what a project saved before 3.5.2 holds. Creating a row always
    /// dates it now, so that one is written afterwards, as a load would bring it.
    fn asset(&self, src: &str, added: chrono::DateTime<chrono::Utc>) {
        let hash = crate::shared::picture_cache::asset_hash(src)
            .unwrap_or_else(|| panic!("{src} names no stored picture"));
        let made = frontend::commands::asset_commands::create_asset(
            &self.app_ctx,
            None,
            &frontend::asset::dtos::CreateAssetDto {
                created_at: added,
                updated_at: added,
                content_hash: hash.to_string(),
                file_name: "shot.png".into(),
                mime_type: "image/png".into(),
                width: 1600,
                height: 900,
                byte_size: 1024,
                alt: String::new(),
            },
            self.ids.work_id.get().unwrap_or_default(),
            -1,
        )
        .unwrap_or_else(|e| panic!("asset: {e}"));
        if made.created_at != added {
            let mut undated: frontend::asset::dtos::UpdateAssetDto = made.into();
            undated.created_at = added;
            undated.updated_at = added;
            frontend::commands::asset_commands::update_asset(&self.app_ctx, None, &undated)
                .unwrap_or_else(|e| panic!("asset: {e}"));
        }
    }
}

/// The picture each tile shows, by the two letters of its source or its file name.
fn shown(tiles: &[GalleryTile]) -> Vec<String> {
    tiles
        .iter()
        .filter_map(|t| match t {
            GalleryTile::Picture { picture, .. } => Some(match &picture.resource {
                Some(r) => r.file_name.clone(),
                None => picture.image.src[7..9].to_string(),
            }),
            _ => None,
        })
        .collect()
}

#[test]
fn a_picture_of_a_text_is_dated_by_its_stored_file() {
    let f = Fixture::new();
    f.note(
        "First trip",
        1,
        &format!("{}\n\n{}", picture(A), picture(B)),
    );
    f.note("Second trip", 1, &picture(C));
    f.asset(A, day(20));
    f.asset(B, day(3));
    f.asset(C, day(11));
    let gallery = f.gallery();
    let notes = gallery.notes();
    let dates: Vec<_> = notes
        .iter()
        .flat_map(|n| n.pictures.iter().map(|p| p.added))
        .collect();
    assert_eq!(dates, [Some(day(20)), Some(day(3)), Some(day(11))]);

    let all = |order| {
        let options = GalleryOptions {
            all_images: true,
            nested: false,
            text_notes: false,
            date_order: Some(order),
        };
        shown(&build_tiles(&notes, options))
    };
    assert_eq!(all(DateOrder::NewestFirst), ["aa", "cc", "bb"]);
    assert_eq!(all(DateOrder::OldestFirst), ["bb", "cc", "aa"]);
    // The viewer goes through the pictures in the order the Gallery shows them.
    let tiles = build_tiles(
        &notes,
        GalleryOptions {
            all_images: true,
            nested: false,
            text_notes: false,
            date_order: Some(DateOrder::NewestFirst),
        },
    );
    let (entries, _) = gallery.viewer_entries(&tiles);
    let srcs: Vec<&str> = entries.iter().map(|e| e.src.as_str()).collect();
    assert_eq!(srcs, [A, C, B]);
}

/// Until 3.5.2 a picture put into a text was recorded with the default date. It has
/// none: it is the oldest, never a picture from 1970 nor one of today.
#[test]
fn a_picture_recorded_with_the_empty_date_has_no_date_and_counts_as_the_oldest() {
    let f = Fixture::new();
    f.note("Old shot", 1, &picture(A));
    f.note("New shot", 1, &picture(B));
    f.note("Never recorded", 1, &picture(C));
    f.asset(A, Default::default());
    f.asset(B, day(11));
    let notes = f.gallery().notes();
    let dates: Vec<_> = notes
        .iter()
        .flat_map(|n| n.pictures.iter().map(|p| p.added))
        .collect();
    assert_eq!(dates, [None, Some(day(11)), None]);
    let newest = GalleryOptions {
        date_order: Some(DateOrder::NewestFirst),
        ..GalleryOptions::default()
    };
    // The undated two after the dated one, in binder order between themselves.
    assert_eq!(shown(&build_tiles(&notes, newest)), ["bb", "aa", "cc"]);
}

/// A note's date is not lent to its pictures: one pasted last week into a note made last
/// year was not added last year. The note's own date files its text tile only.
#[test]
fn a_notes_date_is_not_lent_to_its_undated_pictures() {
    let f = Fixture::new();
    let index = f.next.get();
    f.next.set(index + 1);
    let imported = binder_item_commands::create_binder_item(
        &f.app_ctx,
        None,
        &CreateBinderItemDto {
            created_at: day(8),
            title: "Imported".into(),
            role: BinderItemRole::Item,
            sub_role: BinderItemSubRole::Note,
            activated: true,
            indent: 1,
            ..Default::default()
        },
        f.binder,
        index,
    )
    .unwrap_or_else(|e| panic!("item: {e}"))
    .id;
    f.text(imported, &format!("{}\n\n{}", picture(A), picture(B)));
    f.asset(B, day(14));
    let notes = f.gallery().notes();
    assert_eq!(notes[0].created, Some(day(8)));
    let dates: Vec<_> = notes[0].pictures.iter().map(|p| p.added).collect();
    assert_eq!(dates, [None, Some(day(14))]);
}

/// One process holds every open project in one store. The same picture in another open
/// project is another stored file, with its own date, which is not this project's.
#[test]
fn a_pictures_date_is_never_read_from_another_open_project() {
    let f = Fixture::new();
    f.note("Harbour", 1, &picture(A));
    f.asset(A, day(4));
    let other = work_commands::create_orphan_work(
        &f.app_ctx,
        None,
        &CreateWorkDto {
            unique_id: "the-other-project".into(),
            // A one-to-one relationship: two Works may not name the same one.
            smart_punctuation: 901,
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("work: {e:#}"))
    .id;
    let hash = crate::shared::picture_cache::asset_hash(A).unwrap_or_default();
    frontend::commands::asset_commands::create_asset(
        &f.app_ctx,
        None,
        &frontend::asset::dtos::CreateAssetDto {
            created_at: day(27),
            updated_at: day(27),
            content_hash: hash.to_string(),
            file_name: "shot.png".into(),
            mime_type: "image/png".into(),
            width: 1600,
            height: 900,
            byte_size: 1024,
            alt: String::new(),
        },
        other,
        -1,
    )
    .unwrap_or_else(|e| panic!("asset: {e}"));
    let notes = f.gallery().notes();
    assert_eq!(notes[0].pictures[0].added, Some(day(4)));
}

#[test]
fn a_picture_resource_is_dated_by_the_day_it_was_attached() {
    let f = Fixture::new();
    let note = f.note("Harbour", 1, &picture(A));
    f.asset(A, day(2));
    let research = Research::new(&f);
    let before = chrono::Utc::now();
    research.attach(&[note], "Quay.jpg");
    let gallery = f.gallery_with(&research);
    let notes = gallery.notes();
    let attached = notes[0].pictures[1].added;
    assert!(
        attached.is_some_and(|at| at >= before),
        "attached just now: {attached:?}"
    );
    let options = GalleryOptions {
        all_images: true,
        date_order: Some(DateOrder::NewestFirst),
        ..GalleryOptions::default()
    };
    assert_eq!(shown(&build_tiles(&notes, options)), ["Quay.jpg", "aa"]);
}

/// The order by date is the Gallery's own: it is not one of the Overview's filters, and
/// clearing the filters leaves it.
#[test]
fn the_order_by_date_is_not_a_filter() {
    let f = Fixture::new();
    f.note("Gull on a post", 1, &picture(A));
    let gallery = f.gallery();
    gallery.date_order().set(Some(DateOrder::NewestFirst));
    assert!(!gallery.is_filtered());
    gallery.overview().search_query_signal().set("gull".into());
    gallery.clear_filters();
    assert_eq!(gallery.date_order().get(), Some(DateOrder::NewestFirst));
    assert_eq!(gallery.overview().sort_signal().get(), None);
}
