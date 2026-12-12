// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `new_work` seeds the status ladder it is given: the caller's names, in order, each
//! with the category its ladder gives that rung, and a durable identity. An empty list
//! seeds none, as every caller that passes none has always had.

use frontend::AppContext;
use frontend::commands::{
    binder_status_commands, handling_app_lifecycle_commands, work_commands,
    work_management_commands,
};
use frontend::common::direct_access::work::WorkRelationshipField;
use frontend::common::entities::StatusCategory;
use work_management::{NewWorkDto, NewWorkTemplate, StatusLadder};

fn dto(names: &[&str], ladder: StatusLadder) -> NewWorkDto {
    NewWorkDto {
        file_name: "/tmp/ladder.skrib".to_string(),
        template_kind: NewWorkTemplate::EmptyNovel,
        language: vec!["en".to_string()],
        status_names: names.iter().map(|n| n.to_string()).collect(),
        status_ladder: ladder,
        ..Default::default()
    }
}

/// `(name, category, uid is set)` of the new Work's ladder, in ladder order.
fn ladder(ctx: &AppContext) -> Vec<(String, StatusCategory, bool)> {
    let work = work_commands::get_all_work(ctx)
        .expect("works")
        .pop()
        .expect("a work");
    let ids = work_commands::get_work_relationship(ctx, &work.id, &WorkRelationshipField::Statuses)
        .expect("statuses");
    binder_status_commands::get_binder_status_multi(ctx, &ids)
        .expect("rungs")
        .into_iter()
        .flatten()
        .map(|s| (s.name, s.category, !s.uid.is_nil()))
        .collect()
}

#[test]
fn the_named_ladder_is_seeded_in_order_with_its_categories() {
    let ctx = AppContext::new();
    handling_app_lifecycle_commands::initialize_app(&ctx).expect("app");
    work_management_commands::new_work(
        &ctx,
        &dto(
            &[
                "Plan",
                "Brouillon",
                "Première passe",
                "Seconde passe",
                "Fini",
            ],
            StatusLadder::Passes,
        ),
    )
    .expect("new_work");
    use StatusCategory::*;
    assert_eq!(
        ladder(&ctx),
        vec![
            ("Plan".to_string(), Planned, true),
            ("Brouillon".to_string(), Drafting, true),
            ("Première passe".to_string(), Drafting, true),
            ("Seconde passe".to_string(), Revised, true),
            ("Fini".to_string(), Final, true),
        ]
    );
}

#[test]
fn no_names_seed_no_ladder() {
    let ctx = AppContext::new();
    handling_app_lifecycle_commands::initialize_app(&ctx).expect("app");
    work_management_commands::new_work(&ctx, &dto(&[], StatusLadder::Plume)).expect("new_work");
    assert!(ladder(&ctx).is_empty());
}

#[test]
fn names_from_another_ladder_are_refused_and_nothing_is_created() {
    let ctx = AppContext::new();
    handling_app_lifecycle_commands::initialize_app(&ctx).expect("app");
    let refused = work_management_commands::new_work(
        &ctx,
        &dto(&["To do", "Draft", "Revised", "Final"], StatusLadder::Plume),
    );
    assert!(refused.is_err());
    assert!(work_commands::get_all_work(&ctx).expect("works").is_empty());
}
