// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The names typed for a new project are stored in NFC.

use frontend::AppContext;
use frontend::commands::{work_commands, work_management_commands};
use work_management::{NewWorkDto, NewWorkTemplate};

#[test]
fn the_title_and_the_author_of_a_new_project_are_stored_in_nfc() {
    let dir = std::env::temp_dir().join(format!("skrib-new-work-names-{}", std::process::id()));
    let ctx = AppContext::new();
    work_management_commands::new_work(
        &ctx,
        &NewWorkDto {
            goal_unit: Default::default(),
            file_name: dir.to_string_lossy().to_string(),
            title: "E\u{301}te\u{301}".to_string(),
            is_folder: true,
            template_kind: NewWorkTemplate::EmptyNovel,
            labels: vec![],
            language: vec!["en-US".to_string()],
            author_name: "He\u{301}le\u{300}ne \u{1112}\u{1161}\u{11ab}".to_string(),
            chapter_scene_mode: false,
            paratext_front: Vec::new(),
            paratext_back: Vec::new(),
            status_names: Vec::new(),
            status_ladder: Default::default(),
        },
    )
    .expect("new_work");
    let work = work_commands::get_all_work(&ctx)
        .expect("get_all_work")
        .pop()
        .expect("a work");
    assert_eq!(work.title, "\u{c9}t\u{e9}");
    assert_eq!(work.author_name, "H\u{e9}l\u{e8}ne \u{d55c}");
}
