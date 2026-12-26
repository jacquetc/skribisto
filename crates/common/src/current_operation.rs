// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The long operation the running thread is the worker of.
//!
//! An operation's body is not told its own id: `LongOperation::execute` gets a
//! progress callback and a cancel flag. What it calls may need the id all the same,
//! to say which operation a piece of work belongs to (an extension asked for its
//! files during a save, for one). The manager says it here, for the time the body
//! runs, on the thread it runs on.
//!
//! The id is issued before that thread is started, so it is known from the first
//! line of the body on. It is the very string `start_operation` returns and the
//! operation's events carry. A thread the body starts itself is not the worker, and
//! is told nothing.

use std::cell::RefCell;

thread_local! {
    static CURRENT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The id of the long operation this thread is running, or `None` outside one.
pub fn current_operation() -> Option<String> {
    CURRENT.with_borrow(Clone::clone)
}

/// This thread is the worker of the operation `id` until the guard is dropped.
pub(crate) fn enter(id: &str) -> Entered {
    Entered {
        before: CURRENT.replace(Some(id.to_string())),
    }
}

/// Given back by [`enter`]: dropping it puts back what the thread was before.
pub(crate) struct Entered {
    before: Option<String>,
}

impl Drop for Entered {
    fn drop(&mut self) {
        CURRENT.set(self.before.take());
    }
}
