// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Nothing listens before a session is prepared, and nothing is left once it ends:
//! no listening socket of this process, no thread of a session.
//!
//! Read from the system (Linux's `/proc`): the listening TCP sockets whose inode is
//! one of this process's open files, and this process's threads by name. Alone in
//! its test binary, so no other test opens a socket meanwhile; one test, for the
//! same reason.

#![cfg(target_os = "linux")]

use device_link::{AddressPolicy, ManualClock};
use link_management::linking::{self, Setup};
use link_management::*;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// This process's TCP sockets in the listening state.
fn listening_sockets() -> usize {
    let mine: HashSet<String> = std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|e| std::fs::read_link(e.ok()?.path()).ok())
        .filter_map(|target| {
            let t = target.to_string_lossy().into_owned();
            t.strip_prefix("socket:[")?
                .strip_suffix(']')
                .map(str::to_string)
        })
        .collect();
    let mut count = 0;
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Ok(text) = std::fs::read_to_string(table) else {
            continue;
        };
        for line in text.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            // `st` 0A is LISTEN; the inode is the tenth field.
            if fields.len() > 9 && fields[3] == "0A" && mine.contains(fields[9]) {
                count += 1;
            }
        }
    }
    count
}

/// This process's threads that are a session's.
fn session_threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path().join("comm")).ok())
        .filter(|name| {
            let name = name.trim();
            name == device_link::host::SESSION_THREAD
                || name == device_link::host::ATTEMPT_THREAD
                || name == device_link::host::ANSWER_THREAD
                || name == linking::GUEST_WATCH_THREAD
        })
        .count()
}

/// Wait, in real time and for at most ten seconds, until `done`.
fn soon(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn nothing_listens_before_prepare_and_nothing_is_left_after_a_session() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state").to_string_lossy().into_owned();
    let quiet = |_: common::long_operation::OperationProgress| {};

    // Before prepare_link: what reads or forgets the devices listens on nothing.
    assert_eq!(listening_sockets(), 0);
    linking::list_paired(&ListPairedDevicesDto {
        state_dir: state.clone(),
    })
    .unwrap();
    linking::forget_paired(&ForgetPairedDeviceDto {
        state_dir: state.clone(),
        key: "00".repeat(32),
    })
    .unwrap();
    assert_eq!(listening_sockets(), 0);
    assert_eq!(session_threads(), 0);

    // prepare_link: one listener, one thread. close_link: none.
    let clock = Arc::new(ManualClock::new());
    let setup = Setup {
        policy: AddressPolicy::Loopback,
        clock: clock.clone(),
    };
    let prepare = || {
        linking::prepare_with(
            &PrepareLinkDto {
                label: "the desk".into(),
                state_dir: state.clone(),
                allowed_addresses: Vec::new(),
            },
            &setup,
        )
        .unwrap()
    };
    let prepared = prepare();
    assert_eq!(listening_sockets(), 1);
    assert_eq!(session_threads(), 1);
    linking::close(&CloseLinkDto {
        session_id: prepared.session_id.clone(),
    })
    .unwrap();
    assert_eq!(listening_sockets(), 0);
    assert_eq!(session_threads(), 0);

    // Ten minutes on the session's clock: the listener and the thread go on their
    // own.
    let prepared = prepare();
    assert_eq!(listening_sockets(), 1);
    clock.advance(device_link::LISTEN_FOR);
    soon("the session's thread ends", || session_threads() == 0);
    assert_eq!(listening_sockets(), 0);
    // Ended on its own, nothing closed it, and the process still lists it so a step
    // can say why: no thread and no socket of it is left all the same.
    assert!(linking::open_session_ids().contains(&prepared.session_id));
    let waited = linking::await_peer(
        &AwaitLinkPeerDto {
            session_id: prepared.session_id.clone(),
        },
        &quiet,
        &AtomicBool::new(false),
    )
    .unwrap_err()
    .to_string();
    assert!(
        common::refusal_tags::opens(&waited, EXPIRED_TAG),
        "{waited}"
    );
    linking::close(&CloseLinkDto {
        session_id: prepared.session_id,
    })
    .unwrap();
    assert!(linking::open_session_ids().is_empty());

    // A guest in, its writer deciding: the host's thread and the one reading the
    // guest's answer, the guest's watcher. The guest's no: none of them is left.
    let prepared = prepare();
    let guest_state = dir.path().join("guest").to_string_lossy().into_owned();
    let reached = linking::reach_with(
        &ReachLinkDto {
            payload: prepared.payload.clone(),
            label: "the laptop".into(),
            state_dir: guest_state.clone(),
            scratch_dir: dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        },
        &setup,
        &quiet,
        &AtomicBool::new(false),
    )
    .unwrap();
    soon("the host reads the guest's answer", || {
        session_threads() == 3
    });
    // Three threads are also the host's, the attempt that let the guest in and the
    // guest's watcher, a moment before the host takes the guest and stops
    // listening: waited for, not looked at once.
    soon("the host stops listening once a guest is in", || {
        listening_sockets() == 0
    });
    linking::close(&CloseLinkDto {
        session_id: reached.session_id.clone(),
    })
    .unwrap();
    soon("the guest's no ends the session", || session_threads() == 0);
    linking::close(&CloseLinkDto {
        session_id: prepared.session_id.clone(),
    })
    .unwrap();

    // The same, the guest's writer not answering: its time on the session's clock
    // ends both sides on their own.
    let prepared = prepare();
    let reached = linking::reach_with(
        &ReachLinkDto {
            payload: prepared.payload.clone(),
            label: "the laptop".into(),
            state_dir: guest_state,
            scratch_dir: dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        },
        &setup,
        &quiet,
        &AtomicBool::new(false),
    )
    .unwrap();
    soon("the host reads the guest's answer", || {
        session_threads() == 3
    });
    clock.advance(device_link::GUEST_CONFIRM_LIMIT + Duration::from_secs(10));
    soon("both sides end on their own", || session_threads() == 0);
    for id in [reached.session_id, prepared.session_id] {
        linking::close(&CloseLinkDto { session_id: id }).unwrap();
    }
    assert!(linking::open_session_ids().is_empty());
}
