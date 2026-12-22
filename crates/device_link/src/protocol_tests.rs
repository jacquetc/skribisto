// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The session, the handshake and the wire, between a host and a guest on
//! loopback, honest and hostile.

use crate::address::AddressPolicy;
use crate::channel::Channel;
use crate::clock::{Clock, ManualClock};
use crate::code::TypedCode;
use crate::handshake::{self, Mode};
use crate::host::{EndReason, HostStage};
use crate::join::{JoinConfig, JoinTarget};
use crate::message::{CopyFacts, Decision, Message, ReceiptSays};
use crate::payload::Payload;
use crate::state::DeviceKeys;
use crate::test_support::*;
use crate::wire::{Conn, MAX_FRAME_BYTES, MAX_HANDSHAKE_FRAME, Wait};
use crate::{CONFIRM_LIMIT, HANDSHAKE_LIMIT, LISTEN_FOR, LinkError, MAX_CONNECTIONS, REVIEW_LIMIT};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// A host, and a guest in its session: the host's channel taken as confirmed,
/// the guest's channel, and the clock.
fn connected() -> (Arc<ManualClock>, crate::HostSession, Channel, Channel) {
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "the laptop",
        &clock,
    )
    .unwrap();
    let peer = waited(&host).unwrap();
    let served = host.take_confirmed(&peer.key_hex()).unwrap();
    (clock, host, served, guest)
}

fn files_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn facts(size: u64) -> CopyFacts {
    CopyFacts {
        size,
        state_fp: "fp".into(),
        unique_id: "id".into(),
    }
}

// ── the handshake ────────────────────────────────────────────────────────────

/// Each side learns the other's key and label as the handshake proved them, and
/// nothing listens once the guest is in.
#[test]
fn a_guest_with_the_qr_code_opens_the_session() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host_keys = DeviceKeys::generate().unwrap();
    let host_public = *host_keys.public();
    let host = crate::HostSession::open(crate::HostConfig::new(
        "the desk",
        host_keys,
        AddressPolicy::Loopback,
        clock.clone(),
    ))
    .unwrap();
    assert_eq!(host.stage(), HostStage::Listening);
    let guest_keys = DeviceKeys::generate().unwrap();
    let mut guest = join_as(&scanned(&host), &guest_keys, "the laptop", &clock).unwrap();
    assert_eq!(guest.peer().key, host_public);
    assert_eq!(guest.peer().label, "the desk");

    let peer = waited(&host).unwrap();
    assert_eq!(peer.key, *guest_keys.public());
    assert_eq!(peer.label, "the laptop");
    assert_eq!(host.stage(), HostStage::PeerArrived);
    assert!(!host.listening(), "one guest, then nothing listens");

    let mut served = host.take_confirmed(&peer.key_hex().to_uppercase()).unwrap();
    served
        .send(&Message::Decision(Decision::Accept), &never())
        .unwrap();
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a decision").unwrap(),
        Message::Decision(Decision::Accept)
    );
    guest.send(&Message::Bye, &never()).unwrap();
    assert_eq!(
        served.recv(&never(), Wait::Idle, "bye").unwrap(),
        Message::Bye
    );
    host.finish(Some(served));
    assert_eq!(host.stage(), HostStage::Ended(EndReason::Finished));
}

/// The typed code path: an address and a code typed, groups and case as a writer
/// types them, open the session as the QR code does.
#[test]
fn a_guest_with_the_typed_code_opens_the_session() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let address = format!("{}:{}", host.addresses()[0], host.port());
    let typed = host.typed_code().to_lowercase().replace('-', " ");
    let target = JoinTarget::typed(&address, &typed).unwrap();
    let guest = join_as(
        &target,
        &DeviceKeys::generate().unwrap(),
        "the laptop",
        &clock,
    )
    .unwrap();
    assert_eq!(guest.peer().label, "the desk");
    assert_eq!(waited(&host).unwrap().label, "the laptop");
}

/// A wrong secret is refused, said as such, and counted; the session listens on.
#[test]
fn a_wrong_secret_is_refused_and_counted() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut wrong = Payload::parse(&host.payload()).unwrap();
    wrong.secret = crate::code::Secret::generate().unwrap();
    let e = join_as(
        &JoinTarget::Payload(wrong),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap_err();
    // The QR code's secret is in the prologue too: a wrong one fails at message 1,
    // before the code is used, and is told so; the host counts it all the same.
    assert!(matches!(e, LinkError::HandshakeRefused { .. }), "{e}");
    wait_for_stage(&host, |_| host.failed_attempts() == 1);
    assert_eq!(host.stage(), HostStage::Listening);

    // A wrong typed code too.
    let address = format!("{}:{}", host.addresses()[0], host.port());
    let target = JoinTarget::typed(&address, "0000-0000-0000-0000-0000").unwrap();
    let e = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap_err();
    assert!(
        matches!(e, LinkError::WrongCode { said_last: false }),
        "{e}"
    );
    wait_for_stage(&host, |_| host.failed_attempts() == 2);

    // The right one still opens it.
    let _guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    assert!(waited(&host).is_ok());
}

/// The third failed attempt closes the session and says so; a fourth finds nothing
/// listening, and the host's wait ends.
#[test]
fn a_fourth_attempt_finds_the_session_closed() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    // The codes are wiped as the session ends: taken before.
    let target = scanned(&host);
    let address = format!("{}:{}", host.addresses()[0], host.port());
    let wrong = JoinTarget::typed(&address, "0000-0000-0000-0000-0000").unwrap();
    let keys = DeviceKeys::generate().unwrap();
    for attempt in 1..=3 {
        let e = join_as(&wrong, &keys, "x", &clock).unwrap_err();
        let closed = attempt == 3;
        assert!(
            matches!(e, LinkError::WrongCode { said_last } if said_last == closed),
            "attempt {attempt}: {e}"
        );
    }
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::TooManyAttempts));
    let e = join_as(&target, &keys, "x", &clock).unwrap_err();
    assert!(matches!(e, LinkError::SessionClosed), "{e}");
    assert!(matches!(waited(&host), Err(LinkError::TooManyAttempts)));
}

/// A first message recorded and replayed, with the last message of an attempt that
/// never reached the host, opens nothing: the host's answer has a new ephemeral key
/// every time, so the recorded last message does not read.
#[test]
fn a_replayed_handshake_opens_nothing() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let payload = Payload::parse(&host.payload()).unwrap();
    let address = SocketAddr::new(host.addresses()[0], host.port());
    let keys = DeviceKeys::generate().unwrap();
    let hello = handshake::hello(Mode::Qr, handshake::VERSION);
    let prologue = handshake::prologue(&hello, &payload.binding());
    let psk = payload.secret.key();
    let never = never();
    let raw = |clock: &Arc<ManualClock>| {
        Conn::new(
            TcpStream::connect(address).unwrap(),
            clock.clone(),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap()
    };

    // The honest guest's frames, recorded; its last one never reaches the host.
    let mut first = raw(&clock);
    let mut hs = snow::Builder::new(handshake::params().unwrap())
        .local_private_key(keys.private())
        .unwrap()
        .prologue(&prologue)
        .unwrap()
        .psk(3, &psk)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut buf = vec![0u8; MAX_HANDSHAKE_FRAME];
    let hello_frame = handshake::frame(handshake::HELLO, &hello);
    let n = hs.write_message(&[], &mut buf).unwrap();
    let m1 = handshake::frame(handshake::NOISE, &buf[..n]);
    first
        .write_frame(&hello_frame, &never, Duration::from_secs(5))
        .unwrap();
    first
        .write_frame(&m1, &never, Duration::from_secs(5))
        .unwrap();
    let m2 = first
        .read_frame(MAX_HANDSHAKE_FRAME, &never, Wait::Idle, "m2")
        .unwrap();
    hs.read_message(&m2[1..], &mut buf).unwrap();
    let n = hs.write_message(b"the laptop", &mut buf).unwrap();
    let m3 = handshake::frame(handshake::NOISE, &buf[..n]);
    drop(first);
    wait_for_stage(&host, |_| host.failed_attempts() == 1);

    // The replay: the recorded hello, first and last messages.
    let mut replay = raw(&clock);
    replay
        .write_frame(&hello_frame, &never, Duration::from_secs(5))
        .unwrap();
    replay
        .write_frame(&m1, &never, Duration::from_secs(5))
        .unwrap();
    let answer = replay
        .read_frame(MAX_HANDSHAKE_FRAME, &never, Wait::Idle, "m2")
        .unwrap();
    assert_ne!(answer, m2, "a new ephemeral key every answer");
    replay
        .write_frame(&m3, &never, Duration::from_secs(5))
        .unwrap();
    let refusal = replay
        .read_frame(MAX_HANDSHAKE_FRAME, &never, Wait::Idle, "refusal")
        .unwrap();
    assert_eq!(refusal[0], handshake::REJECT);
    wait_for_stage(&host, |_| host.failed_attempts() == 2);
    assert_eq!(host.stage(), HostStage::Listening, "no guest came in");
}

/// A second device that tries while a guest is in finds nothing listening.
#[test]
fn a_second_connection_during_a_session_is_refused() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let _guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "a",
        &clock,
    )
    .unwrap();
    waited(&host).unwrap();
    let e = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "b",
        &clock,
    )
    .unwrap_err();
    assert!(matches!(e, LinkError::SessionClosed), "{e}");
    assert_eq!(waited(&host).unwrap().label, "a");
}

/// A guest of another version of the exchange (an older build, 1, or a later one,
/// 3) is told so at its hello, before anything else is said; the host counts the
/// attempt, its wait for a guest says so once, and it listens on: the next guest of
/// this version gets in.
#[test]
fn a_guest_of_another_version_is_told_so_and_the_host_too() {
    let _serial = serial();
    for version in [1u8, 3] {
        let clock = Arc::new(ManualClock::new());
        let host = host_on(&clock);
        let keys = DeviceKeys::generate().unwrap();
        let target = scanned(&host);
        let e = crate::join::join_as(
            &JoinConfig {
                target: &target,
                keys: &keys,
                label: "x",
                policy: AddressPolicy::Loopback,
                clock: clock.clone(),
            },
            &never(),
            version,
        )
        .unwrap_err();
        assert!(matches!(e, LinkError::OtherVersion), "{version}: {e}");
        assert!(e.to_string().contains("update both"), "{e}");
        wait_for_stage(&host, |_| host.failed_attempts() == 1);
        let said = waited(&host).unwrap_err();
        assert!(matches!(said, LinkError::OtherVersion), "{version}: {said}");
        assert!(host.listening(), "{version}");
        // Said once: the next wait waits for the next guest.
        let joining = {
            let target = target.clone();
            let clock = clock.clone();
            std::thread::spawn(move || {
                join_as(
                    &target,
                    &DeviceKeys::generate().unwrap(),
                    "the laptop",
                    &clock,
                )
            })
        };
        let peer = waited(&host).unwrap();
        assert_eq!(peer.label, "the laptop");
        drop(joining.join().unwrap().unwrap());
        host.close();
    }
}

/// A host of another version (1 or 3) refuses this guest's hello: the guest is told
/// so, and nothing of the session opens; the host counts the attempt and says so.
#[test]
fn a_host_of_another_version_refuses_this_guest() {
    let _serial = serial();
    for version in [1u8, 3] {
        let clock = Arc::new(ManualClock::new());
        let mut config = crate::HostConfig::new(
            "the desk",
            DeviceKeys::generate().unwrap(),
            AddressPolicy::Loopback,
            clock.clone(),
        );
        config.version = version;
        let host = crate::HostSession::open(config).unwrap();
        let e = join_as(
            &scanned(&host),
            &DeviceKeys::generate().unwrap(),
            "x",
            &clock,
        )
        .unwrap_err();
        assert!(matches!(e, LinkError::OtherVersion), "{version}: {e}");
        wait_for_stage(&host, |_| host.failed_attempts() == 1);
        assert!(matches!(waited(&host), Err(LinkError::OtherVersion)));
        host.close();
    }
}

// ── the guest's answer ───────────────────────────────────────────────────────

/// While the guest's writer decides, the host's wait says so and offers no guest;
/// the guest's yes then offers it, under the key and label the handshake proved.
#[test]
fn the_guest_is_offered_only_once_its_writer_said_yes() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "the laptop",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    assert!(!host.listening());
    // Not offered: the caller cannot take it, nor name it.
    assert!(matches!(
        host.take_confirmed(&"00".repeat(32)),
        Err(LinkError::WrongStep { .. })
    ));
    let deciding = std::sync::atomic::AtomicU32::new(0);
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| {
            host.wait_for_peer(&cancel, &|| {
                deciding.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })
        });
        soon("the wait says the guest decides", || {
            deciding.load(std::sync::atomic::Ordering::SeqCst) == 1
        });
        assert!(!waiting.is_finished());
        guest.answer(true, &never()).unwrap();
        soon("the wait ends with the guest", || waiting.is_finished());
        let peer = waiting.join().unwrap().unwrap();
        assert_eq!(peer.label, "the laptop");
    });
    assert_eq!(deciding.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(host.stage(), HostStage::PeerArrived);
}

/// The guest's no ends the session: the host's wait is told the other device
/// declined, and nothing was sent either way.
#[test]
fn the_guests_no_ends_the_session_and_is_said() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    guest.answer(false, &never()).unwrap();
    let e = waited(&host).unwrap_err();
    assert!(matches!(e, LinkError::PeerDeclined), "{e}");
    assert_eq!(host.stage(), HostStage::Ended(EndReason::PeerDeclined));
    // The host's only word after a no is its goodbye.
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a goodbye").unwrap(),
        Message::Bye
    );
}

/// A yes counts only as the first message of its own session: one bound to another
/// handshake, one sent out of its place (a frame sealed after another, sent first),
/// or one recorded in another session and replayed here ends the session, and no
/// guest is offered.
#[test]
fn a_yes_of_another_session_or_out_of_its_place_counts_for_nothing() {
    let _serial = serial();
    let keys = DeviceKeys::generate().unwrap();
    // Bound to another handshake.
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = reach_as(&scanned(&host), &keys, "x", &clock).unwrap();
    guest
        .send(
            &Message::Answer {
                send: true,
                transcript: [0; 32],
            },
            &never(),
        )
        .unwrap();
    assert!(matches!(
        waited(&host),
        Err(LinkError::TransferDamaged { .. })
    ));
    assert_eq!(host.stage(), HostStage::Ended(EndReason::PeerAnsweredWrong));
    drop(guest);
    host.close();

    // Out of its place: the second frame sealed, sent first.
    let host = host_on(&clock);
    let mut guest = reach_as(&scanned(&host), &keys, "x", &clock).unwrap();
    let transcript = guest.transcript();
    let _first = guest.seal(&Message::Answer {
        send: false,
        transcript,
    });
    let second = guest.seal(&Message::Answer {
        send: true,
        transcript,
    });
    let recorded = second.clone();
    guest
        .send_raw(second.len() as u32, &second, &never())
        .unwrap();
    assert!(waited(&host).is_err());
    assert_eq!(host.stage(), HostStage::Ended(EndReason::PeerAnsweredWrong));
    drop(guest);
    host.close();

    // Recorded, then replayed in another session.
    let host = host_on(&clock);
    let mut guest = reach_as(&scanned(&host), &keys, "x", &clock).unwrap();
    guest
        .send_raw(recorded.len() as u32, &recorded, &never())
        .unwrap();
    assert!(waited(&host).is_err());
    assert_eq!(host.stage(), HostStage::Ended(EndReason::PeerAnsweredWrong));
    drop(guest);
    host.close();
}

/// A guest whose writer does not answer within its limit, or that goes away before
/// answering, ends the session, said as what it was.
#[test]
fn a_guest_that_does_not_answer_or_leaves_ends_the_session() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    clock.advance(crate::GUEST_CONFIRM_LIMIT - Duration::from_secs(1));
    session_looked(&host);
    assert_eq!(host.stage(), HostStage::PeerDeciding);
    clock.advance(Duration::from_secs(1));
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::PeerUnanswered));
    assert!(matches!(waited(&host), Err(LinkError::PeerUnanswered)));
    drop(guest);

    let host = host_on(&clock);
    let guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    drop(guest);
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::PeerLeft));
    assert!(matches!(waited(&host), Err(LinkError::PeerGone)));
}

/// Closing while the guest's writer decides tells the guest goodbye, and leaves no
/// thread behind.
#[test]
fn closing_while_the_guest_decides_says_goodbye() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    host.close();
    assert_eq!(host.stage(), HostStage::Ended(EndReason::Closed));
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a goodbye").unwrap(),
        Message::Bye
    );
}

/// A host given the addresses it may listen on listens on those of them that are
/// this computer's, names only them in its code, and the guest gets in there; one
/// given none of this computer's opens nothing.
#[test]
fn a_host_listens_only_where_its_caller_allows() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let open = |allowed: Vec<std::net::IpAddr>| {
        let mut config = crate::HostConfig::new(
            "the desk",
            DeviceKeys::generate().unwrap(),
            AddressPolicy::Loopback,
            clock.clone(),
        );
        config.allowed = Some(allowed);
        crate::HostSession::open(config)
    };
    let loopback: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    // A documentation address is no address of this computer.
    let elsewhere: std::net::IpAddr = "192.0.2.1".parse().unwrap();
    let host = open(vec![elsewhere, loopback]).unwrap();
    assert_eq!(host.addresses(), &[loopback]);
    let target = scanned(&host);
    let JoinTarget::Payload(payload) = &target else {
        panic!("a QR code");
    };
    assert_eq!(payload.addresses, vec![loopback]);
    let guest = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap();
    assert_eq!(guest.peer().label, "the desk");
    drop(guest);
    host.close();
    match open(vec![elsewhere]) {
        Err(LinkError::NoAllowedAddress { why }) => {
            assert!(why.contains("none of them"), "{why}")
        }
        other => panic!("{other:?}"),
    }
}

/// Under the program's policy, an address that is not on a private local network
/// is refused before anything is sent to it.
#[test]
fn a_payload_pointing_outside_the_local_network_is_refused_unsent() {
    let _serial = serial();
    let payload = Payload::new(
        vec!["192.168.1.20".parse().unwrap(), "8.8.8.8".parse().unwrap()],
        41234,
        crate::code::Secret::generate().unwrap(),
        "",
    )
    .unwrap();
    let keys = DeviceKeys::generate().unwrap();
    let clock = Arc::new(ManualClock::new());
    let config = |target| JoinConfig {
        target,
        keys: &keys,
        label: "x",
        policy: AddressPolicy::PrivateLan,
        clock: clock.clone(),
    };
    let target = JoinTarget::Payload(payload.clone());
    let e = crate::join(&config(&target), &never()).unwrap_err();
    assert!(
        matches!(&e, LinkError::NotPrivate { address } if address == "8.8.8.8"),
        "{e}"
    );
    let payload = Payload::new(
        vec!["127.0.0.1".parse().unwrap()],
        41234,
        crate::code::Secret::generate().unwrap(),
        "",
    )
    .unwrap();
    let target = JoinTarget::Payload(payload);
    assert!(matches!(
        crate::join(&config(&target), &never()),
        Err(LinkError::NotPrivate { .. })
    ));
    let typed =
        JoinTarget::typed("1.1.1.1:41234", &TypedCode::generate().unwrap().shown()).unwrap();
    assert!(matches!(
        crate::join(&config(&typed), &never()),
        Err(LinkError::NotPrivate { .. })
    ));
}

// ── the session's limits ─────────────────────────────────────────────────────

/// Closing ends the listener: nothing listens on its port, and a wait ends.
#[test]
fn the_listener_is_gone_after_close() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    // The codes are wiped as the session ends: taken before.
    let target = scanned(&host);
    host.close();
    assert_eq!(host.stage(), HostStage::Ended(EndReason::Closed));
    assert!(
        host.payload().is_empty() && host.typed_code().is_empty(),
        "the codes are wiped"
    );
    assert!(!host.listening());
    assert!(matches!(waited(&host), Err(LinkError::SessionClosed)));
    let e = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap_err();
    assert!(matches!(e, LinkError::SessionClosed), "{e}");
    host.close();
}

/// Ten minutes with no guest end the listener, on the session's clock: the test
/// moves the clock, it does not wait.
#[test]
fn the_listener_is_gone_after_its_time() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    clock.advance(LISTEN_FOR - Duration::from_secs(1));
    session_looked(&host);
    assert_eq!(host.stage(), HostStage::Listening);
    clock.advance(Duration::from_secs(1));
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::Expired));
    assert!(!host.listening());
    assert!(matches!(waited(&host), Err(LinkError::Expired)));
}

/// A cancelled wait stops waiting and nothing else: the session listens on.
#[test]
fn a_cancelled_wait_leaves_the_session_listening() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    assert!(matches!(
        host.wait_for_peer(&AtomicBool::new(true), &|| {}),
        Err(LinkError::Cancelled)
    ));
    assert_eq!(host.stage(), HostStage::Listening);
    // Held: a guest gone is seen, and ends the session.
    let _guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    assert!(waited(&host).is_ok());
}

/// The guest is handed over only under its own key: that is the writer's yes.
#[test]
fn the_guest_is_taken_only_under_its_own_key() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    assert!(matches!(
        host.take_confirmed(&"00".repeat(32)),
        Err(LinkError::WrongStep { .. })
    ));
    let _guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    let peer = waited(&host).unwrap();
    assert!(matches!(
        host.take_confirmed(&"00".repeat(32)),
        Err(LinkError::NotConfirmed)
    ));
    assert!(matches!(
        host.take_confirmed(""),
        Err(LinkError::NotConfirmed)
    ));
    assert_eq!(host.stage(), HostStage::PeerArrived);
    let channel = host.take_confirmed(&peer.key_hex()).unwrap();
    assert!(matches!(
        host.take_confirmed(&peer.key_hex()),
        Err(LinkError::WrongStep { .. })
    ));
    host.finish(Some(channel));
}

/// A guest still waiting for the writer's answer when the session is closed is
/// told no.
#[test]
fn closing_tells_a_waiting_guest_no() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    waited(&host).unwrap();
    host.close();
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a decision").unwrap(),
        Message::Decision(Decision::Decline)
    );
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "bye").unwrap(),
        Message::Bye
    );
}

/// The session's own time limit ends it with its guest, wherever the exchange
/// stands: a parked guest gets its goodbye, an exchange under way stops.
#[test]
fn the_session_ends_at_its_time_limit_whatever_it_holds() {
    let _serial = serial();
    let (clock, host, served, mut guest) = connected();
    host.park(served).unwrap();
    clock.advance(REVIEW_LIMIT);
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::TimeLimit));
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "bye").unwrap(),
        Message::Bye
    );
    assert!(matches!(host.take_parked(), Err(LinkError::SessionClosed)));

    let (clock, host, mut served, _guest) = connected();
    clock.advance(REVIEW_LIMIT);
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::TimeLimit));
    let e = served.recv(&never(), Wait::Idle, "anything").unwrap_err();
    assert!(matches!(e, LinkError::SessionClosed), "{e}");
}

/// A wait for the other device ends when its deadline passes on the clock, and is
/// said as a time-out.
#[test]
fn a_wait_past_its_deadline_is_a_time_out() {
    let _serial = serial();
    let (clock, _host, _served, mut guest) = connected();
    let deadline = guest.deadline_in(Duration::from_secs(60));
    let waiting =
        std::thread::spawn(move || guest.recv(&never(), Wait::Until(deadline), "a decision"));
    // The deadline was fixed before: whenever the wait begins, it is past.
    clock.advance(Duration::from_secs(61));
    let e = waiting.join().unwrap().unwrap_err();
    assert!(matches!(e, LinkError::TimedOut { .. }), "{e}");
}

/// A cancel stops a read within a poll.
#[test]
fn a_cancel_stops_a_read() {
    let _serial = serial();
    let (_clock, _host, _served, mut guest) = connected();
    let e = guest
        .recv(&AtomicBool::new(true), Wait::Idle, "a decision")
        .unwrap_err();
    assert!(matches!(e, LinkError::Cancelled), "{e}");
}

// ── the wire and the transfer ────────────────────────────────────────────────

/// A frame that announces more than any frame holds is refused before it is read.
#[test]
fn a_frame_over_the_limit_is_refused_unread() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    guest
        .send_raw((MAX_FRAME_BYTES + 1) as u32, &[0u8; 16], &never())
        .unwrap();
    let e = served.recv(&never(), Wait::Idle, "an offer").unwrap_err();
    assert!(
        matches!(e, LinkError::FrameTooLarge { len, .. } if len == (MAX_FRAME_BYTES + 1) as u64),
        "{e}"
    );
}

/// A frame changed on the way does not decrypt.
#[test]
fn a_frame_changed_on_the_way_does_not_decrypt() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let mut sealed = guest.seal(&Message::Bye);
    sealed[0] ^= 1;
    guest
        .send_raw(sealed.len() as u32, &sealed, &never())
        .unwrap();
    let e = served.recv(&never(), Wait::Idle, "anything").unwrap_err();
    assert!(matches!(e, LinkError::TransferDamaged { .. }), "{e}");
}

/// A frame sent twice does not decrypt the second time: Noise counts them.
#[test]
fn a_frame_sent_twice_does_not_read_twice() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let sealed = guest.seal(&Message::Bye);
    guest
        .send_raw(sealed.len() as u32, &sealed, &never())
        .unwrap();
    guest
        .send_raw(sealed.len() as u32, &sealed, &never())
        .unwrap();
    assert_eq!(
        served.recv(&never(), Wait::Idle, "bye").unwrap(),
        Message::Bye
    );
    assert!(matches!(
        served.recv(&never(), Wait::Idle, "bye"),
        Err(LinkError::TransferDamaged { .. })
    ));
}

/// A whole file arrives byte for byte, in chunks, under a new name.
#[test]
fn a_file_arrives_whole() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    let bytes: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
    std::fs::write(&source, &bytes).unwrap();
    let into = tempfile::tempdir().unwrap();
    let size = bytes.len() as u64;
    let sender = std::thread::spawn(move || {
        guest
            .send_file(&source, size, &never(), &|_, _| {})
            .unwrap();
        guest
    });
    let seen = std::sync::Mutex::new(Vec::new());
    let received = served
        .recv_file(
            &facts(size),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|done, total| seen.lock().unwrap().push((done, total)),
            &|_, _| Some(ReceiptSays::Taken),
        )
        .unwrap();
    sender.join().unwrap();
    assert_eq!(std::fs::read(&received.path).unwrap(), bytes);
    assert_eq!(files_in(into.path()).len(), 1);
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 4, "three full chunks and the rest");
    assert_eq!(seen.last(), Some(&(size, size)));
}

/// What the receiver does with each way a transfer can be wrong: nothing is handed
/// over, and nothing of it is left on disk.
/// The sender's end goes once `send` returns.
fn refused_transfer(announced: u64, send: impl FnOnce(&mut Channel) + Send + 'static) -> LinkError {
    let (_clock, _host, mut served, mut guest) = connected();
    let into = tempfile::tempdir().unwrap();
    let sender = std::thread::spawn(move || {
        send(&mut guest);
        // Closed in order: on Windows a reset loses what was sent just before.
        guest.close_in_order();
    });
    let e = served
        .recv_file(
            &facts(announced),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|_, _| {},
            &|_, _| Some(ReceiptSays::Taken),
        )
        .unwrap_err();
    sender.join().unwrap();
    assert!(
        files_in(into.path()).is_empty(),
        "{:?}",
        files_in(into.path())
    );
    e
}

#[test]
fn a_truncated_transfer_hands_nothing_over() {
    let _serial = serial();
    let e = refused_transfer(100, |g| {
        let data = vec![1u8; 50];
        g.send(&Message::Chunk(data.clone()), &never()).unwrap();
        g.send(&Message::Trailer(*blake3::hash(&data).as_bytes()), &never())
            .unwrap();
    });
    assert!(
        matches!(&e, LinkError::TransferDamaged { why } if why.contains("stopped short")),
        "{e}"
    );
}

#[test]
fn a_wrong_trailer_hands_nothing_over() {
    let _serial = serial();
    let e = refused_transfer(50, |g| {
        g.send(&Message::Chunk(vec![1u8; 50]), &never()).unwrap();
        g.send(
            &Message::Trailer(*blake3::hash(b"other").as_bytes()),
            &never(),
        )
        .unwrap();
    });
    assert!(
        matches!(&e, LinkError::TransferDamaged { why } if why.contains("digest")),
        "{e}"
    );
}

#[test]
fn more_bytes_than_announced_hand_nothing_over() {
    let _serial = serial();
    let e = refused_transfer(10, |g| {
        g.send(&Message::Chunk(vec![1u8; 11]), &never()).unwrap();
    });
    assert!(
        matches!(&e, LinkError::TransferDamaged { why } if why.contains("more bytes")),
        "{e}"
    );
}

#[test]
fn a_peer_that_disappears_mid_transfer_hands_nothing_over() {
    let _serial = serial();
    let e = refused_transfer(100, |g| {
        g.send(&Message::Chunk(vec![1u8; 50]), &never()).unwrap();
    });
    assert!(matches!(e, LinkError::PeerGone), "{e}");
}

#[test]
fn another_message_in_a_transfer_hands_nothing_over() {
    let _serial = serial();
    let e = refused_transfer(100, |g| {
        g.send(&Message::Chunk(vec![1u8; 50]), &never()).unwrap();
        g.send(&Message::Decision(Decision::Accept), &never())
            .unwrap();
    });
    assert!(matches!(e, LinkError::UnexpectedMessage { .. }), "{e}");
}

#[test]
fn a_copy_over_the_size_limit_is_refused_before_a_byte() {
    let _serial = serial();
    let e = refused_transfer(crate::MAX_COPY_BYTES + 1, |_| {});
    assert!(matches!(e, LinkError::CopyTooLarge { .. }), "{e}");
}

/// A session left to itself ends on its own, its thread with it: dropping the last
/// handle closes it.
/// A copy announced over what its receiver takes is refused before any byte of it
/// moves: the sender is told the receiver's limit and sends nothing of it, the
/// receiver keeps nothing, and the next thing the receiver reads is the sender's
/// goodbye, not a piece of the copy.
#[test]
fn a_copy_over_the_receivers_limit_is_refused_before_it_moves() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![5u8; 100]).unwrap();
    let into = tempfile::tempdir().unwrap();
    let sender = std::thread::spawn(move || {
        let sent = guest.send_file(&source, 100, &never(), &|_, _| {
            panic!("no byte of a refused copy is sent")
        });
        guest.finish();
        sent
    });
    let e = served
        .recv_file(
            &facts(100),
            into.path(),
            50,
            &never(),
            &|_, _| {},
            &|_, _| Some(ReceiptSays::Taken),
        )
        .unwrap_err();
    assert!(
        matches!(
            e,
            LinkError::CopyTooLarge {
                size: 100,
                limit: 50
            }
        ),
        "{e}"
    );
    let sent = sender.join().unwrap().unwrap_err();
    assert!(
        matches!(
            sent,
            LinkError::CopyRefusedTooLarge {
                size: 100,
                limit: 50
            }
        ),
        "{sent}"
    );
    assert_eq!(
        served.recv(&never(), Wait::Idle, "what follows").unwrap(),
        Message::Bye
    );
    assert!(files_in(into.path()).is_empty());
}

#[test]
fn a_dropped_session_closes() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let address = SocketAddr::new(host.addresses()[0], host.port());
    drop(host);
    assert!(TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_err());
}

// ── a peer that is slow, silent or hostile: every limit is absolute ──────────

/// Move `clock` forward by `step`, `times` times, calling `between` before each
/// step: a device that trickles a byte, a frame, at each.
fn trickle(clock: &ManualClock, step: Duration, times: u32, mut between: impl FnMut()) {
    for _ in 0..times {
        between();
        std::thread::sleep(Duration::from_millis(60));
        clock.advance(step);
    }
}

/// A device that connects and says nothing is cut at the handshake's limit, and
/// counted: it held the connection past it.
#[test]
fn a_silent_peer_is_cut_at_the_handshake_limit_and_counted() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut silent = raw_stream(&host);
    soon("the connection is taken", || host.connections() == 1);
    clock.advance(HANDSHAKE_LIMIT - Duration::from_secs(1));
    session_looked(&host);
    assert_eq!(host.failed_attempts(), 0);
    clock.advance(Duration::from_secs(1));
    soon("the attempt is counted", || host.failed_attempts() == 1);
    let mut byte = [0u8; 1];
    assert_eq!(
        std::io::Read::read(&mut silent, &mut byte).unwrap_or(0),
        0,
        "cut"
    );
    assert_eq!(host.stage(), HostStage::Listening);
}

/// A connection closed before a whole first frame (a port scan) is not one of the
/// three; it is a connection all the same, and enough of them end the session.
#[test]
fn a_bare_connect_is_not_an_attempt_but_a_flood_ends_the_session() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    for _ in 0..3 {
        drop(raw_stream(&host));
    }
    soon("the connections are taken", || host.connections() == 3);
    // Each attempt ends at once (the connection closed): wait until the session has
    // taken their ends, then see none was counted.
    soon("the attempts end", || host.attempts_running() == 0);
    session_looked(&host);
    assert_eq!(host.failed_attempts(), 0);
    assert_eq!(host.stage(), HostStage::Listening);
    for _ in 3..MAX_CONNECTIONS {
        if !host.listening() {
            break;
        }
        drop(std::net::TcpStream::connect(SocketAddr::new(
            host.addresses()[0],
            host.port(),
        )));
        std::thread::sleep(Duration::from_millis(5));
    }
    wait_for_stage(&host, |s| {
        s == HostStage::Ended(EndReason::TooManyConnections)
    });
    assert!(!host.listening());
    assert!(matches!(waited(&host), Err(LinkError::TooManyConnections)));
}

/// A hello trickled a byte at a time, each well inside the time a frame is given:
/// cut at the handshake's limit all the same, and counted.
#[test]
fn a_hello_trickled_is_cut_at_the_handshake_limit() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut stream = raw_stream(&host);
    // The attempt's limit runs from the moment the host takes the connection: only
    // then does the clock move.
    soon("the connection is taken", || host.connections() == 1);
    std::io::Write::write_all(&mut stream, &7u32.to_be_bytes()).unwrap();
    let mut bytes = handshake::frame(handshake::HELLO, &handshake::hello(Mode::Qr, 1)).into_iter();
    trickle(&clock, Duration::from_secs(4), 5, || {
        if let Some(b) = bytes.next() {
            let _ = std::io::Write::write_all(&mut stream, &[b]);
        }
    });
    soon("the attempt is counted", || host.failed_attempts() == 1);
    assert_eq!(host.stage(), HostStage::Listening);
}

/// Each message of the guest's, trickled: cut at the handshake's limit, counted.
#[test]
fn each_handshake_message_trickled_is_cut_and_counted() {
    let _serial = serial();
    for at in [1, 3] {
        let clock = Arc::new(ManualClock::new());
        let host = host_on(&clock);
        let (mut hs, hello) = honest_initiator(&host);
        let mut conn = raw_conn(&host, &clock);
        soon("the connection is taken", || host.connections() == 1);
        let mut buf = vec![0u8; MAX_HANDSHAKE_FRAME];
        conn.write_frame(&hello, &never(), Duration::from_secs(5))
            .unwrap();
        let n = hs.write_message(&[], &mut buf).unwrap();
        let m1 = handshake::frame(handshake::NOISE, &buf[..n]);
        let slow = if at == 1 {
            m1
        } else {
            conn.write_frame(&m1, &never(), Duration::from_secs(5))
                .unwrap();
            let m2 = conn
                .read_frame(MAX_HANDSHAKE_FRAME, &never(), Wait::Idle, "m2")
                .unwrap();
            hs.read_message(&m2[1..], &mut buf).unwrap();
            let n = hs.write_message(b"the laptop", &mut buf).unwrap();
            handshake::frame(handshake::NOISE, &buf[..n])
        };
        let mut framed = (slow.len() as u32).to_be_bytes().to_vec();
        framed.extend_from_slice(&slow);
        let mut bytes = framed.into_iter();
        trickle(&clock, Duration::from_secs(4), 5, || {
            if let Some(b) = bytes.next() {
                let _ = conn.write_raw_bytes(&[b]);
            }
        });
        soon("the attempt is counted", || host.failed_attempts() == 1);
        assert_eq!(host.stage(), HostStage::Listening, "message {at}");
    }
}

/// While a device stalls in an attempt, the real guest gets in beside it.
#[test]
fn a_stalled_attempt_does_not_keep_the_real_guest_out() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut stalled = raw_stream(&host);
    std::io::Write::write_all(&mut stalled, &7u32.to_be_bytes()).unwrap();
    soon("the connection is taken", || host.connections() == 1);
    let _guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "the laptop",
        &clock,
    )
    .unwrap();
    assert_eq!(waited(&host).unwrap().label, "the laptop");
    // The stalled attempt stops as listening does, and is not counted.
    let mut byte = [0u8; 1];
    soon("the stalled attempt is closed", || {
        stalled.set_nonblocking(true).unwrap();
        let r = std::io::Read::read(&mut stalled, &mut byte);
        matches!(r, Ok(0)) || matches!(r, Err(ref e) if e.kind() != std::io::ErrorKind::WouldBlock)
    });
    assert_eq!(host.failed_attempts(), 0);
}

/// The ten minutes of listening hold while an attempt is under way.
#[test]
fn the_listening_limit_holds_during_an_attempt() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut stalled = raw_stream(&host);
    std::io::Write::write_all(&mut stalled, &7u32.to_be_bytes()).unwrap();
    soon("the connection is taken", || host.connections() == 1);
    clock.advance(LISTEN_FOR);
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::Expired));
    assert!(!host.listening());
}

/// A frame announced over the handshake's limit is refused unread and the
/// connection closed; it is no hello, so it is not one of the three.
#[test]
fn an_oversized_frame_during_the_handshake_is_refused_unread() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut stream = raw_stream(&host);
    std::io::Write::write_all(
        &mut stream,
        &((MAX_HANDSHAKE_FRAME + 1) as u32).to_be_bytes(),
    )
    .unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut byte = [0u8; 1];
    let read = std::io::Read::read(&mut stream, &mut byte);
    assert!(matches!(read, Ok(0)) || read.is_err(), "closed: {read:?}");
    soon("the attempt ends", || host.attempts_running() == 0);
    session_looked(&host);
    assert_eq!(host.failed_attempts(), 0);
    assert_eq!(host.stage(), HostStage::Listening);
}

/// A copy trickled a small piece at a time, each frame in time: cut at the least
/// pace a transfer is given, nothing left of it.
#[test]
fn a_transfer_trickled_is_cut_at_its_least_pace() {
    let _serial = serial();
    let (clock, _host, mut served, guest) = connected();
    let into = tempfile::tempdir().unwrap();
    let size = 1 << 20;
    let receiving = Arc::new(AtomicBool::new(true));
    let sender = {
        let receiving = receiving.clone();
        std::thread::spawn(move || {
            let mut guest = guest;
            // A piece, then ten seconds on the clock, for as long as the receiver
            // takes them (at most ten minutes of clock): the receiver's least pace
            // decides, not when its thread began to count.
            for _ in 0..60 {
                if !receiving.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                if guest.send(&Message::Chunk(vec![1]), &never()).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
                clock.advance(Duration::from_secs(10));
            }
            // Gone after its trickle: a receiver with no least pace would see only
            // that.
            drop(guest);
        })
    };
    let e = served
        .recv_file(
            &facts(size),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|_, _| {},
            &|_, _| Some(ReceiptSays::Taken),
        )
        .unwrap_err();
    receiving.store(false, std::sync::atomic::Ordering::Relaxed);
    sender.join().unwrap();
    // 46 seconds of clock for a megabyte: 30 to begin, 16 at 64 KiB/s.
    assert!(matches!(e, LinkError::TimedOut { .. }), "{e}");
    assert!(files_in(into.path()).is_empty());
}

/// A guest in and not answered: the session ends at the confirmation limit and the
/// guest is told no.
#[test]
fn an_unanswered_guest_is_told_no_at_the_confirmation_limit() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = join_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    waited(&host).unwrap();
    clock.advance(CONFIRM_LIMIT);
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::Unanswered));
    assert_eq!(
        next_but_keepalives(&mut guest),
        Message::Decision(Decision::Decline)
    );
}

/// A stop that falls between the look a send begins with and its first byte does
/// not drop the message: it leaves whole, and the channel still says what comes
/// after it (the no a session's end tells its guest, after a keep-alive that was
/// leaving as the session ended).
#[test]
fn a_stop_as_a_message_leaves_does_not_silence_the_channel() {
    struct NoHook;
    impl Drop for NoHook {
        fn drop(&mut self) {
            *crate::wire::BEFORE_WRITE.lock().unwrap() = None;
        }
    }
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let stop = Arc::new(AtomicBool::new(false));
    {
        let _no_hook = NoHook;
        let stops = Arc::clone(&stop);
        *crate::wire::BEFORE_WRITE.lock().unwrap() = Some(Box::new(move || {
            stops.store(true, std::sync::atomic::Ordering::SeqCst)
        }));
        served.send(&Message::Judging, &stop).unwrap();
    }
    assert!(
        stop.load(std::sync::atomic::Ordering::SeqCst),
        "the stop fell as it left"
    );
    served
        .send(&Message::Decision(Decision::Decline), &never())
        .unwrap();
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a message").unwrap(),
        Message::Judging
    );
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a message").unwrap(),
        Message::Decision(Decision::Decline)
    );
}

/// A yes whose cancel came before it was sealed is not said, and costs the channel
/// nothing: the no that follows is the first thing the other side hears. This look
/// just before the sealing is the only one a message gets before its first byte.
#[test]
fn a_message_already_cancelled_is_not_sent_and_the_next_one_is() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let e = served
        .send(&Message::Decision(Decision::Accept), &AtomicBool::new(true))
        .unwrap_err();
    assert!(matches!(e, LinkError::Cancelled), "{e}");
    served
        .send(&Message::Decision(Decision::Decline), &never())
        .unwrap();
    assert_eq!(
        guest.recv(&never(), Wait::Idle, "a message").unwrap(),
        Message::Decision(Decision::Decline)
    );
}

/// The next message on `channel` other than a keep-alive: what a guest that waits
/// with [`Channel::recv_keeping_alive`] would take. One move of the clock past
/// `KEEPALIVE_EVERY` lets the host say it is still there before what follows.
fn next_but_keepalives(channel: &mut Channel) -> Message {
    loop {
        match channel.recv(&never(), Wait::Idle, "a message").unwrap() {
            Message::Judging => continue,
            other => return other,
        }
    }
}

/// A copy is sent only once the other device says it came whole: a receiver that
/// takes the bytes and says nothing leaves the sender with an unconfirmed receipt.
#[test]
fn a_copy_without_its_receipt_is_not_sent() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![5u8; 100]).unwrap();
    let reader = std::thread::spawn(move || {
        // The copy taken, every frame read, the trailer included; no receipt; then
        // gone.
        served
            .send(&Message::Take(crate::Take::Yes), &never())
            .unwrap();
        for _ in 0..2 {
            served.recv(&never(), Wait::Idle, "x").unwrap();
        }
    });
    let e = guest
        .send_file(&source, 100, &never(), &|_, _| {})
        .unwrap_err();
    reader.join().unwrap();
    assert!(matches!(e, LinkError::ReceiptUnconfirmed { .. }), "{e}");
}

/// A receipt for another copy is no receipt.
#[test]
fn a_receipt_for_another_copy_is_refused() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![5u8; 100]).unwrap();
    let reader = std::thread::spawn(move || {
        served
            .send(&Message::Take(crate::Take::Yes), &never())
            .unwrap();
        for _ in 0..2 {
            served.recv(&never(), Wait::Idle, "x").unwrap();
        }
        served
            .send(
                &Message::Received {
                    digest: [0; 32],
                    says: ReceiptSays::Taken,
                },
                &never(),
            )
            .unwrap();
        served
    });
    let e = guest
        .send_file(&source, 100, &never(), &|_, _| {})
        .unwrap_err();
    drop(reader.join().unwrap());
    assert!(
        matches!(&e, LinkError::ReceiptUnconfirmed { cause } if matches!(**cause, LinkError::TransferDamaged { .. })),
        "{e}"
    );
}

/// A QR code altered on the way (its label, or a field added) opens nothing; it is
/// counted, and told as the two sides not showing the same code, not as a wrong
/// code.
#[test]
fn an_altered_qr_code_opens_nothing() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let text = host.payload();
    let altered = [
        text.replace("&n=the%20desk", "&n=another%20desk"),
        format!("{}&z=added", text.as_str()),
    ];
    for (i, altered) in altered.iter().enumerate() {
        let target = JoinTarget::scanned(altered).unwrap();
        let e = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap_err();
        // Not a wrong code: the code was right, what came with it was changed.
        assert!(
            matches!(e, LinkError::HandshakeRefused { .. }),
            "{altered}: {e}"
        );
        soon("counted", || host.failed_attempts() == i as u32 + 1);
    }
    assert_eq!(host.stage(), HostStage::Listening);
}

// ── reaching the host ────────────────────────────────────────────────────────

/// A closed port on loopback: something answers, and refuses.
fn refused_address() -> SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    address
}

/// An address nothing answers at: a documentation network, no route or no answer.
fn silent_address() -> SocketAddr {
    "192.0.2.1:9".parse().unwrap()
}

/// Every address refused: the session is closed. One refused and one silent: the
/// silent one may be where it listens, so it is "no answer", never "closed".
#[test]
fn a_refusal_proves_the_session_closed_only_when_every_address_refused() {
    let _serial = serial();
    let clock: Arc<dyn crate::Clock> = Arc::new(ManualClock::new());
    let both = [refused_address(), refused_address()];
    assert!(matches!(
        crate::join::connect(&both, &never(), &clock),
        Err(LinkError::SessionClosed)
    ));
    // The silent address gives up when the clock passes its limit: moved until the
    // answer comes.
    let manual = Arc::new(ManualClock::new());
    let clock: Arc<dyn crate::Clock> = manual.clone();
    let mixed = [refused_address(), silent_address()];
    let reaching = std::thread::spawn(move || crate::join::connect(&mixed, &never(), &clock));
    while !reaching.is_finished() {
        manual.advance(crate::CONNECT_LIMIT);
        std::thread::sleep(Duration::from_millis(20));
    }
    let e = reaching.join().unwrap().unwrap_err();
    assert!(
        matches!(&e, LinkError::Unreachable { address, .. } if address == "192.0.2.1:9"),
        "{e}"
    );
}

/// Addresses are tried side by side: an address that does not answer, named first,
/// does not hold back the one that does.
#[test]
fn a_silent_first_address_does_not_hold_back_the_next() {
    let _serial = serial();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let open = listener.local_addr().unwrap();
    // The clock never moves, so the silent address never gives up: only an address
    // tried beside it can answer.
    let clock: Arc<dyn crate::Clock> = Arc::new(ManualClock::new());
    let (address, stream) =
        crate::join::connect(&[silent_address(), open], &never(), &clock).unwrap();
    assert_eq!(address, open);
    assert_eq!(stream.peer_addr().unwrap(), open);
}

// ── a device on the path, or pretending to be the host ───────────────────────

/// What a device that pretends to be the host does once it has the guest's hello
/// and first message.
#[derive(Clone, Copy)]
enum Pretend {
    /// A refusal, in place of message 2.
    RefuseFirst,
    /// Zeros, as long as a message 2, in place of it.
    ZeroedAnswer,
    /// A real message 2 under its own key, then a refusal in place of READY.
    RefuseLast,
}

/// A device at `address` that pretends to be the host of `payload`, for one
/// connection.
/// `binding` is what the device can put in the prologue: all it can know of the
/// session from the connection and whatever it saw.
fn pretender_at(
    listener: std::net::TcpListener,
    binding: Vec<u8>,
    how: Pretend,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let clock: Arc<ManualClock> = Arc::new(ManualClock::new());
        let mut conn = Conn::new(stream, clock, Arc::new(AtomicBool::new(false))).unwrap();
        let read = |conn: &mut Conn| {
            conn.read_frame(MAX_HANDSHAKE_FRAME, &never(), Wait::Idle, "x")
                .unwrap()
        };
        let hello = read(&mut conn);
        let m1 = read(&mut conn);
        let refuse = |conn: &mut Conn| {
            conn.write_frame(
                &handshake::frame(handshake::REJECT, &[2]),
                &never(),
                Duration::from_secs(5),
            )
            .unwrap();
        };
        match how {
            Pretend::RefuseFirst => refuse(&mut conn),
            Pretend::ZeroedAnswer => conn
                .write_frame(
                    &handshake::frame(handshake::NOISE, &[0u8; 120]),
                    &never(),
                    Duration::from_secs(5),
                )
                .unwrap(),
            Pretend::RefuseLast => {
                let keys = DeviceKeys::generate().unwrap();
                let prologue = handshake::prologue(&hello[1..], &binding);
                let mut hs = snow::Builder::new(handshake::params().unwrap())
                    .local_private_key(keys.private())
                    .unwrap()
                    .prologue(&prologue)
                    .unwrap()
                    .psk(3, &[0u8; 32])
                    .unwrap()
                    .build_responder()
                    .unwrap();
                let mut buf = vec![0u8; MAX_HANDSHAKE_FRAME];
                if hs.read_message(&m1[1..], &mut buf).is_err() {
                    // Not the session's prologue: message 1 does not even read, and
                    // all this device can send is something that is no message 2.
                    let _ = conn.write_frame(
                        &handshake::frame(handshake::NOISE, &[0u8; 120]),
                        &never(),
                        Duration::from_secs(5),
                    );
                    let _ = conn.read_frame(64, &never(), Wait::Idle, "x");
                    return;
                }
                let n = hs.write_message(&[], &mut buf).unwrap();
                conn.write_frame(
                    &handshake::frame(handshake::NOISE, &buf[..n]),
                    &never(),
                    Duration::from_secs(5),
                )
                .unwrap();
                // The guest's last message, which this device cannot read.
                let _ = read(&mut conn);
                refuse(&mut conn);
            }
        }
        // The guest reads the answer before the connection closes.
        let _ = conn.read_frame(64, &never(), Wait::Idle, "x");
    })
}

/// A device without the code, answering in place of message 2 (a refusal, or
/// zeros), never makes the guest report a wrong code: nothing before message 3
/// involves the code.
#[test]
fn an_answer_before_the_code_is_used_is_never_a_wrong_code() {
    let _serial = serial();
    for how in [Pretend::RefuseFirst, Pretend::ZeroedAnswer] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = Payload::new(
            vec![address.ip()],
            address.port(),
            crate::code::Secret::generate().unwrap(),
            "the desk",
        )
        .unwrap();
        let fake = pretender_at(listener, payload.binding(), how);
        let clock = Arc::new(ManualClock::new());
        let e = join_as(
            &JoinTarget::Payload(payload),
            &DeviceKeys::generate().unwrap(),
            "x",
            &clock,
        )
        .unwrap_err();
        assert!(matches!(e, LinkError::HandshakeRefused { .. }), "{e}");
        assert!(!e.to_string().contains("refused the code"), "{e}");
        fake.join().unwrap();
    }
}

/// A host's address with a device pretending to be the host in front: the guest
/// goes on to the next address and the exchange opens.
#[cfg(target_os = "linux")]
#[test]
fn a_pretender_on_the_first_address_does_not_stop_the_guest() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let front: std::net::IpAddr = "127.0.0.2".parse().unwrap();
    let host = host_advertising(&clock, vec![front]);
    let listener = std::net::TcpListener::bind(SocketAddr::new(front, host.port())).unwrap();
    let payload = Payload::parse(&host.payload()).unwrap();
    assert_eq!(payload.addresses[0], front);
    let fake = pretender_at(listener, payload.binding(), Pretend::RefuseFirst);
    let guest = join_as(
        &JoinTarget::Payload(payload),
        &DeviceKeys::generate().unwrap(),
        "the laptop",
        &clock,
    )
    .unwrap();
    assert_eq!(guest.peer().label, "the desk");
    assert_eq!(waited(&host).unwrap().label, "the laptop");
    fake.join().unwrap();
}

/// The limit that remains (`handshake`, "What the guest concludes"): on the typed
/// path the prologue binds only the port, so a device that takes the connection
/// can form message 2 and then refuse after the code's message. The guest reports
/// only what that answer said, never a closed session, and stops; the host's
/// session is untouched and its attempts unspent, so trying again is the answer.
#[cfg(target_os = "linux")]
#[test]
fn a_device_on_the_typed_path_can_refuse_after_the_code_and_is_told_as_what_it_said() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let front: std::net::IpAddr = "127.0.0.2".parse().unwrap();
    let listener = std::net::TcpListener::bind(SocketAddr::new(front, host.port())).unwrap();
    let fake = pretender_at(
        listener,
        handshake::typed_binding(host.port()),
        Pretend::RefuseLast,
    );
    let target =
        JoinTarget::typed(&format!("{front}:{}", host.port()), &host.typed_code()).unwrap();
    let e = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap_err();
    assert!(matches!(e, LinkError::WrongCode { said_last: true }), "{e}");
    let said = e.to_string();
    assert!(
        said.contains("answered") && said.contains("does not prove"),
        "{said}"
    );
    assert!(!matches!(e, LinkError::SessionClosed));
    fake.join().unwrap();
    session_looked(&host);
    assert_eq!(
        host.failed_attempts(),
        0,
        "the real host's attempts are unspent"
    );
    assert_eq!(host.stage(), HostStage::Listening);
    // Trying again, at the host itself, opens the session.
    let target = JoinTarget::typed(
        &format!("{}:{}", host.addresses()[0], host.port()),
        &host.typed_code(),
    )
    .unwrap();
    join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap();
}

/// On the QR path the prologue also binds a value derived from the secret: a device
/// that takes the connection without having seen the code cannot form message 2,
/// even for a payload with one address and no label, which the connection alone
/// would otherwise give away. The guest is told the handshake was refused before
/// the code was used, never a wrong code, and goes on to the host's other address.
#[cfg(target_os = "linux")]
#[test]
fn without_the_qr_secret_a_device_cannot_answer_message_two() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let front: std::net::IpAddr = "127.0.0.2".parse().unwrap();
    // A device that knows all the code's text but the secret.
    let listener = std::net::TcpListener::bind((front, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let shown = Payload::new(
        vec![front],
        port,
        crate::code::Secret::generate().unwrap(),
        "",
    )
    .unwrap();
    let mut guessed = Payload::parse(&shown.to_text()).unwrap();
    guessed.secret = crate::code::Secret::generate().unwrap();
    let fake = pretender_at(listener, guessed.binding(), Pretend::RefuseLast);
    let e = join_as(
        &JoinTarget::Payload(shown),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap_err();
    assert!(matches!(e, LinkError::HandshakeRefused { .. }), "{e}");
    let _ = fake.join();
}

/// The hello's mode changed on the way, the code right: the host's first message
/// does not read under the prologue the changed mode gives; the guest is told the
/// two do not show the same code, never that the code was wrong.
#[cfg(target_os = "linux")]
#[test]
fn a_hello_changed_on_the_way_is_not_a_wrong_code() {
    let _serial = serial();
    for flip in [false, true] {
        let clock = Arc::new(ManualClock::new());
        let host = host_on(&clock);
        let front: std::net::IpAddr = "127.0.0.2".parse().unwrap();
        let listener = std::net::TcpListener::bind(SocketAddr::new(front, host.port())).unwrap();
        let real = SocketAddr::new(host.addresses()[0], host.port());
        let proxy = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut guest, _) = listener.accept().unwrap();
            let mut upstream = std::net::TcpStream::connect(real).unwrap();
            // The hello frame: four bytes of length, the kind, six bytes.
            let mut hello = [0u8; 11];
            guest.read_exact(&mut hello).unwrap();
            if flip {
                hello[10] = if hello[10] == 2 { 1 } else { 2 };
            }
            upstream.write_all(&hello).unwrap();
            let (mut g2, mut u2) = (guest.try_clone().unwrap(), upstream.try_clone().unwrap());
            let back = std::thread::spawn(move || {
                let _ = std::io::copy(&mut u2, &mut g2);
            });
            let _ = std::io::copy(&mut guest, &mut upstream);
            let _ = upstream.shutdown(std::net::Shutdown::Write);
            back.join().unwrap();
        });
        let address = format!("{front}:{}", host.port());
        let target = JoinTarget::typed(&address, &host.typed_code()).unwrap();
        let joined = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock);
        if flip {
            let e = joined.unwrap_err();
            assert!(matches!(e, LinkError::HandshakeRefused { .. }), "{e}");
            assert!(e.to_string().contains("another code"), "{e}");
        } else {
            let guest = joined.unwrap();
            assert_eq!(guest.peer().label, "the desk");
            drop(guest);
        }
        host.close();
        proxy.join().unwrap();
    }
}

/// The third refusal leaves only once the session has stopped listening: a fourth
/// attempt right after it finds nothing listening, every time.
#[test]
fn the_last_refusal_leaves_after_the_listener_is_gone() {
    let _serial = serial();
    for _ in 0..5 {
        let clock = Arc::new(ManualClock::new());
        let host = host_on(&clock);
        let address = format!("{}:{}", host.addresses()[0], host.port());
        let wrong = JoinTarget::typed(&address, "0000-0000-0000-0000-0000").unwrap();
        let keys = DeviceKeys::generate().unwrap();
        for _ in 0..3 {
            assert!(matches!(
                join_as(&wrong, &keys, "x", &clock),
                Err(LinkError::WrongCode { .. })
            ));
        }
        let e = join_as(&wrong, &keys, "x", &clock).unwrap_err();
        assert!(matches!(e, LinkError::SessionClosed), "{e}");
    }
}

/// A copy received is readable by this user only, whatever the folder allows.
#[cfg(unix)]
#[test]
fn a_copy_received_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![3u8; 1000]).unwrap();
    let sender = std::thread::spawn(move || {
        guest
            .send_file(&source, 1000, &never(), &|_, _| {})
            .unwrap()
    });
    let into = tempfile::tempdir().unwrap();
    std::fs::set_permissions(into.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let received = served
        .recv_file(
            &facts(1000),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|_, _| {},
            &|_, _| Some(ReceiptSays::NeedsNewerVersion),
        )
        .unwrap();
    // The sender learns what the receiver made of it.
    assert_eq!(sender.join().unwrap(), ReceiptSays::NeedsNewerVersion);
    let mode = std::fs::metadata(&received.path)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

// ── the comparison before the receipt ────────────────────────────────────────

/// A receiver that judges a copy for longer than a frame may wait says so every
/// ten seconds: the sender waits on, and the receipt comes. Held by a gate, the
/// clock moved in ten-second steps, each after the receiver's word (an event).
#[test]
fn a_long_comparison_keeps_the_sender_waiting_and_the_receipt_comes() {
    let _serial = serial();
    let (clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![4u8; 1000]).unwrap();
    let sender = std::thread::spawn(move || guest.send_file(&source, 1000, &never(), &|_, _| {}));
    let release = Arc::new(AtomicBool::new(false));
    let judging = Arc::new(AtomicBool::new(false));
    let into = tempfile::tempdir().unwrap();
    let mover = {
        let (clock, release, judging) = (clock.clone(), release.clone(), judging.clone());
        std::thread::spawn(move || {
            // Whatever happens here, the comparison below is let go.
            struct Release(Arc<AtomicBool>);
            impl Drop for Release {
                fn drop(&mut self) {
                    self.0.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            let _release = Release(release);
            soon("the comparison starts", || {
                judging.load(std::sync::atomic::Ordering::SeqCst)
            });
            // 50 seconds of clock, well past what one frame may wait and just
            // inside the comparison's bound for this size, in steps the
            // receiver answers.
            assert!(crate::judge_limit(1000) > Duration::from_secs(50));
            assert!(crate::IDLE_LIMIT < Duration::from_secs(50));
            for _ in 0..5 {
                let said = crate::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst);
                clock.advance(Duration::from_secs(10));
                soon("the receiver says it is still comparing", || {
                    crate::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst) > said
                });
            }
        })
    };
    let received = served
        .recv_file(
            &facts(1000),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|_, _| {},
            &|_, stop| {
                judging.store(true, std::sync::atomic::Ordering::SeqCst);
                while !release.load(std::sync::atomic::Ordering::SeqCst) {
                    if stop.load(std::sync::atomic::Ordering::SeqCst) {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Some(ReceiptSays::Taken)
            },
        )
        .unwrap();
    mover.join().unwrap();
    assert_eq!(sender.join().unwrap().unwrap(), ReceiptSays::Taken);
    assert!(received.path.exists());
}

/// A receiver whose comparison is stopped (a cancel, the session's end, or its
/// bound) sends no receipt and keeps nothing. Its goodbye then tells the sender the
/// copy was not kept; with no goodbye (the receiver vanished), the sender's receipt
/// is unconfirmed.
#[test]
fn a_comparison_stopped_sends_no_receipt_and_keeps_nothing() {
    let _serial = serial();
    for (how, goodbye) in [
        ("cancel", true),
        ("cancel", false),
        ("bound", true),
        ("bound", false),
    ] {
        let (clock, _host, mut served, mut guest) = connected();
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("mine.skrib");
        std::fs::write(&source, vec![4u8; 1000]).unwrap();
        let sender =
            std::thread::spawn(move || guest.send_file(&source, 1000, &never(), &|_, _| {}));
        let into = tempfile::tempdir().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let judging = Arc::new(AtomicBool::new(false));
        let stopper = {
            let (clock, cancel, judging) = (clock.clone(), cancel.clone(), judging.clone());
            std::thread::spawn(move || {
                soon("the comparison starts", || {
                    judging.load(std::sync::atomic::Ordering::SeqCst)
                });
                if how == "cancel" {
                    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                } else {
                    // Up to the bound for a 1000-byte copy, in the steps the
                    // receiver answers, as a real comparison that long would go.
                    let steps = crate::judge_limit(1000).as_secs() / 10;
                    for step in 1..=steps {
                        let said = crate::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst);
                        clock.advance(Duration::from_secs(10));
                        if step < steps {
                            soon("the receiver says it is still comparing", || {
                                crate::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst)
                                    > said
                            });
                        }
                    }
                }
            })
        };
        // Seen by the comparison itself: its stop flag was raised.
        let saw_stop = AtomicBool::new(false);
        let e = served
            .recv_file(
                &facts(1000),
                into.path(),
                crate::MAX_COPY_BYTES,
                &cancel,
                &|_, _| {},
                &|_, stop| {
                    judging.store(true, std::sync::atomic::Ordering::SeqCst);
                    let until = std::time::Instant::now() + Duration::from_secs(10);
                    while std::time::Instant::now() < until {
                        if stop.load(std::sync::atomic::Ordering::SeqCst) {
                            saw_stop.store(true, std::sync::atomic::Ordering::SeqCst);
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    None
                },
            )
            .unwrap_err();
        stopper.join().unwrap();
        assert!(
            saw_stop.load(std::sync::atomic::Ordering::SeqCst),
            "{how}: the comparison was never stopped"
        );
        match how {
            "cancel" => assert!(matches!(e, LinkError::Cancelled), "{e}"),
            _ => assert!(matches!(e, LinkError::TimedOut { .. }), "{e}"),
        }
        assert!(files_in(into.path()).is_empty(), "{how}: nothing kept");
        if goodbye {
            served.finish();
        } else {
            drop(served);
        }
        let sent = sender.join().unwrap().unwrap_err();
        if goodbye {
            assert!(matches!(sent, LinkError::PeerGone), "{how}: {sent}");
        } else {
            assert!(
                matches!(sent, LinkError::ReceiptUnconfirmed { .. }),
                "{how}: {sent}"
            );
        }
    }
}

/// A sender that gives up while the receiver compares (its writer cancelled) says
/// goodbye: the receiver stops comparing, sends no receipt and keeps nothing; the
/// sender's receipt is unconfirmed, as it cannot know which came first.
#[test]
fn a_sender_gone_during_the_comparison_leaves_nothing_kept() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![4u8; 1000]).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let sender = {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            let sent = guest.send_file(&source, 1000, &cancel, &|_, _| {});
            guest.finish();
            sent
        })
    };
    let into = tempfile::tempdir().unwrap();
    let e = served
        .recv_file(
            &facts(1000),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|_, _| {},
            &|_, stop| {
                cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                let until = std::time::Instant::now() + Duration::from_secs(10);
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    assert!(std::time::Instant::now() < until, "never stopped");
                    std::thread::sleep(Duration::from_millis(5));
                }
                None
            },
        )
        .unwrap_err();
    assert!(matches!(e, LinkError::PeerGone), "{e}");
    assert!(files_in(into.path()).is_empty(), "nothing kept");
    let sent = sender.join().unwrap().unwrap_err();
    assert!(
        matches!(&sent, LinkError::ReceiptUnconfirmed { cause } if matches!(**cause, LinkError::Cancelled)),
        "{sent}"
    );
}

/// A receipt that cannot leave (this side's connection broke as the comparison
/// ended) hands nothing over: the copy is removed, and the error is the link's.
#[test]
fn a_receipt_that_cannot_leave_keeps_nothing() {
    let _serial = serial();
    let (_clock, _host, mut served, mut guest) = connected();
    // The copy, sent by hand: the sender then stays silent and connected, so the
    // receipt's own failure is the only thing that can end the step.
    let bytes = vec![4u8; 1000];
    guest
        .send(&Message::Chunk(bytes.clone()), &never())
        .unwrap();
    guest
        .send(
            &Message::Trailer(*blake3::hash(&bytes).as_bytes()),
            &never(),
        )
        .unwrap();
    let into = tempfile::tempdir().unwrap();
    let connection = served.connection();
    let e = served
        .recv_file(
            &facts(1000),
            into.path(),
            crate::MAX_COPY_BYTES,
            &never(),
            &|_, _| {},
            &|_, _| {
                // This side can no longer write.
                connection.shutdown(std::net::Shutdown::Write).unwrap();
                Some(ReceiptSays::Taken)
            },
        )
        .unwrap_err();
    // The sender is silent and connected: the error can only be the receipt's
    // (a connection that no longer writes is said as the other device gone).
    assert!(matches!(e, LinkError::PeerGone), "{e}");
    assert!(files_in(into.path()).is_empty(), "nothing kept");
    drop(guest);
}

/// A clock moved only by the test, that counts how often it was looked at: a test
/// knows from it that a side has begun a wait (its deadline taken) before it moves
/// the clock.
#[derive(Debug, Default)]
struct CountedClock {
    clock: ManualClock,
    looks: std::sync::atomic::AtomicU64,
}

impl crate::Clock for CountedClock {
    fn now(&self) -> std::time::Instant {
        self.looks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.clock.now()
    }
}

/// A receiver that takes the bytes and then says nothing at all (it froze) is seen
/// by the sender within a frame's wait, on the clock: one move of
/// [`crate::IDLE_LIMIT`] is enough, far short of the comparison's bound.
#[test]
fn a_receiver_that_stops_answering_after_the_bytes_is_seen_within_a_frame() {
    let _serial = serial();
    let host_clock = Arc::new(ManualClock::new());
    let host = host_on(&host_clock);
    // The sender on a clock of its own, so that only its looks are counted.
    let clock = Arc::new(CountedClock::default());
    let mut guest = crate::join(
        &JoinConfig {
            target: &scanned(&host),
            keys: &DeviceKeys::generate().unwrap(),
            label: "the laptop",
            policy: AddressPolicy::Loopback,
            clock: clock.clone(),
        },
        &never(),
    )
    .unwrap();
    guest.answer(true, &never()).unwrap();
    let peer = waited(&host).unwrap();
    let mut served = host.take_confirmed(&peer.key_hex()).unwrap();
    // The absolute wait is far past one move: only the frame's wait can end it.
    assert!(crate::judge_limit(100) > crate::IDLE_LIMIT);
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine.skrib");
    std::fs::write(&source, vec![4u8; 100]).unwrap();
    let sender = std::thread::spawn(move || guest.send_file(&source, 100, &never(), &|_, _| {}));
    // The copy taken, the bytes and the trailer read, then nothing.
    served
        .send(&Message::Take(crate::Take::Yes), &never())
        .unwrap();
    for _ in 0..2 {
        served.recv(&never(), Wait::Idle, "x").unwrap();
    }
    // The sender has taken its deadlines once it has looked at its clock twice more
    // since the trailer came: then the clock moves once, by one frame's wait.
    let since = clock.looks.load(std::sync::atomic::Ordering::SeqCst);
    soon("the sender waits for its receipt", || {
        clock.looks.load(std::sync::atomic::Ordering::SeqCst) >= since + 2
    });
    clock.clock.advance(crate::IDLE_LIMIT);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !sender.is_finished() {
        assert!(
            std::time::Instant::now() < until,
            "one frame's wait was not enough"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let e = sender.join().unwrap().unwrap_err();
    assert!(
        matches!(&e, LinkError::ReceiptUnconfirmed { cause } if matches!(**cause, LinkError::TimedOut { .. })),
        "{e}"
    );
    drop(served);
}

// ── review 1 and Grok round 1 ────────────────────────────────────────────────

/// An attempt that ends once a guest is in counts for nothing: not a failure,
/// not a word of another version, and it cannot end the session of a guest that
/// proved the code, however many end so. While listening, failed attempts are
/// counted as before.
#[test]
fn a_late_failed_attempt_counts_for_nothing_once_a_guest_is_in() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    host.attempt_ends(LinkError::OtherVersion);
    host.attempt_ends(LinkError::WrongCode { said_last: false });
    soon("two attempts counted", || host.failed_attempts() == 2);
    // A guest gets in; attempts that were under way end after it.
    let mut guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "the laptop",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    for _ in 0..3 {
        host.attempt_ends(LinkError::OtherVersion);
        host.attempt_ends(LinkError::WrongCode { said_last: false });
    }
    assert!(!host.refusal_counted(), "a late refusal is not the last");
    soon("the late attempts are taken", || {
        host.attempts_running() == 0
    });
    session_looked(&host);
    assert_eq!(host.stage(), HostStage::PeerDeciding);
    assert_eq!(host.failed_attempts(), 2);
    // The guest's yes still offers it: no word of another version comes first.
    guest.answer(true, &never()).unwrap();
    assert_eq!(waited(&host).unwrap().label, "the laptop");
}

/// The first addresses that bind are kept: one that cannot be bound does not keep
/// a later one, past the most a code names, out.
#[test]
fn the_first_addresses_that_bind_are_kept() {
    let _serial = serial();
    // Documentation addresses: no interface of this computer has them, so they
    // cannot be bound.
    let mut candidates: Vec<std::net::IpAddr> = (1..=crate::payload::MAX_ADDRESSES as u8)
        .map(|n| std::net::IpAddr::from([192, 0, 2, n]))
        .collect();
    candidates.push("127.0.0.1".parse().unwrap());
    let (listeners, bound, _port) = crate::host::bind_first(&candidates).unwrap();
    assert_eq!(
        bound,
        vec!["127.0.0.1".parse::<std::net::IpAddr>().unwrap()]
    );
    assert_eq!(listeners.len(), 1);
}

/// A device that reaches the port with the typed path's public prologue and no
/// code reads message 2, and finds nothing in it: the host's label comes only
/// after the code is proved, as the transport message after READY, which the
/// honest guest reads.
#[test]
fn a_device_without_the_code_learns_no_label() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut conn = raw_conn(&host, &clock);
    let hello = handshake::hello(Mode::Typed, handshake::VERSION);
    let prologue = handshake::prologue(&hello, &handshake::typed_binding(host.port()));
    // A code drawn at random: not the session's.
    let psk = TypedCode::generate().unwrap().key().unwrap();
    let mut hs = snow::Builder::new(handshake::params().unwrap())
        .local_private_key(DeviceKeys::generate().unwrap().private())
        .unwrap()
        .prologue(&prologue)
        .unwrap()
        .psk(3, &psk)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut buf = vec![0u8; MAX_HANDSHAKE_FRAME];
    conn.write_frame(
        &handshake::frame(handshake::HELLO, &hello),
        &never(),
        crate::IDLE_LIMIT,
    )
    .unwrap();
    let n = hs.write_message(&[], &mut buf).unwrap();
    conn.write_frame(
        &handshake::frame(handshake::NOISE, &buf[..n]),
        &never(),
        crate::IDLE_LIMIT,
    )
    .unwrap();
    let m2 = conn
        .read_frame(MAX_HANDSHAKE_FRAME, &never(), Wait::Idle, "message 2")
        .unwrap();
    assert_eq!(m2[0], handshake::NOISE);
    let read = hs.read_message(&m2[1..], &mut buf).unwrap();
    assert_eq!(read, 0, "message 2 carries no label");
    assert!(
        !m2.windows(b"the desk".len()).any(|w| w == b"the desk"),
        "the label is not on the wire in the clear"
    );
    drop(conn);
    // The honest guest still learns it, once the code is proved.
    let target = JoinTarget::typed(
        &format!("{}:{}", host.addresses()[0], host.port()),
        &host.typed_code(),
    )
    .unwrap();
    let guest = join_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock).unwrap();
    assert_eq!(guest.peer().label, "the desk");
}

// ── keep-alives while a writer decides ───────────────────────────────────────

fn keepalives() -> u64 {
    crate::KEEPALIVES_SENT.load(std::sync::atomic::Ordering::SeqCst)
}

/// A guest whose connection is lost while its writer decides (it says nothing,
/// not even that it is still there) is seen within a few keep-alive intervals,
/// long before the writer's limit, and ends the session as gone.
#[test]
fn a_guest_lost_while_its_writer_decides_is_seen_in_seconds() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut silent = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    // Each interval seen on the silent guest's own wire (it reads, and says
    // nothing back): this host's keep-alive, not any other test's.
    for _ in 0..crate::KEEPALIVES_UNHEARD {
        clock.advance(crate::KEEPALIVE_EVERY);
        assert_eq!(
            heard(&mut silent, "the host's keep-alive"),
            Message::Judging
        );
        assert_eq!(host.stage(), HostStage::PeerDeciding);
    }
    clock.advance(crate::KEEPALIVE_EVERY);
    wait_for_stage(&host, |s| s == HostStage::Ended(EndReason::PeerLeft));
    assert!(matches!(waited(&host), Err(LinkError::PeerGone)));
    assert!(crate::KEEPALIVE_EVERY * 3 < crate::GUEST_CONFIRM_LIMIT);
}

/// The next message on `channel`, waited for in real time: one that never comes
/// fails the test, where a read on a clock that does not move would hang it.
fn heard(channel: &mut Channel, what: &str) -> Message {
    soon(what, || channel.peer_left());
    channel.recv(&never(), Wait::Idle, "a message").unwrap()
}

/// Sets its flag when dropped, also while a failed test unwinds: a thread that
/// waits on it ends, so a failure is a failure and not a hang.
struct RaiseOnDrop<'a>(&'a AtomicBool);

impl Drop for RaiseOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Wait up to two seconds for `done`; whether it came.
fn within_two_seconds(mut done: impl FnMut() -> bool) -> bool {
    let until = std::time::Instant::now() + Duration::from_secs(2);
    while !done() {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

/// While the guest's writer decides, and then the host's, both sides say they are
/// still there, and the session lives through many intervals.
#[test]
fn both_sides_say_they_are_still_there_while_writers_decide() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    let keep_going = |guest: &mut Channel, stop: &AtomicBool, started: &AtomicBool| {
        let mut state = crate::KeepAlive::from(clock.now());
        started.store(true, std::sync::atomic::Ordering::SeqCst);
        while !stop.load(std::sync::atomic::Ordering::SeqCst) {
            assert_eq!(guest.keep_alive(&mut state, &never()).unwrap(), None);
            std::thread::sleep(crate::POLL);
        }
    };
    // Twelve intervals in all, each heard by both sides: never three unheard.
    let intervals = |n: usize| {
        for _ in 0..n {
            let before = keepalives();
            clock.advance(crate::KEEPALIVE_EVERY);
            soon("both sides say they are still there", || {
                keepalives() >= before + 2
            });
        }
    };
    for phase in 0..2 {
        let (stop, started) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|scope| {
            let _stop = RaiseOnDrop(&stop);
            let kept = scope.spawn(|| keep_going(&mut guest, &stop, &started));
            soon("the guest keeps going", || {
                started.load(std::sync::atomic::Ordering::SeqCst)
            });
            intervals(6);
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            kept.join().unwrap();
        });
        if phase == 0 {
            assert_eq!(host.stage(), HostStage::PeerDeciding);
            guest.answer(true, &never()).unwrap();
            assert!(waited(&host).is_ok());
        }
    }
    assert_eq!(host.stage(), HostStage::PeerArrived);
    let mut served = host
        .take_confirmed(&waited(&host).unwrap().key_hex())
        .unwrap();
    served
        .send(&Message::Decision(Decision::Accept), &never())
        .unwrap();
    assert_eq!(
        guest
            .recv_keeping_alive(&never(), clock.now() + CONFIRM_LIMIT, "the yes")
            .unwrap(),
        Message::Decision(Decision::Accept)
    );
}

/// A guest that said yes and waits for the host's writer sees a host whose
/// connection was lost (it says nothing more) within a few intervals, as a lost
/// connection, not as a writer that did not answer.
#[test]
fn a_host_lost_while_its_writer_decides_is_seen_in_seconds() {
    let _serial = serial();
    // The host's channel is taken, so nothing keeps it alive: as a lost path.
    let (clock, _host, _served, mut guest) = connected();
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _cancel = RaiseOnDrop(&cancel);
        let waiting = scope.spawn(|| {
            guest.recv_keeping_alive(&cancel, clock.now() + CONFIRM_LIMIT, "the host's answer")
        });
        // Each interval moved once the guest has said it is there; the first may
        // be moved before the guest's wait began, and is not counted.
        let mut moved = 0;
        while !waiting.is_finished() && moved < crate::KEEPALIVES_UNHEARD + 3 {
            let before = keepalives();
            clock.advance(crate::KEEPALIVE_EVERY);
            moved += 1;
            within_two_seconds(|| keepalives() > before || waiting.is_finished());
        }
        soon("the guest gives up", || waiting.is_finished());
        assert!(moved <= crate::KEEPALIVES_UNHEARD + 2, "{moved} intervals");
        assert!(matches!(
            waiting.join().unwrap(),
            Err(LinkError::ConnectionLost)
        ));
    });
}

// ── review 2 and Grok round 2 ────────────────────────────────────────────────

/// The first eight addresses that bind are kept, and one past them is not tried:
/// its conflict (here the same address again) cannot cost the others their port.
#[test]
fn an_address_past_the_eighth_is_not_tried() {
    let _serial = serial();
    let mut candidates: Vec<std::net::IpAddr> = (1..=crate::payload::MAX_ADDRESSES as u8)
        .map(|n| std::net::IpAddr::from([127, 0, 0, n]))
        .collect();
    // macOS gives this computer 127.0.0.1 alone of them.
    if cfg!(target_os = "macos") && std::net::TcpListener::bind((candidates[1], 0)).is_err() {
        eprintln!("skipped: this system has one loopback address");
        return;
    }
    candidates.push("127.0.0.1".parse().unwrap());
    let (listeners, bound, _port) = crate::host::bind_first(&candidates).unwrap();
    assert_eq!(bound, candidates[..crate::payload::MAX_ADDRESSES].to_vec());
    assert_eq!(listeners.len(), crate::payload::MAX_ADDRESSES);
}

/// Keep-alives that come faster than they are read hold no wait: a look reads one
/// frame, and the wait looks at its cancel and its deadline between two. Forty
/// wait unread here; a cancelled wait reads none of them, a wait past its deadline
/// none either, and one look reads one.
#[test]
fn keep_alives_that_pile_up_hold_no_wait_past_its_cancel_or_its_deadline() {
    let _serial = serial();
    let (clock, _host, mut served, mut guest) = connected();
    const QUEUED: usize = 40;
    for _ in 0..QUEUED {
        served.send(&Message::Judging, &never()).unwrap();
    }
    // A marker after them, to know when every one of them has come.
    served
        .send(&Message::Decision(Decision::Accept), &never())
        .unwrap();
    // A frame: its length, the message, the authentication tag.
    let whole = QUEUED * (4 + 1 + 16) + (4 + 2 + 16);
    let wire = guest.connection();
    wire.set_nonblocking(true).unwrap();
    let mut seen = vec![0u8; MAX_FRAME_BYTES];
    soon(
        "all of them wait unread",
        || matches!(wire.peek(&mut seen), Ok(n) if n >= whole),
    );
    wire.set_nonblocking(!crate::wire::BLOCKS).unwrap();

    let cancelled = AtomicBool::new(true);
    let far = clock.now() + CONFIRM_LIMIT;
    let said = guest.recv_keeping_alive(&cancelled, far, "the host's answer");
    assert!(matches!(said, Err(LinkError::Cancelled)), "{said:?}");
    let said = guest.recv_keeping_alive(&never(), clock.now(), "the host's answer");
    assert!(matches!(said, Err(LinkError::TimedOut { .. })), "{said:?}");

    let mut state = crate::KeepAlive::from(clock.now());
    assert_eq!(guest.keep_alive(&mut state, &never()).unwrap(), None);

    let mut left = 0;
    while next_but_marker(&mut guest) {
        left += 1;
    }
    assert_eq!(
        left,
        QUEUED - 1,
        "one keep-alive read, by the one look made"
    );
}

/// Whether the next message on `channel` is a keep-alive (`false` at the marker
/// that follows them).
fn next_but_marker(channel: &mut Channel) -> bool {
    match channel.recv(&never(), Wait::Idle, "a message").unwrap() {
        Message::Judging => true,
        Message::Decision(Decision::Accept) => false,
        other => panic!("{other:?}"),
    }
}

/// The start of a frame holds no look: a look reads only a frame that has come
/// whole, and returns at once otherwise. A frame that never comes whole is
/// silence, and silence is a lost connection after the intervals it is given.
#[test]
fn a_frame_that_trickles_in_holds_no_look() {
    let _serial = serial();
    let (clock, _host, mut served, mut guest) = connected();
    // A frame of 64 bytes announced, eight of them sent.
    served.send_raw(64, &[0u8; 8], &never()).unwrap();
    soon("the start of a frame waits", || guest.peer_left());
    let mut state = crate::KeepAlive::from(clock.now());
    let wire = served.connection();
    std::thread::scope(|scope| {
        let looking = scope.spawn(|| guest.keep_alive(&mut state, &never()));
        let came = within_two_seconds(|| looking.is_finished());
        if !came {
            // A look that waits for the rest ends when the connection does: the
            // test fails, and ends.
            let _ = wire.shutdown(std::net::Shutdown::Both);
        }
        let looked = looking.join().unwrap();
        assert!(came, "the look waited for the rest of the frame");
        assert_eq!(looked.unwrap(), None);
    });
    for _ in 0..crate::KEEPALIVES_UNHEARD {
        clock.advance(crate::KEEPALIVE_EVERY);
        assert_eq!(guest.keep_alive(&mut state, &never()).unwrap(), None);
    }
    clock.advance(crate::KEEPALIVE_EVERY);
    assert!(matches!(
        guest.keep_alive(&mut state, &never()),
        Err(LinkError::ConnectionLost)
    ));
}

/// A channel that ends while something the other side said waits unread (a
/// keep-alive that had just come) still ends in order: the other side reads the
/// goodbye, then the end of the connection, and no reset. A reset is what closing
/// over unread bytes gives, and on some systems it costs the other side what it
/// had not read yet.
#[test]
fn a_channel_ends_in_order_over_what_it_had_not_read() {
    use std::io::Read;
    let _serial = serial();
    let (_clock, _host, mut served, guest) = connected();
    served.send(&Message::Judging, &never()).unwrap();
    soon("a keep-alive waits unread", || guest.peer_left());
    let mut wire = served.connection();
    std::thread::scope(|scope| {
        scope.spawn(|| guest.finish());
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let mut got = 0;
        let mut buf = [0u8; 256];
        let end = loop {
            match wire.read(&mut buf) {
                Ok(0) => break Ok(()),
                Ok(n) => got += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    assert!(std::time::Instant::now() < until, "no end came");
                }
                Err(e) => break Err(e),
            }
        };
        assert!(end.is_ok(), "the connection was reset: {end:?}");
        assert!(got > 0, "the goodbye came first");
        // A reset that follows the end of the connection is seen here.
        std::thread::sleep(Duration::from_millis(300));
        let error = wire.take_error().unwrap();
        assert!(error.is_none(), "the connection was reset: {error:?}");
    });
}

/// A refusal ends the connection in order too. A guest sends its first message
/// right after its hello; a hello of another version is refused unread past
/// itself, so that message waits unread when the host closes. The guest reads
/// the refusal, then the end of the connection, and no reset.
#[test]
fn a_refusal_ends_the_connection_in_order() {
    use std::io::Read;
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut conn = raw_conn(&host, &clock);
    let mut wire = conn.stream_clone();
    let other = handshake::VERSION + 1;
    conn.write_frame(
        &handshake::frame(handshake::HELLO, &handshake::hello(Mode::Qr, other)),
        &never(),
        crate::IDLE_LIMIT,
    )
    .unwrap();
    conn.write_frame(
        &handshake::frame(handshake::NOISE, &[7u8; 48]),
        &never(),
        crate::IDLE_LIMIT,
    )
    .unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let mut got = Vec::new();
    let mut buf = [0u8; 64];
    let end = loop {
        match wire.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                assert!(std::time::Instant::now() < until, "no end came");
            }
            Err(e) => break Err(e),
        }
    };
    assert!(end.is_ok(), "the connection was reset: {end:?}");
    assert_eq!(
        got,
        [
            &[0, 0, 0, 2][..],
            &handshake::frame(handshake::REJECT, &[3])
        ]
        .concat(),
        "the refusal: another version"
    );
    // The host closes once this side has, or a second later: a reset that
    // follows the end of the connection is seen here.
    soon("the attempt ends", || host.failed_attempts() == 1);
    std::thread::sleep(Duration::from_millis(300));
    let error = wire.take_error().unwrap();
    assert!(error.is_none(), "the connection was reset: {error:?}");
}

/// The guest's no reaches the host though a keep-alive of the host's waits unread
/// on the guest's side (the whole path of the test above, through a session).
#[test]
fn a_no_said_over_an_unread_keep_alive_is_heard() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = host_on(&clock);
    let mut guest = reach_as(
        &scanned(&host),
        &DeviceKeys::generate().unwrap(),
        "x",
        &clock,
    )
    .unwrap();
    wait_for_stage(&host, |s| s == HostStage::PeerDeciding);
    clock.advance(crate::KEEPALIVE_EVERY);
    soon("the host's keep-alive waits on the guest's side", || {
        guest.peer_left()
    });
    guest.answer(false, &never()).unwrap();
    guest.finish();
    assert!(matches!(waited(&host), Err(LinkError::PeerDeclined)));
    host.close();
}

/// A clock that raises `stop` at one of its next readings: a stop that falls inside
/// a look, wherever the look reads the time.
#[derive(Debug, Default)]
struct StoppingClock {
    clock: ManualClock,
    stop: AtomicBool,
    /// How many readings are left before the stop; none is armed at zero.
    left: std::sync::atomic::AtomicU32,
}

impl crate::Clock for StoppingClock {
    fn now(&self) -> std::time::Instant {
        use std::sync::atomic::Ordering::SeqCst;
        // Read by one thread only, the one that looks.
        let left = self.left.load(SeqCst);
        if left > 0 {
            self.left.store(left - 1, SeqCst);
            self.stop.fetch_or(left == 1, SeqCst);
        }
        self.clock.now()
    }
}

/// A stop that falls inside a look, at whichever of its steps, costs the channel
/// nothing: a frame begun is read whole, a keep-alive sealed leaves whole, and
/// both sides are still understood after it.
#[test]
fn a_stop_inside_a_look_costs_the_channel_nothing() {
    use std::sync::atomic::Ordering::SeqCst;
    let _serial = serial();
    let host_clock = Arc::new(ManualClock::new());
    let host = host_on(&host_clock);
    let clock = Arc::new(StoppingClock::default());
    let mut guest = crate::join(
        &JoinConfig {
            target: &scanned(&host),
            keys: &DeviceKeys::generate().unwrap(),
            label: "the laptop",
            policy: AddressPolicy::Loopback,
            clock: clock.clone(),
        },
        &never(),
    )
    .unwrap();
    guest.answer(true, &never()).unwrap();
    let peer = waited(&host).unwrap();
    let mut served = host.take_confirmed(&peer.key_hex()).unwrap();
    let mut stopped = 0;
    for reading in 1..=16 {
        // A keep-alive waits to be read, and this side's own is due.
        served.send(&Message::Judging, &never()).unwrap();
        soon("a keep-alive waits", || guest.peer_left());
        let mut state = crate::KeepAlive::from(clock.clock.now());
        clock.clock.advance(crate::KEEPALIVE_EVERY);
        clock.left.store(reading, SeqCst);
        match guest.keep_alive(&mut state, &clock.stop) {
            Ok(None) | Err(LinkError::Cancelled) => {}
            other => panic!("a stop at reading {reading}: {other:?}"),
        }
        clock.left.store(0, SeqCst);
        stopped += u32::from(clock.stop.swap(false, SeqCst));
    }
    assert!(stopped >= 6, "the stop fell inside {stopped} looks only");
    served
        .send(&Message::Decision(Decision::Accept), &never())
        .unwrap();
    assert_eq!(
        next_but_keepalives(&mut guest),
        Message::Decision(Decision::Accept)
    );
    guest.answer(false, &never()).unwrap();
    assert!(matches!(
        next_but_keepalives(&mut served),
        Message::Answer { send: false, .. }
    ));
}

/// Write on `wire` until its connection takes nothing more, and say how many bytes
/// it took: the other side has stopped reading.
fn fill_up(wire: &TcpStream) -> usize {
    use std::io::Write;
    wire.set_nonblocking(true).unwrap();
    let mut filled = 0;
    // Down to one byte at a time: what is refused then refuses any message.
    for piece in [64 * 1024, 1] {
        let block = vec![0u8; piece];
        let mut full_since = std::time::Instant::now();
        while full_since.elapsed() < Duration::from_millis(200) {
            match (&mut &*wire).write(&block) {
                Ok(n) => {
                    filled += n;
                    full_since = std::time::Instant::now();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("{e}"),
            }
        }
    }
    wire.set_nonblocking(!crate::wire::BLOCKS).unwrap();
    filled
}

/// A keep-alive the other side leaves no room for holds a look for a second on the
/// session's clock, not for a transfer's wait, and is a connection lost: not a
/// writer who did not answer.
#[test]
fn a_keep_alive_that_cannot_leave_is_a_lost_connection_within_seconds() {
    let _serial = serial();
    let (clock, _host, served, mut guest) = connected();
    let wire = guest.connection();
    fill_up(&wire);
    let mut state = crate::KeepAlive::from(clock.now());
    clock.advance(crate::KEEPALIVE_EVERY);
    let looked = std::thread::scope(|scope| {
        let looking = scope.spawn(|| guest.keep_alive(&mut state, &never()));
        // Moved a little at a time, since the look may begin after a move: five
        // seconds in all, far under a transfer's wait.
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(200));
            if looking.is_finished() {
                break;
            }
            clock.advance(Duration::from_millis(1100));
        }
        let ended = within_two_seconds(|| looking.is_finished());
        // One that still waits ends with the connection: a failure, not a hang.
        let _ = wire.shutdown(std::net::Shutdown::Both);
        let looked = looking.join().unwrap();
        assert!(ended, "the look still waited after five seconds");
        looked
    });
    assert!(
        matches!(looked, Err(LinkError::ConnectionLost)),
        "{looked:?}"
    );
    drop(served);
}

/// A stop that comes while a keep-alive is on its way out does not cut it: it
/// leaves as soon as the other side reads, whole, and the channel still says what
/// comes after it.
#[test]
fn a_stop_while_a_keep_alive_waits_to_leave_does_not_cut_it() {
    use std::io::Read;
    let _serial = serial();
    let (clock, _host, served, mut guest) = connected();
    let filled = fill_up(&guest.connection());
    let mut state = crate::KeepAlive::from(clock.now());
    clock.advance(crate::KEEPALIVE_EVERY);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let looking = scope.spawn(|| guest.keep_alive(&mut state, &stop));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!looking.is_finished(), "the connection is full");
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(200));
        // What filled the connection, then the keep-alive's frame: its length, the
        // message, the authentication tag.
        let mut left = filled + 4 + 1 + 16;
        let mut wire = served.connection();
        let mut buf = vec![0u8; 64 * 1024];
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while left > 0 {
            match wire.read(&mut buf) {
                Ok(0) => panic!("the connection ended with {left} bytes to come"),
                Ok(n) => left -= n,
                Err(_) => assert!(std::time::Instant::now() < until, "{left} bytes never came"),
            }
        }
        assert_eq!(looking.join().unwrap().unwrap(), None);
    });
    guest.answer(true, &never()).unwrap();
}

/// A side that ends its channel reads what still comes for a second in all,
/// however fast and however long the other side goes on.
#[test]
fn ending_a_channel_does_not_last_as_long_as_the_other_side_talks() {
    use std::io::Write;
    let _serial = serial();
    let (_clock, _host, served, guest) = connected();
    let mut wire = served.connection();
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _over = RaiseOnDrop(&over);
        scope.spawn(|| {
            let block = [0u8; 4096];
            let until = std::time::Instant::now() + Duration::from_secs(8);
            while std::time::Instant::now() < until
                && !over.load(std::sync::atomic::Ordering::SeqCst)
            {
                match wire.write(&block) {
                    Ok(_) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    Err(_) => break,
                }
            }
        });
        let started = std::time::Instant::now();
        guest.finish();
        let took = started.elapsed();
        assert!(
            took >= Duration::from_millis(900),
            "nothing held it: {took:?}"
        );
        assert!(took < Duration::from_secs(4), "{took:?}");
    });
}

/// A frame announced larger than any is refused by the look that sees its length,
/// before room is made for it: it is not taken for one still coming.
#[test]
fn an_oversized_frame_is_refused_by_one_look() {
    let _serial = serial();
    let (clock, _host, mut served, mut guest) = connected();
    served
        .send_raw((MAX_FRAME_BYTES + 1) as u32, &[0u8; 16], &never())
        .unwrap();
    soon("its start waits", || guest.peer_left());
    let mut state = crate::KeepAlive::from(clock.now());
    let looked = guest.keep_alive(&mut state, &never());
    assert!(
        matches!(looked, Err(LinkError::FrameTooLarge { .. })),
        "{looked:?}"
    );
}

/// A guest of another version that could not be told so is one all the same: the
/// host hears of it, and its connection ends in order.
#[test]
fn a_guest_of_another_version_that_cannot_be_told_still_counts_as_one() {
    use std::io::{Read, Write};
    struct NoHook;
    impl Drop for NoHook {
        fn drop(&mut self) {
            *crate::wire::BEFORE_WRITE.lock().unwrap() = None;
        }
    }
    let _serial = serial();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut guest = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    let hello = handshake::frame(
        handshake::HELLO,
        &handshake::hello(Mode::Qr, handshake::VERSION + 1),
    );
    guest
        .write_all(&(hello.len() as u32).to_be_bytes())
        .unwrap();
    guest.write_all(&hello).unwrap();
    // More than the host reads: closing over it would be a reset.
    guest.write_all(&[7u8; 48]).unwrap();
    let _no_hook = NoHook;
    let host_end = stream.try_clone().unwrap();
    // The host can say nothing more as it begins to answer.
    *crate::wire::BEFORE_WRITE.lock().unwrap() = Some(Box::new(move || {
        let _ = host_end.shutdown(std::net::Shutdown::Write);
    }));
    let clock = Arc::new(ManualClock::new());
    let psk = crate::code::Secret::generate().unwrap().key();
    let failed = handshake::respond(
        Conn::new(stream, clock.clone(), Arc::new(AtomicBool::new(false))).unwrap(),
        &handshake::HostSide {
            keys: &DeviceKeys::generate().unwrap(),
            qr_psk: &psk,
            typed_psk: &psk,
            qr_binding: &[],
            port: 1,
            label: "the desk",
            on_refusal: &|| false,
            version: handshake::VERSION,
        },
        clock.now(),
    )
    .expect_err("another version is refused");
    assert!(
        matches!(failed.error, LinkError::OtherVersion),
        "{}",
        failed.error
    );
    assert!(failed.counted);
    assert!(matches!(guest.read(&mut [0u8; 8]), Ok(0)));
    std::thread::sleep(Duration::from_millis(100));
    let error = guest.take_error().unwrap();
    assert!(error.is_none(), "the connection was reset: {error:?}");
}

/// Clears the hook of a refusal's count when dropped.
struct NoHook;

impl Drop for NoHook {
    fn drop(&mut self) {
        *crate::host::BEFORE_COUNT
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = None;
    }
}

/// A refusal counted just as a guest proves the code: the look at the session, the
/// count and the end are one step, so the guest is not taken in between the look
/// and an end by that count. Whichever comes first, no guest that is in has its
/// session ended as too many attempts.
///
/// The hook runs where the step would be cut in two. With the state held there the
/// guest is not taken in, which is what the test is for; were it let go before,
/// the guest would come in under the hook and lose its session to the count.
#[test]
fn a_refusal_counted_as_a_guest_comes_in_ends_no_guest_that_is_in() {
    let _serial = serial();
    let clock = Arc::new(ManualClock::new());
    let host = Arc::new(host_on(&clock));
    host.attempt_ends(LinkError::WrongCode { said_last: false });
    host.attempt_ends(LinkError::WrongCode { said_last: false });
    soon("two attempts counted", || host.failed_attempts() == 2);
    let came_in = Arc::new(AtomicBool::new(false));
    let reaching = Arc::new(std::sync::Mutex::new(None));
    let _hook = NoHook;
    {
        let (host, clock) = (host.clone(), clock.clone());
        let (came_in, reaching) = (came_in.clone(), reaching.clone());
        let hook = move || {
            // Between the look and the count, a guest proves the code, and is given
            // a second to be taken in, if anything lets it.
            let (target, clock) = (scanned(&host), clock.clone());
            *reaching.lock().unwrap() = Some(std::thread::spawn(move || {
                reach_as(&target, &DeviceKeys::generate().unwrap(), "x", &clock)
            }));
            let until = std::time::Instant::now() + Duration::from_secs(1);
            while host.listening() && std::time::Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            came_in.store(!host.listening(), std::sync::atomic::Ordering::SeqCst);
        };
        *crate::host::BEFORE_COUNT
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(Box::new(hook));
    }
    let last = host.refusal_counted();
    let came_in = came_in.load(std::sync::atomic::Ordering::SeqCst);
    let guest = reaching.lock().unwrap().take().unwrap();
    soon("the guest's reach ends", || guest.is_finished());
    let reached = guest.join().unwrap();
    assert!(
        !(came_in && host.stage() == HostStage::Ended(EndReason::TooManyAttempts)),
        "a guest was taken in between the look and the count, and its session ended by it"
    );
    // Here the count came first: it was the last, and the guest finds no session.
    assert!(last);
    assert_eq!(host.stage(), HostStage::Ended(EndReason::TooManyAttempts));
    assert_eq!(host.failed_attempts(), 3);
    if let Ok(mut channel) = reached {
        // Its handshake had ended on its own thread: the session never took it.
        assert_eq!(heard(&mut channel, "a goodbye"), Message::Bye);
    }
}
