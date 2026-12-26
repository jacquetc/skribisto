// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The hand changes of `common::long_operation`, which a regeneration of that file
//! drops: a failure's detail is said on standard error, the handles of operations
//! whose end is forgotten are dropped, and an operation's body can ask which operation
//! it is. Each test fails when its change
//! is lost.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Context, anyhow};
use common::long_operation::{LongOperation, LongOperationManager, OperationProgress};

/// An operation that returns `Ok(())`, or fails with a cause under its own text.
struct Ends {
    fails: bool,
}

impl LongOperation for Ends {
    type Output = ();

    fn execute(
        &self,
        _progress: Box<dyn Fn(OperationProgress) + Send>,
        _cancel: Arc<AtomicBool>,
    ) -> anyhow::Result<()> {
        if self.fails {
            return Err(anyhow!("disk full")).context("writing the copy");
        }
        Ok(())
    }
}

fn run(manager: &LongOperationManager, fails: bool) -> String {
    let id = manager.start_operation(Ends { fails });
    assert!(manager.wait_for_operation(&id, Some(Duration::from_secs(60))));
    id
}

/// What the child run of the test below does: one failing operation.
const CHILD: &str = "SKRIB_LONG_OPERATION_FAILS";

/// A failed operation says its whole account on standard error, the causes
/// included: this application installs no `log` logger, so it is the only place
/// the detail is said. The test runs itself again as a child process, whose
/// standard error it reads.
#[test]
fn a_failure_is_said_with_its_causes_on_standard_error() {
    if std::env::var_os(CHILD).is_some() {
        run(&LongOperationManager::new(), true);
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_failure_is_said_with_its_causes_on_standard_error",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("skrib: the long operation op_1 failed: writing the copy: disk full"),
        "{said}"
    );
}

/// However many operations end, the manager keeps the handle of no more of them
/// than it remembers the ends of, and the one starting.
#[test]
fn handles_are_bounded_by_the_retention_however_many_operations_end() {
    let manager = LongOperationManager::with_finished_retention(3);
    for n in 0..40 {
        run(&manager, n % 3 == 0);
        let listed = manager.list_operations().len();
        assert!(
            listed <= 3 + 1,
            "{listed} handles after {} operations",
            n + 1
        );
    }
}

/// An operation that tells the id it finds itself running under, from its first line,
/// and from a thread of its own.
struct TellsItsId(std::sync::mpsc::Sender<[Option<String>; 2]>);

impl LongOperation for TellsItsId {
    type Output = ();

    fn execute(
        &self,
        _progress: Box<dyn Fn(OperationProgress) + Send>,
        _cancel: Arc<AtomicBool>,
    ) -> anyhow::Result<()> {
        use common::current_operation::current_operation;
        let here = current_operation();
        let elsewhere = std::thread::spawn(current_operation).join().unwrap();
        self.0.send([here, elsewhere])?;
        Ok(())
    }
}

/// The body of an operation finds the id its caller was given, each its own when
/// several run at once; outside an operation there is none.
#[test]
fn an_operation_can_ask_which_one_it_is() {
    let manager = LongOperationManager::new();
    let started: Vec<_> = (0..8)
        .map(|_| {
            let (tell, told) = std::sync::mpsc::channel();
            (manager.start_operation(TellsItsId(tell)), told)
        })
        .collect();
    for (id, told) in started {
        let said = told.recv_timeout(Duration::from_secs(60)).unwrap();
        assert_eq!(said, [Some(id), None]);
    }
    assert_eq!(common::current_operation::current_operation(), None);
}
