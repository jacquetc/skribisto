// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two copies were brought together: told to code outside this workspace that
//! keeps state beside a manuscript.
//!
//! The project's file is then the work of two files, and a save cannot say so:
//! a merge writes the project without one. What an extension needs to know is
//! which manuscripts went in and which one came out, so the event carries the
//! fingerprint of each ([`skrib_format::manuscript::fingerprint`], the function
//! a save and an open are asked with too).
//!
//! ## What it costs, and what it cannot do
//!
//! Three fingerprints of a whole manuscript are not free, so they are computed
//! only while something is registered here. That is why this is a registry of
//! its own and not one more [`LifecycleEvent`](work_management::lifecycle): a
//! listener there that cares nothing for merges would have them computed.
//!
//! The merge is done, and the project read back, before anyone is told. Nothing
//! here can make it fail: a panic, in a listener or in the computing, is caught
//! and reported on stderr. A merge that wrote nothing, because it was refused,
//! cancelled or left with a question, tells nobody.
//!
//! ## When
//!
//! On the thread the merge ran on, before the merge's own result is returned:
//! so before a window opens the merged project again. A listener must not block.

use skrib_format::WorkBundle;
use skrib_format::manuscript::{ManuscriptFingerprint, fingerprint};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

/// Two files of one project were brought together, and the project holds both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiesMerged {
    /// The project's durable identity, which the two files shared.
    pub unique_id: String,
    /// The project's file or folder, as the merge was given it: what was merged
    /// into, and what now holds the result.
    pub path: String,
    /// The manuscript the project held before the merge.
    pub mine: ManuscriptFingerprint,
    /// The manuscript of the copy that was brought in.
    pub other: ManuscriptFingerprint,
    /// The manuscript the project holds now, read back from the disk.
    pub merged: ManuscriptFingerprint,
}

/// Something to be told of a merge.
pub trait MergeListener: Send + Sync {
    /// Must not block. A panic is caught and reported.
    fn on_merged(&self, event: &CopiesMerged);
}

struct Registration {
    /// Told apart from an earlier one of the same namespace.
    number: u64,
    namespace: String,
    listener: Arc<dyn MergeListener>,
}

static NEXT: AtomicU64 = AtomicU64::new(0);
static LISTENERS: LazyLock<RwLock<Vec<Registration>>> = LazyLock::new(|| RwLock::new(Vec::new()));

/// Listen for merges. Registering a `namespace` again replaces the earlier
/// listener. The handle unregisters on drop, and only what it was given for: the
/// handle of a listener since replaced does nothing.
pub fn register(namespace: impl Into<String>, listener: Arc<dyn MergeListener>) -> Handle {
    let namespace = namespace.into();
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    remove(
        |r| r.namespace == namespace,
        Some(Registration {
            number,
            namespace: namespace.clone(),
            listener,
        }),
    );
    Handle { number }
}

/// Take out the registrations that are `out`, and put `new` in, in one step.
///
/// What is taken out is dropped once the lock is released: a listener may own
/// the handle of another, whose drop comes back here.
fn remove(out: impl Fn(&Registration) -> bool, new: Option<Registration>) {
    let mut reg = LISTENERS.write().unwrap_or_else(|e| e.into_inner());
    let removed: Vec<Registration> = reg.extract_if(.., |r| out(r)).collect();
    reg.extend(new);
    drop(reg);
    drop(removed);
}

/// Unregisters its listener on drop.
#[must_use = "the listener is unregistered when this is dropped"]
pub struct Handle {
    number: u64,
}

impl Drop for Handle {
    fn drop(&mut self) {
        remove(|r| r.number == self.number, None);
    }
}

/// Whether anything is listening.
pub fn has_listeners() -> bool {
    !LISTENERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
}

/// Tell every listener that `mine` and `other` were brought together at `path`,
/// where `back` was read.
pub(crate) fn merged(path: &str, mine: &WorkBundle, other: &WorkBundle, back: &WorkBundle) {
    tell(|| CopiesMerged {
        unique_id: back.manifest.work.unique_id.clone(),
        path: path.to_string(),
        mine: fingerprint(mine),
        other: fingerprint(other),
        merged: fingerprint(back),
    });
}

/// Tell every listener what `event` makes, and make it only if there is one.
fn tell(event: impl FnOnce() -> CopiesMerged) {
    // Taken out of the lock, so that a listener may register or unregister.
    let listeners: Vec<(String, Arc<dyn MergeListener>)> = LISTENERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|r| (r.namespace.clone(), r.listener.clone()))
        .collect();
    if listeners.is_empty() {
        return;
    }
    // `AssertUnwindSafe`, here and below: nothing of ours is borrowed mutably,
    // so a panic leaves nothing torn.
    let Ok(event) = catch_unwind(AssertUnwindSafe(event)) else {
        eprintln!("skribisto: naming the two copies brought together panicked, telling nobody");
        return;
    };
    for (namespace, listener) in listeners {
        if catch_unwind(AssertUnwindSafe(|| listener.on_merged(&event))).is_err() {
            eprintln!("skribisto: merge listener '{namespace}' panicked, skipping it");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::{Mutex, MutexGuard};

    #[derive(Default)]
    struct Heard(Mutex<Vec<CopiesMerged>>);
    impl MergeListener for Heard {
        fn on_merged(&self, event: &CopiesMerged) {
            self.0.lock().unwrap().push(event.clone());
        }
    }

    struct Panicking;
    impl MergeListener for Panicking {
        fn on_merged(&self, _: &CopiesMerged) {
            panic!("deliberately broken");
        }
    }

    fn event() -> CopiesMerged {
        CopiesMerged {
            unique_id: "the-novel".into(),
            path: "Novel.skrib".into(),
            mine: Default::default(),
            other: Default::default(),
            merged: Default::default(),
        }
    }

    /// The registry is the process's, and "nobody listens" can only be shown
    /// while no other test registers: one at a time.
    fn alone() -> MutexGuard<'static, ()> {
        static ALONE: Mutex<()> = Mutex::new(());
        ALONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether [`tell`] makes the event.
    fn computed() -> bool {
        let made = Cell::new(false);
        tell(|| {
            made.set(true);
            event()
        });
        made.get()
    }

    #[test]
    fn it_is_computed_for_a_listener_only_and_a_panic_goes_no_further() {
        let _alone = alone();
        assert!(!has_listeners());
        assert!(!computed(), "computed for nobody");

        // A panicking listener does not keep the next from hearing.
        let heard = Arc::new(Heard::default());
        let broken = register("test.broken", Arc::new(Panicking));
        let listening = register("test.heard", heard.clone());
        assert!(has_listeners());
        assert!(computed());
        assert_eq!(*heard.0.lock().unwrap(), [event()]);
        drop(broken);

        // Nor does a panic in the computing get out: nobody is told.
        tell(|| panic!("deliberately broken"));
        assert_eq!(heard.0.lock().unwrap().len(), 1);

        drop(listening);
        assert!(!has_listeners());
        assert!(!computed(), "computed for nobody");
    }

    /// Registering again replaces, and the handle of what was replaced, dropped
    /// after, takes nothing from what replaced it.
    #[test]
    fn a_listener_registered_again_into_the_same_variable_still_hears() {
        let _alone = alone();
        let (first, second) = (Arc::new(Heard::default()), Arc::new(Heard::default()));
        let mut listening = [register("test.again", first.clone())];
        tell(event);
        // The old handle is dropped here, once the new listener is in.
        listening[0] = register("test.again", second.clone());
        tell(event);
        assert_eq!(first.0.lock().unwrap().len(), 1);
        assert_eq!(second.0.lock().unwrap().len(), 1);
        drop(listening);
        assert!(!has_listeners());
    }

    /// A listener that owns the handle of another can be unregistered, and
    /// replaced. On a thread of its own, so that a deadlock fails and does not
    /// hang.
    #[test]
    fn a_listener_that_owns_a_handle_can_be_dropped() {
        struct Owner(#[allow(dead_code)] Handle);
        impl MergeListener for Owner {
            fn on_merged(&self, _: &CopiesMerged) {}
        }
        let _alone = alone();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let owner = |inner: &str| {
                Arc::new(Owner(register(inner, Arc::new(Heard::default()))))
                    as Arc<dyn MergeListener>
            };
            let outer = register("test.outer", owner("test.inner.1"));
            let replaced = register("test.outer", owner("test.inner.2"));
            drop(outer);
            drop(replaced);
            done.send(()).unwrap();
        });
        finished
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("dropping a listener that owns a handle came back");
        assert!(!has_listeners());
    }
}
