// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! How a long operation ended, as a caller that polls reads it through
//! `frontend::commands`: the typed `get_<use_case>_result` and
//! `long_operation_commands::get_operation_outcome`. A failure gives its reason, the
//! error's own text a refusal's tag opens, and its detail, the whole account with its
//! causes; an operation whose end the manager no longer remembers says so.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Context, anyhow};
use frontend::AppContext;
use frontend::commands::{copy_management_commands, long_operation_commands};
use frontend::common::long_operation::{
    LongOperation, OperationError, OperationProgress, lock_or_recover,
};
use frontend::copy_management::ReplaceWithCopyDto;

/// An operation that ends with `outcome`: `Ok` its value, `Err` an error with a
/// cause under its own text.
struct Ends(Result<u32, (&'static str, &'static str)>);

impl LongOperation for Ends {
    type Output = u32;

    fn execute(
        &self,
        _progress: Box<dyn Fn(OperationProgress) + Send>,
        _cancel: Arc<AtomicBool>,
    ) -> anyhow::Result<u32> {
        match self.0 {
            Ok(value) => Ok(value),
            Err((own, cause)) => Err(anyhow!(cause)).context(own),
        }
    }
}

/// Start `op` on the context's manager and wait for its end.
fn run(ctx: &AppContext, op: Ends) -> String {
    let id = lock_or_recover(&ctx.long_operation_manager).start_operation(op);
    wait(ctx, &id);
    id
}

fn wait(ctx: &AppContext, id: &str) {
    let completion = lock_or_recover(&ctx.long_operation_manager).completion_signal();
    assert!(completion.wait_for(id, Some(Duration::from_secs(60))));
}

/// The `OperationError` an error from the frontend downcasts to.
fn said(error: &anyhow::Error) -> OperationError {
    error
        .downcast_ref::<OperationError>()
        .unwrap_or_else(|| panic!("not an operation's error: {error:#}"))
        .clone()
}

/// A failed operation gives a caller that polls its reason and its detail, through
/// the outcome and through a typed getter alike.
#[test]
fn a_failure_gives_a_caller_that_polls_its_reason_and_its_detail() {
    let ctx = AppContext::new();
    let id = run(&ctx, Ends(Err(("writing the copy", "disk full"))));
    let failed = OperationError::Failed {
        reason: "writing the copy".to_string(),
        detail: "writing the copy: disk full".to_string(),
    };

    assert_eq!(
        long_operation_commands::get_operation_outcome(&ctx, &id),
        Err(failed.clone())
    );
    let typed = copy_management_commands::get_replace_with_copy_result(&ctx, &id).unwrap_err();
    assert_eq!(said(&typed), failed);
}

/// A refusal of the copies reaches a caller that polls with its tag opening the
/// failure's reason, and what led to it in the detail.
#[test]
fn a_copies_refusal_opens_the_reason_a_caller_that_polls_reads() {
    let ctx = AppContext::new();
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let id = copy_management_commands::replace_with_copy(
        &ctx,
        &ReplaceWithCopyDto {
            target_path: path("Novel.skrib"),
            incoming_path: path("Copy.skrib"),
            aside_dir: String::new(),
            ..Default::default()
        },
    )
    .unwrap();
    wait(&ctx, &id);

    let tag = frontend::copy_management::copies::NO_PLACE_TAG;
    let typed = copy_management_commands::get_replace_with_copy_result(&ctx, &id).unwrap_err();
    let OperationError::Failed { reason, detail } = said(&typed) else {
        panic!("not a failure: {typed:#}");
    };
    assert!(
        frontend::common::refusal_tags::opens(&reason, tag),
        "{reason}"
    );
    assert!(
        frontend::common::refusal_tags::opens(&detail, tag),
        "{detail}"
    );
    assert_eq!(
        frontend::common::refusal_tags::reason_after(&detail, tag).as_deref(),
        Some("no place was given to keep the replaced file")
    );
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "nothing written"
    );
}

/// An operation whose end the manager no longer remembers is forgotten, not
/// unknown and not still running; an id never issued is unknown.
#[test]
fn an_operation_ended_beyond_the_retention_is_forgotten() {
    let ctx = AppContext::new();
    lock_or_recover(&ctx.long_operation_manager).set_finished_retention(1);
    let first = run(&ctx, Ends(Ok(1)));
    let second = run(&ctx, Ends(Ok(2)));

    assert_eq!(
        long_operation_commands::get_operation_outcome(&ctx, &second),
        Ok(Some("2".to_string()))
    );
    assert_eq!(
        long_operation_commands::get_operation_outcome(&ctx, &first),
        Err(OperationError::Forgotten(first.clone()))
    );
    let typed = copy_management_commands::get_replace_with_copy_result(&ctx, &first).unwrap_err();
    assert_eq!(said(&typed), OperationError::Forgotten(first.clone()));
    assert_eq!(
        long_operation_commands::get_operation_outcome(&ctx, "op_99"),
        Err(OperationError::NotFound("op_99".to_string()))
    );
    // Its handle goes with it: it is no longer listed.
    let third = run(&ctx, Ends(Ok(3)));
    let listed = long_operation_commands::list_operations(&ctx);
    assert!(!listed.contains(&first), "{listed:?}");
    assert!(listed.contains(&third), "{listed:?}");
}
