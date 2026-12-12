// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The hand edits of `work_management/src/dtos.rs` that a regeneration undoes without
//! a word, held here so that it does not.
//!
//! The file is generated from `qleany.yaml`, which cannot say either of these (Qleany
//! 2.1.0: a DTO field takes a name, a type, `is_list`, `optional` and an enum, nothing
//! else, and a DTO enum is always one of the feature's own):
//!
//! * `#[serde(default)]` on the fields added to a DTO since it was first written.
//!   Without it, a DTO written as JSON before the field existed is refused for a
//!   missing field;
//! * `NewWorkDto::goal_unit` as the entity's `common::entities::GoalUnit`, where the
//!   generator declares a `GoalUnit` of the feature's own, a second type every caller
//!   would have to convert to and from.
//!
//! These tests live outside the generated file for that reason: a regeneration that
//! loses the edits leaves them standing, and they fail.

use work_management::{BackupNowDto, NewWorkDto, StatusLadder};

#[test]
fn a_new_work_written_before_the_later_fields_is_still_read() {
    // A `NewWorkDto` as a caller wrote it before the later fields existed.
    let mut json = serde_json::to_value(NewWorkDto::default()).expect("json");
    let fields = json.as_object_mut().expect("an object");
    for later in [
        "goal_unit",
        "paratext_front",
        "paratext_back",
        "status_names",
        "status_ladder",
    ] {
        fields.remove(later).expect("the field is there");
    }
    let dto: NewWorkDto = serde_json::from_value(json).expect(
        "goal_unit, paratext_front, paratext_back, status_names and status_ladder \
         each need #[serde(default)]: see this file's header",
    );
    assert_eq!(dto.goal_unit, common::entities::GoalUnit::default());
    assert!(dto.paratext_front.is_empty() && dto.paratext_back.is_empty());
    assert!(dto.status_names.is_empty());
    assert_eq!(dto.status_ladder, StatusLadder::default());
}

#[test]
fn a_backup_request_written_before_pinned_paths_is_still_read() {
    let mut json = serde_json::to_value(BackupNowDto::default()).expect("json");
    json.as_object_mut()
        .expect("an object")
        .remove("pinned_paths")
        .expect("the field is there");
    let dto: BackupNowDto = serde_json::from_value(json)
        .expect("pinned_paths needs #[serde(default)]: see this file's header");
    assert!(dto.pinned_paths.is_empty());
}

/// Compiles only while the field is the entity's enum.
#[test]
fn a_new_works_goal_unit_is_the_entitys() {
    fn the_entitys(unit: &common::entities::GoalUnit) -> &common::entities::GoalUnit {
        unit
    }
    let dto = NewWorkDto {
        goal_unit: common::entities::GoalUnit::Characters,
        ..Default::default()
    };
    assert_eq!(
        the_entitys(&dto.goal_unit),
        &common::entities::GoalUnit::Characters
    );
}
