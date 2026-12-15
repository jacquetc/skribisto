// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the protocol tests share: a host and a guest on loopback, on a clock the
//! test moves.

use crate::address::AddressPolicy;
use crate::channel::Channel;
use crate::clock::ManualClock;
use crate::host::{HostConfig, HostSession, HostStage};
use crate::join::{JoinConfig, JoinTarget};
use crate::state::DeviceKeys;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

pub(crate) fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// A host on loopback, on `clock`.
pub(crate) fn host_on(clock: &Arc<ManualClock>) -> HostSession {
    HostSession::open(HostConfig::new(
        "the desk",
        DeviceKeys::generate().unwrap(),
        AddressPolicy::Loopback,
        clock.clone(),
    ))
    .unwrap()
}

/// A host on loopback whose QR code names `first` before its own address.
pub(crate) fn host_advertising(
    clock: &Arc<ManualClock>,
    first: Vec<std::net::IpAddr>,
) -> HostSession {
    let mut config = HostConfig::new(
        "the desk",
        DeviceKeys::generate().unwrap(),
        AddressPolicy::Loopback,
        clock.clone(),
    );
    config.advertise_first = first;
    HostSession::open(config).unwrap()
}

pub(crate) fn scanned(host: &HostSession) -> JoinTarget {
    JoinTarget::scanned(&host.payload()).unwrap()
}

/// Join `target` as a guest called `label`, on loopback, and say yes to the host
/// reached (`Message::Answer`), as a guest whose writer goes on does.
pub(crate) fn join_as(
    target: &JoinTarget,
    keys: &DeviceKeys,
    label: &str,
    clock: &Arc<ManualClock>,
) -> Result<Channel, crate::LinkError> {
    let mut channel = reach_as(target, keys, label, clock)?;
    channel.answer(true, &never())?;
    Ok(channel)
}

/// Join `target` as a guest called `label`, on loopback: the handshake only, the
/// guest's writer not having answered yet.
pub(crate) fn reach_as(
    target: &JoinTarget,
    keys: &DeviceKeys,
    label: &str,
    clock: &Arc<ManualClock>,
) -> Result<Channel, crate::LinkError> {
    crate::join(
        &JoinConfig {
            target,
            keys,
            label,
            policy: AddressPolicy::Loopback,
            clock: clock.clone(),
        },
        &never(),
    )
}

/// Wait, in real time and for at most ten seconds, until `host` is at a stage
/// `wanted` accepts.
pub(crate) fn wait_for_stage(host: &HostSession, wanted: impl Fn(HostStage) -> bool) -> HostStage {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let stage = host.stage();
        if wanted(stage) {
            return stage;
        }
        assert!(Instant::now() < until, "the session stayed at {stage:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// One protocol test at a time: a test that says nothing listens on a port, or
/// that a guest finds a session closed, must not meet another test's host given
/// that port meanwhile.
pub(crate) fn serial() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|p| p.into_inner())
}

/// A raw connection to `host`, on `clock`, that follows no session.
pub(crate) fn raw_conn(host: &HostSession, clock: &Arc<ManualClock>) -> crate::wire::Conn {
    let address = std::net::SocketAddr::new(host.addresses()[0], host.port());
    crate::wire::Conn::new(
        std::net::TcpStream::connect(address).unwrap(),
        clock.clone(),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
}

/// A raw TCP stream to `host`.
pub(crate) fn raw_stream(host: &HostSession) -> std::net::TcpStream {
    std::net::TcpStream::connect(std::net::SocketAddr::new(host.addresses()[0], host.port()))
        .unwrap()
}

/// The initiator's handshake state of an honest guest of `host`'s QR code, and its
/// hello frame.
pub(crate) fn honest_initiator(host: &HostSession) -> (snow::HandshakeState, Vec<u8>) {
    let payload = crate::payload::Payload::parse(&host.payload()).unwrap();
    let keys = DeviceKeys::generate().unwrap();
    let hello = crate::handshake::hello(crate::handshake::Mode::Qr, crate::handshake::VERSION);
    let prologue = crate::handshake::prologue(&hello, &payload.binding());
    let psk = payload.secret.key();
    let hs = snow::Builder::new(crate::handshake::params().unwrap())
        .local_private_key(keys.private())
        .unwrap()
        .prologue(&prologue)
        .unwrap()
        .psk(3, &psk)
        .unwrap()
        .build_initiator()
        .unwrap();
    (hs, crate::handshake::frame(crate::handshake::HELLO, &hello))
}

/// Wait until the session's thread has made two whole looks from now: whatever it
/// was to see of the clock and the attempts as they stand now, it has seen. An
/// event, waited for with a generous deadline.
pub(crate) fn session_looked(host: &HostSession) {
    let from = host.looks();
    soon("the session's thread looks", || host.looks() >= from + 2);
}

/// Wait, in real time and for at most ten seconds, until `done`.
pub(crate) fn soon(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `host.wait_for_peer`, bounded in real time: a wait that would never end (a
/// mutation that loses what it waits for) fails the test after ten seconds
/// instead of hanging it.
pub(crate) fn waited(host: &HostSession) -> Result<crate::PeerIdentity, crate::LinkError> {
    let cancel = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            let until = Instant::now() + Duration::from_secs(10);
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                if Instant::now() >= until {
                    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let result = host.wait_for_peer(&cancel, &|| {});
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        result
    });
    assert!(
        !matches!(result, Err(crate::LinkError::Cancelled)),
        "the wait for a guest did not end within ten seconds"
    );
    result
}
