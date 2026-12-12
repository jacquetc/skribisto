// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Opening a project never changes a creation date.
//!
//! Every entity created in the app is dated at the generic create use cases
//! (`common::dated`). `load_work` writes through its own unit of work, straight to the
//! repositories, so it does not pass there. This test pins that: a date read from the
//! file comes back as written, and a row stored with the empty date (1970-01-01, what
//! older builds wrote) stays empty rather than becoming the moment the file was opened.

use frontend::AppContext;
use frontend::commands::{
    binder_item_commands, binder_tag_commands, work_commands, work_management_commands,
};
use frontend::common::direct_access::work::WorkRelationshipField;
use std::collections::HashMap;
use std::time::Duration;
use work_management::{LoadWorkDto, NewWorkDto, NewWorkTemplate, SaveWorkDto};

#[test]
fn a_loaded_project_keeps_the_dates_of_its_file_and_an_empty_date_stays_empty() {
    let dir = std::env::temp_dir().join(format!("skrib-loaded-dates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    // Uid -> creation date of every item, as the first store held them.
    let written: HashMap<_, _> = {
        let ctx = AppContext::new();
        work_management_commands::new_work(
            &ctx,
            &NewWorkDto {
                goal_unit: Default::default(),
                file_name: dir.to_string_lossy().to_string(),
                title: String::new(),
                is_folder: true,
                template_kind: NewWorkTemplate::EmptyNovel,
                labels: vec![],
                language: vec!["en-US".to_string()],
                author_name: String::new(),
                chapter_scene_mode: false,
                paratext_front: Vec::new(),
                paratext_back: Vec::new(),
                status_names: Vec::new(),
                status_ladder: Default::default(),
            },
        )
        .expect("new_work seeds the store");
        let work = work_commands::get_all_work(&ctx)
            .expect("get_all_work")
            .pop()
            .expect("new_work made a Work")
            .id;
        let op_id = work_management_commands::save_work(
            &ctx,
            &SaveWorkDto {
                work_id: work,
                file_name: dir.to_string_lossy().to_string(),
                replace: String::new(),
                without_history: false,
                media_root: String::new(),
            },
        )
        .expect("save_work dispatch");
        let completion = ctx
            .long_operation_manager
            .lock()
            .unwrap()
            .completion_signal();
        assert!(
            completion.wait_for(&op_id, Some(Duration::from_secs(30))),
            "save_work should finish within the timeout"
        );
        work_management_commands::get_save_work_result(&ctx, &op_id)
            .expect("save result")
            .expect("a finished save has a result");

        binder_item_commands::get_all_binder_item(&ctx)
            .expect("items")
            .into_iter()
            .map(|i| (i.uid, i.created_at.timestamp()))
            .collect()
    };
    assert!(!written.is_empty(), "the template made some items");

    // One tag with a real, old date and one with the empty date of an older build.
    let tags_ron = r##"[
    (
        file_id: 9001,
        uid: "11111111-1111-4111-8111-111111111111",
        created_at: "2019-03-04T05:06:07Z",
        updated_at: "2020-01-02T03:04:05Z",
        name: "Dated",
        color: "#4488cc",
        details: "",
        discoverable: true,
        creates_in: None,
        note_template: None,
    ),
    (
        file_id: 9002,
        uid: "22222222-2222-4222-8222-222222222222",
        created_at: "1970-01-01T00:00:00Z",
        updated_at: "1970-01-01T00:00:00Z",
        name: "Undated",
        color: "#4488cc",
        details: "",
        discoverable: true,
        creates_in: None,
        note_template: None,
    ),
]
"##;
    std::fs::write(dir.join("tags.ron"), tags_ron).expect("rewrite tags.ron");

    // The file was written a moment ago: a date stamped on load would be later than this.
    std::thread::sleep(Duration::from_millis(1100));

    let ctx = AppContext::new();
    work_management_commands::load_work(
        &ctx,
        &LoadWorkDto {
            media_root: String::new(),
            file_name: dir.to_string_lossy().to_string(),
        },
    )
    .expect("load the bundle back");

    let work = work_commands::get_all_work(&ctx)
        .expect("get_all_work")
        .pop()
        .expect("one Work was loaded")
        .id;
    let tag_ids = work_commands::get_work_relationship(&ctx, &work, &WorkRelationshipField::Tags)
        .expect("work tags");
    let tags: HashMap<String, _> = tag_ids
        .iter()
        .map(|id| {
            let tag = binder_tag_commands::get_binder_tag(&ctx, id)
                .expect("read tag")
                .expect("the tag exists");
            (tag.name.clone(), tag)
        })
        .collect();

    let dated = &tags["Dated"];
    assert_eq!(dated.created_at.to_rfc3339(), "2019-03-04T05:06:07+00:00");
    assert_eq!(dated.updated_at.to_rfc3339(), "2020-01-02T03:04:05+00:00");

    let undated = &tags["Undated"];
    assert_eq!(
        undated.created_at,
        chrono::DateTime::<chrono::Utc>::default(),
        "a row stored with no date must not be dated by the day the file was opened"
    );
    assert_eq!(
        undated.updated_at,
        chrono::DateTime::<chrono::Utc>::default()
    );

    let loaded = binder_item_commands::get_all_binder_item(&ctx).expect("items");
    assert_eq!(loaded.len(), written.len(), "every item came back");
    for item in &loaded {
        assert_eq!(
            Some(&item.created_at.timestamp()),
            written.get(&item.uid),
            "item {:?} changed its creation date on load",
            item.title
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
