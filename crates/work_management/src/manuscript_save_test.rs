// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The numbered fingerprint of the manuscript (`skrib_format::manuscript`)
//! through the real write paths: what a save tells an extension is what the
//! file read back gives, and what the next session opens on.

use super::*;
use crate::bundle_contributors::{
    BundleContributor, SaveContext, manuscript_fingerprint, register,
};
use skrib::manuscript::{ManuscriptFingerprint, fingerprint};
use std::collections::BTreeMap;

/// Writes a file of its own into one project, another content at every write,
/// and keeps what it was told.
struct Writes {
    uid: String,
    told: std::sync::Mutex<Vec<SaveContext>>,
}

impl BundleContributor for Writes {
    fn files(&self, ctx: &SaveContext) -> anyhow::Result<BTreeMap<String, Vec<u8>>> {
        if ctx.work_unique_id != self.uid {
            return Ok(BTreeMap::new());
        }
        let mut told = self.told.lock().unwrap();
        told.push(ctx.clone());
        let bytes = format!("write {}", told.len()).into_bytes();
        Ok([("extension/data.ron".to_string(), bytes)].into())
    }
}

impl Writes {
    fn last(&self) -> SaveContext {
        self.told.lock().unwrap().last().expect("a write").clone()
    }
}

fn on_disk(path: &str) -> ManuscriptFingerprint {
    fingerprint(&skrib::read_bundle(path).unwrap())
}

#[test]
fn a_save_the_file_and_the_next_session_give_the_manuscript_one_fingerprint() {
    for shape in [SkribShape::ZipFile, SkribShape::ExplodedFolder] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Novel.skrib");
        let uid = format!("manuscript-fingerprint-{shape:?}");
        let mut bundle = sample_bundle();
        bundle.manifest.shape = match shape {
            SkribShape::ExplodedFolder => ShapeTag::Folder,
            _ => ShapeTag::Zip,
        };
        bundle.manifest.work.unique_id = uid.clone();
        bundle.manifest.work.dict_language = vec!["en-US".into(), "fr-FR".into()];
        skrib::write_bundle(path.to_str().unwrap(), shape, &bundle).unwrap();

        let writes = Arc::new(Writes {
            uid: uid.clone(),
            told: Default::default(),
        });
        let _h = register(format!("test.{uid}"), writes.clone());
        let save = |c: &Computer| {
            assert_eq!(c.save("").outcome, crate::disk_baseline::OUTCOME_SAVED);
            let told = writes.last().manuscript;
            assert_eq!(told.method, skrib::manuscript::METHOD);
            assert_eq!(told, on_disk(&c.path), "{shape:?}");
            told
        };

        // A folder these lines wrote, and not a save, is one the writer is asked
        // about before a session saves into it: answered.
        let open = || {
            if shape == SkribShape::ExplodedFolder {
                use crate::disk_baseline::{FolderDecision, decide_folder};
                decide_folder(&path, FolderDecision::Trust);
            }
            Computer::open(&path)
        };
        let here = open();
        let first = save(&here);
        assert_eq!(save(&here), first, "a save that changes nothing");
        drop(here);

        // Another day begins: a row more in the progress history, no word written.
        let mut later = skrib::read_bundle(path.to_str().unwrap()).unwrap();
        let older = manuscript_fingerprint(&later);
        assert!(!later.carried.is_empty());
        later.progress_snapshots.push(skrib::ProgressSnapshotFile {
            file_id: 1,
            created_at: "2026-05-05T00:00:00+00:00".into(),
            updated_at: "2026-05-05T00:00:00+00:00".into(),
            day: "2026-05-05T00:00:00+00:00".into(),
            total_word_count: 12,
            total_char_count: None,
            book_item_ids: Vec::new(),
            book_word_counts: Vec::new(),
            counting_rule: 0,
            baseline_word_count: None,
            baseline_book_word_counts: Vec::new(),
            joined: Vec::new(),
        });
        assert_ne!(manuscript_fingerprint(&later), older, "the other one moves");
        skrib::write_bundle(path.to_str().unwrap(), shape, &later).unwrap();

        // The next session: what it opens on, what it saves, and a copy of it.
        assert_eq!(on_disk(path.to_str().unwrap()), first);
        let here = open();
        assert_eq!(save(&here), first, "after closing and opening again");
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        BackupNowUseCase::new(
            Box::new(BackupNowUnitOfWorkFactory::new(&here.db, &here.hub)),
            &plain_backup_dto(
                live_work_id(&here.db),
                vec![backups.to_str().unwrap().to_string()],
                vec![],
            ),
        )
        .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
        .expect("backup_now");
        let backup = writes.last();
        assert_eq!(backup.kind, crate::lifecycle::SaveKind::Backup);
        assert_eq!(backup.manuscript, first);

        here.retitle("Another title");
        assert_ne!(save(&here), first, "an edit");
    }
}
