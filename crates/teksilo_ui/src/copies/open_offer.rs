// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The offer made when a file about to be opened holds a project the writer
//! already has: a copy brought back from another device and opened like any
//! file would become a second project beside the first, each going its own way.
//!
//! The file is recognised by the project's `unique_id`, looked for among the
//! projects on the recents list. Asked before anything is opened:
//!
//! - when the project it is a copy of is the one in this window, the two can be
//!   compared here and now ([`super::CopiesViewModel::compare_with`]);
//! - when it is another project, the writer can open that project instead, and
//!   bring the copy in from its window, where the comparison has a session to
//!   answer to;
//! - and the copy can always be opened as the file it is.

use std::path::Path;
use std::rc::Rc;

use teksilo::prelude::*;
use teksilo::widgets::message_box::EventContextMessageBoxExt;
use teksilo::widgets::{MessageBox, MessageBoxButton, MessageBoxButtons, StandardButton};

/// A project the writer already has, of which the file being opened is a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Twin {
    pub path: String,
    pub title: String,
}

/// The project the file at `picked` is a copy of, if the writer has one:
/// `here`, the project open in this window, or one among `known` (the recents,
/// newest first). Reads the manifest of each: for a worker.
///
/// A backup is not a copy to compare (it opens in a window of its own, which
/// already says what it is a backup of), and neither is a file that names no
/// project.
///
/// The project in this window comes first, whatever its record says: it is the
/// one the writer is working in, and the one a comparison can be made with
/// here and now. Among the recents, several may hold the project: a copy opened
/// as the file it is joins them, above the project it is a copy of. The one
/// named is the first whose record does not say it was written as a copy; when
/// every one says so, the first. A copy put in place of its project stops
/// saying so when it is put there (`copy_management::copies::replace`).
pub(crate) fn twin_of(picked: &str, here: Option<&str>, known: &[String]) -> Option<Twin> {
    let manifest = skrib_format::peek_manifest(picked).ok()?;
    let unique_id = manifest.work.unique_id;
    if unique_id.is_empty() || manifest.kind != skrib_format::BundleKind::Regular {
        return None;
    }
    let twin_at = |path: &str| -> Option<Twin> {
        if frontend::copy_management::copies::same_place(Path::new(picked), Path::new(path)) {
            return None;
        }
        let known = skrib_format::peek_manifest(path).ok()?;
        (known.kind == skrib_format::BundleKind::Regular && known.work.unique_id == unique_id).then(
            || Twin {
                path: path.to_string(),
                title: known.work.title,
            },
        )
    };
    if let Some(twin) = here.and_then(twin_at) {
        return Some(twin);
    }
    let mut first_copy = None;
    for path in known {
        let Some(twin) = twin_at(path) else {
            continue;
        };
        let written_as_a_copy =
            skrib_format::lineage::load_record(path).is_some_and(|record| record.is_copy());
        if !written_as_a_copy {
            return Some(twin);
        }
        first_copy.get_or_insert(twin);
    }
    first_copy
}

/// One thing the offer can lead to.
pub(crate) type Door = Rc<dyn Fn(&mut EventContext)>;

/// What the offer leads to.
pub(crate) struct Doors {
    /// Compare the picked file with the project in this window. `None` when the
    /// project it is a copy of is not this window's.
    pub compare_here: Option<Door>,
    /// Open the project the file is a copy of.
    pub open_mine: Door,
    /// Open the picked file as it is.
    pub open_copy: Door,
}

/// Ask what to do with `picked`, a copy of `twin`.
pub(crate) fn present(ctx: &mut EventContext, picked: &str, twin: &Twin, doors: Doors) {
    let name = Path::new(picked)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| picked.to_string());
    let here = doors.compare_here.is_some();
    let first = if here {
        MessageBoxButton::standard(StandardButton::Yes).label(tr!(copies_offer_compare()))
    } else {
        MessageBoxButton::standard(StandardButton::Yes).label(tr!(copies_offer_open_mine()))
    };
    let message = MessageBox::question(tr!(copies_offer_title()))
        .text(if here {
            tr!(copies_offer_here_text(name = name))
        } else {
            tr!(copies_offer_elsewhere_text(
                name = name,
                title = twin.title.clone(),
                path = twin.path.clone()
            ))
        })
        .informative_text(if here {
            tr!(copies_offer_here_info())
        } else {
            tr!(copies_offer_elsewhere_info())
        })
        .buttons(MessageBoxButtons::Custom(vec![
            first,
            MessageBoxButton::standard(StandardButton::No).label(tr!(copies_button_open_copy())),
            MessageBoxButton::standard(StandardButton::Cancel),
        ]))
        .default_button(StandardButton::Yes)
        .escape_button(StandardButton::Cancel)
        .on_result(move |r, c| match r.button {
            StandardButton::Yes => match &doors.compare_here {
                Some(compare) => compare(c),
                None => (doors.open_mine)(c),
            },
            StandardButton::No => (doors.open_copy)(c),
            _ => {}
        });
    ctx.present_message_box(message);
}

#[cfg(all(test, not(feature = "mocks")))]
mod tests {
    use super::*;
    use crate::test_support::RealProject;
    use skrib_format::{SkribShape, read_bundle, write_bundle};

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn a_file_holding_a_known_project_is_recognised_as_its_copy() {
        let novel = RealProject::empty_novel();
        novel.save();
        let essay = RealProject::empty_novel();
        essay.save();
        let mine = text(&novel.path);
        let other = text(&essay.path);
        let dir = tempfile::tempdir().unwrap();
        let copy = text(&dir.path().join("Novel (copy).skrib"));
        std::fs::copy(&mine, &copy).unwrap();
        let known = vec![other.clone(), mine.clone()];

        let twin = twin_of(&copy, None, &known).expect("the copy is recognised");
        assert_eq!(twin.path, mine);
        assert_eq!(
            twin.title,
            skrib_format::peek_manifest(&mine).unwrap().work.title
        );
        // A project is not a copy of itself, and one nobody has is nobody's copy.
        assert_eq!(twin_of(&mine, None, &known), None);
        assert_eq!(twin_of(&copy, None, std::slice::from_ref(&other)), None);
        // A backup is left to the door backups open through, on either side.
        let mut bundle = read_bundle(&mine).unwrap();
        bundle.manifest.kind = skrib_format::BundleKind::Backup;
        let backup = text(&dir.path().join("Novel backup.skrib"));
        write_bundle(&backup, SkribShape::ZipFile, &bundle).unwrap();
        assert_eq!(twin_of(&backup, None, &known), None);
        assert_eq!(twin_of(&copy, None, std::slice::from_ref(&backup)), None);
        // A recent that is gone, or does not read, is no reason to ask.
        let gone = text(&dir.path().join("gone.skrib"));
        let junk = text(&dir.path().join("junk.skrib"));
        std::fs::write(&junk, b"junk").unwrap();
        assert_eq!(twin_of(&copy, None, &[gone, junk.clone()]), None);
        assert_eq!(twin_of(&junk, None, &known), None);
    }

    /// A copy opened as the file it is stands above the project in the recents.
    /// A second copy brought back is still a copy of the project, not of the
    /// first copy.
    #[test]
    fn the_project_is_named_before_a_copy_of_it_that_was_opened() {
        let novel = RealProject::empty_novel();
        novel.save();
        let mine = text(&novel.path);
        let dir = tempfile::tempdir().unwrap();
        // A file written as a copy: its record says so.
        let written_as_copy = |name: &str| {
            let mut bundle = read_bundle(&mine).unwrap();
            let state = skrib_format::lineage::state_fingerprint(&bundle);
            bundle.lineage.stamp(&state, "");
            let held = bundle.clone();
            bundle.lineage.share(&held, name, "");
            let path = text(&dir.path().join(format!("{name}.skrib")));
            write_bundle(&path, SkribShape::ZipFile, &bundle).unwrap();
            path
        };
        let opened_copy = written_as_copy("opened");
        let brought_back = written_as_copy("brought back");
        assert!(
            skrib_format::lineage::load_record(&opened_copy)
                .unwrap()
                .is_copy()
        );

        let twin = twin_of(&brought_back, None, &[opened_copy.clone(), mine.clone()]).unwrap();
        assert_eq!(twin.path, mine, "the project, not the copy above it");
        // With nothing but copies to choose from, the most recent.
        let twin = twin_of(&brought_back, None, std::slice::from_ref(&opened_copy)).unwrap();
        assert_eq!(twin.path, opened_copy);
        // The project open in this window is the one, whatever its record says
        // and wherever it stands among the recents: here it is a file written
        // as a copy, below a project file that is not.
        let twin = twin_of(
            &brought_back,
            Some(&opened_copy),
            &[mine.clone(), opened_copy.clone()],
        )
        .unwrap();
        assert_eq!(twin.path, opened_copy);
        // Unless it is the very file picked, or another project.
        let twin = twin_of(
            &brought_back,
            Some(&brought_back),
            std::slice::from_ref(&mine),
        );
        assert_eq!(twin.map(|t| t.path), Some(mine.clone()));
    }
}
