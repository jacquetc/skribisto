// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The refusals of `write_presence_file` and `remove_presence_file`, read from the
//! error's text alone, as a caller of `frontend::commands` receives it: the copies'
//! tags open that text, with or without its causes, and nothing is written.

use frontend::AppContext;
use frontend::commands::copy_management_commands;
use frontend::copy_management::{RemovePresenceFileDto, WritePresenceFileDto};

const NOT_A_DEVICE_TAG: &str = "[copies-not-a-device-id]";
const NO_PLACE_TAG: &str = "[copies-no-place]";

fn writing(project: &str, device: &str) -> WritePresenceFileDto {
    WritePresenceFileDto {
        project_path: project.to_string(),
        device: device.to_string(),
        host: "atelier".to_string(),
        label: "Atelier".to_string(),
        session: "s1".to_string(),
    }
}

fn removing(project: &str, device: &str) -> RemovePresenceFileDto {
    RemovePresenceFileDto {
        project_path: project.to_string(),
        device: device.to_string(),
        host: "atelier".to_string(),
        session: "s1".to_string(),
    }
}

/// `tag` opens the text of `error`, its own and with its causes, and the value
/// after it, when there is one, reads back whole.
fn opens(error: &anyhow::Error, tag: &str, value: Option<&str>) {
    for text in [error.to_string(), format!("{error:#}")] {
        assert!(
            frontend::common::refusal_tags::opens(&text, tag),
            "{tag} does not open: {text}"
        );
        assert_eq!(
            frontend::common::refusal_tags::path_after(&text, tag).as_deref(),
            value,
            "{text}"
        );
    }
}

#[test]
fn the_presence_refusals_open_the_text_a_caller_of_the_commands_gets() {
    let ctx = AppContext::new();
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("Novel.skrib");
    let project = project.to_str().unwrap();

    let said =
        copy_management_commands::write_presence_file(&ctx, &writing(project, "nope")).unwrap_err();
    opens(&said, NOT_A_DEVICE_TAG, Some("nope"));
    let said = copy_management_commands::remove_presence_file(&ctx, &removing(project, "nope"))
        .unwrap_err();
    opens(&said, NOT_A_DEVICE_TAG, Some("nope"));

    let said =
        copy_management_commands::write_presence_file(&ctx, &writing("", "0a1b2c3d")).unwrap_err();
    opens(&said, NO_PLACE_TAG, None);
    let said = copy_management_commands::remove_presence_file(&ctx, &removing("", "0a1b2c3d"))
        .unwrap_err();
    opens(&said, NO_PLACE_TAG, None);

    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "nothing written"
    );
}
