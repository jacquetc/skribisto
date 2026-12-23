// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Whole exchanges between two ends on loopback, each on real projects: a host
//! (`prepare`, `await_peer`, `serve`, `reply`, `close`) and a guest (`join`), each
//! with its own private state and scratch folder.
//!
//! A `Desk` is one computer's project, opened in its own store. The sessions of
//! this process are one list, so the tests here run one at a time.

use common::database::db_context::DbContext;
use common::entities::ContentRole;
use common::event::EventHub;
use common::long_operation::{
    LongOperationManager, OperationError, OperationProgress, OperationStatus, is_past_no_return,
};
use copy_management::{
    AnalyzeCopyMergeDto, ApplyCopyMergeDto, CopyMergeAnalysis, CopyMergeOutcome,
    ReplaceWithCopyDto, ReplaceWithCopyOutcome, WriteSharedCopyDto,
};
use device_link::{AddressPolicy, ManualClock, SystemClock};
use link_management::link_management_controller as links;
use link_management::linking::{self, Setup};
use link_management::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;
use work_management::work_management_controller as works;
use work_management::{LoadWorkDto, NewWorkDto, NewWorkTemplate, SaveWorkDto, disk_baseline};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    let held = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    skrib_format::scratch::set_root(scratch_root()).unwrap();
    // A test that failed may have left its session open: nothing of it reaches the
    // next one.
    for id in linking::open_session_ids() {
        let _ = linking::close(&CloseLinkDto { session_id: id });
    }
    held
}

/// The folder every read and write of a project in these tests unpacks in
/// (`skrib_format::scratch`), this process's own, so a test can make it unwritable
/// for a while.
fn scratch_root() -> &'static Path {
    static ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| tempfile::tempdir().unwrap()).path()
}

fn s(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

fn quiet() -> impl Fn(OperationProgress) + Send {
    |_| {}
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// The next message on `channel` that says something: on a slow computer the other
/// side also says that it is still there.
fn heard(channel: &mut device_link::Channel, waiting_for: &'static str) -> device_link::Message {
    loop {
        match channel
            .recv(&never(), device_link::Wait::Idle, waiting_for)
            .unwrap()
        {
            device_link::Message::Judging => {}
            said => return said,
        }
    }
}

fn finished(mgr: &LongOperationManager, id: &str) -> Result<(), String> {
    assert!(mgr.wait_for_operation(id, Some(Duration::from_secs(120))));
    match mgr.get_operation_status(id) {
        Some(OperationStatus::Completed) => Ok(()),
        Some(OperationStatus::Failed(e)) => Err(e),
        other => Err(format!("{other:?}")),
    }
}

struct Desk {
    db: DbContext,
    hub: Arc<EventHub>,
    path: PathBuf,
}

impl Desk {
    fn with(path: &Path) -> Self {
        Desk {
            db: DbContext::new().unwrap(),
            hub: Arc::new(EventHub::new()),
            path: path.to_path_buf(),
        }
    }

    fn create(path: &Path) -> Self {
        let desk = Desk::with(path);
        works::new_work(
            &desk.db,
            &desk.hub,
            &NewWorkDto {
                goal_unit: Default::default(),
                file_name: s(path),
                title: String::new(),
                is_folder: false,
                template_kind: NewWorkTemplate::Novel,
                labels: [
                    "Manuscript",
                    "Notes",
                    "Research",
                    "Notebook",
                    "",
                    "",
                    "Note",
                    "Front matter",
                    "Back matter",
                    "Characters",
                    "Places",
                ]
                .iter()
                .map(|l| l.to_string())
                .collect(),
                language: vec!["en-US".to_string()],
                author_name: String::new(),
                chapter_scene_mode: false,
                paratext_front: Vec::new(),
                paratext_back: Vec::new(),
                status_names: Vec::new(),
                status_ladder: Default::default(),
            },
        )
        .expect("new_work");
        desk.save();
        desk
    }

    fn open(path: &Path) -> Self {
        let desk = Desk::with(path);
        works::load_work(
            &desk.db,
            &desk.hub,
            &LoadWorkDto {
                media_root: String::new(),
                file_name: s(path),
            },
        )
        .expect("load_work");
        desk
    }

    fn work_id(&self) -> u64 {
        *self
            .db
            .get_store()
            .works
            .read()
            .unwrap()
            .keys()
            .next()
            .unwrap()
    }

    fn save(&self) {
        let mut mgr = LongOperationManager::new();
        let id = works::save_work(
            &self.db,
            &self.hub,
            &mut mgr,
            &SaveWorkDto {
                media_root: String::new(),
                work_id: self.work_id(),
                file_name: String::new(),
                replace: String::new(),
                without_history: false,
            },
        )
        .unwrap();
        finished(&mgr, &id).expect("save");
        let saved = works::get_save_work_result(&mgr, &id).unwrap().unwrap();
        assert_eq!(saved.outcome, disk_baseline::OUTCOME_SAVED);
    }

    fn write_scene(&self, nth: usize, text: &str) {
        let store = self.db.get_store();
        let mut contents = store.contents.write().unwrap();
        let mut scenes: Vec<_> = contents
            .iter()
            .filter(|(_, c)| c.role == ContentRole::SceneText)
            .map(|(id, _)| *id)
            .collect();
        scenes.sort();
        let id = scenes[nth];
        let mut c = contents.get(&id).cloned().unwrap();
        c.data = format!("{text}\n");
        contents.insert(id, c);
    }

    /// A single-file copy of the open project at `to`, as an exchange offers it.
    fn share(&self, to: &Path) -> PathBuf {
        let mut mgr = LongOperationManager::new();
        let id = copy_management::copy_management_controller::write_shared_copy(
            &self.db,
            &self.hub,
            &mut mgr,
            &WriteSharedCopyDto {
                work_id: self.work_id(),
                file_name: s(to),
                replace: String::new(),
                media_root: String::new(),
                label: "exchange".into(),
            },
        )
        .unwrap();
        finished(&mgr, &id).expect("the copy");
        to.to_path_buf()
    }

    fn scene_texts(&self) -> Vec<String> {
        let store = self.db.get_store();
        let contents = store.contents.read().unwrap();
        let mut scenes: Vec<_> = contents
            .iter()
            .filter(|(_, c)| c.role == ContentRole::SceneText)
            .map(|(id, c)| (*id, c.data.clone()))
            .collect();
        scenes.sort();
        scenes.into_iter().map(|(_, d)| d).collect()
    }
}

/// One computer: its folder, its private state, its scratch folder.
#[derive(Clone)]
struct End {
    root: PathBuf,
    state: PathBuf,
    scratch: PathBuf,
}

impl End {
    fn at(root: PathBuf) -> Self {
        let state = root.join("state");
        let scratch = root.join("scratch");
        std::fs::create_dir_all(&scratch).unwrap();
        End {
            root,
            state,
            scratch,
        }
    }

    fn project(&self) -> PathBuf {
        self.root.join("Novel.skrib")
    }

    fn offer(&self, desk: &Desk) -> PathBuf {
        let to = self
            .scratch
            .join(format!("offer-{}.skrib", uuid::Uuid::new_v4().simple()));
        desk.share(&to)
    }

    fn received(&self) -> Vec<PathBuf> {
        std::fs::read_dir(&self.scratch)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().contains("received"))
            })
            .collect()
    }
}

/// A desk and a laptop, the laptop's project a copy of the desk's, opened there.
fn two_computers() -> (tempfile::TempDir, End, Desk, End, Desk) {
    let dir = tempfile::tempdir().unwrap();
    let host = End::at(dir.path().join("desk"));
    let guest = End::at(dir.path().join("laptop"));
    let here = Desk::create(&host.project());
    here.share(&guest.project());
    let there = Desk::open(&guest.project());
    (dir, host, here, guest, there)
}

fn on_loopback() -> Setup {
    Setup {
        policy: AddressPolicy::Loopback,
        clock: Arc::new(SystemClock),
    }
}

fn prepare(host: &End, setup: &Setup) -> PreparedLinkDto {
    linking::prepare_with(
        &PrepareLinkDto {
            label: "the desk".into(),
            state_dir: s(&host.state),
            allowed_addresses: Vec::new(),
        },
        setup,
    )
    .expect("prepare")
}

/// What a guest is handed for its two steps, reach_link then join_link.
#[derive(Clone, Debug, Default)]
struct GuestDto {
    payload: String,
    address: String,
    code: String,
    mine_path: String,
    label: String,
    scratch_dir: String,
    wait_secs: u64,
    state_dir: String,
}

impl GuestDto {
    fn reach(&self) -> ReachLinkDto {
        ReachLinkDto {
            payload: self.payload.clone(),
            address: self.address.clone(),
            code: self.code.clone(),
            label: self.label.clone(),
            state_dir: self.state_dir.clone(),
            mine_path: self.mine_path.clone(),
            scratch_dir: self.scratch_dir.clone(),
        }
    }

    fn join(&self, reached: &LinkReachedDto) -> JoinLinkDto {
        JoinLinkDto {
            session_id: reached.session_id.clone(),
            peer_key: reached.peer_key.clone(),
            scratch_dir: self.scratch_dir.clone(),
            wait_secs: self.wait_secs,
        }
    }
}

/// The guest's two steps, its writer saying yes to the host reached: reach_link
/// on `setup`, then join_link. `progress` and `cancel` reach both.
fn guest_join_with(
    dto: &GuestDto,
    setup: &Setup,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> anyhow::Result<LinkJoinedDto> {
    let reached = linking::reach_with(&dto.reach(), setup, progress, cancel)?;
    let joined = linking::join(&dto.join(&reached), progress, cancel);
    if joined.is_err() {
        // A join refused before it took the session leaves it open: the caller
        // closes it, which tells the host no.
        let _ = linking::close(&CloseLinkDto {
            session_id: reached.session_id.clone(),
        });
    }
    joined
}

fn join_dto(prepared: &PreparedLinkDto, guest: &End, mine: Option<&Path>) -> GuestDto {
    GuestDto {
        payload: prepared.payload.clone(),
        address: String::new(),
        code: String::new(),
        mine_path: mine.map(s).unwrap_or_default(),
        label: "the laptop".into(),
        scratch_dir: s(&guest.scratch),
        wait_secs: 60,
        state_dir: s(&guest.state),
    }
}

fn guest_joins(dto: GuestDto, setup: Setup) -> JoinHandle<anyhow::Result<LinkJoinedDto>> {
    std::thread::spawn(move || guest_join_with(&dto, &setup, &quiet(), &never()))
}

fn await_peer(prepared: &PreparedLinkDto) -> LinkPeerDto {
    linking::await_peer(
        &AwaitLinkPeerDto {
            session_id: prepared.session_id.clone(),
        },
        &quiet(),
        &never(),
    )
    .expect("a guest")
}

fn serve(
    prepared: &PreparedLinkDto,
    peer: &LinkPeerDto,
    host: &End,
    offered: &Path,
) -> anyhow::Result<LinkServedDto> {
    linking::serve(
        &ServeLinkDto {
            session_id: prepared.session_id.clone(),
            peer_key: peer.peer_key.clone(),
            offered_path: s(offered),
            scratch_dir: s(&host.scratch),
        },
        &quiet(),
        &never(),
    )
}

fn close(prepared: &PreparedLinkDto) -> CloseLinkOutcome {
    linking::close(&CloseLinkDto {
        session_id: prepared.session_id.clone(),
    })
    .unwrap()
    .outcome
}

/// One whole exchange: the host serves `offered`, the guest offers `mine`.
fn exchange(
    host: &End,
    offered: &Path,
    guest: &End,
    mine: Option<&Path>,
) -> (LinkServedDto, LinkJoinedDto) {
    let prepared = prepare(host, &on_loopback());
    let joining = guest_joins(join_dto(&prepared, guest, mine), on_loopback());
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, host, offered).expect("serve");
    let joined = joining.join().unwrap().expect("join");
    assert_eq!(
        close(&prepared),
        CloseLinkOutcome::NotOpen,
        "the exchange ended the session"
    );
    (served, joined)
}

fn replace(
    target: &Path,
    incoming: &str,
    mine_fp: &str,
    other_fp: &str,
    aside: &Path,
) -> ReplaceWithCopyOutcome {
    copy_management::copies::replace(
        &ReplaceWithCopyDto {
            target_path: s(target),
            incoming_path: incoming.to_string(),
            mine_fp: mine_fp.to_string(),
            other_fp: other_fp.to_string(),
            aside_dir: s(aside),
            replace: String::new(),
        },
        &quiet(),
        &never(),
    )
    .expect("replace")
    .outcome
}

// ── the four relations ───────────────────────────────────────────────────────

#[test]
fn identical_copies_are_not_sent() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let (served, joined) = exchange(
        &host,
        &host.offer(&here),
        &guest,
        Some(&guest.offer(&there)),
    );
    assert_eq!(served.outcome, ServeLinkOutcome::Identical);
    assert_eq!(served.relation, LinkRelation::Identical);
    assert_eq!(served.peer_label, "the laptop");
    assert_eq!(joined.outcome, JoinLinkOutcome::Identical);
    assert_eq!(joined.relation, JoinRelation::Identical);
    assert_eq!(joined.peer_label, "the desk");
    assert!(served.incoming_path.is_empty() && joined.incoming_path.is_empty());
    assert!(host.received().is_empty() && guest.received().is_empty());
}

/// The laptop wrote since: its copy comes to the desk, which puts it in place.
#[test]
fn the_guests_newer_copy_comes_to_the_host() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let (served, joined) = exchange(
        &host,
        &host.offer(&here),
        &guest,
        Some(&guest.offer(&there)),
    );
    assert_eq!(served.outcome, ServeLinkOutcome::Received);
    assert_eq!(served.relation, LinkRelation::OtherIsNewer);
    assert_eq!(joined.outcome, JoinLinkOutcome::SentMine);
    assert_eq!(joined.relation, JoinRelation::MineIsNewer);
    assert!(joined.incoming_path.is_empty() && guest.received().is_empty());

    let aside = dir.path().join("aside");
    let outcome = replace(
        &host.project(),
        &served.incoming_path,
        &served.mine_fp,
        &served.other_fp,
        &aside,
    );
    assert_eq!(outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(
        Desk::open(&host.project()).scene_texts()[0],
        "Written on the laptop.\n"
    );
}

/// The desk wrote since: its copy goes to the laptop, which puts it in place.
#[test]
fn the_hosts_newer_copy_goes_to_the_guest() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    let (served, joined) = exchange(
        &host,
        &host.offer(&here),
        &guest,
        Some(&guest.offer(&there)),
    );
    assert_eq!(served.outcome, ServeLinkOutcome::SentMine);
    assert_eq!(served.relation, LinkRelation::MineIsNewer);
    assert!(served.incoming_path.is_empty() && host.received().is_empty());
    assert_eq!(joined.outcome, JoinLinkOutcome::Received);
    assert_eq!(joined.relation, JoinRelation::OtherIsNewer);

    let aside = dir.path().join("aside");
    let outcome = replace(
        &guest.project(),
        &joined.incoming_path,
        &joined.mine_fp,
        &joined.other_fp,
        &aside,
    );
    assert_eq!(outcome, ReplaceWithCopyOutcome::Replaced);
    assert_eq!(
        Desk::open(&guest.project()).scene_texts()[0],
        "Written at the desk.\n"
    );
}

/// The result of a merge on `host`'s project: analyze, apply with each conflict's
/// default, the project rewritten in place.
fn merge_on_host(project: &Path, incoming: &str, aside: &Path) {
    let plan = copy_management::merging::analyze(
        &AnalyzeCopyMergeDto {
            mine_path: s(project),
            other_path: incoming.to_string(),
        },
        &quiet(),
        &never(),
    )
    .unwrap();
    assert_eq!(plan.outcome, CopyMergeAnalysis::Ready);
    let mut dto = ApplyCopyMergeDto {
        mine_path: s(project),
        other_path: incoming.to_string(),
        plan_fingerprint: plan.plan_fingerprint.clone(),
        aside_dir: s(aside),
        ..Default::default()
    };
    for (key, default) in plan.conflict_keys.iter().zip(&plan.conflict_defaults) {
        dto.choice_keys.push(key.clone());
        dto.choices.push(if default.is_empty() {
            "both".into()
        } else {
            default.clone()
        });
    }
    let merged = copy_management::merging::apply(&dto, &quiet(), &never()).unwrap();
    assert_eq!(merged.outcome, CopyMergeOutcome::Merged);
}

/// Both wrote: the laptop's copy comes, the desk merges, and the result goes back
/// and is a plain "newer" on the laptop.
#[test]
fn both_changed_the_host_merges_and_replies_with_the_result() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.outcome, ServeLinkOutcome::Received);
    assert_eq!(served.relation, LinkRelation::BothChanged);
    assert!(Path::new(&served.incoming_path).is_file());

    let aside = dir.path().join("aside");
    merge_on_host(&host.project(), &served.incoming_path, &aside);
    let result = host.offer(&Desk::open(&host.project()));
    let replied = linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: s(&result),
        },
        &quiet(),
        &never(),
    )
    .unwrap();
    assert_eq!(replied.outcome, ReplyLinkOutcome::Sent);
    let joined = joining.join().unwrap().unwrap();
    assert_eq!(joined.outcome, JoinLinkOutcome::Received);
    assert_eq!(joined.relation, JoinRelation::OtherIsNewer);
    let outcome = replace(
        &guest.project(),
        &joined.incoming_path,
        &joined.mine_fp,
        &joined.other_fp,
        &aside,
    );
    assert_eq!(outcome, ReplaceWithCopyOutcome::Replaced);
    let texts = Desk::open(&guest.project()).scene_texts();
    assert_eq!(texts[0], "Written at the desk.\n");
    assert_eq!(texts[1], "Written on the laptop.\n");
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);
}

/// Both wrote, and the desk's writer keeps the two apart: nothing goes back.
#[test]
fn both_changed_and_no_result_is_said_as_such() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    let replied = linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: String::new(),
        },
        &quiet(),
        &never(),
    )
    .unwrap();
    assert_eq!(replied.outcome, ReplyLinkOutcome::NothingSent);
    let joined = joining.join().unwrap().unwrap();
    assert_eq!(joined.outcome, JoinLinkOutcome::NoResult);
    assert_eq!(joined.relation, JoinRelation::BothChanged);
    assert!(guest.received().is_empty());
}

/// A device with no copy yet takes the host's as its first.
#[test]
fn a_guest_with_no_copy_takes_the_hosts() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, _there) = two_computers();
    let (served, joined) = exchange(&host, &host.offer(&here), &guest, None);
    assert_eq!(served.outcome, ServeLinkOutcome::SentMine);
    assert_eq!(served.relation, LinkRelation::None);
    assert_eq!(joined.outcome, JoinLinkOutcome::Received);
    assert_eq!(joined.relation, JoinRelation::None);
    assert!(skrib_format::read_bundle(&joined.incoming_path).is_ok());
}

#[test]
fn copies_of_two_projects_are_not_sent() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, _there) = two_computers();
    let other = Desk::create(&dir.path().join("Other.skrib"));
    let (served, joined) = exchange(
        &host,
        &host.offer(&here),
        &guest,
        Some(&guest.offer(&other)),
    );
    assert_eq!(served.outcome, ServeLinkOutcome::DifferentProject);
    assert_eq!(joined.outcome, JoinLinkOutcome::DifferentProject);
    assert!(host.received().is_empty() && guest.received().is_empty());
}

/// The typed code path, at the level of the use cases.
#[test]
fn a_guest_with_the_typed_code_exchanges() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let mut dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    dto.payload.clear();
    dto.address = format!("{}:{}", prepared.addresses[0], prepared.port);
    dto.code = prepared.typed_code.to_lowercase();
    let joining = guest_joins(dto, on_loopback());
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.relation, LinkRelation::OtherIsNewer);
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::SentMine
    );
}

// ── the writer's yes ─────────────────────────────────────────────────────────

/// Nothing is sent under a key that is not the guest's; the guest still waits, and
/// the right key goes ahead.
#[test]
fn nothing_is_sent_before_the_writer_says_yes_to_that_guest() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let offered = host.offer(&here);
    // Before any guest.
    let early = serve(
        &prepared,
        &LinkPeerDto {
            peer_key: "00".repeat(32),
            ..Default::default()
        },
        &host,
        &offered,
    )
    .unwrap_err()
    .to_string();
    assert!(
        common::refusal_tags::opens(&early, WRONG_STEP_TAG),
        "{early}"
    );
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    assert!(!peer.peer_known);
    for wrong in [String::new(), "00".repeat(32)] {
        let forged = LinkPeerDto {
            peer_key: wrong,
            ..peer.clone()
        };
        let e = serve(&prepared, &forged, &host, &offered)
            .unwrap_err()
            .to_string();
        assert_eq!(
            common::refusal_tags::path_after(&e, NOT_CONFIRMED_TAG).as_deref(),
            Some(prepared.session_id.as_str()),
            "{e}"
        );
    }
    let served = serve(&prepared, &peer, &host, &offered).unwrap();
    assert_eq!(served.outcome, ServeLinkOutcome::Identical);
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::Identical
    );
}

/// The writer says no: closing the session tells the waiting guest.
#[test]
fn the_host_saying_no_is_a_declined_exchange() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    await_peer(&prepared);
    assert_eq!(close(&prepared), CloseLinkOutcome::Closed);
    let joined = joining.join().unwrap().unwrap();
    assert_eq!(joined.outcome, JoinLinkOutcome::Declined);
    assert_eq!(joined.peer_label, "the desk");
    assert!(guest.received().is_empty());
}

/// A device exchanged with is known the next time, under the label it gave; once
/// forgotten it is not.
#[test]
fn a_known_device_is_recognised_and_a_forgotten_one_is_not() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let mine = guest.offer(&there);
    let offered = host.offer(&here);
    let round = || {
        let prepared = prepare(&host, &on_loopback());
        let joining = guest_joins(join_dto(&prepared, &guest, Some(&mine)), on_loopback());
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &offered).unwrap();
        assert_eq!(served.peer_known, peer.peer_known);
        (peer, joining.join().unwrap().unwrap())
    };
    let (first, joined) = round();
    assert!(!first.peer_known && first.peer_known_as.is_empty());
    assert!(!joined.peer_known);

    let (second, joined) = round();
    assert!(second.peer_known);
    assert_eq!(second.peer_known_as, "the laptop");
    assert_eq!(
        second.peer_key, first.peer_key,
        "the same device, the same key"
    );
    assert!(joined.peer_known);

    let listed = linking::list_paired(&ListPairedDevicesDto {
        state_dir: s(&host.state),
    })
    .unwrap();
    assert_eq!(listed.keys, vec![first.peer_key.clone()]);
    assert_eq!(listed.labels, vec!["the laptop".to_string()]);
    let forgotten = linking::forget_paired(&ForgetPairedDeviceDto {
        state_dir: s(&host.state),
        key: first.peer_key.clone(),
    })
    .unwrap();
    assert_eq!(forgotten.outcome, ForgetPairedDeviceOutcome::Forgotten);
    let again = linking::forget_paired(&ForgetPairedDeviceDto {
        state_dir: s(&host.state),
        key: first.peer_key.clone(),
    })
    .unwrap();
    assert_eq!(again.outcome, ForgetPairedDeviceOutcome::NotKnown);

    let (third, joined) = round();
    assert!(!third.peer_known);
    assert!(joined.peer_known, "the laptop still knows the desk");
}

// ── what can go wrong ────────────────────────────────────────────────────────

/// An archive that is no project's (a member that would land outside its folder)
/// from a device that pretends to be a guest: read as any project from elsewhere,
/// refused, removed, never handed over, and nothing of it lands outside.
#[test]
fn a_hostile_archive_from_the_peer_is_never_handed_over() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, there) = two_computers();
    // The guest's real copy, with one member more, named to climb out.
    let honest = guest.offer(&there);
    let hostile = dir.path().join("hostile.skrib");
    {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&honest).unwrap()).unwrap();
        let mut out = zip::ZipWriter::new(std::fs::File::create(&hostile).unwrap());
        for i in 0..archive.len() {
            let mut member = archive.by_index(i).unwrap();
            let name = member.name().unwrap().to_string();
            out.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::copy(&mut member, &mut out).unwrap();
        }
        out.start_file(
            "../../escaped.txt",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        std::io::Write::write_all(&mut out, b"out of the folder").unwrap();
        out.finish().unwrap();
    }
    let unique_id = skrib_format::peek_manifest(&s(&honest))
        .unwrap()
        .work
        .unique_id;
    let size = std::fs::metadata(&hostile).unwrap().len();

    let prepared = prepare(&host, &on_loopback());
    let payload = prepared.payload.clone();
    let pretender = std::thread::spawn(move || {
        let keys = device_link::state::DeviceKeys::generate().unwrap();
        let target = device_link::JoinTarget::scanned(&payload).unwrap();
        let mut ch = device_link::join(
            &device_link::JoinConfig {
                target: &target,
                keys: &keys,
                label: "a guest",
                policy: AddressPolicy::Loopback,
                clock: Arc::new(SystemClock),
            },
            &never(),
        )
        .unwrap();
        // Its writer says yes to the host it reached.
        ch.answer(true, &never()).unwrap();
        assert!(matches!(
            heard(&mut ch, "yes"),
            device_link::Message::Decision(_)
        ));
        assert!(matches!(
            heard(&mut ch, "offer"),
            device_link::Message::Offer(_)
        ));
        ch.send(
            &device_link::Message::Offer(device_link::Offer {
                copy: Some(device_link::CopyFacts {
                    size,
                    state_fp: "not the host's".into(),
                    unique_id,
                }),
            }),
            &never(),
        )
        .unwrap();
        ch.send_file(&hostile, size, &never(), &|_, _| {}).unwrap();
        heard(&mut ch, "verdict")
    });
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.outcome, ServeLinkOutcome::ReceivedUnreadable);
    assert_eq!(served.relation, LinkRelation::OtherUnreadable);
    assert!(served.incoming_path.is_empty());
    assert!(host.received().is_empty(), "{:?}", host.received());
    let verdict = pretender.join().unwrap();
    assert_eq!(
        verdict,
        device_link::Message::Verdict(device_link::Verdict {
            relation: device_link::WireRelation::OtherUnreadable,
            next: device_link::Next::Done,
        })
    );
    for place in [
        dir.path().join("escaped.txt"),
        host.root.join("escaped.txt"),
        dir.path().parent().unwrap().join("escaped.txt"),
    ] {
        assert!(!place.exists(), "{}", place.display());
    }
}

/// The guest goes away while the desk's writer reviews the merge: the desk still
/// merges (the reply finds nobody), and the next exchange is a plain "newer".
#[test]
fn a_peer_gone_during_the_review_leaves_a_clean_newer_next_time() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let mine = guest.offer(&there);
    let prepared = prepare(&host, &on_loopback());
    let guest_clock = Arc::new(ManualClock::new());
    let guest_setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: guest_clock.clone(),
    };
    let (waiting, joining) = guest_joins_watched_on(
        join_dto(&prepared, &guest, Some(&mine)),
        Arc::new(AtomicBool::new(false)),
        guest_setup,
        65.0,
    );
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.relation, LinkRelation::BothChanged);
    // The laptop waits for the merge (its receipt and the verdict read): only then
    // does its clock pass the minute it waits.
    raised(&waiting, "the laptop never waited for the merge");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !joining.is_finished() {
        assert!(std::time::Instant::now() < until, "the laptop kept waiting");
        guest_clock.advance(Duration::from_secs(61));
        std::thread::sleep(Duration::from_millis(50));
    }
    let gave_up = joining.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&gave_up.to_string(), TIMED_OUT_TAG),
        "{gave_up}"
    );
    assert!(
        is_past_no_return(&gave_up),
        "the laptop's copy had gone: a failure, not a cancel"
    );

    let aside = dir.path().join("aside");
    merge_on_host(&host.project(), &served.incoming_path, &aside);
    let result = host.offer(&Desk::open(&host.project()));
    let e = linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: s(&result),
        },
        &quiet(),
        &never(),
    )
    .unwrap_err()
    .to_string();
    assert!(common::refusal_tags::opens(&e, PEER_GONE_TAG), "{e}");

    // Next time: the desk's merged project is newer than the laptop's.
    let (served, joined) = exchange(&host, &result, &guest, Some(&mine));
    assert_eq!(served.outcome, ServeLinkOutcome::SentMine);
    assert_eq!(served.relation, LinkRelation::MineIsNewer);
    assert_eq!(joined.outcome, JoinLinkOutcome::Received);
    assert_eq!(joined.relation, JoinRelation::OtherIsNewer);

    // The laptop wrote while it waited: its project is no longer the one compared,
    // the swap is refused, and a new comparison is the way on.
    there.write_scene(2, "Written while waiting.");
    there.save();
    let outcome = replace(
        &guest.project(),
        &joined.incoming_path,
        &joined.mine_fp,
        &joined.other_fp,
        &aside,
    );
    assert_eq!(outcome, ReplaceWithCopyOutcome::MineChanged);
    // The comparison run again on the project as it is now: both changed since.
    let again = copy_management::copies::compare(
        &copy_management::CompareCopiesDto {
            mine_path: s(&guest.project()),
            other_path: joined.incoming_path.clone(),
        },
        &quiet(),
        &never(),
    )
    .unwrap();
    assert_eq!(again.relation, copy_management::CopyRelation::BothChanged);
}

/// A wrong code at the level of the use cases: said by its tag; the third closes
/// the session, the fourth finds it closed, and the host's wait ends with the
/// reason.
#[test]
fn wrong_codes_are_told_and_the_fourth_finds_the_session_closed() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, _there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let mut dto = join_dto(&prepared, &guest, None);
    dto.payload.clear();
    dto.address = format!("{}:{}", prepared.addresses[0], prepared.port);
    dto.code = "0000-0000-0000-0000-0000".into();
    for _ in 0..3 {
        let e = guest_join_with(&dto, &on_loopback(), &quiet(), &never())
            .unwrap_err()
            .to_string();
        assert!(common::refusal_tags::opens(&e, WRONG_CODE_TAG), "{e}");
    }
    let e = guest_join_with(&dto, &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, SESSION_CLOSED_TAG), "{e}");
    let waited = linking::await_peer(
        &AwaitLinkPeerDto {
            session_id: prepared.session_id.clone(),
        },
        &quiet(),
        &never(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        common::refusal_tags::opens(&waited, TOO_MANY_ATTEMPTS_TAG),
        "{waited}"
    );
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);
}

/// Ten minutes with no guest, on a clock the test moves: the wait ends, said as
/// such, and the session holds nothing open.
#[test]
fn a_session_nobody_comes_to_ends_on_its_own() {
    let _one = one_at_a_time();
    let (_dir, host, _here, _guest, _there) = two_computers();
    let clock = Arc::new(ManualClock::new());
    let setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    };
    let prepared = prepare(&host, &setup);
    clock.advance(device_link::LISTEN_FOR);
    let waited = linking::await_peer(
        &AwaitLinkPeerDto {
            session_id: prepared.session_id.clone(),
        },
        &quiet(),
        &never(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        common::refusal_tags::opens(&waited, EXPIRED_TAG),
        "{waited}"
    );
    let address = format!("{}:{}", prepared.addresses[0], prepared.port);
    assert!(std::net::TcpStream::connect(address.as_str()).is_err());
    // A new session may be opened: the one that ended is let go.
    let next = prepare(&host, &on_loopback());
    assert_eq!(close(&next), CloseLinkOutcome::Closed);
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);
}

#[test]
fn one_session_at_a_time_and_an_unknown_one_is_said_so() {
    let _one = one_at_a_time();
    let (_dir, host, _here, _guest, _there) = two_computers();
    let first = prepare(&host, &on_loopback());
    let e = linking::prepare_with(
        &PrepareLinkDto {
            label: String::new(),
            state_dir: s(&host.state),
            allowed_addresses: Vec::new(),
        },
        &on_loopback(),
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&e, BUSY_TAG).as_deref(),
        Some(first.session_id.as_str())
    );
    assert_eq!(close(&first), CloseLinkOutcome::Closed);
    assert_eq!(close(&first), CloseLinkOutcome::NotOpen);
    let e = linking::await_peer(
        &AwaitLinkPeerDto {
            session_id: first.session_id.clone(),
        },
        &quiet(),
        &never(),
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&e, NO_SESSION_TAG).as_deref(),
        Some(first.session_id.as_str())
    );
}

/// A host given the addresses it may listen on listens on those of this computer,
/// in the caller's order, and the exchange runs there; a list that does not read,
/// or that names nothing of this computer, opens nothing. The program's own path
/// takes loopback because it is named, and only then.
#[test]
fn the_addresses_a_caller_allows_are_the_only_ones_listened_on() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let with = |allowed: &[&str]| PrepareLinkDto {
        label: "the desk".into(),
        state_dir: s(&host.state),
        allowed_addresses: allowed.iter().map(|a| a.to_string()).collect(),
    };
    // 127.0.0.2 is loopback, and no interface's address here: left out.
    let prepared =
        linking::prepare_with(&with(&["127.0.0.2", "127.0.0.1"]), &on_loopback()).expect("prepare");
    assert_eq!(prepared.addresses, vec!["127.0.0.1".to_string()]);
    assert!(
        prepared.payload.contains("a=127.0.0.1&"),
        "only that address"
    );
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    assert_eq!(served.outcome, ServeLinkOutcome::Identical);
    assert_eq!(
        joining.join().unwrap().expect("join").outcome,
        JoinLinkOutcome::Identical
    );
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);

    let refused = |allowed: &[&str], tag: &str, subject: Option<&str>| {
        let e = linking::prepare_with(&with(allowed), &on_loopback())
            .unwrap_err()
            .to_string();
        match subject {
            Some(subject) => assert_eq!(
                common::refusal_tags::path_after(&e, tag).as_deref(),
                Some(subject),
                "{e}"
            ),
            None => assert!(common::refusal_tags::opens(&e, tag), "{e}"),
        }
        assert!(linking::open_session_ids().is_empty(), "{e}");
    };
    refused(
        &["127.0.0.1", "0.0.0.0"],
        NOT_AN_ADDRESS_TAG,
        Some("0.0.0.0"),
    );
    refused(&["224.0.0.251"], NOT_AN_ADDRESS_TAG, Some("224.0.0.251"));
    refused(&["localhost"], NOT_AN_ADDRESS_TAG, Some("localhost"));
    refused(&["192.168.1.20"], NOT_PRIVATE_TAG, Some("192.168.1.20"));
    refused(&["192.0.2.1"], NOT_PRIVATE_TAG, Some("192.0.2.1"));

    // The program's path: a private address that is not this computer's opens
    // nothing; loopback, named, is listened on.
    let e = linking::prepare(&with(&["10.254.253.252"]))
        .unwrap_err()
        .to_string();
    assert!(
        common::refusal_tags::opens(&e, NO_ALLOWED_ADDRESS_TAG),
        "{e}"
    );
    assert!(linking::open_session_ids().is_empty());
    let prepared = linking::prepare(&with(&["127.0.0.1"])).expect("prepare");
    assert_eq!(prepared.addresses, vec!["127.0.0.1".to_string()]);
    assert_eq!(close(&prepared), CloseLinkOutcome::Closed);
}

#[test]
fn what_a_caller_must_give_is_asked_for() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, _there) = two_computers();
    let e = linking::prepare_with(&PrepareLinkDto::default(), &on_loopback())
        .unwrap_err()
        .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&e, NO_PLACE_TAG).as_deref(),
        Some("state_dir")
    );
    let prepared = prepare(&host, &on_loopback());
    let mut dto = join_dto(&prepared, &guest, None);
    dto.code = "1234".into();
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, NOT_A_CODE_TAG), "{e}");
    let mut dto = join_dto(&prepared, &guest, None);
    dto.state_dir = String::new();
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&e, NO_PLACE_TAG).as_deref(),
        Some("state_dir")
    );
    // The copy offered is taken before the host is reached: one that does not
    // read reaches nobody, and no slot stays taken.
    let mut dto = join_dto(&prepared, &guest, Some(&here.path));
    dto.mine_path = s(&guest.root.join("nothing.skrib"));
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, COPY_UNREADABLE_TAG), "{e}");
    let mut dto = join_dto(&prepared, &guest, Some(&here.path));
    dto.scratch_dir = s(&guest.root.join("no such folder"));
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert_eq!(
        common::refusal_tags::path_after(&e, NO_PLACE_TAG).as_deref(),
        Some("scratch_dir")
    );
    assert_eq!(
        linking::open_session_ids(),
        vec![prepared.session_id.clone()]
    );
    // A join refused before its yes leaves the session as it was, the host still
    // waiting for this side's answer.
    let dto = join_dto(&prepared, &guest, Some(&here.path));
    let reached =
        linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).expect("reach");
    let refused_join = |join: JoinLinkDto| {
        linking::join(&join, &quiet(), &never())
            .unwrap_err()
            .to_string()
    };
    let mut join = dto.join(&reached);
    join.scratch_dir = s(&guest.root.join("no such folder"));
    let e = refused_join(join);
    assert_eq!(
        common::refusal_tags::path_after(&e, NO_PLACE_TAG).as_deref(),
        Some("scratch_dir")
    );
    let mut join = dto.join(&reached);
    join.peer_key = "00".repeat(32);
    let e = refused_join(join);
    assert_eq!(
        common::refusal_tags::path_after(&e, NOT_CONFIRMED_TAG).as_deref(),
        Some(reached.session_id.as_str())
    );
    let mut join = dto.join(&reached);
    join.session_id = "link-none".into();
    let e = refused_join(join);
    assert_eq!(
        common::refusal_tags::path_after(&e, NO_SESSION_TAG).as_deref(),
        Some("link-none")
    );
    // Nothing of the project reached the host; the guest's no ends its wait.
    assert_eq!(
        linking::close(&CloseLinkDto {
            session_id: reached.session_id.clone(),
        })
        .unwrap()
        .outcome,
        CloseLinkOutcome::Closed
    );
    let e = linking::await_peer(
        &AwaitLinkPeerDto {
            session_id: prepared.session_id.clone(),
        },
        &quiet(),
        &never(),
    )
    .unwrap_err()
    .to_string();
    assert!(common::refusal_tags::opens(&e, PEER_DECLINED_TAG), "{e}");
    assert!(host.received().is_empty());
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);
}

// ── through the controllers ──────────────────────────────────────────────────

/// The use cases as a caller runs them: the program's guest refuses an address
/// that is not on a private local network (loopback here) before sending anything;
/// a cancelled wait is a cancellation and leaves the session open.
#[test]
fn through_the_controllers() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, _there) = two_computers();
    let desk = Desk::with(&host.project());
    let prepared = prepare(&host, &on_loopback());

    let mut mgr = LongOperationManager::new();
    let id = links::reach_link(
        &desk.db,
        &desk.hub,
        &mut mgr,
        &join_dto(&prepared, &guest, None).reach(),
    )
    .unwrap();
    let e = finished(&mgr, &id).unwrap_err();
    assert_eq!(
        common::refusal_tags::path_after(&e, NOT_PRIVATE_TAG).as_deref(),
        Some("127.0.0.1"),
        "{e}"
    );

    let id = links::await_link_peer(
        &desk.db,
        &desk.hub,
        &mut mgr,
        &AwaitLinkPeerDto {
            session_id: prepared.session_id.clone(),
        },
    )
    .unwrap();
    // Whether the wait has begun or not, a cancel ends it as a cancellation.
    assert!(mgr.cancel_operation(&id));
    assert!(mgr.wait_for_operation(&id, Some(Duration::from_secs(10))));
    assert_eq!(
        mgr.get_operation_outcome(&id),
        Err(OperationError::Cancelled)
    );

    let listed = links::list_paired_devices(
        &desk.db,
        &desk.hub,
        &ListPairedDevicesDto {
            state_dir: s(&host.state),
        },
    )
    .unwrap();
    assert!(listed.keys.is_empty());
    let closed = links::close_link(
        &desk.db,
        &desk.hub,
        &CloseLinkDto {
            session_id: prepared.session_id.clone(),
        },
    )
    .unwrap();
    assert_eq!(closed.outcome, CloseLinkOutcome::Closed);
    // A synchronous refusal opens with its tag: no name in front of it.
    let e = links::forget_paired_device(&desk.db, &desk.hub, &ForgetPairedDeviceDto::default())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, NO_PLACE_TAG), "{e}");
}

// ── the question cannot be skipped; cancels say what was done ────────────────

/// A device that pretends to be a guest, driven by the test: it joins, says yes to
/// the host it reached, and waits.
fn pretender(payload: &str) -> device_link::Channel {
    let keys = device_link::state::DeviceKeys::generate().unwrap();
    let target = device_link::JoinTarget::scanned(payload).unwrap();
    let mut channel = device_link::join(
        &device_link::JoinConfig {
            target: &target,
            keys: &keys,
            label: "a guest",
            policy: AddressPolicy::Loopback,
            clock: Arc::new(SystemClock),
        },
        &never(),
    )
    .unwrap();
    // Its writer says yes to the host it reached.
    channel.answer(true, &never()).unwrap();
    channel
}

/// Refused serves send nothing at all: the guest's end of the wire stays silent,
/// byte for byte, until the writer's yes.
#[test]
fn the_wire_stays_silent_before_the_yes() {
    let _one = one_at_a_time();
    let (_dir, host, here, _guest, _there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let mut guest = pretender(&prepared.payload);
    let peer = await_peer(&prepared);
    let offered = host.offer(&here);
    for wrong in [String::new(), "00".repeat(32)] {
        let forged = LinkPeerDto {
            peer_key: wrong,
            ..peer.clone()
        };
        assert!(serve(&prepared, &forged, &host, &offered).is_err());
    }
    // Nothing waits on the guest's end of the wire; and below, the first message
    // that ever comes to it is the yes: the refused serves sent nothing at all.
    assert!(!guest.peer_left(), "not a byte came to the guest");
    let serving = {
        let prepared = prepared.clone();
        let peer = peer.clone();
        let scratch = s(&host.scratch);
        let offered = offered.clone();
        std::thread::spawn(move || {
            linking::serve(
                &ServeLinkDto {
                    session_id: prepared.session_id.clone(),
                    peer_key: peer.peer_key.clone(),
                    offered_path: s(&offered),
                    scratch_dir: scratch,
                },
                &quiet(),
                &never(),
            )
        })
    };
    assert_eq!(
        heard(&mut guest, "the yes"),
        device_link::Message::Decision(device_link::Decision::Accept)
    );
    drop(guest);
    let _ = serving.join().unwrap();
    close(&prepared);
}

/// The guest's key alone does not open the exchange: it must be the one
/// await_link_peer gave in this session, even for a device already known.
#[test]
fn a_known_devices_key_does_not_skip_the_question() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let mine = guest.offer(&there);
    let offered = host.offer(&here);
    // A first exchange: the laptop is known from now on.
    let (served, _) = exchange(&host, &offered, &guest, Some(&mine));
    assert_eq!(served.outcome, ServeLinkOutcome::Identical);
    let key = linking::list_paired(&ListPairedDevicesDto {
        state_dir: s(&host.state),
    })
    .unwrap()
    .keys[0]
        .clone();

    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(join_dto(&prepared, &guest, Some(&mine)), on_loopback());
    // Wait until the guest is in, without asking await_peer.
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let e = loop {
        let known_key = LinkPeerDto {
            peer_key: key.clone(),
            ..Default::default()
        };
        let e = serve(&prepared, &known_key, &host, &offered)
            .unwrap_err()
            .to_string();
        if !common::refusal_tags::opens(&e, WRONG_STEP_TAG) {
            break e;
        }
        assert!(std::time::Instant::now() < until, "no guest came");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(common::refusal_tags::opens(&e, NOT_CONFIRMED_TAG), "{e}");
    let peer = await_peer(&prepared);
    assert!(peer.peer_known);
    assert_eq!(peer.peer_key, key);
    let served = serve(&prepared, &peer, &host, &offered).unwrap();
    assert!(served.peer_known);
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::Identical
    );
}

/// A cancel of the host's exchange stops it, and the session: the guest is told.
#[test]
fn a_cancelled_serve_is_a_cancellation_and_ends_the_session() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let e = linking::serve(
        &ServeLinkDto {
            session_id: prepared.session_id.clone(),
            peer_key: peer.peer_key.clone(),
            offered_path: s(&host.offer(&here)),
            scratch_dir: s(&host.scratch),
        },
        &quiet(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(
        common::refusal_tags::opens(&e.to_string(), CANCELLED_TAG),
        "{e}"
    );
    assert!(!is_past_no_return(&e));
    assert!(host.received().is_empty());
    // The cancel came before the yes left: the guest is told no.
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::Declined
    );
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);
}

/// A cancel of the reply sends nothing; the guest learns the host ended the exchange
/// without deciding, never that the two were kept apart.
#[test]
fn a_cancelled_reply_sends_nothing() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    let e = linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: s(&host.offer(&here)),
        },
        &quiet(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(
        common::refusal_tags::opens(&e.to_string(), CANCELLED_TAG),
        "{e}"
    );
    // A cancelled reply is no decision: the guest is not told "kept apart".
    let ended = joining.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&ended.to_string(), ENDED_WITHOUT_RESULT_TAG),
        "{ended}"
    );
    assert!(
        is_past_no_return(&ended),
        "the laptop's copy is at the desk"
    );
    assert!(guest.received().is_empty());
}

/// The guest cancelled before anything went: a plain cancellation. Cancelled once
/// its copy had reached the host and the host had said so: its own tag, and a
/// failure, not a cancellation.
#[test]
fn a_cancelled_join_says_whether_its_copy_had_gone() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let early = guest_join_with(
        &join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        &on_loopback(),
        &quiet(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(
        common::refusal_tags::opens(&early.to_string(), CANCELLED_TAG),
        "{early}"
    );
    assert!(!is_past_no_return(&early));
    close(&prepared);

    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let cancel = Arc::new(AtomicBool::new(false));
    let (waiting, joining) = guest_joins_watched(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        cancel.clone(),
    );
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.relation, LinkRelation::BothChanged);
    // The laptop's copy is at the desk, its receipt read, and the laptop waits:
    // cancelled there, on that event.
    raised(&waiting, "the laptop never waited");
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let late = joining.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&late.to_string(), CANCELLED_AFTER_SENT_TAG),
        "{late}"
    );
    assert!(is_past_no_return(&late));
    close(&prepared);
}

// ── the Grok round: what each side says, and when ────────────────────────────

/// A guest's join on its own thread, with a flag raised once the guest waits for
/// the host's verdict (its copy, if any, sent and its receipt read): the event a
/// test cancels on, so the cancel lands in that wait and nowhere earlier.
fn guest_joins_watched(
    dto: GuestDto,
    cancel: Arc<AtomicBool>,
) -> (Arc<AtomicBool>, JoinHandle<anyhow::Result<LinkJoinedDto>>) {
    guest_joins_watched_on(dto, cancel, on_loopback(), 60.0)
}

/// [`guest_joins_watched`] on `setup`, the flag raised once the guest waits at
/// `from` percent or later (60: for the verdict; 65: for the result of a merge).
fn guest_joins_watched_on(
    dto: GuestDto,
    cancel: Arc<AtomicBool>,
    setup: Setup,
    from: f32,
) -> (Arc<AtomicBool>, JoinHandle<anyhow::Result<LinkJoinedDto>>) {
    let waiting = Arc::new(AtomicBool::new(false));
    let seen = waiting.clone();
    let joining = std::thread::spawn(move || {
        let progress = move |p: OperationProgress| {
            if p.percentage >= from && p.message.as_deref() == Some(linking::PHASE_WAITING) {
                seen.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        };
        guest_join_with(&dto, &setup, &progress, &cancel)
    });
    (waiting, joining)
}

/// Wait, for at most ten seconds, until `flag` is raised.
fn raised(flag: &AtomicBool, what: &str) {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !flag.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(std::time::Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Clears the test hooks of `linking` when it goes.
struct Hooks;

impl Drop for Hooks {
    fn drop(&mut self) {
        linking::set_before_verdict(None);
        linking::set_judge_override(None);
        linking::set_while_remembering(None);
        linking::set_while_judging(None);
        linking::set_copy_limit(None);
        linking::set_host_version(None);
        linking::set_guest_version(None);
        linking::set_after_channel_taken(None);
        linking::WATCHERS_PAUSED.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The guest cancels after its copy reached the host and the host said so, while
/// the host is still comparing: the host keeps the copy and says the guest left; the
/// guest's "cancelled after sent" is then true.
#[test]
fn a_guest_cancel_while_the_host_compares_leaves_the_copy_with_the_host() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let cancel = Arc::new(AtomicBool::new(false));
    let (waiting, joining) = guest_joins_watched(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        cancel.clone(),
    );
    let joining = Arc::new(Mutex::new(Some(joining)));
    let ended: Arc<Mutex<Option<anyhow::Result<LinkJoinedDto>>>> = Arc::new(Mutex::new(None));
    {
        let cancel = cancel.clone();
        let joining = joining.clone();
        let ended = ended.clone();
        linking::set_before_verdict(Some(Box::new(move |peer_left| {
            // Inside the host's exchange, the guest's copy here and compared, and the
            // guest past its receipt, waiting for the verdict: cancelled there.
            raised(&waiting, "the guest never waited for the verdict");
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(j) = joining.lock().unwrap().take() {
                *ended.lock().unwrap() = Some(j.join().unwrap());
            }
            // The guest's goodbye has reached the host's end of the wire: an event,
            // waited for with a generous deadline.
            let until = std::time::Instant::now() + Duration::from_secs(10);
            while !peer_left() {
                assert!(
                    std::time::Instant::now() < until,
                    "the guest's goodbye never came"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        })));
    }
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.outcome, ServeLinkOutcome::ReceivedPeerLeft);
    assert_eq!(served.relation, LinkRelation::OtherIsNewer);
    assert!(skrib_format::read_bundle(&served.incoming_path).is_ok());
    let late = ended.lock().unwrap().take().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&late.to_string(), CANCELLED_AFTER_SENT_TAG),
        "{late}"
    );
    assert!(is_past_no_return(&late));
    close(&prepared);
}

/// Closing the session while the guest waits for the merge is no decision either.
#[test]
fn closing_during_the_review_is_no_decision() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(close(&prepared), CloseLinkOutcome::Closed);
    let ended = joining.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&ended.to_string(), ENDED_WITHOUT_RESULT_TAG),
        "{ended}"
    );
    assert!(is_past_no_return(&ended));
}

/// Closing the session while the host's exchange runs (here, as its verdict is
/// about to leave): the host's serve says the session closed and keeps nothing; the
/// guest, whose copy had gone, fails rather than says it was cancelled.
#[test]
fn closing_during_the_exchange_ends_both_sides() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let id = prepared.session_id.clone();
    linking::set_before_verdict(Some(Box::new(move |_| {
        let _ = linking::close(&CloseLinkDto {
            session_id: id.clone(),
        });
    })));
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let e = serve(&prepared, &peer, &host, &host.offer(&here))
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, SESSION_CLOSED_TAG), "{e}");
    assert!(host.received().is_empty());
    let ended = joining.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&ended.to_string(), SESSION_CLOSED_TAG),
        "{ended}"
    );
    assert!(is_past_no_return(&ended));
}

/// A reply asked twice: the first ends the session, the second says so.
#[test]
fn a_second_reply_finds_the_session_closed() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    let reply = |result: &str| {
        linking::reply(
            &ReplyLinkDto {
                session_id: prepared.session_id.clone(),
                result_path: result.to_string(),
            },
            &quiet(),
            &never(),
        )
    };
    assert_eq!(reply("").unwrap().outcome, ReplyLinkOutcome::NothingSent);
    let e = reply("").unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, SESSION_CLOSED_TAG), "{e}");
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::NoResult
    );
}

/// A device forgotten between await_link_peer and serve_link stays forgotten: the
/// exchange does not record it again.
#[test]
fn a_device_forgotten_during_its_exchange_stays_forgotten() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let forgotten = linking::forget_paired(&ForgetPairedDeviceDto {
        state_dir: s(&host.state),
        key: peer.peer_key.clone(),
    })
    .unwrap();
    assert_eq!(forgotten.outcome, ForgetPairedDeviceOutcome::NotKnown);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    joining.join().unwrap().unwrap();
    let listed = linking::list_paired(&ListPairedDevicesDto {
        state_dir: s(&host.state),
    })
    .unwrap();
    assert!(listed.keys.is_empty(), "{:?}", listed.keys);
}

/// A serve that never got its yes to the guest records nothing: the two sides do
/// not end up disagreeing about whether they know each other.
#[test]
fn a_serve_cancelled_before_the_yes_records_nobody() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let e = linking::serve(
        &ServeLinkDto {
            session_id: prepared.session_id.clone(),
            peer_key: peer.peer_key.clone(),
            offered_path: s(&host.offer(&here)),
            scratch_dir: s(&host.scratch),
        },
        &quiet(),
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert!(common::refusal_tags::opens(&e.to_string(), CANCELLED_TAG));
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::Declined
    );
    for state in [&host.state, &guest.state] {
        let listed = linking::list_paired(&ListPairedDevicesDto {
            state_dir: s(state),
        })
        .unwrap();
        assert!(listed.keys.is_empty(), "{:?}", listed.keys);
    }
}

/// The copy sent is the copy compared, whatever the writer saves meanwhile: an
/// edit of the offered file during the exchange, same size, changes nothing of it.
#[test]
fn an_edit_during_the_exchange_does_not_change_what_is_sent() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    let offered = host.offer(&here);
    {
        let offered = offered.clone();
        linking::set_before_verdict(Some(Box::new(move |_| {
            let len = std::fs::metadata(&offered).unwrap().len() as usize;
            std::fs::write(&offered, vec![b'x'; len]).unwrap();
        })));
    }
    let (served, joined) = exchange(&host, &offered, &guest, Some(&guest.offer(&there)));
    assert_eq!(served.outcome, ServeLinkOutcome::SentMine);
    assert_eq!(joined.outcome, JoinLinkOutcome::Received);
    assert_eq!(joined.relation, JoinRelation::OtherIsNewer);
    assert!(skrib_format::read_bundle(&joined.incoming_path).is_ok());
}

/// A copy the receiver cannot read (it needs a newer version), each way: the sender
/// is told so in the receipt and never says the other side took it.
#[test]
fn a_copy_the_receiver_cannot_read_is_said_so_both_ways() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    // Host to guest: a guest with no copy yet.
    let (_dir, host, here, guest, there) = two_computers();
    linking::set_judge_override(Some(device_link::ReceiptSays::NeedsNewerVersion));
    let (served, joined) = exchange(&host, &host.offer(&here), &guest, None);
    assert_eq!(served.outcome, ServeLinkOutcome::SentUnreadable);
    assert_eq!(joined.outcome, JoinLinkOutcome::ReceivedUnreadable);
    assert_eq!(joined.relation, JoinRelation::OtherNeedsNewerVersion);
    assert!(joined.incoming_path.is_empty() && guest.received().is_empty());

    // Guest to host: the host could not read the guest's copy.
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let (served, joined) = exchange(
        &host,
        &host.offer(&here),
        &guest,
        Some(&guest.offer(&there)),
    );
    assert_eq!(served.outcome, ServeLinkOutcome::ReceivedUnreadable);
    assert_eq!(served.relation, LinkRelation::OtherNeedsNewerVersion);
    assert_eq!(joined.outcome, JoinLinkOutcome::PeerCouldNotRead);
    assert_eq!(joined.relation, JoinRelation::OtherNeedsNewerVersion);

    // A merge result the guest cannot read.
    here.write_scene(1, "Written at the desk.");
    here.save();
    linking::set_judge_override(None);
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    linking::set_judge_override(Some(device_link::ReceiptSays::Unreadable));
    let replied = linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: s(&host.offer(&here)),
        },
        &quiet(),
        &never(),
    )
    .unwrap();
    assert_eq!(replied.outcome, ReplyLinkOutcome::SentUnreadable);
    let joined = joining.join().unwrap().unwrap();
    assert_eq!(joined.outcome, JoinLinkOutcome::ReceivedUnreadable);
}

/// Two files of one project with no state on record in common: like both changed,
/// the host's writer decides, and the session waits for the reply.
#[test]
fn copies_with_no_common_state_wait_for_the_writer() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, _there) = two_computers();
    let other = dir.path().join("found on a stick.skrib");
    let mut bundle = skrib_format::read_bundle(&s(&here.path)).unwrap();
    bundle.manifest.work.title = "Changed somewhere".into();
    bundle.lineage = Default::default();
    skrib_format::write_bundle(&s(&other), skrib_format::SkribShape::ZipFile, &bundle).unwrap();
    here.write_scene(0, "Written at the desk.");
    here.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(join_dto(&prepared, &guest, Some(&other)), on_loopback());
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    assert_eq!(served.outcome, ServeLinkOutcome::Received);
    assert_eq!(served.relation, LinkRelation::NoCommonState);
    let replied = linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: String::new(),
        },
        &quiet(),
        &never(),
    )
    .unwrap();
    assert_eq!(replied.outcome, ReplyLinkOutcome::NothingSent);
    let joined = joining.join().unwrap().unwrap();
    assert_eq!(joined.outcome, JoinLinkOutcome::NoResult);
    assert_eq!(joined.relation, JoinRelation::NoCommonState);
}

/// serve_link on a session that ended before a guest was named says why it ended.
#[test]
fn serving_an_ended_session_says_why_it_ended() {
    let _one = one_at_a_time();
    let (_dir, host, here, _guest, _there) = two_computers();
    let clock = Arc::new(ManualClock::new());
    let prepared = prepare(
        &host,
        &Setup {
            policy: AddressPolicy::Loopback,
            clock: clock.clone(),
        },
    );
    clock.advance(device_link::LISTEN_FOR);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let e = loop {
        let e = serve(
            &prepared,
            &LinkPeerDto {
                peer_key: "00".repeat(32),
                ..Default::default()
            },
            &host,
            &host.offer(&here),
        )
        .unwrap_err()
        .to_string();
        if !common::refusal_tags::opens(&e, WRONG_STEP_TAG) {
            break e;
        }
        assert!(std::time::Instant::now() < until);
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(common::refusal_tags::opens(&e, EXPIRED_TAG), "{e}");
    close(&prepared);
}

// ── Grok round 3: every relation, every pair ─────────────────────────────────

/// How the two copies of a scenario stand, as the host will find them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Identical,
    DifferentProject,
    GuestHasNone,
    GuestNewer,
    HostNewer,
    BothChanged,
    NoCommonState,
    GuestUnreadable,
    GuestNeedsNewer,
}

const SCENARIOS: [Scenario; 9] = [
    Scenario::Identical,
    Scenario::DifferentProject,
    Scenario::GuestHasNone,
    Scenario::GuestNewer,
    Scenario::HostNewer,
    Scenario::BothChanged,
    Scenario::NoCommonState,
    Scenario::GuestUnreadable,
    Scenario::GuestNeedsNewer,
];

/// The host's copy and the guest's (none for a guest with no copy yet), set up for
/// `scenario`, and the relation the host is to find.
fn set_up(
    scenario: Scenario,
    dir: &Path,
    host: &End,
    here: &Desk,
    guest: &End,
    there: &Desk,
) -> (PathBuf, Option<PathBuf>, LinkRelation) {
    match scenario {
        Scenario::Identical => (
            host.offer(here),
            Some(guest.offer(there)),
            LinkRelation::Identical,
        ),
        Scenario::DifferentProject => {
            let other = Desk::create(&dir.join("Other.skrib"));
            (
                host.offer(here),
                Some(guest.offer(&other)),
                LinkRelation::DifferentProject,
            )
        }
        Scenario::GuestHasNone => (host.offer(here), None, LinkRelation::None),
        Scenario::GuestNewer | Scenario::GuestUnreadable | Scenario::GuestNeedsNewer => {
            there.write_scene(0, "Written on the laptop.");
            there.save();
            let relation = match scenario {
                Scenario::GuestUnreadable => LinkRelation::OtherUnreadable,
                Scenario::GuestNeedsNewer => LinkRelation::OtherNeedsNewerVersion,
                _ => LinkRelation::OtherIsNewer,
            };
            (host.offer(here), Some(guest.offer(there)), relation)
        }
        Scenario::HostNewer => {
            here.write_scene(0, "Written at the desk.");
            here.save();
            (
                host.offer(here),
                Some(guest.offer(there)),
                LinkRelation::MineIsNewer,
            )
        }
        Scenario::BothChanged => {
            here.write_scene(0, "Written at the desk.");
            here.save();
            there.write_scene(1, "Written on the laptop.");
            there.save();
            (
                host.offer(here),
                Some(guest.offer(there)),
                LinkRelation::BothChanged,
            )
        }
        Scenario::NoCommonState => {
            let other = dir.join("found on a stick.skrib");
            let mut bundle = skrib_format::read_bundle(&s(&here.path)).unwrap();
            bundle.manifest.work.title = "Changed somewhere".into();
            bundle.lineage = Default::default();
            skrib_format::write_bundle(&s(&other), skrib_format::SkribShape::ZipFile, &bundle)
                .unwrap();
            here.write_scene(0, "Written at the desk.");
            here.save();
            (host.offer(here), Some(other), LinkRelation::NoCommonState)
        }
    }
}

/// What the receiving host is made to find unreadable in `scenario`.
fn override_for(scenario: Scenario) -> Option<device_link::ReceiptSays> {
    match scenario {
        Scenario::GuestUnreadable => Some(device_link::ReceiptSays::Unreadable),
        Scenario::GuestNeedsNewer => Some(device_link::ReceiptSays::NeedsNewerVersion),
        _ => None,
    }
}

/// G2: the guest goes away after the host compared and before its verdict reaches
/// it, for every relation. The host ends truthfully every time: it keeps a copy it
/// took (`ReceivedPeerLeft`), or keeps nothing and says the guest left
/// (`PeerLeft`); the guest says it was cancelled after its copy reached the host
/// only when the host's receipt said it took it.
#[test]
fn a_guest_gone_before_the_verdict_ends_truthfully_whatever_the_relation() {
    let _one = one_at_a_time();
    for scenario in SCENARIOS {
        let _hooks = Hooks;
        let (dir, host, here, guest, there) = two_computers();
        let (offered, mine, relation) = set_up(scenario, dir.path(), &host, &here, &guest, &there);
        linking::set_judge_override(override_for(scenario));
        let prepared = prepare(&host, &on_loopback());
        let cancel = Arc::new(AtomicBool::new(false));
        let (waiting, joining) =
            guest_joins_watched(join_dto(&prepared, &guest, mine.as_deref()), cancel.clone());
        let joining = Arc::new(Mutex::new(Some(joining)));
        let ended: Arc<Mutex<Option<anyhow::Result<LinkJoinedDto>>>> = Arc::new(Mutex::new(None));
        {
            let (cancel, joining, ended) = (cancel.clone(), joining.clone(), ended.clone());
            linking::set_before_verdict(Some(Box::new(move |peer_left| {
                // The guest waits for the verdict, its receipt read: the cancel
                // lands there.
                raised(&waiting, "the guest never waited for the verdict");
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                if let Some(j) = joining.lock().unwrap().take() {
                    *ended.lock().unwrap() = Some(j.join().unwrap());
                }
                let until = std::time::Instant::now() + Duration::from_secs(10);
                while !peer_left() {
                    assert!(std::time::Instant::now() < until, "no goodbye came");
                    std::thread::sleep(Duration::from_millis(5));
                }
            })));
        }
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &offered)
            .unwrap_or_else(|e| panic!("{scenario:?}: serve failed: {e:#}"));
        assert_eq!(served.relation, relation, "{scenario:?}");
        let keeps = matches!(
            relation,
            LinkRelation::OtherIsNewer | LinkRelation::BothChanged | LinkRelation::NoCommonState
        );
        if keeps {
            assert_eq!(
                served.outcome,
                ServeLinkOutcome::ReceivedPeerLeft,
                "{scenario:?}"
            );
            assert!(
                skrib_format::read_bundle(&served.incoming_path).is_ok(),
                "{scenario:?}"
            );
        } else {
            assert_eq!(served.outcome, ServeLinkOutcome::PeerLeft, "{scenario:?}");
            assert!(
                served.incoming_path.is_empty() && host.received().is_empty(),
                "{scenario:?}"
            );
        }
        let late = ended
            .lock()
            .unwrap()
            .take()
            .unwrap()
            .unwrap_err()
            .to_string();
        let tag = if keeps {
            CANCELLED_AFTER_SENT_TAG
        } else {
            CANCELLED_TAG
        };
        assert!(
            common::refusal_tags::opens(&late, tag),
            "{scenario:?}: {late}"
        );
        close(&prepared);
    }
}

/// G3: for every relation, and every way a reply can go, what the host says and
/// what the guest says agree, and each can be acted on.
#[test]
fn what_each_side_says_always_agrees() {
    let _one = one_at_a_time();
    // The pairs that agree. Anything else is a contradiction.
    let agree = |served: &LinkServedDto,
                 replied: Option<&LinkRepliedDto>,
                 joined: &LinkJoinedDto| {
        use JoinLinkOutcome as J;
        use ReplyLinkOutcome as R;
        use ServeLinkOutcome as S;
        let path_ok = match joined.outcome {
            J::Received => !joined.incoming_path.is_empty(),
            _ => joined.incoming_path.is_empty(),
        };
        let pair = match (
            &served.outcome,
            replied.map(|r| &r.outcome),
            &joined.outcome,
        ) {
            (S::Identical, None, J::Identical) => true,
            (S::DifferentProject, None, J::DifferentProject) => true,
            (S::SentMine, None, J::Received) => true,
            (S::SentUnreadable, None, J::ReceivedUnreadable) => true,
            (S::SentNotTaken, None, J::ReceivedNotTaken) => true,
            (S::Received, None, J::SentMine) => !served.incoming_path.is_empty(),
            (S::ReceivedUnreadable, None, J::PeerCouldNotRead) => served.incoming_path.is_empty(),
            (S::Received, Some(R::Sent), J::Received) => true,
            (S::Received, Some(R::SentNotTaken), J::ReceivedNotTaken) => true,
            (S::Received, Some(R::SentUnreadable), J::ReceivedUnreadable) => true,
            (S::Received, Some(R::NothingSent), J::NoResult) => true,
            _ => false,
        };
        pair && path_ok
    };
    let mut seen = Vec::new();
    for scenario in SCENARIOS {
        // A merge waits for a reply: each kind of reply is one more case.
        let replies: &[Option<&str>] = match scenario {
            Scenario::BothChanged | Scenario::NoCommonState => {
                &[Some("merged"), Some("theirs"), Some("unreadable"), None]
            }
            _ => &[None],
        };
        for reply in replies {
            let _hooks = Hooks;
            let (dir, host, here, guest, there) = two_computers();
            let (offered, mine, _) = set_up(scenario, dir.path(), &host, &here, &guest, &there);
            linking::set_judge_override(override_for(scenario));
            let prepared = prepare(&host, &on_loopback());
            let joining = guest_joins(join_dto(&prepared, &guest, mine.as_deref()), on_loopback());
            let peer = await_peer(&prepared);
            let served = serve(&prepared, &peer, &host, &offered).unwrap();
            let replied = if served.outcome == ServeLinkOutcome::Received
                && matches!(scenario, Scenario::BothChanged | Scenario::NoCommonState)
            {
                let result = match reply {
                    Some("merged") => {
                        merge_on_host(
                            &host.project(),
                            &served.incoming_path,
                            &dir.path().join("aside"),
                        );
                        s(&host.offer(&Desk::open(&host.project())))
                    }
                    // The guest's own state: nothing new for it.
                    Some("theirs") => served.incoming_path.clone(),
                    Some(_) => {
                        linking::set_judge_override(Some(device_link::ReceiptSays::Unreadable));
                        s(&offered)
                    }
                    None => String::new(),
                };
                Some(
                    linking::reply(
                        &ReplyLinkDto {
                            session_id: prepared.session_id.clone(),
                            result_path: result,
                        },
                        &quiet(),
                        &never(),
                    )
                    .unwrap(),
                )
            } else {
                None
            };
            let joined = joining.join().unwrap().unwrap();
            assert!(
                agree(&served, replied.as_ref(), &joined),
                "{scenario:?} {reply:?}: host {:?} / reply {:?} / guest {:?} (path '{}')",
                served.outcome,
                replied.as_ref().map(|r| &r.outcome),
                joined.outcome,
                joined.incoming_path
            );
            seen.push((
                format!("{:?}", served.outcome),
                replied.map(|r| format!("{:?}", r.outcome)),
                format!("{:?}", joined.outcome),
            ));
            close(&prepared);
        }
    }
    // Every agreeing pair was met at least once but the host-to-guest unreadable
    // and not-taken ones, which the next test makes.
    assert!(seen.len() >= 12, "{seen:?}");
}

/// G3, the host's copy the guest does not take, and the one it cannot read.
#[test]
fn a_copy_the_guest_does_not_take_is_said_so_on_both_sides() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, _there) = two_computers();
    linking::set_judge_override(Some(device_link::ReceiptSays::NothingNew));
    let (served, joined) = exchange(&host, &host.offer(&here), &guest, None);
    assert_eq!(served.outcome, ServeLinkOutcome::SentNotTaken);
    assert_eq!(joined.outcome, JoinLinkOutcome::ReceivedNotTaken);
    assert!(joined.incoming_path.is_empty() && guest.received().is_empty());
}

/// G3: a result of another project than the guest's is refused before a byte
/// leaves; the guest still waits, and a right reply then goes.
#[test]
fn a_result_of_another_project_is_refused_before_it_leaves() {
    let _one = one_at_a_time();
    let (dir, host, here, guest, there) = two_computers();
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    let other = host.offer(&Desk::create(&dir.path().join("Other.skrib")));
    let reply = |result: String| {
        linking::reply(
            &ReplyLinkDto {
                session_id: prepared.session_id.clone(),
                result_path: result,
            },
            &quiet(),
            &never(),
        )
    };
    let e = reply(s(&other)).unwrap_err().to_string();
    assert_eq!(
        common::refusal_tags::path_after(&e, OTHER_PROJECT_TAG).as_deref(),
        Some(s(&other).as_str()),
        "{e}"
    );
    assert_eq!(
        reply(String::new()).unwrap().outcome,
        ReplyLinkOutcome::NothingSent
    );
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::NoResult
    );
}

/// G4: a forget that comes while the exchange is recording the device waits for the
/// record, then removes it: a forget that said `Forgotten` is never undone.
#[test]
fn a_forget_racing_the_record_is_never_undone() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let forgetting: Arc<Mutex<Option<std::thread::JoinHandle<ForgetPairedDeviceOutcome>>>> =
        Arc::new(Mutex::new(None));
    {
        let forgetting = forgetting.clone();
        let state = s(&host.state);
        let key = peer.peer_key.clone();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        linking::set_while_remembering(Some(Box::new(move |_| {
            // The guest records the host first (on the yes), the host the guest after
            // (on the guest's offer): the second record is the host's.
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) != 1 {
                return;
            }
            // Between the look at the flag and the write: a forget now must wait for
            // the write, not slip in before it.
            let state = state.clone();
            let key = key.clone();
            let forget = std::thread::spawn(move || {
                linking::forget_paired(&ForgetPairedDeviceDto {
                    state_dir: state,
                    key,
                })
                .unwrap()
                .outcome
            });
            // It cannot end while the record is being written: given a full second, it
            // still has not.
            let until = std::time::Instant::now() + Duration::from_secs(1);
            while std::time::Instant::now() < until {
                assert!(
                    !forget.is_finished(),
                    "the forget slipped in before the record"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            *forgetting.lock().unwrap() = Some(forget);
        })));
    }
    serve(&prepared, &peer, &host, &host.offer(&here)).unwrap();
    linking::set_while_remembering(None);
    joining.join().unwrap().unwrap();
    let forgot = forgetting.lock().unwrap().take().unwrap().join().unwrap();
    assert_eq!(forgot, ForgetPairedDeviceOutcome::Forgotten);
    let listed = linking::list_paired(&ListPairedDevicesDto {
        state_dir: s(&host.state),
    })
    .unwrap();
    assert!(listed.keys.is_empty(), "{:?}", listed.keys);
}

/// G5: a scratch folder nobody may write in is said of that folder, never of the
/// (valid) copy offered.
#[cfg(unix)]
#[test]
fn a_scratch_folder_that_cannot_be_written_is_said_of_the_folder() {
    use std::os::unix::fs::PermissionsExt;
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let offered = host.offer(&here);
    std::fs::set_permissions(&host.scratch, std::fs::Permissions::from_mode(0o500)).unwrap();
    let prepared = prepare(&host, &on_loopback());
    let joining = guest_joins(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        on_loopback(),
    );
    let peer = await_peer(&prepared);
    let e = serve(&prepared, &peer, &host, &offered).unwrap_err();
    std::fs::set_permissions(&host.scratch, std::fs::Permissions::from_mode(0o700)).unwrap();
    let text = format!("{e:#}");
    assert!(
        common::refusal_tags::opens(&e.to_string(), LOCAL_ERROR_TAG),
        "{text}"
    );
    assert!(text.contains(&s(&host.scratch)), "{text}");
    assert!(!common::refusal_tags::opens(
        &e.to_string(),
        COPY_UNREADABLE_TAG
    ));
    // Nothing was taken: the guest still waits; closing tells it no.
    close(&prepared);
    assert_eq!(
        joining.join().unwrap().unwrap().outcome,
        JoinLinkOutcome::Declined
    );
}

// ── Grok round 4: the comparison before the receipt ──────────────────────────

/// The side that compares the copy that came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judge {
    /// The host, comparing the guest's newer copy.
    Host,
    /// The guest, comparing the host's newer copy (once the host compared the
    /// guest's and found its own newer).
    Guest,
    /// The guest, with no copy yet, reading the host's.
    GuestWithNone,
    /// The guest, comparing the host's reply after a merge (the host compared the
    /// guest's copy first).
    GuestReply,
}

/// The copies that make `judge` compare one: the host's offer and the guest's
/// (none for a guest with none).
fn judged_by(
    judge: Judge,
    dir: &Path,
    host: &End,
    here: &Desk,
    guest: &End,
    there: &Desk,
) -> (PathBuf, Option<PathBuf>) {
    let scenario = match judge {
        Judge::Host => Scenario::GuestNewer,
        Judge::Guest => Scenario::HostNewer,
        Judge::GuestWithNone => Scenario::GuestHasNone,
        Judge::GuestReply => Scenario::BothChanged,
    };
    let (offered, mine, _) = set_up(scenario, dir, host, here, guest, there);
    (offered, mine)
}

/// Which judging of the exchange is the one held. A guest with a copy sends it
/// first, and the host compares it (the first judging): the guest's own comes
/// second.
fn held_judging(judge: Judge) -> usize {
    match judge {
        Judge::Host | Judge::GuestWithNone => 0,
        Judge::Guest | Judge::GuestReply => 1,
    }
}

fn on_clock(clock: &Arc<ManualClock>) -> Setup {
    Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    }
}

/// Run `hold` inside the judging numbered `which` (0 for the first) of this
/// process, on the judging side, before the copy is read. It is handed the look
/// at the judging's stop flag.
fn hold_judging(which: usize, hold: impl Fn(&dyn Fn() -> bool) + Send + Sync + 'static) {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    linking::set_while_judging(Some(Box::new(move |stopped| {
        if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == which {
            hold(stopped);
        }
    })));
}

/// The "still comparing" frames sent so far in this process.
fn keepalives() -> u64 {
    device_link::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst)
}

/// Wait, for at most ten seconds, until `done`.
fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn serve_cancellable(
    prepared: &PreparedLinkDto,
    peer: &LinkPeerDto,
    host: &End,
    offered: &Path,
    cancel: &AtomicBool,
) -> anyhow::Result<LinkServedDto> {
    linking::serve(
        &ServeLinkDto {
            session_id: prepared.session_id.clone(),
            peer_key: peer.peer_key.clone(),
            offered_path: s(offered),
            scratch_dir: s(&host.scratch),
        },
        &quiet(),
        cancel,
    )
}

/// The host's reply after a merge of the two (the result is the merged project).
fn merged_reply(
    dir: &Path,
    prepared: &PreparedLinkDto,
    host: &End,
    served: &LinkServedDto,
    cancel: &AtomicBool,
) -> anyhow::Result<LinkRepliedDto> {
    merge_on_host(&host.project(), &served.incoming_path, &dir.join("aside"));
    let result = host.offer(&Desk::open(&host.project()));
    linking::reply(
        &ReplyLinkDto {
            session_id: prepared.session_id.clone(),
            result_path: s(&result),
        },
        &quiet(),
        cancel,
    )
}

/// A comparison that takes longer than a frame may be waited for (the old 30
/// seconds), on either side and for the reply too, ends the exchange as a quick
/// one would: the judging side says every ten seconds that it is still at it, and
/// the side that waits for the receipt waits as long as the comparison's bound.
/// On one clock both sides share and the test moves; nothing waits on time.
#[test]
fn a_comparison_longer_than_a_frames_wait_ends_the_exchange_on_either_side() {
    let _one = one_at_a_time();
    assert!(device_link::IDLE_LIMIT < Duration::from_secs(50));
    for judge in [
        Judge::Host,
        Judge::Guest,
        Judge::GuestWithNone,
        Judge::GuestReply,
    ] {
        let _hooks = Hooks;
        let (dir, host, here, guest, there) = two_computers();
        let (offered, mine) = judged_by(judge, dir.path(), &host, &here, &guest, &there);
        let clock = Arc::new(ManualClock::new());
        let held = Arc::new(AtomicBool::new(false));
        {
            let (clock, held) = (clock.clone(), held.clone());
            hold_judging(held_judging(judge), move |_| {
                // 50 seconds of comparison, in steps the judging side answers.
                for _ in 0..5 {
                    let said = keepalives();
                    clock.advance(Duration::from_secs(10));
                    until("the judging side says it is still comparing", || {
                        keepalives() > said
                    });
                }
                held.store(true, std::sync::atomic::Ordering::SeqCst);
            });
        }
        let prepared = prepare(&host, &on_clock(&clock));
        let joining = guest_joins(
            join_dto(&prepared, &guest, mine.as_deref()),
            on_clock(&clock),
        );
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &offered)
            .unwrap_or_else(|e| panic!("{judge:?}: serve: {e:#}"));
        let replied = (judge == Judge::GuestReply).then(|| {
            merged_reply(dir.path(), &prepared, &host, &served, &never())
                .unwrap_or_else(|e| panic!("{judge:?}: reply: {e:#}"))
        });
        let joined = joining
            .join()
            .unwrap()
            .unwrap_or_else(|e| panic!("{judge:?}: join: {e:#}"));
        assert!(held.load(std::sync::atomic::Ordering::SeqCst), "{judge:?}");
        match judge {
            Judge::Host => {
                assert_eq!(served.outcome, ServeLinkOutcome::Received);
                assert_eq!(joined.outcome, JoinLinkOutcome::SentMine);
                assert!(skrib_format::read_bundle(&served.incoming_path).is_ok());
            }
            Judge::Guest | Judge::GuestWithNone => {
                assert_eq!(served.outcome, ServeLinkOutcome::SentMine);
                assert_eq!(joined.outcome, JoinLinkOutcome::Received);
                assert!(skrib_format::read_bundle(&joined.incoming_path).is_ok());
            }
            Judge::GuestReply => {
                assert_eq!(served.outcome, ServeLinkOutcome::Received);
                assert_eq!(replied.unwrap().outcome, ReplyLinkOutcome::Sent);
                assert_eq!(joined.outcome, JoinLinkOutcome::Received);
                assert!(skrib_format::read_bundle(&joined.incoming_path).is_ok());
            }
        }
        close(&prepared);
    }
}

/// What cuts a comparison in a test of the endings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// The judging side's own writer cancels.
    JudgeCancels,
    /// The waiting side's writer cancels.
    WaiterCancels,
    /// The host's writer closes the session.
    HostCloses,
}

/// How one side ended: its error's tag and whether it is marked past the point of
/// no return, or the outcome it said.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    Failed {
        tag: &'static str,
        past_no_return: bool,
    },
    Said(String),
}

fn ended<T: std::fmt::Debug>(
    result: &anyhow::Result<T>,
    outcome: impl Fn(&T) -> String,
    tags: &[&'static str],
) -> Ended {
    match result {
        Ok(dto) => Ended::Said(outcome(dto)),
        Err(e) => {
            let text = e.to_string();
            let tag = tags
                .iter()
                .find(|t| common::refusal_tags::opens(&text, t))
                .unwrap_or_else(|| panic!("an error of no tag expected here: {e:#}"));
            Ended::Failed {
                tag,
                past_no_return: is_past_no_return(e),
            }
        }
    }
}

/// A comparison cut in the middle, on either side and for the reply, by either
/// writer's cancel or by the host closing the session: the judging side sends no
/// receipt and keeps nothing, and each side says exactly that. The table below is
/// every ending; and over all of them, the two never contradict each other: no
/// side says its copy was taken (a received outcome, or "cancelled after sent")
/// while the other kept nothing, and a side that kept nothing has no file left.
#[test]
fn a_comparison_cut_keeps_nothing_and_both_sides_agree() {
    let _one = one_at_a_time();
    let tags = [
        CANCELLED_TAG,
        CANCELLED_AFTER_SENT_TAG,
        PEER_GONE_TAG,
        RECEIPT_UNCONFIRMED_TAG,
        SESSION_CLOSED_TAG,
    ];
    let failed = |tag, past_no_return| Ended::Failed {
        tag,
        past_no_return,
    };
    // (judge, cut) → (the host's ending: serve, or reply for the reply; the guest's).
    let table: [(Judge, Cut, Ended, Ended); 12] = [
        // The host compares the guest's copy.
        (
            Judge::Host,
            Cut::JudgeCancels,
            failed(CANCELLED_TAG, false),
            failed(PEER_GONE_TAG, false),
        ),
        (
            Judge::Host,
            Cut::WaiterCancels,
            failed(PEER_GONE_TAG, false),
            failed(RECEIPT_UNCONFIRMED_TAG, true),
        ),
        (
            Judge::Host,
            Cut::HostCloses,
            failed(SESSION_CLOSED_TAG, false),
            failed(PEER_GONE_TAG, false),
        ),
        // The guest compares the host's copy.
        (
            Judge::Guest,
            Cut::JudgeCancels,
            failed(PEER_GONE_TAG, false),
            failed(CANCELLED_TAG, false),
        ),
        (
            Judge::Guest,
            Cut::WaiterCancels,
            failed(RECEIPT_UNCONFIRMED_TAG, true),
            failed(PEER_GONE_TAG, false),
        ),
        (
            Judge::Guest,
            Cut::HostCloses,
            failed(RECEIPT_UNCONFIRMED_TAG, true),
            failed(PEER_GONE_TAG, false),
        ),
        // The guest, with no copy, reads the host's.
        (
            Judge::GuestWithNone,
            Cut::JudgeCancels,
            failed(PEER_GONE_TAG, false),
            failed(CANCELLED_TAG, false),
        ),
        (
            Judge::GuestWithNone,
            Cut::WaiterCancels,
            failed(RECEIPT_UNCONFIRMED_TAG, true),
            failed(PEER_GONE_TAG, false),
        ),
        (
            Judge::GuestWithNone,
            Cut::HostCloses,
            failed(RECEIPT_UNCONFIRMED_TAG, true),
            failed(PEER_GONE_TAG, false),
        ),
        // The guest compares the host's reply; the guest's copy is the host's.
        (
            Judge::GuestReply,
            Cut::JudgeCancels,
            failed(PEER_GONE_TAG, false),
            failed(CANCELLED_AFTER_SENT_TAG, true),
        ),
        (
            Judge::GuestReply,
            Cut::WaiterCancels,
            failed(RECEIPT_UNCONFIRMED_TAG, true),
            failed(PEER_GONE_TAG, true),
        ),
        (
            Judge::GuestReply,
            Cut::HostCloses,
            failed(RECEIPT_UNCONFIRMED_TAG, true),
            failed(PEER_GONE_TAG, true),
        ),
    ];
    for (judge, cut, host_ends, guest_ends) in table {
        let _hooks = Hooks;
        let (dir, host, here, guest, there) = two_computers();
        let (offered, mine) = judged_by(judge, dir.path(), &host, &here, &guest, &there);
        let prepared = prepare(&host, &on_loopback());
        let host_cancel = Arc::new(AtomicBool::new(false));
        let guest_cancel = Arc::new(AtomicBool::new(false));
        let stopped_seen = Arc::new(AtomicBool::new(false));
        {
            let judging_side = match judge {
                Judge::Host => host_cancel.clone(),
                _ => guest_cancel.clone(),
            };
            let waiting_side = match judge {
                Judge::Host => guest_cancel.clone(),
                _ => host_cancel.clone(),
            };
            let id = prepared.session_id.clone();
            let seen = stopped_seen.clone();
            hold_judging(held_judging(judge), move |stopped| {
                match cut {
                    Cut::JudgeCancels => {
                        judging_side.store(true, std::sync::atomic::Ordering::SeqCst)
                    }
                    Cut::WaiterCancels => {
                        waiting_side.store(true, std::sync::atomic::Ordering::SeqCst)
                    }
                    Cut::HostCloses => {
                        linking::close(&CloseLinkDto {
                            session_id: id.clone(),
                        })
                        .unwrap();
                    }
                }
                // The judging is stopped: an event, from this side's own look.
                until("the comparison was never stopped", stopped);
                seen.store(true, std::sync::atomic::Ordering::SeqCst);
            });
        }
        let (_, joining) = guest_joins_watched(
            join_dto(&prepared, &guest, mine.as_deref()),
            guest_cancel.clone(),
        );
        let peer = await_peer(&prepared);
        let served = serve_cancellable(&prepared, &peer, &host, &offered, &host_cancel);
        let host_result = if judge == Judge::GuestReply {
            let served = served.unwrap_or_else(|e| panic!("{judge:?} {cut:?}: serve: {e:#}"));
            assert_eq!(served.outcome, ServeLinkOutcome::Received);
            let replied = merged_reply(dir.path(), &prepared, &host, &served, &host_cancel);
            ended(&replied, |r| format!("{:?}", r.outcome), &tags)
        } else {
            ended(&served, |r| format!("{:?}", r.outcome), &tags)
        };
        let joined = joining.join().unwrap();
        let guest_result = ended(&joined, |r| format!("{:?}", r.outcome), &tags);
        assert!(
            stopped_seen.load(std::sync::atomic::Ordering::SeqCst),
            "{judge:?} {cut:?}"
        );
        assert_eq!(
            (&host_result, &guest_result),
            (&host_ends, &guest_ends),
            "{judge:?} {cut:?}"
        );
        // The judging side kept nothing, and no side says its copy was taken there.
        let judging_end = match judge {
            Judge::Host => &host,
            _ => &guest,
        };
        assert!(
            judging_end.received().is_empty(),
            "{judge:?} {cut:?}: {:?}",
            judging_end.received()
        );
        let sender_says_taken = match judge {
            Judge::Host => matches!(
                &guest_result,
                Ended::Said(o) if o == "SentMine"
            ),
            _ => matches!(
                &host_result,
                Ended::Said(o) if o == "SentMine" || o == "Sent"
            ),
        };
        assert!(!sender_says_taken, "{judge:?} {cut:?}");
        // "Cancelled after sent" is said only of a copy the host has: the reply's
        // case, where the guest's copy was compared and taken first.
        if matches!(&guest_result, Ended::Failed { tag, .. } if *tag == CANCELLED_AFTER_SENT_TAG) {
            assert_eq!(judge, Judge::GuestReply, "{cut:?}");
        }
        close(&prepared);
    }
}

/// A clock moved only by the test, that counts how often it was looked at: a test
/// knows from it that a side has begun a wait (its deadline taken) before it moves
/// the clock.
#[derive(Debug, Default)]
struct CountedClock {
    clock: ManualClock,
    looks: std::sync::atomic::AtomicU64,
}

impl device_link::Clock for CountedClock {
    fn now(&self) -> std::time::Instant {
        self.looks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        device_link::Clock::now(&self.clock)
    }
}

/// A sender whose receipt never comes because the judging side went silent (it
/// froze, or its machine went down) is not kept waiting past a frame's wait, far
/// short of the comparison's bound: one move of the guest's clock by
/// `IDLE_LIMIT` is enough. The guest's copy at a host that stops answering while it
/// compares: the guest says its receipt is unconfirmed, past the point of no return.
#[test]
fn a_judging_side_gone_silent_is_seen_within_the_bound() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (dir, host, here, guest, there) = two_computers();
    let (offered, mine) = judged_by(Judge::Host, dir.path(), &host, &here, &guest, &there);
    let guest_clock = Arc::new(CountedClock::default());
    let release = Arc::new(AtomicBool::new(false));
    let judging = Arc::new(AtomicBool::new(false));
    {
        let (release, judging) = (release.clone(), judging.clone());
        // The host's judging hangs, and with it the host's whole side: no frame
        // leaves it (its own clock does not move, so it says nothing).
        hold_judging(0, move |_| {
            judging.store(true, std::sync::atomic::Ordering::SeqCst);
            until("the test never let the host go", || {
                release.load(std::sync::atomic::Ordering::SeqCst)
            });
        });
    }
    let host_clock = Arc::new(ManualClock::new());
    let prepared = prepare(&host, &on_clock(&host_clock));
    let joining = guest_joins(
        join_dto(&prepared, &guest, mine.as_deref()),
        Setup {
            policy: AddressPolicy::Loopback,
            clock: guest_clock.clone(),
        },
    );
    let peer = await_peer(&prepared);
    let serving = {
        let (prepared, peer, host, offered) = (
            prepared.clone(),
            peer.clone(),
            host.clone(),
            offered.clone(),
        );
        std::thread::spawn(move || serve(&prepared, &peer, &host, &offered))
    };
    until("the host never began comparing", || {
        judging.load(std::sync::atomic::Ordering::SeqCst)
    });
    // The guest has taken its deadlines once it has looked at its clock twice more
    // since the host began comparing (all its bytes were sent by then): then its
    // clock moves once, by one frame's wait, in which the host says nothing.
    assert!(device_link::judge_limit(1 << 30) > device_link::IDLE_LIMIT);
    let since = guest_clock.looks.load(std::sync::atomic::Ordering::SeqCst);
    until("the guest waits for its receipt", || {
        guest_clock.looks.load(std::sync::atomic::Ordering::SeqCst) >= since + 2
    });
    guest_clock.clock.advance(device_link::IDLE_LIMIT);
    until("one frame's wait was not enough", || joining.is_finished());
    let ended = joining.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&ended.to_string(), RECEIPT_UNCONFIRMED_TAG),
        "{ended:#}"
    );
    assert!(is_past_no_return(&ended));
    // The host comes back: its guest is gone, so it keeps nothing.
    release.store(true, std::sync::atomic::Ordering::SeqCst);
    let e = serving.join().unwrap().unwrap_err();
    assert!(
        common::refusal_tags::opens(&e.to_string(), PEER_GONE_TAG),
        "{e:#}"
    );
    assert!(host.received().is_empty(), "{:?}", host.received());
    close(&prepared);
}

/// The scratch root made unwritable until dropped (Unix).
#[cfg(unix)]
struct RootLocked;

#[cfg(unix)]
impl RootLocked {
    fn now() -> Self {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(scratch_root(), std::fs::Permissions::from_mode(0o500)).unwrap();
        RootLocked
    }
}

#[cfg(unix)]
impl Drop for RootLocked {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(scratch_root(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
}

/// `e` is this side's own failure, said of the scratch root: `[link-local-error]`
/// naming that folder, never a copy that does not read.
fn of_the_scratch_root(e: &anyhow::Error, what: &str) {
    let text = format!("{e:#}");
    assert!(
        common::refusal_tags::opens(&e.to_string(), LOCAL_ERROR_TAG),
        "{what}: {text}"
    );
    assert!(text.contains(&s(scratch_root())), "{what}: {text}");
    assert!(
        !common::refusal_tags::opens(&e.to_string(), COPY_UNREADABLE_TAG),
        "{what}: {text}"
    );
}

/// H2: the folder a copy is unpacked in to be read (`skrib_format::scratch`) that
/// cannot be written is this side's own failure, `[link-local-error]` naming that
/// folder: when the copy offered is read, and when a copy that came is compared,
/// on either side. Never the copy's `[link-copy-unreadable]`: a copy that does not
/// read is still said so (`what_a_caller_must_give_is_asked_for`). A comparison
/// that failed so sends no receipt and keeps nothing.
#[cfg(unix)]
#[test]
fn a_scratch_root_that_cannot_be_written_is_this_sides_own_failure() {
    let _one = one_at_a_time();

    // The copy offered, read before the guest is taken.
    {
        let (_dir, host, here, guest, there) = two_computers();
        let offered = host.offer(&here);
        let prepared = prepare(&host, &on_loopback());
        let joining = guest_joins(
            join_dto(&prepared, &guest, Some(&guest.offer(&there))),
            on_loopback(),
        );
        let peer = await_peer(&prepared);
        let e = {
            let _locked = RootLocked::now();
            serve(&prepared, &peer, &host, &offered).unwrap_err()
        };
        of_the_scratch_root(&e, "the copy offered");
        // Nothing was taken: the guest still waits; closing tells it no.
        close(&prepared);
        assert_eq!(
            joining.join().unwrap().unwrap().outcome,
            JoinLinkOutcome::Declined
        );
    }

    // A copy that came, compared on the host, then read on a guest with none.
    for judge in [Judge::Host, Judge::GuestWithNone] {
        let _hooks = Hooks;
        let (dir, host, here, guest, there) = two_computers();
        let (offered, mine) = judged_by(judge, dir.path(), &host, &here, &guest, &there);
        let locked: Arc<Mutex<Option<RootLocked>>> = Arc::new(Mutex::new(None));
        {
            let locked = locked.clone();
            hold_judging(held_judging(judge), move |_| {
                *locked.lock().unwrap() = Some(RootLocked::now());
            });
        }
        let prepared = prepare(&host, &on_loopback());
        let joining = guest_joins(join_dto(&prepared, &guest, mine.as_deref()), on_loopback());
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &offered);
        let joined = joining.join().unwrap();
        locked.lock().unwrap().take();
        let (failed, other, judging_end) = match judge {
            Judge::Host => (served.unwrap_err(), joined.unwrap_err(), &host),
            _ => (joined.unwrap_err(), served.unwrap_err(), &guest),
        };
        of_the_scratch_root(&failed, &format!("{judge:?}"));
        assert!(judging_end.received().is_empty(), "{judge:?}");
        // No receipt left: the other side is told it was not kept.
        assert!(
            common::refusal_tags::opens(&other.to_string(), PEER_GONE_TAG),
            "{judge:?}: {other:#}"
        );
        assert!(!is_past_no_return(&other), "{judge:?}");
        close(&prepared);
    }
}

/// Grok round 5: a scratch folder that fails while the comparison unpacks a copy
/// (here a full disk: every write into it fails), after the folder itself was
/// made, is this side's own failure: `[link-local-error]` naming what failed, no
/// receipt, nothing kept, and the other side is told the copy was not kept. Never
/// a receipt saying a sound copy does not read. On the host, and on a guest with a
/// copy of its own and without one.
#[test]
fn a_full_disk_while_comparing_sends_no_receipt() {
    let _one = one_at_a_time();
    for judge in [Judge::Host, Judge::Guest, Judge::GuestWithNone] {
        let _hooks = Hooks;
        let (dir, host, here, guest, there) = two_computers();
        let (offered, mine) = judged_by(judge, dir.path(), &host, &here, &guest, &there);
        let judging_end = match judge {
            Judge::Host => host.clone(),
            _ => guest.clone(),
        };
        let faulted: Arc<Mutex<Option<skrib_format::scratch::Faulted>>> =
            Arc::new(Mutex::new(None));
        {
            let (faulted, folder) = (faulted.clone(), judging_end.scratch.clone());
            // From the judging on: the copies taken before it read as usual.
            hold_judging(held_judging(judge), move |_| {
                *faulted.lock().unwrap() = Some(skrib_format::scratch::fault_reads_in(
                    &folder,
                    skrib_format::scratch::Fault::FailWritesAfter(0),
                ));
            });
        }
        let prepared = prepare(&host, &on_loopback());
        let joining = guest_joins(join_dto(&prepared, &guest, mine.as_deref()), on_loopback());
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &offered);
        let joined = joining.join().unwrap();
        faulted.lock().unwrap().take();
        let (failed, other) = match judge {
            Judge::Host => (served.unwrap_err(), joined.unwrap_err()),
            _ => (joined.unwrap_err(), served.unwrap_err()),
        };
        let text = format!("{failed:#}");
        assert!(
            common::refusal_tags::opens(&failed.to_string(), LOCAL_ERROR_TAG),
            "{judge:?}: {text}"
        );
        assert!(text.contains("writing the file"), "{judge:?}: {text}");
        assert!(text.contains(&s(scratch_root())), "{judge:?}: {text}");
        assert!(judging_end.received().is_empty(), "{judge:?}");
        // No receipt left: the other side is told it was not kept, never that its
        // copy does not read.
        assert!(
            common::refusal_tags::opens(&other.to_string(), PEER_GONE_TAG),
            "{judge:?}: {other:#}"
        );
        assert!(!is_past_no_return(&other), "{judge:?}");
        close(&prepared);
    }
}

// ── version 2: the guest's answer, sizes, versions, waits ────────────────────

/// await_link_peer, its progress kept: the phases it reported, in order.
fn await_watched(
    prepared: &PreparedLinkDto,
) -> (
    Arc<Mutex<Vec<String>>>,
    JoinHandle<anyhow::Result<LinkPeerDto>>,
) {
    let phases = Arc::new(Mutex::new(Vec::new()));
    let seen = phases.clone();
    let id = prepared.session_id.clone();
    let waiting = std::thread::spawn(move || {
        linking::await_peer(
            &AwaitLinkPeerDto { session_id: id },
            &move |p: OperationProgress| {
                if let Some(m) = p.message {
                    seen.lock().unwrap().push(m);
                }
            },
            &never(),
        )
    });
    (phases, waiting)
}

fn phases_seen(phases: &Mutex<Vec<String>>, phase: &str) -> bool {
    phases.lock().unwrap().iter().any(|p| p == phase)
}

/// The guest learns who it reached before anything of its project leaves: the
/// host's label, and that it is met for the first time; the host meanwhile says the
/// guest decides, and offers no guest. A yes then runs the exchange; the next time,
/// the same host is known, under the label it had.
#[test]
fn the_guest_is_told_who_it_reached_and_goes_on_only_on_its_yes() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let mine = guest.offer(&there);
    let offered = host.offer(&here);
    for round in 0..2 {
        let prepared = prepare(&host, &on_loopback());
        let (phases, waiting) = await_watched(&prepared);
        let dto = join_dto(&prepared, &guest, Some(&mine));
        let reached =
            linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).expect("reach");
        assert_eq!(reached.peer_label, "the desk");
        assert_eq!(reached.peer_known, round == 1, "round {round}");
        assert_eq!(
            reached.peer_known_as,
            if round == 1 { "the desk" } else { "" }
        );
        let host_key = linking::list_paired(&ListPairedDevicesDto {
            state_dir: s(&guest.state),
        })
        .unwrap()
        .keys;
        assert_eq!(host_key.contains(&reached.peer_key), round == 1);
        // The host says the guest decides, and names no guest.
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !phases_seen(&phases, linking::PHASE_PEER_DECIDING) {
            assert!(std::time::Instant::now() < until, "the guest decides");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!waiting.is_finished());
        assert!(host.received().is_empty() && guest.received().is_empty());
        // The yes.
        let joining = {
            let join = dto.join(&reached);
            std::thread::spawn(move || linking::join(&join, &quiet(), &never()))
        };
        let peer = waiting.join().unwrap().expect("the guest said yes");
        assert_eq!(peer.peer_label, "the laptop");
        let served = serve(&prepared, &peer, &host, &offered).expect("serve");
        assert_eq!(served.outcome, ServeLinkOutcome::Identical);
        let joined = joining.join().unwrap().expect("join");
        assert_eq!(joined.outcome, JoinLinkOutcome::Identical);
        assert_eq!(joined.peer_known, round == 1);
        close(&prepared);
    }
}

/// The guest's no reaches the host as such, during its wait: nothing was sent
/// either way, neither side records the other, and the guest's session is gone.
#[test]
fn the_guests_no_reaches_the_host_and_nothing_is_sent() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let (phases, waiting) = await_watched(&prepared);
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached =
        linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).expect("reach");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !phases_seen(&phases, linking::PHASE_PEER_DECIDING) {
        assert!(std::time::Instant::now() < until, "the guest decides");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        linking::close(&CloseLinkDto {
            session_id: reached.session_id.clone(),
        })
        .unwrap()
        .outcome,
        CloseLinkOutcome::Closed
    );
    let e = waiting.join().unwrap().unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, PEER_DECLINED_TAG), "{e}");
    assert!(e.contains("declined"), "{e}");
    // The guest's session is no more: a join on it finds nothing.
    let e = linking::join(&dto.join(&reached), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, NO_SESSION_TAG), "{e}");
    // Nothing sent, nobody recorded, the host's session ended.
    assert!(host.received().is_empty() && guest.received().is_empty());
    for end in [&host, &guest] {
        let listed = linking::list_paired(&ListPairedDevicesDto {
            state_dir: s(&end.state),
        })
        .unwrap();
        assert!(listed.keys.is_empty());
    }
    let e = serve(
        &prepared,
        &LinkPeerDto {
            peer_key: "00".repeat(32),
            ..Default::default()
        },
        &host,
        &host.project(),
    )
    .unwrap_err()
    .to_string();
    assert!(common::refusal_tags::opens(&e, PEER_DECLINED_TAG), "{e}");
    assert_eq!(close(&prepared), CloseLinkOutcome::NotOpen);
    assert!(linking::open_session_ids().is_empty());
}

/// A guest whose writer does not answer within the time the host waits: both sides
/// end, each said so, nothing sent. On one clock both sides keep: the host ends at
/// its limit, and the guest, seeing it go past that limit, says why.
#[test]
fn a_guest_that_does_not_answer_in_time_ends_both_sides() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let clock = Arc::new(ManualClock::new());
    let setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    };
    let prepared = prepare(&host, &setup);
    let (phases, waiting) = await_watched(&prepared);
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached = linking::reach_with(&dto.reach(), &setup, &quiet(), &never()).expect("reach");
    // The host's limit runs from when it took the guest in: the clock moves once
    // the host says the guest decides.
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !phases_seen(&phases, linking::PHASE_PEER_DECIDING) {
        assert!(std::time::Instant::now() < until, "the guest decides");
        std::thread::sleep(Duration::from_millis(5));
    }
    clock.advance(link_management::GUEST_CONFIRM_LIMIT);
    let e = waiting.join().unwrap().unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, UNANSWERED_TAG), "{e}");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let e = loop {
        let e = linking::join(&dto.join(&reached), &quiet(), &never())
            .unwrap_err()
            .to_string();
        // The guest's own watcher sees the host go, past its limit.
        if common::refusal_tags::opens(&e, UNANSWERED_TAG) {
            break e;
        }
        assert!(std::time::Instant::now() < until, "{e}");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(!e.is_empty());
    assert!(host.received().is_empty() && guest.received().is_empty());
    assert!(
        linking::open_session_ids()
            .iter()
            .all(|id| *id != reached.session_id)
    );
    close(&prepared);
}

/// A copy announced over what its receiver takes is refused before a byte of it
/// moves, said on both sides, the size announced handed back; nothing is kept, and
/// the side whose copy it was is not past its point of no return. Both ways: the
/// guest's newer copy to the host, and the host's newer copy to the guest.
#[test]
fn a_copy_over_the_limit_is_refused_before_it_moves_both_ways() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    for host_newer in [false, true] {
        let (_dir, host, here, guest, there) = two_computers();
        if host_newer {
            here.write_scene(0, "Written at the desk.");
            here.save();
        } else {
            there.write_scene(0, "Written on the laptop.");
            there.save();
        }
        let offered = host.offer(&here);
        let mine = guest.offer(&there);
        let size = std::fs::metadata(if host_newer { &offered } else { &mine })
            .unwrap()
            .len();
        linking::set_copy_limit(Some(size - 1));
        let prepared = prepare(&host, &on_loopback());
        let joining = guest_joins(join_dto(&prepared, &guest, Some(&mine)), on_loopback());
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &offered).unwrap_err();
        let joined = joining.join().unwrap().unwrap_err();
        linking::set_copy_limit(None);
        for (side, e) in [("host", &served), ("guest", &joined)] {
            let text = e.to_string();
            assert!(
                common::refusal_tags::opens(&text, COPY_TOO_LARGE_TAG),
                "{side}: {e:#}"
            );
            assert!(
                format!("{e:#}").contains(&size.to_string()),
                "{side}: {e:#}"
            );
            assert!(!is_past_no_return(e), "{side}: {e:#}");
        }
        assert!(host.received().is_empty() && guest.received().is_empty());
        close(&prepared);
    }
}

/// The size each side announced is handed back with the outcome.
#[test]
fn the_size_of_what_the_other_side_announced_is_handed_back() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    there.write_scene(0, "Written on the laptop.");
    there.save();
    let offered = host.offer(&here);
    let mine = guest.offer(&there);
    let (served, joined) = exchange(&host, &offered, &guest, Some(&mine));
    assert_eq!(served.outcome, ServeLinkOutcome::Received);
    assert_eq!(
        served.peer_copy_size,
        std::fs::metadata(&mine).unwrap().len()
    );
    assert_eq!(
        joined.peer_copy_size,
        std::fs::metadata(&offered).unwrap().len()
    );
    let (_, joined) = exchange(&host, &offered, &guest, None);
    assert_eq!(joined.outcome, JoinLinkOutcome::Received);
    assert_eq!(
        joined.peer_copy_size,
        std::fs::metadata(&offered).unwrap().len()
    );
}

/// A guest of another version (1, never released, or 3, a later one) is refused at
/// its hello and told so; the host's wait says so, and the session listens on for a
/// guest of this version. A host of another version refuses this guest likewise.
#[test]
fn another_version_is_refused_on_both_sides_and_said() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    let mine = guest.offer(&there);
    for version in [1u8, 3] {
        let prepared = prepare(&host, &on_loopback());
        linking::set_guest_version(Some(version));
        let e = guest_join_with(
            &join_dto(&prepared, &guest, Some(&mine)),
            &on_loopback(),
            &quiet(),
            &never(),
        )
        .unwrap_err();
        linking::set_guest_version(None);
        assert!(
            common::refusal_tags::opens(&e.to_string(), OTHER_VERSION_TAG),
            "{version}: {e:#}"
        );
        assert!(format!("{e:#}").contains("update both"), "{e:#}");
        let e = linking::await_peer(
            &AwaitLinkPeerDto {
                session_id: prepared.session_id.clone(),
            },
            &quiet(),
            &never(),
        )
        .unwrap_err()
        .to_string();
        assert!(common::refusal_tags::opens(&e, OTHER_VERSION_TAG), "{e}");
        // The session listens on: a guest of this version gets in.
        let joining = guest_joins(join_dto(&prepared, &guest, Some(&mine)), on_loopback());
        let peer = await_peer(&prepared);
        let served = serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
        assert_eq!(served.outcome, ServeLinkOutcome::Identical);
        joining.join().unwrap().expect("join");
        close(&prepared);

        linking::set_host_version(Some(version));
        let prepared = prepare(&host, &on_loopback());
        linking::set_host_version(None);
        let e = guest_join_with(
            &join_dto(&prepared, &guest, Some(&mine)),
            &on_loopback(),
            &quiet(),
            &never(),
        )
        .unwrap_err()
        .to_string();
        assert!(common::refusal_tags::opens(&e, OTHER_VERSION_TAG), "{e}");
        assert!(host.received().is_empty() && guest.received().is_empty());
        close(&prepared);
    }
}

/// A test that moved a [`CountedClock`] knows the side reading it has looked since,
/// and decided on what it saw, once it was read twice more (one look may have
/// begun before the move).
impl CountedClock {
    fn advance(&self, by: Duration) {
        self.clock.advance(by);
    }

    /// Wait, for at most ten seconds, until the clock was read twice since now.
    fn looked_twice(&self) {
        let from = self.looks.load(std::sync::atomic::Ordering::SeqCst);
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while self.looks.load(std::sync::atomic::Ordering::SeqCst) < from + 2 {
            assert!(std::time::Instant::now() < until, "the clock is not read");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// At wait_secs 0 the guest waits eleven minutes for the host's writer's yes, and,
/// once its copy was taken, the host's whole review for the result of a merge: on
/// its own clock, the guest still waits at 59 minutes, and gives up past 60.
#[test]
fn the_guests_default_waits_cover_the_hosts_answer_and_its_review() {
    let _one = one_at_a_time();
    // Before the yes.
    let (_dir, host, here, guest, there) = two_computers();
    let clock = Arc::new(CountedClock::default());
    let guest_setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    };
    // The host on a clock that does not move: neither its own limits nor its
    // keep-alives decide this test, only the guest's waits.
    let host_setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: Arc::new(ManualClock::new()),
    };
    let mut dto = join_dto(
        &prepare(&host, &host_setup),
        &guest,
        Some(&guest.offer(&there)),
    );
    dto.wait_secs = 0;
    let prepared_id = linking::open_session_ids()[0].clone();
    let (waiting, joining) = {
        let waiting = Arc::new(AtomicBool::new(false));
        let seen = waiting.clone();
        let dto = dto.clone();
        let setup = guest_setup.clone();
        (
            waiting,
            std::thread::spawn(move || {
                let progress = move |p: OperationProgress| {
                    if p.percentage >= 5.0 && p.message.as_deref() == Some(linking::PHASE_WAITING) {
                        seen.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                };
                guest_join_with(&dto, &setup, &progress, &never())
            }),
        )
    };
    raised(&waiting, "the guest waits for the yes");
    // Its deadline taken: it reads its clock in its wait.
    clock.looked_twice();
    // The documented defaults, not the constants that hold them: eleven minutes for
    // the yes, the host's review limit afterwards.
    assert_eq!(linking::DEFAULT_WAIT, Duration::from_secs(11 * 60));
    clock.advance(Duration::from_secs(11 * 60) - Duration::from_secs(1));
    clock.looked_twice();
    assert!(
        !joining.is_finished(),
        "still waiting just before eleven minutes"
    );
    clock.advance(Duration::from_secs(2));
    let e = joining.join().unwrap().unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, TIMED_OUT_TAG), "{e}");
    let _ = linking::close(&CloseLinkDto {
        session_id: prepared_id,
    });

    // After the copy was taken: both changed, the host reviews.
    here.write_scene(0, "Written at the desk.");
    here.save();
    there.write_scene(1, "Written on the laptop.");
    there.save();
    let prepared = prepare(&host, &host_setup);
    let mut dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    dto.wait_secs = 0;
    let (waiting, joining) =
        guest_joins_watched_on(dto, Arc::new(AtomicBool::new(false)), guest_setup, 65.0);
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    assert_eq!(served.relation, LinkRelation::BothChanged);
    raised(&waiting, "the guest waits for the result");
    clock.advance(link_management::REVIEW_LIMIT - Duration::from_secs(60));
    clock.looked_twice();
    assert!(!joining.is_finished(), "still waiting at 59 minutes");
    clock.advance(Duration::from_secs(61));
    let e = joining.join().unwrap().unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, TIMED_OUT_TAG), "{e}");
    close(&prepared);
}

/// The host's limit for the guest's answer runs from a moment a little earlier than
/// the guest's own: a host that ends the session at its limit is said to the guest
/// as its writer not having answered in time, not as a host that closed its
/// session, when its goodbye comes within the grace of the guest's own limit.
#[test]
fn a_host_that_times_the_guest_out_is_said_as_unanswered() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let (host_clock, guest_clock) = (Arc::new(ManualClock::new()), Arc::new(ManualClock::new()));
    let host_setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: host_clock.clone(),
    };
    let guest_setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: guest_clock.clone(),
    };
    let prepared = prepare(&host, &host_setup);
    let (phases, waiting) = await_watched(&prepared);
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached =
        linking::reach_with(&dto.reach(), &guest_setup, &quiet(), &never()).expect("reach");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !phases_seen(&phases, linking::PHASE_PEER_DECIDING) {
        assert!(std::time::Instant::now() < until, "the guest decides");
        std::thread::sleep(Duration::from_millis(5));
    }
    // The guest's clock three seconds short of its own limit; the host's at its.
    guest_clock.advance(link_management::GUEST_CONFIRM_LIMIT - Duration::from_secs(3));
    host_clock.advance(link_management::GUEST_CONFIRM_LIMIT);
    let e = waiting.join().unwrap().unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, UNANSWERED_TAG), "{e}");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let e = loop {
        let e = linking::join(&dto.join(&reached), &quiet(), &never())
            .unwrap_err()
            .to_string();
        if !common::refusal_tags::opens(&e, NOT_CONFIRMED_TAG)
            && (common::refusal_tags::opens(&e, UNANSWERED_TAG)
                || common::refusal_tags::opens(&e, SESSION_CLOSED_TAG))
        {
            break e;
        }
        assert!(std::time::Instant::now() < until, "{e}");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(common::refusal_tags::opens(&e, UNANSWERED_TAG), "{e}");
    close(&prepared);
}

/// A guest says it is still there until it reads the host's yes: a keep-alive it
/// sent just before is read by the host ahead of its offer, and passed over.
#[test]
fn a_keep_alive_ahead_of_the_guests_offer_is_passed_over() {
    let _one = one_at_a_time();
    let (_dir, host, here, _guest, _there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let mut guest = pretender(&prepared.payload);
    let peer = await_peer(&prepared);
    let offered = host.offer(&here);
    let serving = {
        let (prepared, peer, scratch) = (prepared.clone(), peer.clone(), s(&host.scratch));
        std::thread::spawn(move || {
            linking::serve(
                &ServeLinkDto {
                    session_id: prepared.session_id.clone(),
                    peer_key: peer.peer_key.clone(),
                    offered_path: s(&offered),
                    scratch_dir: scratch,
                },
                &quiet(),
                &never(),
            )
        })
    };
    let wait = device_link::Wait::Idle;
    let mut next = || loop {
        match guest.recv(&never(), wait, "the host").unwrap() {
            device_link::Message::Judging => continue,
            other => break other,
        }
    };
    assert_eq!(
        next(),
        device_link::Message::Decision(device_link::Decision::Accept)
    );
    assert!(matches!(next(), device_link::Message::Offer(_)));
    guest
        .send(&device_link::Message::Judging, &never())
        .unwrap();
    guest
        .send(
            &device_link::Message::Offer(device_link::Offer {
                copy: Some(device_link::CopyFacts {
                    size: 1,
                    state_fp: "x".into(),
                    unique_id: "another project".into(),
                }),
            }),
            &never(),
        )
        .unwrap();
    let served = serving.join().unwrap().expect("serve");
    assert_eq!(served.outcome, ServeLinkOutcome::DifferentProject);
    drop(guest);
    close(&prepared);
}

/// One guest's session at a time, taken in the same step as the look: a reach
/// while another reaches, and a reach while a join runs, are both busy.
#[test]
fn one_guest_session_at_a_time_from_the_first_connection() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    // A device that takes the connection and says nothing: the first reach waits
    // in its handshake.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut slow = join_dto(&prepare(&host, &on_loopback()), &guest, None);
    let prepared_id = linking::open_session_ids()[0].clone();
    slow.payload = String::new();
    slow.address = silent.local_addr().unwrap().to_string();
    slow.code = "0000-0000-0000-0000-0000".into();
    let cancel = Arc::new(AtomicBool::new(false));
    let reaching = {
        let (slow, cancel) = (slow.clone(), cancel.clone());
        std::thread::spawn(move || {
            linking::reach_with(&slow.reach(), &on_loopback(), &quiet(), &cancel)
        })
    };
    let (_held, _) = silent.accept().unwrap();
    let other = join_dto(&prepare_again(&host, &prepared_id), &guest, None);
    let e = linking::reach_with(&other.reach(), &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, BUSY_TAG), "{e}");
    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(reaching.join().unwrap().is_err());
    let _ = linking::close(&CloseLinkDto {
        session_id: prepared_id,
    });

    // A join under way holds the slot too.
    let prepared = prepare(&host, &on_loopback());
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).unwrap();
    let joining = {
        let join = dto.join(&reached);
        std::thread::spawn(move || linking::join(&join, &quiet(), &never()))
    };
    let peer = await_peer(&prepared);
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, BUSY_TAG), "{e}");
    serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    joining.join().unwrap().expect("join");
    close(&prepared);
    assert!(linking::open_session_ids().is_empty());
}

/// The prepared session of `id`, for a second guest's look: the same one.
fn prepare_again(_host: &End, id: &str) -> PreparedLinkDto {
    PreparedLinkDto {
        session_id: id.to_string(),
        payload: "skribisto-link:1?a=127.0.0.1&p=9&k=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&n=x"
            .into(),
        ..Default::default()
    }
}

/// A reach cancelled as it registers the session (its caller gone) closes it at
/// once: the host is told no, and nothing is held for nobody.
#[test]
fn a_reach_cancelled_as_it_registers_holds_nothing() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let (_phases, waiting) = await_watched(&prepared);
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let cancel = Arc::new(AtomicBool::new(false));
    let raise = cancel.clone();
    // Cancelled once the host is reached and before the session is handed back.
    let progress = move |p: OperationProgress| {
        if p.percentage >= 3.0 {
            raise.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    };
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &progress, &cancel)
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, CANCELLED_TAG), "{e}");
    assert_eq!(
        linking::open_session_ids(),
        vec![prepared.session_id.clone()]
    );
    let e = waiting.join().unwrap().unwrap_err().to_string();
    assert!(common::refusal_tags::opens(&e, PEER_DECLINED_TAG), "{e}");
    close(&prepared);
}

/// The two sides record each other on the same step: the host as the guest's
/// offer comes, the guest as the host's verdict that follows. A break between
/// the two (the guest gone before the verdict) leaves the guest's list as it was:
/// the next time, the guest says "first time" again, the safe way round.
#[test]
fn the_guest_records_the_host_only_once_the_host_has() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let cancel = Arc::new(AtomicBool::new(false));
    let (waiting, joining) = guest_joins_watched(
        join_dto(&prepared, &guest, Some(&guest.offer(&there))),
        cancel.clone(),
    );
    let flag = waiting.clone();
    linking::set_before_verdict(Some(Box::new(move |peer_left| {
        raised(&flag, "the guest waits for the verdict");
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !peer_left() {
            assert!(std::time::Instant::now() < until, "the guest leaves");
            std::thread::sleep(Duration::from_millis(5));
        }
    })));
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    assert_eq!(served.outcome, ServeLinkOutcome::PeerLeft);
    assert!(joining.join().unwrap().is_err());
    let listed = |end: &End| {
        linking::list_paired(&ListPairedDevicesDto {
            state_dir: s(&end.state),
        })
        .unwrap()
        .keys
        .len()
    };
    assert_eq!(
        listed(&host),
        1,
        "the host recorded the guest as its offer came"
    );
    assert_eq!(
        listed(&guest),
        0,
        "the guest had no verdict: it recorded nothing"
    );
    close(&prepared);
}

/// A guest's session that ends on its own while its writer decides is told to the
/// caller that holds it, with why: the host closed its session.
#[test]
fn a_session_that_ends_while_the_guest_decides_is_told() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let said = Arc::new(Mutex::new(Vec::<String>::new()));
    let heard = said.clone();
    let reached = linking::reach_told_with(
        &dto.reach(),
        &on_loopback(),
        &quiet(),
        &never(),
        Arc::new(move |text: &str| heard.lock().unwrap().push(text.to_string())),
    )
    .expect("reach");
    assert!(said.lock().unwrap().is_empty());
    close(&prepared);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while said.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < until, "the end is told");
        std::thread::sleep(Duration::from_millis(5));
    }
    let said = said.lock().unwrap().clone();
    assert_eq!(said.len(), 1);
    assert_eq!(
        common::refusal_tags::path_after(&said[0], SESSION_CLOSED_TAG).as_deref(),
        Some(reached.session_id.as_str())
    );
    // Closing it now finds nothing to tell the host.
    assert_eq!(
        linking::close(&CloseLinkDto {
            session_id: reached.session_id,
        })
        .unwrap()
        .outcome,
        CloseLinkOutcome::NotOpen
    );
}

/// The copy offered is taken by reach_link, before the host is reached: what the
/// writer saves after that changes nothing of this exchange, and join_link has
/// nothing to read before its yes.
#[test]
fn the_copy_offered_is_the_one_taken_at_reach() {
    let _one = one_at_a_time();
    let (_dir, host, here, guest, there) = two_computers();
    let mine = guest.offer(&there);
    let prepared = prepare(&host, &on_loopback());
    let dto = join_dto(&prepared, &guest, Some(&mine));
    let reached =
        linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).expect("reach");
    // The file at the path no longer reads as a project.
    std::fs::write(&mine, b"no longer a project").unwrap();
    let joining = {
        let join = dto.join(&reached);
        std::thread::spawn(move || linking::join(&join, &quiet(), &never()))
    };
    let peer = await_peer(&prepared);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    assert_eq!(served.outcome, ServeLinkOutcome::Identical);
    assert_eq!(
        joining.join().unwrap().expect("join").outcome,
        JoinLinkOutcome::Identical
    );
}

/// Pause the guests' watchers, and let the host say it is still there: on return
/// that word waits unread on the session of `reached`.
fn a_keep_alive_waits_unread(clock: &ManualClock, reached: &LinkReachedDto) {
    linking::WATCHERS_PAUSED.store(true, std::sync::atomic::Ordering::SeqCst);
    // A look under way as the pause began has ended, and nothing waited: the host
    // has nothing to say before its interval has passed.
    std::thread::sleep(device_link::POLL * 4);
    assert!(!linking::guest_has_unread(&reached.session_id));
    clock.advance(device_link::KEEPALIVE_EVERY);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !linking::guest_has_unread(&reached.session_id) {
        assert!(std::time::Instant::now() < until, "the host's keep-alive");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The host leaves while a keep-alive of its own waits unread on the guest's side:
/// the yes said then is told the host left, and is not said to nobody. The
/// counterpart of [`a_yes_said_over_an_unread_keep_alive_goes_through`].
#[test]
fn a_yes_said_over_an_unread_keep_alive_and_a_goodbye_finds_the_host_gone() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, _here, guest, there) = two_computers();
    let clock = Arc::new(ManualClock::new());
    let setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    };
    let prepared = prepare(&host, &setup);
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached = linking::reach_with(&dto.reach(), &setup, &quiet(), &never()).expect("reach");
    a_keep_alive_waits_unread(&clock, &reached);
    assert_eq!(close(&prepared), CloseLinkOutcome::Closed);
    let e = linking::join(&dto.join(&reached), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, SESSION_CLOSED_TAG), "{e}");
    assert!(linking::open_session_ids().is_empty());
}

/// A session that ended on its own keeps its reason while another reach runs: the
/// yes given to it is told why it ended, not that no such session is open. The
/// copy it offered is gone from the scratch folder at once.
#[test]
fn a_session_that_ended_keeps_its_reason_past_another_reach() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let first = prepare(&host, &on_loopback());
    let dto = join_dto(&first, &guest, Some(&guest.offer(&there)));
    let ended =
        linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).expect("reach");
    close(&first);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !linking::guest_ended_on_its_own(&ended.session_id) || !offered_copies(&guest).is_empty()
    {
        assert!(
            std::time::Instant::now() < until,
            "the session ends, and lets go of its copy"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // It holds nothing: another reach is not busy because of it.
    let second = prepare(&host, &on_loopback());
    let other = join_dto(&second, &guest, None);
    let reached =
        linking::reach_with(&other.reach(), &on_loopback(), &quiet(), &never()).expect("reach");
    let e = linking::join(&dto.join(&ended), &quiet(), &never())
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, SESSION_CLOSED_TAG), "{e}");
    // The one reached since is held all the same.
    assert_eq!(
        linking::close(&CloseLinkDto {
            session_id: reached.session_id,
        })
        .unwrap()
        .outcome,
        CloseLinkOutcome::Closed
    );
    close(&second);
}

/// The private copies of files offered in `end`'s scratch folder.
fn offered_copies(end: &End) -> Vec<PathBuf> {
    std::fs::read_dir(&end.scratch)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(".offered-"))
        })
        .collect()
}

/// The writer's yes said while a keep-alive of the host's waits unread (the
/// watcher had not looked since it came): the keep-alive is passed over, and the
/// exchange runs. It used to be taken for the host's goodbye.
#[test]
fn a_yes_said_over_an_unread_keep_alive_goes_through() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    let clock = Arc::new(ManualClock::new());
    let setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    };
    let prepared = prepare(&host, &setup);
    let (phases, waiting) = await_watched(&prepared);
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached = linking::reach_with(&dto.reach(), &setup, &quiet(), &never()).expect("reach");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !phases_seen(&phases, linking::PHASE_PEER_DECIDING) {
        assert!(std::time::Instant::now() < until, "the guest decides");
        std::thread::sleep(Duration::from_millis(5));
    }
    a_keep_alive_waits_unread(&clock, &reached);
    let joining = {
        let join = dto.join(&reached);
        std::thread::spawn(move || linking::join(&join, &quiet(), &never()))
    };
    let peer = waiting.join().unwrap().expect("the guest said yes");
    linking::WATCHERS_PAUSED.store(false, std::sync::atomic::Ordering::SeqCst);
    let served = serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    assert_eq!(served.outcome, ServeLinkOutcome::Identical);
    assert_eq!(
        joining.join().unwrap().expect("join").outcome,
        JoinLinkOutcome::Identical
    );
    close(&prepared);
}

/// A reach already cancelled as it starts reaches nobody, and leaves nothing in the
/// scratch folder. (A cancel in the middle of the copy, and after it, are
/// `linking`'s own tests.)
#[test]
fn a_reach_cancelled_from_the_start_reaches_nobody() {
    let _one = one_at_a_time();
    let (_dir, host, _here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let cancel = AtomicBool::new(true);
    let e = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &cancel)
        .unwrap_err()
        .to_string();
    assert!(common::refusal_tags::opens(&e, CANCELLED_TAG), "{e}");
    assert!(offered_copies(&guest).is_empty());
    assert_eq!(
        linking::open_session_ids(),
        vec![prepared.session_id.clone()]
    );
    close(&prepared);
}

/// A reach beside a join finds the slot taken at every moment of the join, also
/// the one where the join has taken the channel out of the session: the slot is
/// marked as joining in the same step as the session is found held.
#[test]
fn a_reach_while_a_join_takes_the_channel_is_busy() {
    let _one = one_at_a_time();
    let _hooks = Hooks;
    let (_dir, host, here, guest, there) = two_computers();
    let prepared = prepare(&host, &on_loopback());
    let dto = join_dto(&prepared, &guest, Some(&guest.offer(&there)));
    let reached = linking::reach_with(&dto.reach(), &on_loopback(), &quiet(), &never()).unwrap();
    let said = Arc::new(Mutex::new(None));
    {
        let (said, beside) = (said.clone(), dto.reach());
        linking::set_after_channel_taken(Some(Box::new(move || {
            let reached = linking::reach_with(&beside, &on_loopback(), &quiet(), &never());
            *said.lock().unwrap() = Some(reached.map(|_| ()).map_err(|e| e.to_string()));
        })));
    }
    let joining = {
        let join = dto.join(&reached);
        std::thread::spawn(move || linking::join(&join, &quiet(), &never()))
    };
    let peer = await_peer(&prepared);
    serve(&prepared, &peer, &host, &host.offer(&here)).expect("serve");
    joining.join().unwrap().expect("join");
    let said = said.lock().unwrap().take().expect("the reach beside ran");
    let e = said.expect_err("a second guest's session beside the join");
    assert!(common::refusal_tags::opens(&e, BUSY_TAG), "{e}");
    close(&prepared);
    assert!(linking::open_session_ids().is_empty());
}
