// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Stopping a save into a project folder after a given number of its writes, for the
//! tests of what such a save leaves on disk.
//!
//! Every file written, renamed or removed by a save asks [`step`] first. Once the number
//! given is reached, that one and every later one fails: nothing more changes on disk, as
//! when the process is killed at that moment ([`after`]).
//!
//! The folder as a save stopped at a change leaves it is also the folder as it is before
//! that change of a save that goes on, so one save shows them all ([`watching`]).

use std::cell::{Cell, RefCell};

thread_local! {
    static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Run `save` with its first `steps` changes to the disk let through and no other, on
/// this thread. Returns what it returned, and whether it was stopped.
pub fn after<T>(steps: usize, save: impl FnOnce() -> T) -> (T, bool) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LEFT.with(|left| left.set(None));
        }
    }
    let _reset = Reset;
    STOPPED.with(|stopped| stopped.set(false));
    LEFT.with(|left| left.set(Some(steps)));
    let got = save();
    (got, STOPPED.with(Cell::get))
}

thread_local! {
    static STOPPED: Cell<bool> = const { Cell::new(false) };
}

type Look = Box<dyn FnMut()>;

thread_local! {
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
}

/// Run `save` on this thread, calling `look` before each change it makes to the disk.
/// A save `look` makes itself is not looked at.
pub fn watching<T>(look: impl FnMut() + 'static, save: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LOOK.with(|now| now.borrow_mut().take());
        }
    }
    let _reset = Reset;
    LOOK.with(|now| *now.borrow_mut() = Some(Box::new(look)));
    save()
}

/// Called before each change to the disk: an error once the save is to be stopped.
pub(crate) fn step() -> std::io::Result<()> {
    if let Some(mut look) = LOOK.with(|now| now.borrow_mut().take()) {
        look();
        LOOK.with(|now| *now.borrow_mut() = Some(look));
    }
    LEFT.with(|left| match left.get() {
        None => Ok(()),
        Some(0) => {
            STOPPED.with(|stopped| stopped.set(true));
            Err(std::io::Error::other("the save is cut short here"))
        }
        Some(steps) => {
            left.set(Some(steps - 1));
            Ok(())
        }
    })
}
