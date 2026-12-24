// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What one save of a large project costs. A measurement, not a check: it is
//! ignored by default and prints its numbers.
//!
//! ```text
//! cargo test --release -p skribisto-work-management save_cost -- --ignored --nocapture
//! ```
//!
//! The project is a novel of 300 scenes of 1,000 words each, with 30 pictures
//! of 400 KB. Each timed save follows the rewrite of one scene, as a save in the
//! middle of a writing session does.
//!
//! It is measured twice in each shape: as it is, and as a file that carries as
//! many snapshots as a file keeps (`SNAPSHOT_CAP`), twenty scenes rewritten
//! between one copy and the next, so that each snapshot pins texts of its own.

use super::*;
use std::time::{Duration, Instant};

const SCENES: u64 = 300;
const WORDS_PER_SCENE: usize = 1000;
const PICTURES: u64 = 30;
const PICTURE_BYTES: usize = 400 * 1024;
const SAVES: usize = 21;

fn next(seed: &mut u64) -> u64 {
    // xorshift64*: text and bytes that do not compress better than prose and
    // pictures do.
    *seed ^= *seed >> 12;
    *seed ^= *seed << 25;
    *seed ^= *seed >> 27;
    seed.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// `n` words of prose, in paragraphs of about a hundred words.
fn prose(seed: &mut u64, n: usize) -> String {
    const SYLLABLES: [&str; 24] = [
        "ta", "ri", "mo", "len", "sa", "ve", "ku", "dor", "an", "el", "is", "tho", "mar", "pe",
        "li", "son", "gra", "ny", "ost", "wi", "ber", "cha", "ul", "fen",
    ];
    let mut out = String::with_capacity(n * 7);
    for w in 0..n {
        for _ in 0..(1 + next(seed) % 3) {
            out.push_str(SYLLABLES[(next(seed) % SYLLABLES.len() as u64) as usize]);
        }
        out.push_str(if (w + 1) % 100 == 0 { ".\n\n" } else { " " });
    }
    out
}

fn large_project(shape: ShapeTag) -> WorkBundle {
    let mut seed = 0x9E37_79B9_7F4A_7C15;
    let scenes = (0..SCENES)
        .map(|n| {
            let id = 10_000 + n;
            let mut scene = item(
                id,
                &format!("Scene {n}"),
                BinderItemRole::Item,
                BinderItemSubRole::Scene,
                vec![
                    content(
                        20_000 + 2 * n,
                        ContentRole::SceneText,
                        &prose(&mut seed, WORDS_PER_SCENE),
                    ),
                    content(20_001 + 2 * n, ContentRole::SynopsisText, "What happens."),
                ],
            );
            scene.item.uid = common::uid::fixture_uid(id);
            scene
        })
        .collect();
    let mut bundle = sample_bundle_with(scenes);
    bundle.manifest.shape = shape;
    for n in 0..PICTURES {
        let bytes: Vec<u8> = (0..PICTURE_BYTES / 8)
            .flat_map(|_| next(&mut seed).to_le_bytes())
            .collect();
        let hash = blake3::hash(&bytes).to_hex().to_string();
        bundle.assets.push(skrib::AssetFile {
            file_id: 700 + n,
            created_at: "2020-01-01T00:00:00+00:00".into(),
            updated_at: "2020-01-01T00:00:00+00:00".into(),
            content_hash: hash.clone(),
            file_name: format!("picture-{n}.jpg"),
            mime_type: "image/jpeg".into(),
            width: 1200,
            height: 800,
            byte_size: bytes.len() as u64,
            alt: String::new(),
            path: skrib::media::asset_relpath(&hash, "jpg"),
        });
        bundle.asset_blobs.insert(hash, bytes.into());
    }
    bundle
}

fn summary(mut times: Vec<Duration>) -> String {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    format!(
        "median {:.1} ms, fastest {:.1} ms, slowest {:.1} ms over {} runs",
        ms(times[times.len() / 2]),
        ms(times[0]),
        ms(times[times.len() - 1]),
        times.len()
    )
}

fn size_on_disk(path: &std::path::Path) -> u64 {
    if path.is_file() {
        return std::fs::metadata(path).unwrap().len();
    }
    walkdir_files(path)
        .iter()
        .map(|f| std::fs::metadata(f).unwrap().len())
        .sum()
}

/// Open the project at `path` and save it `SAVES` times (after two that are not
/// counted), one scene rewritten before each. Returns the times, the scenes and
/// how many words they hold.
fn timed_saves(
    path: &std::path::Path,
    media: &std::path::Path,
) -> (Vec<Duration>, Vec<common::types::EntityId>, usize) {
    let (db, hub) = load_at(path, media);
    let scenes: Vec<_> = {
        let store = db.get_store();
        let contents = store.contents.read().unwrap();
        let mut ids: Vec<_> = contents
            .iter()
            .filter(|(_, c)| c.role == ContentRole::SceneText && c.data.len() > 1000)
            .map(|(id, _)| *id)
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(scenes.len() as u64, SCENES);
    let words: usize = {
        let store = db.get_store();
        let contents = store.contents.read().unwrap();
        scenes
            .iter()
            .map(|id| contents[id].data.split_whitespace().count())
            .sum()
    };
    let save = || {
        let saved = SaveWorkUseCase::new(
            Box::new(SaveWorkUnitOfWorkFactory::new(&db, &hub)),
            &SaveWorkDto {
                media_root: media.to_string_lossy().into_owned(),
                work_id: live_work_id(&db),
                file_name: String::new(),
                replace: String::new(),
                without_history: false,
            },
        )
        .execute(Box::new(|_| {}), Arc::new(AtomicBool::new(false)))
        .expect("save");
        assert_eq!(saved.outcome, crate::disk_baseline::OUTCOME_SAVED);
    };

    let mut seed = 7;
    let mut times = Vec::new();
    for n in 0..SAVES + 2 {
        {
            let store = db.get_store();
            let mut contents = store.contents.write().unwrap();
            let id = scenes[n % scenes.len()];
            let mut c = contents.get(&id).cloned().unwrap();
            c.data = prose(&mut seed, WORDS_PER_SCENE);
            contents.insert(id, c);
        }
        let started = Instant::now();
        save();
        // The first two fill the caches of the disk and of the allocator.
        if n >= 2 {
            times.push(started.elapsed());
        }
    }
    (times, scenes, words)
}

#[test]
#[ignore = "a measurement, run by hand: it prints what a save costs"]
fn the_cost_of_a_save_of_a_large_project() {
    for (shape, tag, name) in [
        (SkribShape::ZipFile, ShapeTag::Zip, "single file"),
        (SkribShape::ExplodedFolder, ShapeTag::Folder, "folder"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("media");
        let path = dir.path().join("Large.skrib");
        skrib::write_bundle(path.to_str().unwrap(), shape, &large_project(tag)).unwrap();
        if shape == SkribShape::ExplodedFolder {
            crate::disk_baseline::decide_folder(&path, crate::disk_baseline::FolderDecision::Trust);
        }
        let (times, scenes, words) = timed_saves(&path, &media);

        // The same project as a file that went out as a copy four times.
        let mut bundle = skrib::read_bundle(path.to_str().unwrap()).unwrap();
        let mut seed = 99;
        for round in 0..skrib::lineage::SNAPSHOT_CAP {
            let mut left = 20;
            for text in bundle
                .binders
                .iter_mut()
                .flat_map(|b| b.items.iter_mut())
                .flat_map(|i| i.prose.iter_mut())
                .map(|(_, text)| text)
                .filter(|text| text.len() > 1000)
            {
                if left == 0 {
                    break;
                }
                *text = prose(&mut seed, WORDS_PER_SCENE);
                left -= 1;
            }
            let state = skrib::lineage::state_fingerprint(&bundle);
            let at = format!("2026-01-0{}T00:00:00+00:00", round + 1);
            bundle.lineage.stamp(&state, &at);
            let held = bundle.clone();
            bundle.lineage.share(&held, &format!("copy {round}"), &at);
        }
        let with_snapshots = dir.path().join("Large with snapshots.skrib");
        skrib::write_bundle(with_snapshots.to_str().unwrap(), shape, &bundle).unwrap();
        if shape == SkribShape::ExplodedFolder {
            crate::disk_baseline::decide_folder(
                &with_snapshots,
                crate::disk_baseline::FolderDecision::Trust,
            );
        }
        let (times_with_snapshots, _, _) = timed_saves(&with_snapshots, &media);
        let carried = skrib::read_bundle(with_snapshots.to_str().unwrap()).unwrap();
        assert_eq!(
            carried.lineage.snapshots.len(),
            skrib::lineage::SNAPSHOT_CAP,
            "the saves kept every snapshot"
        );
        let record_bytes = std::fs::metadata(
            crate::disk_baseline::folder_root(&with_snapshots).join("lineage.ron"),
        )
        .map(|m| m.len())
        .ok();

        let saved = skrib::read_bundle(path.to_str().unwrap()).unwrap();
        assert_eq!(saved.assets.len() as u64, PICTURES);
        let timed = |name: fn(&WorkBundle) -> String| -> Vec<Duration> {
            (0..SAVES)
                .map(|_| {
                    let started = Instant::now();
                    std::hint::black_box(name(&saved));
                    started.elapsed()
                })
                .collect()
        };
        let fingerprints = timed(skrib::content_fingerprint);
        let states = timed(skrib::lineage::state_fingerprint);
        let manuscripts = timed(|b| skrib::manuscript::fingerprint(b).hash);
        println!(
            "{name}: {words} words in {} scenes, {PICTURES} pictures, {:.1} MB on disk",
            scenes.len(),
            size_on_disk(&path) as f64 / (1024.0 * 1024.0)
        );
        println!("  save_work:           {}", summary(times));
        println!(
            "  save_work, {} snapshots: {}",
            carried.lineage.snapshots.len(),
            summary(times_with_snapshots)
        );
        println!(
            "    on disk: {:.1} MB; snapshot files {} bytes in all; {} text hashes named beside them; {} pinned texts of {} bytes in all{}",
            size_on_disk(&with_snapshots) as f64 / (1024.0 * 1024.0),
            carried
                .lineage
                .snapshots
                .values()
                .map(String::len)
                .sum::<usize>(),
            carried
                .lineage
                .pins
                .values()
                .map(|p| p.len())
                .sum::<usize>(),
            carried.lineage.texts.len(),
            carried
                .lineage
                .texts
                .values()
                .map(String::len)
                .sum::<usize>(),
            match record_bytes {
                Some(bytes) => format!("; lineage.ron {bytes} bytes"),
                None => String::new(),
            }
        );
        println!("  content_fingerprint: {}", summary(fingerprints));
        println!("  state_fingerprint:   {}", summary(states));
        println!("  manuscript::fingerprint: {}", summary(manuscripts));
    }
}
