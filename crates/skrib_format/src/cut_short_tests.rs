// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A save into a project folder, stopped after every single change it makes to the disk.
//!
//! The store numbers every row anew at each opening, so the first save after one brings
//! ids of its own to a folder written under others. Every save here is such a save. After
//! each stop the project has to open, with every item once, under its own binder, with
//! its words, its tags and the rest; and the save that follows has to give exactly what
//! the writer wanted.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::bundle::*;
use crate::folder_io::FolderTerms;
use crate::folder_state::Listing;
use crate::tests::refile_prose;
use crate::{Links, SkribShape, content_fingerprint, cut_short, read_bundle, write_folder_checked};

fn doubtful_links(root: &Path) -> Vec<Links> {
    crate::doubtful_links(root, crate::seal::read(root).as_ref())
}

const TAG: u64 = 2;
const TEMPLATE: u64 = 5;
const STATUS: u64 = 6;
const ASSET: u64 = 7;
const RESOURCE: u64 = 8;
const BINDER: u64 = 12;
const ITEM: u64 = 13;
const CONTENT: u64 = 14;

/// `bundle` as the store holds it once reopened: each kind of row numbered from
/// `base + 1`, in the order a load creates them.
pub(crate) fn reopened(bundle: &WorkBundle, base: u64) -> WorkBundle {
    let mut ids: HashMap<(u64, u64), u64> = HashMap::new();
    let mut number = |kind: u64, rows: Vec<u64>| {
        for (row, id) in rows.into_iter().enumerate() {
            ids.entry((kind, id)).or_insert(base + 1 + row as u64);
        }
    };
    let items = || bundle.binders.iter().flat_map(|bb| &bb.items);
    number(TAG, bundle.tags.iter().map(|r| r.file_id).collect());
    number(
        TEMPLATE,
        bundle.note_templates.iter().map(|r| r.file_id).collect(),
    );
    number(STATUS, bundle.statuses.iter().map(|r| r.file_id).collect());
    number(ASSET, bundle.assets.iter().map(|r| r.file_id).collect());
    number(
        RESOURCE,
        bundle.resources.iter().map(|r| r.file_id).collect(),
    );
    number(
        BINDER,
        bundle.binders.iter().map(|bb| bb.binder.file_id).collect(),
    );
    number(ITEM, items().map(|it| it.item.file_id).collect());
    number(
        CONTENT,
        items()
            .flat_map(|it| {
                let inline = it.item.inline_contents.iter().map(|c| c.file_id);
                inline.chain(it.item.prose_refs.iter().map(|c| c.file_id))
            })
            .collect(),
    );
    let mut out = bundle.clone();
    crate::fingerprint::tests::renumber(&mut out, |kind, id| {
        ids.get(&(kind, id)).copied().unwrap_or(id + 100_000)
    });
    out
}

fn uid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

const MANUSCRIPT: u128 = 0xB001;
const NOTES: u128 = 0xB002;
const OTHER_NOTES: u128 = 0xB003;
const OLD: u128 = 0xB004;

/// A project of four binders, two of them of one name, with something in every list of
/// the format, and words of its own in every text.
fn book() -> WorkBundle {
    let mut b = crate::fingerprint::tests::bundle_with_every_id();
    let hash = b.assets[0].content_hash.clone();
    b.asset_blobs
        .insert(hash, crate::Blob::from(b"a picture".to_vec()));
    let all = std::mem::take(&mut b.binders[0].items);
    let template = b.binders[0].binder.clone();
    b.binders.clear();
    let names = [
        (MANUSCRIPT, "Manuscript"),
        (NOTES, "Notes"),
        (OTHER_NOTES, "Notes"),
        (OLD, "Old"),
    ];
    // Three items to a binder is all the edits below need, and every text more is one
    // more place to stop at. The one with everything attached to it is among them.
    let share = 3;
    let (mut all, rest): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|it| it.prose.len() > 1 || !it.comments.is_empty());
    all.extend(rest);
    all.truncate(share * names.len());
    assert_eq!(all.len(), 12, "the sample holds enough items to deal out");
    let mut all = all.into_iter();
    for (index, (id, name)) in names.into_iter().enumerate() {
        let mut binder = template.clone();
        binder.uid = uid(id);
        binder.name = name.into();
        binder.file_id = 500 + index as u64;
        binder.activated = true;
        let mut items: Vec<BundledItem> = all.by_ref().take(share).collect();
        for it in &mut items {
            it.item.indent = 0;
            it.item.activated = true;
            let own = it.item.uid;
            for pr in &it.item.prose_refs {
                it.prose
                    .insert(pr.file_id, format!("The words of {own}, {:?}.\n", pr.role));
            }
        }
        b.binders.push(BundledBinder { binder, items });
    }
    b.trash_infos.clear();
    trash(&mut b, 1, 1);
    settle_lists(&mut b);
    // Everything refers to something.
    let ids: Vec<u64> = items_of(&b).map(|it| it.item.file_id).collect();
    let (tag, status) = (b.tags[0].file_id, b.statuses[0].file_id);
    for (at, it) in b
        .binders
        .iter_mut()
        .flat_map(|bb| &mut bb.items)
        .enumerate()
    {
        it.item.reference_ids = vec![ids[(at + 1) % ids.len()], ids[(at + 5) % ids.len()]];
        it.item.tag_ids = vec![tag];
        it.item.status_id = Some(status);
    }
    b
}

fn items_of(b: &WorkBundle) -> impl Iterator<Item = &BundledItem> {
    b.binders.iter().flat_map(|bb| &bb.items)
}

/// Put the item `at` of binder `binder` in the trash.
fn trash(b: &mut WorkBundle, binder: usize, at: usize) {
    let origin = b.binders[binder].binder.file_id;
    let item = &mut b.binders[binder].items[at].item;
    item.activated = false;
    b.trash_infos.push(TrashInfoFile {
        file_id: 900 + b.trash_infos.len() as u64,
        created_at: "2026-01-02T03:04:05Z".into(),
        updated_at: "2026-01-02T03:04:05Z".into(),
        trashed_at: "2026-01-02T03:04:05Z".into(),
        origin_binder_id: origin as i64,
        trashed_binder: None,
        trashed_binder_item: Some(item.file_id),
    });
}

/// What the save makes of the bundle's lists after an edit: the order in the manifest
/// and in each binder, and each text in its binder's folder.
fn settle_lists(b: &mut WorkBundle) {
    b.manifest.binder_order = b.binders.iter().map(|bb| bb.binder.file_id).collect();
    b.manifest.work.tag_ids = b.tags.iter().map(|t| t.file_id).collect();
    for bb in &mut b.binders {
        bb.binder.item_order = bb.items.iter().map(|it| it.item.file_id).collect();
    }
    refile_prose(b);
}

fn at(b: &WorkBundle, id: u128) -> usize {
    b.binders
        .iter()
        .position(|bb| bb.binder.uid == uid(id))
        .expect("the binder")
}

fn move_item(b: &mut WorkBundle, from: u128, to: u128) {
    let (from, to) = (at(b, from), at(b, to));
    let item = b.binders[from].items.remove(0);
    b.binders[to].items.insert(0, item);
}

fn rename(b: &mut WorkBundle, id: u128, name: &str) {
    let at = at(b, id);
    b.binders[at].binder.name = name.into();
}

fn delete(b: &mut WorkBundle, id: u128) {
    let gone = b.binders.remove(at(b, id));
    let ids: BTreeSet<u64> = gone.items.iter().map(|it| it.item.file_id).collect();
    b.trash_infos.retain(|t| {
        t.trashed_binder_item
            .is_none_or(|item| !ids.contains(&item))
    });
}

/// A new binder, in front, with one new item.
fn add(b: &mut WorkBundle, id: u128, name: &str) {
    let mut binder = b.binders[0].binder.clone();
    binder.uid = uid(id);
    binder.name = name.into();
    binder.file_id = b.binders.iter().map(|bb| bb.binder.file_id).max().unwrap() + 1;
    let mut item = items_of(b).next().unwrap().clone();
    let new_item = items_of(b).map(|it| it.item.file_id).max().unwrap() + 1;
    item.item.file_id = new_item;
    item.item.uid = uid(id + 0x1000);
    item.item.inline_contents.clear();
    item.item.prose_refs.truncate(1);
    item.comments.clear();
    item.footnotes.clear();
    item.prose.clear();
    let next = items_of(b)
        .flat_map(|it| {
            let inline = it.item.inline_contents.iter().map(|c| c.file_id);
            inline.chain(it.item.prose_refs.iter().map(|c| c.file_id))
        })
        .max()
        .unwrap()
        + 1;
    for pr in &mut item.item.prose_refs {
        pr.file_id = next;
        pr.uid = uid(id + 0x2000);
        pr.path = "binders/x/text/0added00-new.scene.djot".into();
        item.prose.insert(next, "New words.\n".into());
    }
    b.binders.insert(
        0,
        BundledBinder {
            binder,
            items: vec![item],
        },
    );
}

type Edit = (&'static str, fn(&mut WorkBundle));

/// What the writer does between the opening and the save.
const EDITS: &[Edit] = &[
    ("nothing", |_| {}),
    ("a text", |b| {
        for text in b.binders[0]
            .items
            .iter_mut()
            .flat_map(|it| it.prose.values_mut())
        {
            text.push_str("More.\n");
        }
    }),
    ("a binder renamed, an item moved into it", |b| {
        rename(b, NOTES, "Aaa");
        move_item(b, MANUSCRIPT, NOTES);
    }),
    (
        "a binder renamed to sort last, an item moved into it",
        |b| {
            rename(b, NOTES, "Zzz");
            move_item(b, MANUSCRIPT, NOTES);
        },
    ),
    ("two binders of one name swapped", |b| {
        b.binders.swap(1, 2);
    }),
    (
        "two binders of one name swapped, items moved both ways",
        |b| {
            b.binders.swap(1, 2);
            move_item(b, NOTES, OTHER_NOTES);
            move_item(b, OTHER_NOTES, MANUSCRIPT);
            move_item(b, MANUSCRIPT, NOTES);
        },
    ),
    ("the order of the binders turned round", |b| {
        b.binders.reverse();
    }),
    ("the first binder deleted", |b| {
        delete(b, MANUSCRIPT);
    }),
    ("a binder deleted, its item moved into a renamed one", |b| {
        move_item(b, OLD, NOTES);
        rename(b, NOTES, "Zzz");
        delete(b, OLD);
    }),
    ("a binder of one name deleted", |b| {
        delete(b, NOTES);
    }),
    ("a binder added, an item moved into it", |b| {
        add(b, 0xB005, "Notes");
        move_item(b, MANUSCRIPT, 0xB005);
    }),
    ("a binder added where another was deleted", |b| {
        move_item(b, MANUSCRIPT, OLD);
        delete(b, MANUSCRIPT);
        add(b, 0xB005, "Manuscript");
        move_item(b, OTHER_NOTES, 0xB005);
    }),
    ("an item trashed, another brought back", |b| {
        b.trash_infos.clear();
        for it in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
            it.item.activated = true;
        }
        trash(b, 2, 0);
    }),
    ("a tag, a status and the picture gone, others there", |b| {
        b.tags[0].uid = uid(0x7A60);
        b.statuses[0].uid = uid(0x57A7);
        b.assets[0].content_hash = "decade".into();
        b.assets[0].path = "assets/decade.png".into();
        b.asset_blobs = BTreeMap::from([(
            "decade".to_string(),
            crate::Blob::from(b"another picture".to_vec()),
        )]);
    }),
    ("all of it", |b| {
        b.binders.swap(1, 2);
        rename(b, NOTES, "Zzz");
        move_item(b, MANUSCRIPT, NOTES);
        move_item(b, OLD, MANUSCRIPT);
        delete(b, OLD);
        add(b, 0xB005, "Notes");
        move_item(b, OTHER_NOTES, 0xB005);
        b.binders.reverse();
    }),
];

fn some_edits(names: &[&str]) -> Vec<&'static Edit> {
    let some: Vec<_> = EDITS.iter().filter(|(n, _)| names.contains(n)).collect();
    assert_eq!(some.len(), names.len());
    some
}

/// What one item is, everything it refers to named by what lasts.
#[derive(Debug, Clone, Default, PartialEq)]
struct Facts {
    binder: Uuid,
    title: String,
    active: bool,
    texts: BTreeMap<String, String>,
    /// Tags, status, cover, resources, references, comments: each a set of names.
    links: BTreeMap<&'static str, BTreeSet<String>>,
}

fn facts(b: &WorkBundle) -> BTreeMap<Uuid, Facts> {
    let names = |rows: Vec<(u64, String)>| rows.into_iter().collect::<HashMap<u64, String>>();
    let tags = names(
        b.tags
            .iter()
            .map(|t| (t.file_id, t.uid.to_string()))
            .collect(),
    );
    let statuses = names(
        b.statuses
            .iter()
            .map(|t| (t.file_id, t.uid.to_string()))
            .collect(),
    );
    let assets = names(
        b.assets
            .iter()
            .map(|t| (t.file_id, t.content_hash.clone()))
            .collect(),
    );
    let resources = names(
        b.resources
            .iter()
            .map(|t| (t.file_id, t.uid.to_string()))
            .collect(),
    );
    let items = names(
        items_of(b)
            .map(|it| (it.item.file_id, it.item.uid.to_string()))
            .collect(),
    );
    // As a load keys comments: by the content's number, across the whole project.
    let mut contents: HashMap<u64, Uuid> = HashMap::new();
    for it in items_of(b) {
        for pr in &it.item.prose_refs {
            contents.insert(pr.file_id, it.item.uid);
        }
    }
    let mut remarks: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    for (content, list) in items_of(b).flat_map(|it| &it.comments) {
        for c in list {
            remarks
                .entry(contents[content])
                .or_default()
                .insert(format!("{}: {}", c.uid, c.body));
        }
    }
    let set = |ids: &[u64], names: &HashMap<u64, String>| -> BTreeSet<String> {
        ids.iter().filter_map(|id| names.get(id).cloned()).collect()
    };
    let mut out = BTreeMap::new();
    for bb in &b.binders {
        for it in &bb.items {
            let item = &it.item;
            let links = BTreeMap::from([
                ("tags", set(&item.tag_ids, &tags)),
                ("status", set(item.status_id.as_slice(), &statuses)),
                ("cover", set(item.cover_id.as_slice(), &assets)),
                ("resources", set(&item.resource_ids, &resources)),
                ("references", set(&item.reference_ids, &items)),
                ("points of view", set(&item.point_of_view_ids, &items)),
                ("books", set(&item.book_ids, &items)),
                ("comments", remarks.remove(&item.uid).unwrap_or_default()),
            ]);
            let texts = item
                .prose_refs
                .iter()
                .map(|pr| (format!("{:?}", pr.role), it.prose[&pr.file_id].clone()))
                .collect();
            let fact = Facts {
                binder: bb.binder.uid,
                title: item.title.clone(),
                active: item.activated,
                texts,
                links,
            };
            assert!(
                out.insert(item.uid, fact).is_none(),
                "the item {} is there twice",
                item.uid
            );
        }
    }
    out
}

fn order(b: &WorkBundle) -> Vec<Uuid> {
    b.binders.iter().map(|bb| bb.binder.uid).collect()
}

/// Hold what a stopped save left, `got`, against what the project was at each moment it
/// was whole or was to be: before the save, and what the save was writing.
fn check(got: &WorkBundle, moments: &[&WorkBundle], sealed: bool, when: &str) {
    let orders: Vec<_> = moments.iter().map(|b| order(b)).collect();
    assert!(
        orders.contains(&order(got)),
        "{when}: the binders are {:?}, none of {orders:#?}",
        order(got)
    );
    let is = facts(got);
    let moments: Vec<_> = moments.iter().map(|b| facts(b)).collect();
    for id in moments[0].keys() {
        if moments.iter().all(|m| m.contains_key(id)) {
            assert!(is.contains_key(id), "{when}: the item {id} is lost");
        }
    }
    for (id, is) in &is {
        let sides: Vec<&Facts> = moments.iter().filter_map(|m| m.get(id)).collect();
        assert!(!sides.is_empty(), "{when}: the item {id} is from nowhere");
        let one = |ok: &dyn Fn(&Facts) -> bool, what: &str| {
            assert!(
                sides.iter().any(|side| ok(side)),
                "{when}: {what} of {id}: {is:#?}\nis none of {sides:#?}"
            );
        };
        one(&|side| side.binder == is.binder, "the binder");
        one(&|side| side.title == is.title, "the title");
        one(&|side| side.active == is.active, "whether it is trashed");
        for (role, text) in &is.texts {
            one(&|side| side.texts.get(role) == Some(text), "a text");
        }
        assert!(
            sides.iter().any(|side| side.texts.len() == is.texts.len()),
            "{when}: {id} has not all its texts"
        );
        for (kind, names) in &is.links {
            let any: BTreeSet<_> = sides.iter().flat_map(|side| &side.links[kind]).collect();
            assert!(
                names.iter().all(|name| any.contains(name)),
                "{when}: {kind} of {id} are {names:?}, which it never had: {any:?}"
            );
            for name in any {
                let always = sides.iter().all(|side| side.links[kind].contains(name));
                assert!(
                    !always || names.contains(name),
                    "{when}: {kind} of {id} lost {name}"
                );
            }
        }
    }
    // Every trashed item is in the trash, and nothing else is.
    let by_id: HashMap<u64, &BundledItem> = items_of(got).map(|it| (it.item.file_id, it)).collect();
    let binned: BTreeSet<Uuid> = got
        .trash_infos
        .iter()
        .filter_map(|t| by_id.get(&t.trashed_binder_item?))
        .map(|it| it.item.uid)
        .collect();
    let inactive: BTreeSet<Uuid> = items_of(got)
        .filter(|it| !it.item.activated)
        .map(|it| it.item.uid)
        .collect();
    if sealed {
        assert_eq!(binned, inactive, "{when}: the trash");
    } else {
        // Without a seal nothing says a save was cut short, and a record of an item
        // brought back can still be there.
        assert!(binned.is_superset(&inactive), "{when}: the trash");
    }
}

fn terms(root: &Path) -> FolderTerms {
    FolderTerms {
        known: Listing::scan(root).unwrap(),
        ..FolderTerms::default()
    }
}

fn save(root: &Path, bundle: &WorkBundle) -> anyhow::Result<()> {
    write_folder_checked(root, bundle, &mut terms(root))
}

pub(crate) fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

/// Nothing hidden and no folder of a binder that is gone.
fn assert_tidy(root: &Path, bundle: &WorkBundle, when: &str) {
    let folders: BTreeSet<String> = std::fs::read_dir(root.join("binders"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let wanted: BTreeSet<String> = bundle
        .binders
        .iter()
        .enumerate()
        .map(|(i, bb)| crate::binder_dir_name(i, &bb.binder.name))
        .collect();
    assert_eq!(folders, wanted, "{when}");
}

/// The project on disk before the session: `book` as an earlier session numbered it.
/// `turned` gives the binders numbers that run against their order, as after a session
/// that moved them.
fn on_disk(root: &Path, turned: bool) -> WorkBundle {
    let mut old = reopened(&book(), 0);
    if turned {
        let ids: Vec<u64> = old.binders.iter().map(|bb| bb.binder.file_id).collect();
        let turn = |id: u64| ids[ids.len() - 1 - ids.iter().position(|i| *i == id).unwrap()];
        for bb in &mut old.binders {
            bb.binder.file_id = turn(bb.binder.file_id);
        }
        for t in &mut old.trash_infos {
            t.origin_binder_id = turn(t.origin_binder_id as u64) as i64;
        }
        settle_lists(&mut old);
    }
    std::fs::create_dir_all(root).unwrap();
    save(root, &old).unwrap();
    old
}

/// What the session holds when it saves: the project reopened, its rows numbered from
/// `base`, then `edit`.
fn edited(root: &Path, base: u64, edit: fn(&mut WorkBundle)) -> WorkBundle {
    let mut new = reopened(&read_bundle(root.to_str().unwrap()).unwrap(), base);
    edit(&mut new);
    settle_lists(&mut new);
    new
}

struct Scene {
    _dir: tempfile::TempDir,
    before: PathBuf,
}

impl Scene {
    fn new() -> Scene {
        let dir = tempfile::tempdir().unwrap();
        Scene {
            before: dir.path().join("before"),
            _dir: dir,
        }
    }
}

fn read(root: &Path, when: &str) -> WorkBundle {
    match read_bundle(root.to_str().unwrap()) {
        Ok(bundle) => bundle,
        Err(e) => panic!("{when}: the project does not open: {e:#}"),
    }
}

/// A place among those that work at once, given back when dropped. The tests here are many
/// and each has threads of its own: all at once they would keep the processors from the
/// long tests of the rest of the crate, and the whole would take longer.
struct Place;

/// How many places are taken.
static TAKEN: (std::sync::Mutex<usize>, std::sync::Condvar) =
    (std::sync::Mutex::new(0), std::sync::Condvar::new());

impl Place {
    fn wait_for() -> Place {
        let most = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(3));
        let taken = TAKEN.0.lock().unwrap();
        *TAKEN.1.wait_while(taken, |taken| *taken >= most).unwrap() += 1;
        Place
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        *TAKEN.0.lock().unwrap() -= 1;
        TAKEN.1.notify_one();
    }
}

thread_local! {
    /// The place of a thread that looks at a state, which it lends to the saves it runs.
    static MINE: std::cell::RefCell<Option<Place>> = const { std::cell::RefCell::new(None) };
}

/// How many threads look at the states one save goes through.
const LOOKERS: usize = 4;

/// Run `save` once, over a copy of the project folder `from`. `look` is given the folder
/// as the save would have left it stopped after each number of its changes to the disk,
/// that number, and whether the save was then over; the folder is its own to write into,
/// and gone after it. Returns how many stops there were.
fn each_stop(
    from: &Path,
    save: impl FnOnce(&Path) -> anyhow::Result<()>,
    look: impl Fn(&Path, usize, bool) + Sync,
) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("saved").join("Novel");
    copy_folder(from, &root);
    let (send, states) = std::sync::mpsc::sync_channel::<(PathBuf, usize, bool)>(LOOKERS);
    let states = std::sync::Mutex::new(states);
    let steps = std::rc::Rc::new(std::cell::Cell::new(0));
    // Waiting for those who look while keeping a place could leave none for them.
    let lent = MINE.take().is_some();
    std::thread::scope(|scope| {
        for _ in 0..LOOKERS {
            scope.spawn(|| {
                // Once a look has failed the others are taken and not looked at, or the
                // save would wait for ever for somebody to take them.
                let mut failed = None;
                loop {
                    let next = states.lock().unwrap().recv();
                    let Ok((state, steps, over)) = next else {
                        break;
                    };
                    if failed.is_none() {
                        MINE.set(Some(Place::wait_for()));
                        let look = std::panic::AssertUnwindSafe(|| look(&state, steps, over));
                        failed = std::panic::catch_unwind(look).err();
                        MINE.take();
                    }
                    std::fs::remove_dir_all(state.parent().unwrap()).unwrap();
                }
                if let Some(panic) = failed {
                    std::panic::resume_unwind(panic);
                }
            });
        }
        let (dir, disk, count) = (dir.path().to_path_buf(), root.clone(), steps.clone());
        let hand_out = move |over: bool| {
            let state = dir.join(count.get().to_string()).join("Novel");
            copy_folder(&disk, &state);
            send.send((state, count.get(), over)).unwrap();
            count.set(count.get() + 1);
        };
        let hand_out = std::rc::Rc::new(hand_out);
        let before_each = hand_out.clone();
        cut_short::watching(move || before_each(false), || save(&root)).unwrap();
        hand_out(true);
    });
    if lent {
        MINE.set(Some(Place::wait_for()));
    }
    steps.get() - 1
}

/// After a stop that left `root`: the project opens and holds together, and the next
/// session's save, of what the writer wanted or of what was read, gives exactly that.
/// That save is made once for all the stops that `saved` holds alike.
fn check_stop(root: &Path, old: &WorkBundle, new: &WorkBundle, saved: &Seen, when: &str) {
    let got = read(root, when);
    let sealed = root.join(crate::seal::SEAL_NAME).exists();
    check(&got, &[old, new], sealed, when);
    if !saved.first_time_with_these_lists(root) {
        return;
    }
    // Not the bundles whole: a text or a remark from before they had a uid is given
    // another at each read, until a save writes it.
    let again = read(root, when);
    assert!(
        order(&got) == order(&again) && facts(&got) == facts(&again),
        "{when}: a second read differs"
    );
    for (what, wanted, base) in [("what was wanted", new, 0), ("what was read", &got, 7)] {
        let next = root.with_file_name("next");
        copy_folder(root, &next);
        let mut wanted = reopened(wanted, base);
        // As a save from the store names them: a stopped save leaves texts in the folder
        // their binder was moving to.
        settle_lists(&mut wanted);
        save(&next, &wanted).unwrap();
        assert_eq!(
            content_fingerprint(&read(&next, when)),
            content_fingerprint(&wanted),
            "{when}, then a save of {what}"
        );
        assert_tidy(&next, &wanted, when);
        std::fs::remove_dir_all(&next).unwrap();
    }
}

/// The folders already looked at, for a test that meets the same one again and again.
#[derive(Default)]
struct Seen(std::sync::Mutex<BTreeSet<[u8; 32]>>);

impl Seen {
    /// Whether no folder with the very files of `root` came before.
    fn first_time(&self, root: &Path) -> bool {
        self.is_new(root, |_| true)
    }

    /// Whether no folder with the lists of `root` came before, whatever its texts: the
    /// save that goes on from there makes the same changes.
    fn first_time_with_these_lists(&self, root: &Path) -> bool {
        self.is_new(root, |rel| rel.ends_with(".ron") || rel.ends_with(".skrib"))
    }

    fn is_new(&self, root: &Path, which: impl Fn(&str) -> bool) -> bool {
        let mut hash = blake3::Hasher::new();
        for (path, mut bytes) in everything(root) {
            let rel = path.to_str().unwrap();
            if !which(rel) {
                bytes.clear();
            }
            hash.update(format!("{rel}\0{}\0", bytes.len()).as_bytes());
            hash.update(&bytes);
        }
        self.0.lock().unwrap().insert(*hash.finalize().as_bytes())
    }
}

/// Every file under `root`, hidden ones included, but for the moment its seal was written.
fn everything(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let text = std::fs::read(&path).unwrap();
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.insert(rel, text);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    if let Some(seal) = out.get_mut(Path::new(crate::seal::SEAL_NAME)) {
        let lines = String::from_utf8(std::mem::take(seal)).unwrap();
        let lines = lines
            .lines()
            .filter(|l| !l.trim_start().starts_with("at: "));
        *seal = lines.collect::<Vec<_>>().join("\n").into_bytes();
    }
    out
}

/// What the tests below look at is what a save really stopped leaves.
#[test]
fn a_save_stopped_leaves_what_was_there_before_that_change() {
    let (_, edit) = EDITS.last().unwrap();
    let scene = Scene::new();
    on_disk(&scene.before, true);
    let new = edited(&scene.before, 1, *edit);
    let stops = each_stop(
        &scene.before,
        |root| save(root, &new),
        |state, steps, over| {
            let root = state.with_file_name("stopped");
            copy_folder(&scene.before, &root);
            let (_, stopped) = cut_short::after(steps, || save(&root, &new));
            assert_eq!(stopped, !over, "{steps}");
            assert!(everything(&root) == everything(state), "{steps}");
        },
    );
    assert!(stops > 20, "only {stops} stops");
}

/// Stop the save of every edit after each of its changes to the disk, for sessions whose
/// rows are numbered from each of `bases`.
///
/// What a save puts on disk is under the folder's own numbers, so nearly all of these
/// sessions leave the same files: each folder is looked at once.
fn stop_everywhere(turned: bool, bases: &[u64]) {
    let (stops, looked) = (&mut 0, std::sync::atomic::AtomicUsize::new(0));
    for (name, edit) in EDITS {
        let scene = Scene::new();
        let old = on_disk(&scene.before, turned);
        let seen = Seen::default();
        for base in bases {
            let saved = Seen::default();
            let new = edited(&scene.before, *base, *edit);
            *stops += each_stop(
                &scene.before,
                |root| save(root, &new),
                |root, steps, _| {
                    if seen.first_time(root) {
                        looked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let when = format!("{name}, from {base}, stopped after {steps}");
                        check_stop(root, &old, &new, &saved, &when);
                    }
                },
            );
        }
    }
    let looked = looked.into_inner();
    assert!(looked > 100, "only {looked} looked at, of {stops} stops");
}

/// Numbered as on disk, by others that overlap those, and by others far from them.
#[test]
fn a_save_can_stop_anywhere_whatever_the_numbers_of_the_session() {
    stop_everywhere(false, &[0, 1, 50]);
}

#[test]
fn a_save_after_the_binders_were_numbered_against_their_order_can_stop_anywhere() {
    stop_everywhere(true, &[0]);
}

#[test]
fn a_save_that_starts_over_a_stopped_one_can_stop_anywhere_too() {
    let (name, edit) = EDITS.last().unwrap();
    let scene = Scene::new();
    let old = on_disk(&scene.before, true);
    let new = edited(&scene.before, 0, *edit);
    let (seen, looked) = (Seen::default(), Seen::default());
    each_stop(
        &scene.before,
        |root| save(root, &new),
        |first, steps, _| {
            if !seen.first_time_with_these_lists(first) {
                return;
            }
            // The next session turns the binders round once more.
            let mut again = reopened(&new, 1);
            again.binders.reverse();
            settle_lists(&mut again);
            each_stop(
                first,
                |root| save(root, &again),
                |root, more, _| {
                    // Saves started over from different stops come to the same folders.
                    if !looked.first_time(root) {
                        return;
                    }
                    let when = format!("{name}, stopped after {steps}, then after {more}");
                    check(&read(root, &when), &[&old, &new, &again], true, &when);
                },
            );
        },
    );
}

/// Beside a binder's folder, a list of the same binder the project does not read and the
/// writer keeps: a copy made by hand, or the folder it had before a save cut short. Its
/// rows bear numbers of another day, which the rows read bear by now, or some of them.
#[test]
fn a_save_beside_a_kept_copy_of_a_binder_can_stop_anywhere() {
    // Before the binder's own folder in the order of names, and after it.
    for folder in ["00-notes", "02-notes (copy)"] {
        for first in [2, 4, 7, 10, 500] {
            let scene = Scene::new();
            on_disk(&scene.before, false);
            let own = scene.before.join("binders/02-notes/items.ron");
            let mut copy: ItemsFile =
                ron::from_str(&std::fs::read_to_string(own).unwrap()).unwrap();
            for (item, number) in copy.items.iter_mut().zip(first..) {
                item.file_id = number;
                let texts = item.prose_refs.iter_mut().map(|c| &mut c.file_id);
                let short = item.inline_contents.iter_mut().map(|c| &mut c.file_id);
                for (text, number) in texts.chain(short).zip(number * 3..) {
                    *text = number;
                }
            }
            copy.binder.file_id = first;
            copy.binder.item_order = copy.items.iter().map(|i| i.file_id).collect();
            let rel = format!("binders/{folder}/items.ron");
            let path = scene.before.join(&rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, crate::folder_io::to_ron(&copy).unwrap()).unwrap();
            let save = |root: &Path, bundle: &WorkBundle| {
                let mut terms = terms(root);
                terms.unnamed = [rel.clone()].into();
                write_folder_checked(root, bundle, &mut terms)
            };
            let old = read(&scene.before, folder);
            // With 4 the session before this one kept it, and its seal says so. With the
            // others it was put there since, and this save is the first to meet it.
            if first == 4 {
                save(&scene.before, &old).unwrap();
            }
            // Which rows its numbers fall on is one thing, and what the save does to the
            // binders another.
            let edits: &[&str] = match first {
                4 => &[
                    "nothing",
                    "two binders of one name swapped",
                    "a binder of one name deleted",
                    "all of it",
                ],
                _ => &["all of it"],
            };
            for (name, edit) in some_edits(edits) {
                let new = edited(&scene.before, 0, *edit);
                let keeps = std::fs::read(&path).unwrap();
                let saved = Seen::default();
                each_stop(
                    &scene.before,
                    |root| save(root, &new),
                    |root, steps, _| {
                        let when = format!("{folder} from {first}: {name}, after {steps}");
                        check(&read(root, &when), &[&old, &new], true, &when);
                        assert!(std::fs::read(root.join(&rel)).unwrap() == keeps, "{when}");
                        if !saved.first_time_with_these_lists(root) {
                            return;
                        }
                        let mut wanted = reopened(&new, 1);
                        settle_lists(&mut wanted);
                        save(root, &wanted).unwrap();
                        assert_eq!(
                            content_fingerprint(&read(root, &when)),
                            content_fingerprint(&wanted),
                            "{when}, then saved"
                        );
                    },
                );
            }
        }
    }
}

/// A folder that does not open, which the writer tells a save to replace: whatever that
/// save is stopped at, the folder opens no more than it did or holds what was wanted.
#[test]
fn a_save_over_a_folder_that_does_not_open_can_stop_anywhere() {
    let scene = Scene::new();
    on_disk(&scene.before, false);
    let news: Vec<_> = EDITS
        .iter()
        .map(|(name, edit)| (*name, edited(&scene.before, 0, *edit)))
        .collect();
    // Two of the lists as if from another day: a binder the manifest names is in none,
    // and the items of both bear the numbers of others.
    for (folder, by) in [("02-notes", 3), ("04-old", 1)] {
        let path = scene.before.join("binders").join(folder).join("items.ron");
        let mut list: ItemsFile = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        list.binder.file_id += by;
        for item in &mut list.items {
            item.file_id += by;
        }
        std::fs::write(&path, crate::folder_io::to_ron(&list).unwrap()).unwrap();
    }
    assert!(read_bundle(scene.before.to_str().unwrap()).is_err());
    for (name, new) in news {
        let opened = std::sync::atomic::AtomicUsize::new(0);
        let saved = Seen::default();
        each_stop(
            &scene.before,
            |root| save(root, &new),
            |root, steps, over| {
                let when = format!("{name}, stopped after {steps}");
                match read_bundle(root.to_str().unwrap()) {
                    Ok(got) => {
                        opened.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        check(&got, &[&new], true, &when);
                    }
                    Err(e) => assert!(!over, "{when}: {e:#}"),
                }
                if !saved.first_time_with_these_lists(root) {
                    return;
                }
                // Saved again, and all is as wanted.
                let mut wanted = reopened(&new, 7);
                settle_lists(&mut wanted);
                save(root, &wanted).unwrap();
                assert_eq!(
                    content_fingerprint(&read(root, &when)),
                    content_fingerprint(&wanted),
                    "{when}, then saved"
                );
                assert_tidy(root, &wanted, &when);
            },
        );
        assert!(opened.into_inner() > 0, "{name}");
    }
}

/// The same without a session's listing and seal, as a tool writes a folder.
#[test]
fn a_plain_write_can_stop_anywhere() {
    for (name, edit) in EDITS {
        let scene = Scene::new();
        let old = on_disk(&scene.before, false);
        crate::seal::remove(&scene.before).unwrap();
        let new = edited(&scene.before, 1, *edit);
        let write = |root: &Path| {
            crate::write_bundle(root.to_str().unwrap(), SkribShape::ExplodedFolder, &new)?;
            anyhow::Ok(())
        };
        let saved = Seen::default();
        each_stop(&scene.before, write, |root, steps, _| {
            let when = format!("{name}, stopped after {steps}");
            check_stop(root, &old, &new, &saved, &when);
        });
    }
}

/// The project on disk as a build of the format `version` left it, without a seal, and as
/// this build reads it.
fn on_disk_in_format(root: &Path, version: u32) -> WorkBundle {
    std::fs::create_dir_all(root).unwrap();
    let mut old = reopened(&book(), 0);
    old.manifest.format_version = version;
    if version < 10 {
        for t in &mut old.note_templates {
            t.uid = Uuid::nil();
        }
        for t in &mut old.tags {
            t.uid = Uuid::nil();
        }
    }
    if version < 3 {
        // The edits name the other binders by uid.
        old.binders[0].binder.uid = Uuid::nil();
        for it in old.binders.iter_mut().flat_map(|bb| &mut bb.items) {
            it.item.uid = Uuid::nil();
        }
    }
    // From format 12 on a body is Djot, and says the same thus.
    let body = |words: &str| match version {
        12.. => words.replace('*', "\\*"),
        _ => words.to_string(),
    };
    let threads = old.binders.iter_mut().flat_map(|bb| &mut bb.items);
    for c in threads.flat_map(|it| it.comments.values_mut()).flatten() {
        c.body = body("*not* like this");
    }
    for c in &mut old.orphan_comments {
        c.body = body("nor *this*");
    }
    let chapter = items_of(&old).next().unwrap().item.file_id;
    let waypoint = &mut old.paces[0].milestones[0];
    waypoint.target_item = Some(chapter);
    waypoint.kind = common::entities::MilestoneKind::Item;
    crate::write_bundle(root.to_str().unwrap(), SkribShape::ExplodedFolder, &old).unwrap();
    let old = read(root, "the old format");
    assert!(items_of(&old).all(|it| !it.item.uid.is_nil()));
    old
}

/// What the writer has after `edit` of `old`, read from [`on_disk_in_format`].
fn edited_from(old: &WorkBundle, base: u64, edit: fn(&mut WorkBundle)) -> WorkBundle {
    let manuscript = old.binders[0].binder.uid;
    let mut new = reopened(old, base);
    new.binders[0].binder.uid = uid(MANUSCRIPT);
    edit(&mut new);
    for bb in &mut new.binders {
        if bb.binder.uid == uid(MANUSCRIPT) {
            bb.binder.uid = manuscript;
        }
    }
    // A chapter a waypoint named is gone, which leaves the waypoint the chapter's.
    new.paces[0].milestones[0].target_item = None;
    settle_lists(&mut new);
    new
}

/// What only a step from one format to the next could have changed twice.
fn check_turned_once(got: &WorkBundle, when: &str) {
    for c in &got.orphan_comments {
        assert_eq!(c.body, "nor \\*this\\*", "{when}");
    }
    assert_eq!(
        got.paces[0].milestones[0].kind,
        common::entities::MilestoneKind::Item,
        "{when}"
    );
}

/// A project written before rows had uids and before comments were Djot, saved by this
/// build for the first time and stopped anywhere: the same items under the same uids at
/// every read, and no remark escaped twice.
#[test]
fn the_first_save_over_an_old_format_can_stop_anywhere() {
    for (name, edit) in EDITS {
        let scene = Scene::new();
        let old = on_disk_in_format(&scene.before, 2);
        let new = edited_from(&old, 1, *edit);
        let saved = Seen::default();
        each_stop(
            &scene.before,
            |root| save(root, &new),
            |root, steps, _| {
                let when = format!("{name}, stopped after {steps}");
                check_turned_once(&read(root, &when), &when);
                check_stop(root, &old, &new, &saved, &when);
            },
        );
    }
}

/// The same from each format with a step of its own after it, and the save that mends
/// what that one left stopped anywhere in its turn.
#[test]
fn the_save_that_mends_an_old_format_can_stop_anywhere() {
    for version in [2, 3, 9, 10, 11, 12] {
        for (name, edit) in some_edits(&["nothing", "all of it"]) {
            let scene = Scene::new();
            let old = on_disk_in_format(&scene.before, version);
            let new = edited_from(&old, 1, *edit);
            let seen = Seen::default();
            each_stop(
                &scene.before,
                |root| save(root, &new),
                |first, steps, _| {
                    // Every other stop of the first save: the second has as many.
                    if steps % 2 != 0 || !seen.first_time_with_these_lists(first) {
                        return;
                    }
                    let when = format!("{name} over format {version}, stopped after {steps}");
                    let mut again = reopened(&read(first, &when), 1);
                    settle_lists(&mut again);
                    each_stop(
                        first,
                        |root| save(root, &again),
                        |root, more, _| {
                            let when = format!("{when}, then after {more}");
                            let got = read(root, &when);
                            check_turned_once(&got, &when);
                            check(&got, &[&old, &new, &again], true, &when);
                        },
                    );
                },
            );
        }
    }
}

// ── Folders left half written by builds up to 3.7.1 ───────────────────────────

/// A folder save as builds up to 3.7.1 made it, in its order and under the store's own
/// numbers, for the folders one of them left half written. `sealed` is false for the
/// builds before the seal.
fn earlier_save(root: &Path, b: &WorkBundle, sealed: bool) -> anyhow::Result<()> {
    use crate::folder_io::{comments_file_name, set_aside_name, step, to_ron};
    use crate::seal::{Own, Seal, SealState};
    fn put(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
        if std::fs::read(path).is_ok_and(|have| have == bytes) {
            return Ok(());
        }
        step()?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
    fn prune(dir: &Path, keep: &BTreeSet<String>) -> anyhow::Result<()> {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if !keep.contains(entry.file_name().to_str().unwrap()) {
                step()?;
                if entry.file_type()?.is_dir() {
                    std::fs::remove_dir_all(entry.path())?;
                } else {
                    std::fs::remove_file(entry.path())?;
                }
            }
        }
        Ok(())
    }
    let name = |path: &str| path.rsplit('/').next().unwrap().to_string();
    let seal = |state| -> anyhow::Result<()> {
        if !sealed {
            return Ok(());
        }
        let listing = Listing::scan(root)?;
        let mut seal = Seal::new(state, &Own::default(), &listing, vec![], &BTreeSet::new());
        seal.keeps_numbers = false;
        crate::seal::write(root, &seal)
    };

    seal(SealState::Saving)?;
    put(&root.join("tags.ron"), to_ron(&b.tags)?.as_bytes())?;
    put(&root.join("trash.ron"), to_ron(&b.trash_infos)?.as_bytes())?;
    put(&root.join("paces.ron"), to_ron(&b.paces)?.as_bytes())?;
    put(
        &root.join("snapshots.ron"),
        to_ron(&b.progress_snapshots)?.as_bytes(),
    )?;
    put(
        &root.join("orphan_comments.ron"),
        to_ron(&b.orphan_comments)?.as_bytes(),
    )?;
    for t in &b.note_templates {
        put(
            &root.join(&t.path),
            b.note_template_bodies[&t.file_id].as_bytes(),
        )?;
    }
    put(
        &root.join("templates.ron"),
        to_ron(&b.note_templates)?.as_bytes(),
    )?;
    put(&root.join("statuses.ron"), to_ron(&b.statuses)?.as_bytes())?;
    for a in &b.assets {
        put(
            &root.join(&a.path),
            &b.asset_blobs[&a.content_hash].read().unwrap(),
        )?;
    }
    put(&root.join("assets.ron"), to_ron(&b.assets)?.as_bytes())?;
    prune(
        &root.join("assets"),
        &b.assets.iter().map(|a| name(&a.path)).collect(),
    )?;
    put(
        &root.join("resources.ron"),
        to_ron(&b.resources)?.as_bytes(),
    )?;
    let state = crate::lineage::state_fingerprint(b);
    let record = crate::lineage::Record::begin(&state, "2026-12-01T00:00:00Z");
    put(&root.join("lineage.ron"), to_ron(&record)?.as_bytes())?;

    let binders = root.join("binders");
    let mut texts: Vec<BTreeSet<String>> = Vec::new();
    let mut lists: Vec<(String, ItemsFile)> = Vec::new();
    for (index, bb) in b.binders.iter().enumerate() {
        let mut names = BTreeSet::new();
        for it in &bb.items {
            for pr in &it.item.prose_refs {
                put(&root.join(&pr.path), it.prose[&pr.file_id].as_bytes())?;
                names.insert(name(&pr.path));
                if let Some(list) = it.comments.get(&pr.file_id) {
                    let file = comments_file_name(&pr.path);
                    put(&root.join(&file), to_ron(list)?.as_bytes())?;
                    names.insert(name(&file));
                }
            }
        }
        texts.push(names);
        lists.push((
            crate::binder_dir_name(index, &bb.binder.name),
            ItemsFile {
                binder: bb.binder.clone(),
                items: bb.items.iter().map(|it| it.item.clone()).collect(),
                moving_out: Vec::new(),
            },
        ));
    }

    let home: HashMap<Uuid, usize> = lists
        .iter()
        .enumerate()
        .flat_map(|(at, (_, list))| list.items.iter().map(move |i| (i.uid, at)))
        .collect();
    let mut disk: BTreeMap<String, ItemsFile> = BTreeMap::new();
    for entry in std::fs::read_dir(&binders).into_iter().flatten().flatten() {
        let folder = entry.file_name().into_string().unwrap();
        if let Ok(text) = std::fs::read_to_string(entry.path().join("items.ron"))
            && !folder.starts_with('.')
        {
            disk.insert(folder, ron::from_str(&text)?);
        }
    }
    for (folder, old) in &mut disk {
        let moving: Vec<Uuid> = old
            .items
            .iter()
            .map(|i| i.uid)
            .filter(|uid| {
                home.get(uid)
                    .is_some_and(|to| lists[*to].1.binder.uid != old.binder.uid)
            })
            .collect();
        if !moving.is_empty() {
            old.moving_out = moving;
            put(
                &binders.join(folder).join("items.ron"),
                to_ron(old)?.as_bytes(),
            )?;
        }
    }
    let mut again = Vec::new();
    for (index, (folder, list)) in lists.iter().enumerate() {
        let out: Vec<BinderItemFile> = disk
            .values()
            .filter(|old| old.binder.uid == list.binder.uid)
            .flat_map(|old| &old.items)
            .filter(|i| home.get(&i.uid).is_some_and(|to| *to != index))
            .cloned()
            .collect();
        let mut first = list.clone();
        first.moving_out = out.iter().map(|i| i.uid).collect();
        if !out.is_empty() {
            again.push(index);
        }
        first.items.extend(out);
        if let Some(old) = disk.get(folder)
            && old.binder.uid != list.binder.uid
        {
            let aside = binders.join(set_aside_name(std::ffi::OsStr::new(folder)));
            put(&aside.join("items.ron"), to_ron(old)?.as_bytes())?;
        }
        put(
            &binders.join(folder).join("items.ron"),
            to_ron(&first)?.as_bytes(),
        )?;
    }
    for index in again {
        let (folder, list) = &lists[index];
        put(
            &binders.join(folder).join("items.ron"),
            to_ron(list)?.as_bytes(),
        )?;
    }
    put(&root.join("project.skrib"), to_ron(&b.manifest)?.as_bytes())?;
    for ((folder, _), names) in lists.iter().zip(&texts) {
        prune(&binders.join(folder).join("text"), names)?;
    }
    prune(
        &binders,
        &lists.iter().map(|(folder, _)| folder.clone()).collect(),
    )?;
    seal(SealState::Complete)
}

/// What such a folder still says for certain: every item, once, in a binder it was in
/// or was going to, with its words and its remarks. What an item refers to in another
/// file is not held: those builds wrote it under a number nothing explains any more.
fn check_words(got: &WorkBundle, old: &WorkBundle, new: &WorkBundle, when: &str) {
    // A binder the save was adding can be there before its time, for what moved into it.
    let known = order(old);
    let mut kept = order(got);
    if kept != order(new) {
        kept.retain(|id| known.contains(id));
        assert_eq!(kept, known, "{when}: the binders");
    }
    let (is, was, will) = (facts(got), facts(old), facts(new));
    for id in was.keys().filter(|id| will.contains_key(id)) {
        assert!(is.contains_key(id), "{when}: the item {id} is lost");
    }
    for (id, is) in &is {
        let sides: Vec<&Facts> = [was.get(id), will.get(id)].into_iter().flatten().collect();
        assert!(!sides.is_empty(), "{when}: the item {id} is from nowhere");
        assert!(
            sides.iter().any(|side| side.binder == is.binder),
            "{when}: {id} is in another binder"
        );
        assert!(
            sides.iter().any(|side| side.texts.len() == is.texts.len()),
            "{when}: {id} has not all its texts"
        );
        for (role, text) in &is.texts {
            assert!(
                sides.iter().any(|side| side.texts.get(role) == Some(text)),
                "{when}: a text of {id}"
            );
        }
        assert!(
            sides
                .iter()
                .any(|side| side.links["comments"] == is.links["comments"]),
            "{when}: the remarks of {id}"
        );
    }
}

/// Each kind of thing `got` attaches wrongly or not at all, against what the project was
/// and what the save was making of it, is among the `doubtful`.
fn check_links(
    got: &WorkBundle,
    old: &WorkBundle,
    new: &WorkBundle,
    doubtful: &[Links],
    when: &str,
) {
    let (is, was, will) = (facts(got), facts(old), facts(new));
    let kind = |link: &str| match link {
        "tags" => Links::Tags,
        "status" => Links::Statuses,
        "cover" => Links::Covers,
        "resources" => Links::Resources,
        _ => Links::References,
    };
    let known: BTreeSet<Uuid> = is.keys().copied().collect();
    let there = |link: &str, name: &String| match kind(link) {
        // Something that refers to an item in no list any more, or not yet in one.
        Links::References => Uuid::parse_str(name).is_ok_and(|uid| known.contains(&uid)),
        _ => true,
    };
    for (id, is) in &is {
        let sides: Vec<&Facts> = [was.get(id), will.get(id)].into_iter().flatten().collect();
        for (link, names) in is.links.iter().filter(|(link, _)| **link != "comments") {
            if doubtful.contains(&kind(link)) {
                continue;
            }
            let sides: Vec<BTreeSet<&String>> = sides
                .iter()
                .map(|side| side.links[link].iter().filter(|n| there(link, n)).collect())
                .collect();
            let names: BTreeSet<&String> = names.iter().collect();
            assert!(
                sides.contains(&names),
                "{when}: {link} of {id} are {names:?}, not {sides:?}, and only {doubtful:?} \
                 are said to be doubtful"
            );
        }
    }
    // Everything trashed can be seen in the trash, and brought back from it.
    let binned: BTreeSet<u64> = got
        .trash_infos
        .iter()
        .filter_map(|t| t.trashed_binder_item)
        .collect();
    let inactive: BTreeSet<u64> = items_of(got)
        .filter(|it| !it.item.activated)
        .map(|it| it.item.file_id)
        .collect();
    assert_eq!(binned, inactive, "{when}: the trash");
    assert_eq!(got.trash_infos.len(), inactive.len(), "{when}: the trash");
    let title = |b: &WorkBundle, id: Option<u64>| {
        let item = items_of(b).find(|it| Some(it.item.file_id) == id);
        item.map(|it| it.item.uid)
    };
    let goal = |b: &WorkBundle| title(b, b.paces[0].book_item);
    if !doubtful.contains(&Links::Goals) {
        assert!(
            [goal(old), goal(new)].contains(&goal(got)),
            "{when}: the goals"
        );
    }
    let words = |b: &WorkBundle| {
        let rows = b.progress_snapshots.iter();
        rows.flat_map(|s| s.book_item_ids.iter().map(|id| title(b, Some(*id))))
            .collect::<Vec<_>>()
    };
    if !doubtful.contains(&Links::Progress) {
        assert!(
            [words(old), words(new)].contains(&words(got)),
            "{when}: the progress"
        );
    }
}

/// `old` on disk as a 3.7.1 left it whole, `edits` saved over it by a 3.7.1 stopped after
/// each of its changes, then opened and saved by this build.
///
/// Returns how many stops left something doubtful, of how many.
fn stop_an_earlier_build(turned: bool, base: u64, sealed: bool, edits: &[Edit]) -> (usize, usize) {
    let doubted = std::sync::atomic::AtomicUsize::new(0);
    let mut stops = 0;
    for (name, edit) in edits {
        let scene = Scene::new();
        let old = left_by_an_earlier_build(&scene.before, turned, sealed);
        let new = edited(&scene.before, base, *edit);
        let saved = Seen::default();
        stops += each_stop(
            &scene.before,
            |root| earlier_save(root, &new, sealed),
            |root, steps, _| {
                let when = format!("{name}, from {base}, 3.7.1 stopped after {steps}");
                let got = read(root, &when);
                check_words(&got, &old, &new, &when);
                let doubtful = doubtful_links(root);
                // Without a seal, only where the two numberings have no number in common is
                // every mix of them seen.
                if sealed || base >= 50 {
                    check_links(&got, &old, &new, &doubtful, &when);
                }
                if !doubtful.is_empty() {
                    doubted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                if !saved.first_time_with_these_lists(root) {
                    return;
                }
                let mut got = reopened(&got, 3);
                settle_lists(&mut got);
                save(root, &got).unwrap();
                assert_eq!(
                    content_fingerprint(&read(root, &when)),
                    content_fingerprint(&got),
                    "{when}, then saved"
                );
                assert_tidy(root, &got, &when);
                assert_eq!(doubtful_links(root), [], "{when}, then saved");
            },
        );
    }
    (doubted.into_inner(), stops)
}

/// [`on_disk`], written by an earlier build.
fn left_by_an_earlier_build(root: &Path, turned: bool, sealed: bool) -> WorkBundle {
    let old = on_disk(root, turned);
    std::fs::remove_dir_all(root).unwrap();
    std::fs::create_dir_all(root).unwrap();
    earlier_save(root, &old, sealed).unwrap();
    old
}

#[test]
fn a_folder_an_earlier_build_left_half_written_opens() {
    for (turned, base) in [(false, 1), (false, 50), (true, 0)] {
        let (doubted, stops) = stop_an_earlier_build(turned, base, true, EDITS);
        // Nothing more is said than has to be: past the last text, the project is known to
        // be the very one the save was writing.
        assert!(doubted < stops * 3 / 4, "{doubted} of {stops}");
    }
}

/// A project of an older format a 3.7.1 was saving for the first time when it stopped:
/// what it wrote is as today, the rest as it was, and only the seal tells which.
#[test]
fn an_old_format_an_earlier_build_left_half_written_can_be_mended() {
    for version in [2, 3, 9, 11, 12] {
        for (name, edit) in some_edits(&["a text", "a binder added, an item moved into it"]) {
            // The items of format 2 have no uid. One a 3.7.1 took out of its old binder's
            // list is not known again in the list of a binder no manifest names yet.
            if version == 2 && *name != "a text" {
                continue;
            }
            let scene = Scene::new();
            let old = on_disk_in_format(&scene.before, version);
            let new = edited_from(&old, 1, *edit);
            let seen = Seen::default();
            each_stop(
                &scene.before,
                |root| earlier_save(root, &new, true),
                |first, steps, _| {
                    let when = format!("{name} over format {version}, stopped after {steps}");
                    let got = read(first, &when);
                    check_turned_once(&got, &when);
                    check_words(&got, &old, &new, &when);
                    let doubtful = doubtful_links(first);
                    check_links(&got, &old, &new, &doubtful, &when);
                    if steps % 3 != 0 || !seen.first_time_with_these_lists(first) {
                        return;
                    }
                    let mut next = reopened(&got, 1);
                    settle_lists(&mut next);
                    each_stop(
                        first,
                        |root| save(root, &next),
                        |root, more, _| {
                            let when = format!("{when}, then after {more}");
                            let now = read(root, &when);
                            check_turned_once(&now, &when);
                            check(&now, &[&got, &next], true, &when);
                        },
                    );
                },
            );
        }
    }
}

type Session = fn(&mut WorkBundle);

/// What an earlier session did, which leaves numbers the next one does not give again.
const EARLIER: &[(&str, Session)] = &[
    ("a tag and a status deleted", |b| {
        let (tag, status) = (b.tags.remove(0).file_id, b.statuses.remove(0).file_id);
        for it in b.binders.iter_mut().flat_map(|bb| &mut bb.items) {
            it.item.tag_ids.retain(|id| *id != tag);
            it.item.status_id = it.item.status_id.filter(|id| *id != status);
        }
    }),
    ("the binders turned round", |b| b.binders.reverse()),
    ("the items turned round", |b| {
        for bb in &mut b.binders {
            bb.items.reverse();
        }
    }),
];

/// A project with several tags and statuses, each item with others than its neighbours,
/// that a 3.7.1 saved after a session of `EARLIER`, and one of these sessions more cut
/// short by the next 3.7.1: nothing is attached wrongly without being said, and no tag and
/// no status is even doubtful as long as the writer left those alone.
#[test]
fn what_an_earlier_build_half_renumbered_is_known_again_or_said() {
    for (before, earlier) in EARLIER {
        for (name, edit) in some_edits(&[
            "nothing",
            "a text",
            "the order of the binders turned round",
            "an item trashed, another brought back",
        ]) {
            let mut old = reopened(&book(), 0);
            let (tag, status) = (old.tags[0].clone(), old.statuses[0].clone());
            old.tags.clear();
            old.statuses.clear();
            for n in 1..=4 {
                let mut tag = tag.clone();
                (tag.file_id, tag.uid) = (n, uid(0x7A60 + n as u128));
                (tag.creates_in, tag.note_template) = (None, None);
                tag.name = format!("Tag {n}");
                old.tags.push(tag);
                let mut status = status.clone();
                (status.file_id, status.uid) = (n, uid(0x57A0 + n as u128));
                status.name = format!("Status {n}");
                old.statuses.push(status);
            }
            let items = old.binders.iter_mut().flat_map(|bb| &mut bb.items);
            for (at, it) in items.enumerate() {
                it.item.tag_ids = vec![1 + at as u64 % 4, 1 + (at as u64 + 1) % 4];
                it.item.status_id = Some(1 + at as u64 % 4);
            }
            earlier(&mut old);
            settle_lists(&mut old);
            let scene = Scene::new();
            std::fs::create_dir_all(&scene.before).unwrap();
            earlier_save(&scene.before, &old, true).unwrap();
            let new = edited(&scene.before, 0, *edit);
            let seen = Seen::default();
            each_stop(
                &scene.before,
                |root| earlier_save(root, &new, true),
                |first, steps, _| {
                    let when = format!("{before}, then {name}, stopped after {steps}");
                    let got = read(first, &when);
                    check_words(&got, &old, &new, &when);
                    let doubtful = doubtful_links(first);
                    check_links(&got, &old, &new, &doubtful, &when);
                    for sure in [Links::Tags, Links::Statuses, Links::Covers] {
                        assert!(!doubtful.contains(&sure), "{when}: {doubtful:?}");
                    }
                    // The save that sets it right, stopped anywhere, leaves what was read,
                    // and says what was said until every number is right.
                    if steps % 3 != 0 || !seen.first_time_with_these_lists(first) {
                        return;
                    }
                    let mut next = reopened(&got, 1);
                    settle_lists(&mut next);
                    each_stop(
                        first,
                        |root| save(root, &next),
                        |root, more, _| {
                            let when = format!("{when}, then after {more}");
                            check(&read(root, &when), &[&got, &next], true, &when);
                            let still = doubtful_links(root);
                            assert!(still == doubtful || still.is_empty(), "{when}: {still:?}");
                        },
                    );
                },
            );
        }
    }
}

/// A session of an earlier build, then one whose save was cut short and left lists over.
/// The writer accepts the folder, so these are kept, and the save that mends it is stopped
/// anywhere: a list kept is never read in place of the binder's own, and what it tells of
/// the numbers there were is not lost, so that every item is where the writer was shown it,
/// with all it refers to.
#[test]
fn a_list_accepted_as_left_over_is_not_read_while_the_folder_is_mended() {
    let dated = |b: &mut WorkBundle, day: &str| {
        let notes = at(b, NOTES);
        b.binders[notes].binder.updated_at = format!("2026-12-{day}T00:00:00Z");
    };
    type Session<'a> = &'a dyn Fn(&mut WorkBundle);
    let all_of_it = some_edits(&["all of it"])[0].1;
    let sessions: [(&str, Session, Session); 5] = [
        // Undoing gives the binder its older date back.
        (
            "a rename undone, an item moved in",
            &|b| {
                rename(b, NOTES, "Zzz");
                dated(b, "20");
            },
            &|b| {
                rename(b, NOTES, "Notes");
                dated(b, "10");
                move_item(b, MANUSCRIPT, NOTES);
            },
        ),
        (
            "the binders turned round, then one renamed and an item moved in",
            &|b| b.binders.reverse(),
            &|b| {
                rename(b, NOTES, "People");
                move_item(b, MANUSCRIPT, NOTES);
            },
        ),
        (
            "an item moved, then a binder deleted",
            &|b| move_item(b, MANUSCRIPT, OTHER_NOTES),
            &|b| delete(b, NOTES),
        ),
        ("the first binder deleted", &|_| {}, &|b| {
            delete(b, MANUSCRIPT)
        }),
        (
            "two binders swapped, then all of it",
            &|b| b.binders.swap(1, 2),
            &all_of_it,
        ),
    ];
    // This one leaves nothing over but lists set aside.
    let swapped: (&str, Session, Session) = ("two binders of one name swapped", &|_| {}, &|b| {
        b.binders.swap(1, 2)
    });
    for (name, first, second) in sessions.into_iter().chain([swapped]) {
        let scene = Scene::new();
        let mut before = reopened(&on_disk(&scene.before, false), 0);
        first(&mut before);
        settle_lists(&mut before);
        earlier_save(&scene.before, &before, true).unwrap();
        let mut new = reopened(&read(&scene.before, name), 1);
        second(&mut new);
        settle_lists(&mut new);
        let (seen, left_over) = (Seen::default(), std::sync::atomic::AtomicUsize::new(0));
        each_stop(
            &scene.before,
            |root| earlier_save(root, &new, true),
            |first, steps, _| {
                if !seen.first_time_with_these_lists(first) {
                    return;
                }
                let when = format!("{name}: 3.7.1 stopped after {steps}");
                let got = read(first, &when);
                let doubtful = doubtful_links(first);
                let kept: BTreeSet<String> = crate::plan_removals(first, &got)
                    .unwrap()
                    .into_iter()
                    .collect();
                if kept.iter().any(|rel| rel.ends_with("/items.ron")) {
                    left_over.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                let mut next = reopened(&got, 1);
                settle_lists(&mut next);
                each_stop(
                    first,
                    |root| {
                        let mut terms = terms(root);
                        terms.unnamed = kept.clone();
                        write_folder_checked(root, &next, &mut terms)
                    },
                    |root, more, _| {
                        let when = format!("{when}, this build after {more}");
                        check(&read(root, &when), &[&got, &next], true, &when);
                        let still = doubtful_links(root);
                        assert!(still == doubtful || still.is_empty(), "{when}: {still:?}");
                    },
                );
            },
        );
        assert_eq!(left_over.into_inner() > 0, name != swapped.0, "{name}");
    }
}

/// A binder's folder renamed by hand, or a second one at the same place, tells no place:
/// the list still as it was says which binder the manifest's number is.
#[test]
fn an_earlier_build_stopped_over_folders_named_by_hand_swaps_no_binders() {
    for name in ["my notes", "01-notes"] {
        for (what, edit) in some_edits(&["nothing", "the order of the binders turned round"]) {
            let scene = Scene::new();
            let mut old = left_by_an_earlier_build(&scene.before, true, true);
            let binders = scene.before.join("binders");
            std::fs::rename(binders.join("02-notes"), binders.join(name)).unwrap();
            let list = binders.join(name).join("items.ron");
            let text = std::fs::read_to_string(&list).unwrap();
            std::fs::write(
                &list,
                text.replace("binders/02-notes/", &format!("binders/{name}/")),
            )
            .unwrap();
            old = {
                let read = read(&scene.before, name);
                assert_eq!(order(&read), order(&old));
                read
            };
            let new = edited(&scene.before, 0, *edit);
            each_stop(
                &scene.before,
                |root| earlier_save(root, &new, true),
                |root, steps, _| {
                    let when = format!("{name}: {what}, stopped after {steps}");
                    let got = read(root, &when);
                    check_words(&got, &old, &new, &when);
                    check_links(&got, &old, &new, &doubtful_links(root), &when);
                },
            );
        }
    }
}

/// The same from a build that wrote no seal, for a save that left the binders as they
/// were, which is nearly every save: the names of the folders then say enough.
#[test]
fn a_folder_left_half_written_without_a_seal_opens() {
    for base in [1, 50] {
        stop_an_earlier_build(false, base, false, &EDITS[..2]);
    }
}

/// The save over such a folder can itself be stopped anywhere.
#[test]
fn the_save_that_mends_a_half_written_folder_can_stop_anywhere() {
    for (name, edit) in some_edits(&[
        "nothing",
        "two binders of one name swapped, items moved both ways",
        "all of it",
    ]) {
        let scene = Scene::new();
        let old = left_by_an_earlier_build(&scene.before, true, true);
        let new = edited(&scene.before, 0, *edit);
        let (seen, looked) = (Seen::default(), Seen::default());
        each_stop(
            &scene.before,
            |root| earlier_save(root, &new, true),
            |first, steps, _| {
                if !seen.first_time_with_these_lists(first) {
                    return;
                }
                let mut got = reopened(&read(first, name), 1);
                settle_lists(&mut got);
                each_stop(
                    first,
                    |root| save(root, &got),
                    |root, more, _| {
                        if !looked.first_time(root) {
                            return;
                        }
                        let when =
                            format!("{name}, 3.7.1 stopped after {steps}, this build after {more}");
                        check_words(&read(root, &when), &old, &new, &when);
                    },
                );
            },
        );
    }
}
