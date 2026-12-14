// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Every transition and every exit of the exchange dialog, both roles, and the
//! three rules of the module doc walked over every stage and every input.

use super::*;
use frontend::link_management::{LinkJoinedDto, LinkRepliedDto, LinkServedDto};

fn shown() -> Shown {
    Shown {
        width: 2,
        modules: vec![true, false, false, true],
        typed_code: "ABCD-EFGH-JKMN-PQRS-TVWX".into(),
        addresses: vec!["192.168.1.20:41234".into()],
    }
}

fn peer() -> Peer {
    Peer {
        label: "Laptop".into(),
        known: false,
        known_as: String::new(),
        key: "ab12".into(),
    }
}

fn close(session: &str) -> Effect {
    Effect::Close {
        session: session.into(),
    }
}

/// A host that showed its code, with the wait running as `op-await`.
fn showing() -> Exchange {
    let mut x = Exchange::new();
    assert_eq!(x.handle(Input::ShowCode), vec![Effect::Prepare]);
    assert_eq!(
        x.handle(Input::Prepared(Ok(("s1".into(), shown())))),
        vec![Effect::Await {
            session: "s1".into()
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-await".into()))).is_empty());
    x
}

/// A host asked whether to exchange with [`peer`].
fn asking() -> Exchange {
    let mut x = showing();
    assert!(
        x.handle(Input::PeerCame {
            op: "op-await".into(),
            peer: peer(),
        })
        .is_empty()
    );
    x
}

/// A host that said yes: its copy is being written as `op-offer`.
fn writing_offer() -> Exchange {
    let mut x = asking();
    assert_eq!(
        x.handle(Input::Yes),
        vec![Effect::WriteCopy {
            label: "Laptop".into()
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-offer".into()))).is_empty());
    x
}

/// A host exchanging, as `op-serve`.
fn serving() -> Exchange {
    let mut x = writing_offer();
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-offer".into(),
            path: "/scratch/offer.skrib".into(),
        }),
        vec![Effect::Serve {
            session: "s1".into(),
            peer_key: "ab12".into(),
            offered: "/scratch/offer.skrib".into(),
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-serve".into()))).is_empty());
    x
}

fn served(outcome: ServeLinkOutcome, relation: LinkRelation, incoming: &str) -> LinkServedDto {
    LinkServedDto {
        outcome,
        peer_label: "Laptop".into(),
        peer_known: false,
        incoming_path: incoming.into(),
        relation,
        mine_fp: String::new(),
        other_fp: String::new(),
    }
}

/// A host whose guest waits for the result of a merge.
fn deciding() -> Exchange {
    let mut x = serving();
    assert!(
        x.handle(Input::Served {
            op: "op-serve".into(),
            dto: served(
                ServeLinkOutcome::Received,
                LinkRelation::BothChanged,
                "/scratch/Novel (Laptop).skrib"
            ),
        })
        .is_empty(),
        "the session stays open while the other device waits"
    );
    x
}

/// A guest at its fields.
fn entering() -> Exchange {
    let mut x = Exchange::new();
    assert!(x.handle(Input::EnterCode).is_empty());
    x
}

/// A guest writing its copy (`op-mine`) to join with the typed address and code.
fn writing_mine() -> Exchange {
    let mut x = entering();
    assert_eq!(
        x.handle(Input::Connect {
            address: "192.168.1.20:41234".into(),
            code: "abcd efgh jkmn pqrs tvwx".into(),
        }),
        vec![Effect::WriteCopy {
            label: String::new()
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-mine".into()))).is_empty());
    x
}

/// A guest exchanging, as `op-join`.
fn joining() -> Exchange {
    let mut x = writing_mine();
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-mine".into(),
            path: "/scratch/mine.skrib".into(),
        }),
        vec![Effect::Join {
            target: JoinTarget::Typed {
                address: "192.168.1.20:41234".into(),
                code: "abcd efgh jkmn pqrs tvwx".into(),
            },
            mine: "/scratch/mine.skrib".into(),
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-join".into()))).is_empty());
    x
}

fn ending(x: &Exchange) -> &Ending {
    match x.stage() {
        Stage::Ended(e) => e,
        other => panic!("not ended: {other:?}"),
    }
}

// ── the host ─────────────────────────────────────────────────────────────────

#[test]
fn showing_a_code_opens_the_session_and_waits_for_a_device() {
    let x = showing();
    assert_eq!(x.session(), Some("s1"));
    match x.stage() {
        Stage::ShowingCode { shown: s, wait } => {
            assert_eq!(*s, shown());
            assert_eq!(wait.step, Step::Await);
            assert_eq!(wait.op.as_deref(), Some("op-await"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_session_that_could_not_open_ends_with_its_refusal_and_nothing_to_close() {
    let mut x = Exchange::new();
    x.handle(Input::ShowCode);
    let effects = x.handle(Input::Prepared(Err("[link-busy] \"link-9\"".into())));
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(x.session(), None);
    assert!(matches!(
        ending(&x),
        Ending::Refused { step: Step::Prepare, error, .. } if error.starts_with("[link-busy]")
    ));
}

#[test]
fn a_session_opened_after_the_dialog_went_is_closed_unseen() {
    let mut x = Exchange::new();
    x.handle(Input::ShowCode);
    x.handle(Input::Dismissed);
    assert_eq!(
        x.handle(Input::Prepared(Ok(("s1".into(), shown())))),
        vec![close("s1")]
    );
    assert_eq!(x.session(), None);
    assert_eq!(*x.stage(), Stage::Closed);
}

#[test]
fn a_wait_that_could_not_start_ends_and_closes_the_session() {
    let mut x = Exchange::new();
    x.handle(Input::ShowCode);
    x.handle(Input::Prepared(Ok(("s1".into(), shown()))));
    assert_eq!(
        x.handle(Input::Started(Err("await_link_peer: no".into()))),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::Await,
            ..
        }
    ));
}

#[test]
fn a_device_that_came_is_asked_about_and_nothing_is_sent() {
    let x = asking();
    assert!(matches!(x.stage(), Stage::Asking { peer: p, .. } if *p == peer()));
    assert_eq!(x.session(), Some("s1"));
}

#[test]
fn an_answer_of_another_operation_is_ignored() {
    let mut x = showing();
    assert!(
        x.handle(Input::PeerCame {
            op: "op-other".into(),
            peer: peer(),
        })
        .is_empty()
    );
    assert!(matches!(x.stage(), Stage::ShowingCode { .. }));
    for input in [
        Input::Failed {
            op: "op-other".into(),
            error: "[link-expired]".into(),
            detail: String::new(),
        },
        Input::Cancelled {
            op: "op-other".into(),
        },
        Input::CopyWritten {
            op: "op-other".into(),
            path: "/x".into(),
        },
    ] {
        assert!(x.handle(input).is_empty());
        assert!(matches!(x.stage(), Stage::ShowingCode { .. }));
    }
}

#[test]
fn stopping_the_code_stops_the_wait_and_closes_the_session() {
    let mut x = showing();
    assert_eq!(
        x.handle(Input::Stop),
        vec![
            Effect::Cancel {
                op: "op-await".into()
            },
            close("s1")
        ]
    );
    assert_eq!(*x.stage(), Stage::Start);
    assert_eq!(x.session(), None);
}

#[test]
fn nobody_came_in_time_ends_with_the_refusal_and_closes() {
    let mut x = showing();
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-await".into(),
            error: "[link-expired]".into(),
            detail: "[link-expired]: no guest came".into(),
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::Await,
            peer: None,
            ..
        }
    ));
}

#[test]
fn no_closes_the_session_and_says_so() {
    let mut x = asking();
    assert_eq!(x.handle(Input::No), vec![close("s1")]);
    assert_eq!(*ending(&x), Ending::Declined { peer: peer() });
}

#[test]
fn yes_writes_the_copy_for_that_device_and_nothing_is_offered_before() {
    let x = writing_offer();
    assert!(matches!(
        x.stage(),
        Stage::Hosting { peer: p, run } if *p == peer() && run.step == Step::WriteOffer
    ));
}

#[test]
fn nothing_is_offered_without_the_yes() {
    // A copy written that nothing asked for, while the writer is being asked, is
    // not offered.
    let mut x = asking();
    assert!(
        x.handle(Input::CopyWritten {
            op: "op-await".into(),
            path: "/scratch/offer.skrib".into(),
        })
        .is_empty()
    );
    assert!(matches!(x.stage(), Stage::Asking { .. }));
    // Neither is a yes given before anyone came.
    let mut x = showing();
    assert!(x.handle(Input::Yes).is_empty());
    assert!(matches!(x.stage(), Stage::ShowingCode { .. }));
}

#[test]
fn the_copy_written_is_offered_to_the_device_said_yes_to() {
    let x = serving();
    assert!(matches!(
        x.stage(),
        Stage::Hosting { run, .. } if run.step == Step::Serve && run.op.as_deref() == Some("op-serve")
    ));
}

#[test]
fn every_answer_of_the_exchange_but_a_merge_ends_it_and_closes() {
    for outcome in [
        ServeLinkOutcome::Failed,
        ServeLinkOutcome::Identical,
        ServeLinkOutcome::SentMine,
        ServeLinkOutcome::PeerDeclined,
        ServeLinkOutcome::DifferentProject,
        ServeLinkOutcome::ReceivedUnreadable,
        ServeLinkOutcome::ReceivedPeerLeft,
        ServeLinkOutcome::SentUnreadable,
        ServeLinkOutcome::SentNotTaken,
        ServeLinkOutcome::PeerLeft,
    ] {
        for relation in [
            LinkRelation::None,
            LinkRelation::OtherIsNewer,
            LinkRelation::BothChanged,
            LinkRelation::NoCommonState,
        ] {
            let mut x = serving();
            let effects = x.handle(Input::Served {
                op: "op-serve".into(),
                dto: served(outcome.clone(), relation.clone(), ""),
            });
            assert_eq!(effects, vec![close("s1")], "{outcome:?} {relation:?}");
            assert!(matches!(ending(&x), Ending::Served { outcome: o, .. } if *o == outcome));
        }
    }
    // A newer copy received ends it too, the copy offered to the comparison.
    let mut x = serving();
    x.handle(Input::Served {
        op: "op-serve".into(),
        dto: served(
            ServeLinkOutcome::Received,
            LinkRelation::OtherIsNewer,
            "/scratch/Novel (Laptop).skrib",
        ),
    });
    assert_eq!(ending(&x).incoming(), Some("/scratch/Novel (Laptop).skrib"));
    assert_eq!(x.session(), None);
}

#[test]
fn both_changed_keeps_the_session_for_the_answer() {
    let x = deciding();
    assert_eq!(x.session(), Some("s1"));
    assert!(matches!(
        x.stage(),
        Stage::Deciding {
            relation: LinkRelation::BothChanged,
            merged: false,
            note: None,
            ..
        }
    ));
    let mut x = serving();
    x.handle(Input::Served {
        op: "op-serve".into(),
        dto: served(
            ServeLinkOutcome::Received,
            LinkRelation::NoCommonState,
            "/i",
        ),
    });
    assert!(matches!(
        x.stage(),
        Stage::Deciding {
            relation: LinkRelation::NoCommonState,
            ..
        }
    ));
}

#[test]
fn compare_and_decide_hands_the_copy_to_the_comparison_and_waits() {
    let mut x = deciding();
    assert_eq!(
        x.handle(Input::CompareReceived),
        vec![Effect::Review {
            incoming: "/scratch/Novel (Laptop).skrib".into(),
            from: "Laptop".into()
        }]
    );
    assert!(matches!(x.stage(), Stage::Deciding { .. }));
    assert_eq!(x.session(), Some("s1"));
}

#[test]
fn send_nothing_back_replies_with_nothing() {
    let mut x = deciding();
    assert_eq!(
        x.handle(Input::SendNothing),
        vec![Effect::Reply {
            session: "s1".into(),
            result: String::new()
        }]
    );
    x.handle(Input::Started(Ok("op-reply".into())));
    let effects = x.handle(Input::Replied {
        op: "op-reply".into(),
        dto: LinkRepliedDto {
            outcome: ReplyLinkOutcome::NothingSent,
        },
    });
    assert_eq!(effects, vec![close("s1")]);
    assert!(matches!(
        ending(&x),
        Ending::Replied {
            outcome: ReplyLinkOutcome::NothingSent,
            with_result: false,
            ..
        }
    ));
}

/// The merge, then the merged project written from the window once it shows it,
/// then sent.
#[test]
fn the_merge_is_written_from_the_window_and_sent_back() {
    let mut x = deciding();
    x.handle(Input::CompareReceived);
    assert!(x.handle(Input::MergeStarted).is_empty());
    assert!(matches!(x.stage(), Stage::Merging { .. }));
    assert!(
        x.handle(Input::MergeEnded(MergeEnd::Merged {
            target: "/books/Novel.skrib".into(),
            shown: true,
        }))
        .is_empty()
    );
    assert!(matches!(x.stage(), Stage::Reloading { .. }));
    // Another project shown is not the merge.
    assert!(
        x.handle(Input::WindowShows {
            path: "/books/Other.skrib".into()
        })
        .is_empty()
    );
    assert_eq!(
        x.handle(Input::WindowShows {
            path: "/books/Novel.skrib".into()
        }),
        vec![Effect::WriteCopy {
            label: "Laptop".into()
        }]
    );
    x.handle(Input::Started(Ok("op-result".into())));
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-result".into(),
            path: "/scratch/result.skrib".into(),
        }),
        vec![Effect::Reply {
            session: "s1".into(),
            result: "/scratch/result.skrib".into()
        }]
    );
    x.handle(Input::Started(Ok("op-reply".into())));
    assert_eq!(
        x.handle(Input::Replied {
            op: "op-reply".into(),
            dto: LinkRepliedDto {
                outcome: ReplyLinkOutcome::Sent,
            },
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Replied {
            outcome: ReplyLinkOutcome::Sent,
            with_result: true,
            ..
        }
    ));
    // Merged: the copy that came is in the project now, not offered again.
    assert_eq!(ending(&x).incoming(), None);
}

#[test]
fn a_merge_that_did_not_happen_asks_again() {
    let mut x = deciding();
    x.handle(Input::MergeStarted);
    x.handle(Input::MergeEnded(MergeEnd::NotMerged));
    assert!(matches!(
        x.stage(),
        Stage::Deciding {
            merged: false,
            note: None,
            ..
        }
    ));
    assert_eq!(x.session(), Some("s1"));
}

#[test]
fn a_merge_this_window_did_not_open_cannot_be_sent_from_it() {
    let mut x = deciding();
    x.handle(Input::MergeStarted);
    x.handle(Input::MergeEnded(MergeEnd::Merged {
        target: "/books/Novel.skrib".into(),
        shown: false,
    }));
    assert!(matches!(
        x.stage(),
        Stage::Deciding {
            merged: true,
            note: Some(DecideNote::MergedNotShown),
            ..
        }
    ));
    // Sending nothing is still the writer's to choose.
    assert_eq!(
        x.handle(Input::SendNothing),
        vec![Effect::Reply {
            session: "s1".into(),
            result: String::new()
        }]
    );
}

#[test]
fn a_merged_project_that_could_not_be_written_asks_again_with_why() {
    let mut x = deciding();
    x.handle(Input::MergeStarted);
    x.handle(Input::MergeEnded(MergeEnd::Merged {
        target: "/books/Novel.skrib".into(),
        shown: true,
    }));
    x.handle(Input::WindowShows {
        path: "/books/Novel.skrib".into(),
    });
    x.handle(Input::Started(Ok("op-result".into())));
    assert!(
        x.handle(Input::Failed {
            op: "op-result".into(),
            error: "[shared-copy-not-written] \"/s\"".into(),
            detail: String::new(),
        })
        .is_empty(),
        "the other device still waits: nothing is closed"
    );
    assert!(matches!(
        x.stage(),
        Stage::Deciding { merged: true, note: Some(DecideNote::ResultNotWritten { error }), .. }
            if error.starts_with("[shared-copy-not-written]")
    ));
    // Cancelled while it was written: asked again.
    let mut x = deciding();
    x.handle(Input::MergeStarted);
    x.handle(Input::MergeEnded(MergeEnd::Merged {
        target: "/b".into(),
        shown: true,
    }));
    x.handle(Input::WindowShows { path: "/b".into() });
    x.handle(Input::Started(Ok("op-result".into())));
    assert_eq!(
        x.handle(Input::Cancel),
        vec![Effect::Cancel {
            op: "op-result".into()
        }]
    );
    assert!(
        x.handle(Input::Cancelled {
            op: "op-result".into()
        })
        .is_empty()
    );
    assert!(matches!(
        x.stage(),
        Stage::Deciding {
            note: Some(DecideNote::ResultCancelled),
            ..
        }
    ));
    // Written before the cancel reached it: nothing is sent.
    let mut x = deciding();
    x.handle(Input::MergeStarted);
    x.handle(Input::MergeEnded(MergeEnd::Merged {
        target: "/b".into(),
        shown: true,
    }));
    x.handle(Input::WindowShows { path: "/b".into() });
    x.handle(Input::Started(Ok("op-result".into())));
    x.handle(Input::Cancel);
    assert!(
        x.handle(Input::CopyWritten {
            op: "op-result".into(),
            path: "/scratch/result.skrib".into(),
        })
        .is_empty()
    );
    assert!(matches!(
        x.stage(),
        Stage::Deciding {
            note: Some(DecideNote::ResultCancelled),
            ..
        }
    ));
}

#[test]
fn a_reply_that_failed_ends_closing_and_keeps_the_copy_that_came() {
    let mut x = deciding();
    x.handle(Input::SendNothing);
    x.handle(Input::Started(Ok("op-reply".into())));
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-reply".into(),
            error: "[link-peer-gone]".into(),
            detail: String::new(),
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::Reply,
            ..
        }
    ));
    // Not merged: what came may still be brought in.
    assert_eq!(ending(&x).incoming(), Some("/scratch/Novel (Laptop).skrib"));
}

#[test]
fn a_failed_exchange_ends_with_its_step_and_closes() {
    let mut x = serving();
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-serve".into(),
            error: "[link-peer-gone]".into(),
            detail: "[link-peer-gone]: gone".into(),
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused { step: Step::Serve, peer: Some(p), .. } if *p == peer()
    ));
    // A copy that could not be written either.
    let mut x = writing_offer();
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-offer".into(),
            error: "[shared-copy-source-not-saved]".into(),
            detail: String::new(),
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::WriteOffer,
            ..
        }
    ));
}

/// Cancel is a request: the step is asked to stop and said so, and the dialog
/// ends with what the step answers, which may be a finished exchange.
#[test]
fn a_cancel_is_a_request_and_the_real_ending_is_reported() {
    let mut x = serving();
    assert_eq!(
        x.handle(Input::Cancel),
        vec![Effect::Cancel {
            op: "op-serve".into()
        }]
    );
    assert!(x.running().is_some_and(|r| r.cancel_requested));
    assert_eq!(
        x.session(),
        Some("s1"),
        "nothing is closed before the answer"
    );
    // The exchange had finished: that is what is said.
    assert_eq!(
        x.handle(Input::Served {
            op: "op-serve".into(),
            dto: served(ServeLinkOutcome::SentMine, LinkRelation::MineIsNewer, ""),
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Served {
            outcome: ServeLinkOutcome::SentMine,
            ..
        }
    ));
    // Or it stopped.
    let mut x = serving();
    x.handle(Input::Cancel);
    assert_eq!(
        x.handle(Input::Cancelled {
            op: "op-serve".into()
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::Serve,
            ..
        }
    ));
    // Or it failed past the point a cancel undoes, and says so.
    let mut x = joining();
    x.handle(Input::Cancel);
    x.handle(Input::Failed {
        op: "op-join".into(),
        error: "[link-cancelled-after-sent]".into(),
        detail: String::new(),
    });
    assert!(matches!(
        ending(&x),
        Ending::Refused { step: Step::Join, error, .. } if error == "[link-cancelled-after-sent]"
    ));
}

#[test]
fn a_cancel_asked_before_the_step_started_is_made_when_it_starts() {
    let mut x = asking();
    x.handle(Input::Yes);
    assert!(x.handle(Input::Cancel).is_empty());
    assert_eq!(
        x.handle(Input::Started(Ok("op-offer".into()))),
        vec![Effect::Cancel {
            op: "op-offer".into()
        }]
    );
}

#[test]
fn a_copy_written_after_a_cancel_is_not_offered_and_the_device_is_told_no() {
    let mut x = writing_offer();
    x.handle(Input::Cancel);
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-offer".into(),
            path: "/scratch/offer.skrib".into(),
        }),
        vec![close("s1")]
    );
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::WriteOffer,
            ..
        }
    ));
}

#[test]
fn waiting_for_a_device_is_not_cancelled_it_is_stopped() {
    let mut x = showing();
    assert!(x.handle(Input::Cancel).is_empty());
    assert!(matches!(x.stage(), Stage::ShowingCode { .. }));
}

#[test]
fn progress_moves_the_running_step_only() {
    let mut x = serving();
    x.handle(Input::Progress {
        op: "op-serve".into(),
        phase: Some(Phase::Comparing),
        percent: 150.0,
    });
    let run = x.running().unwrap();
    assert_eq!((run.phase, run.percent), (Phase::Comparing, 100.0));
    x.handle(Input::Progress {
        op: "op-serve".into(),
        phase: None,
        percent: 20.0,
    });
    assert_eq!(x.running().unwrap().phase, Phase::Comparing);
    x.handle(Input::Progress {
        op: "op-other".into(),
        phase: Some(Phase::Sending),
        percent: 1.0,
    });
    assert_eq!(x.running().unwrap().phase, Phase::Comparing);
}

#[test]
fn a_new_code_after_an_ending_opens_a_new_session() {
    let mut x = asking();
    x.handle(Input::No);
    assert_eq!(x.handle(Input::Again), vec![Effect::Prepare]);
    assert_eq!(
        x.handle(Input::Prepared(Ok(("s2".into(), shown())))),
        vec![Effect::Await {
            session: "s2".into()
        }]
    );
    assert_eq!(x.session(), Some("s2"));
}

#[test]
fn the_copy_that_came_goes_to_the_comparison_and_the_dialog_closes_first() {
    let mut x = serving();
    x.handle(Input::Served {
        op: "op-serve".into(),
        dto: served(
            ServeLinkOutcome::Received,
            LinkRelation::OtherIsNewer,
            "/in.skrib",
        ),
    });
    assert_eq!(
        x.handle(Input::CompareReceived),
        vec![
            Effect::Dismiss,
            Effect::Compare {
                incoming: "/in.skrib".into(),
                from: "Laptop".into()
            }
        ]
    );
    assert_eq!(*x.stage(), Stage::Closed);
    // An ending with nothing that came offers nothing.
    let mut x = serving();
    x.handle(Input::Served {
        op: "op-serve".into(),
        dto: served(ServeLinkOutcome::Identical, LinkRelation::Identical, ""),
    });
    assert!(x.handle(Input::CompareReceived).is_empty());
}

// ── the guest ────────────────────────────────────────────────────────────────

#[test]
fn entering_a_code_and_going_back() {
    let mut x = entering();
    assert!(matches!(x.stage(), Stage::Entering { .. }));
    assert_eq!(x.session(), None);
    x.handle(Input::Back);
    assert_eq!(*x.stage(), Stage::Start);
}

#[test]
fn nothing_is_tried_with_an_empty_field() {
    let mut x = entering();
    for (address, code) in [("", "ABCD"), ("192.168.1.20:4", ""), ("  ", "  ")] {
        assert!(
            x.handle(Input::Connect {
                address: address.into(),
                code: code.into(),
            })
            .is_empty()
        );
        assert!(matches!(x.stage(), Stage::Entering { .. }));
    }
}

#[test]
fn a_pasted_code_is_given_whole() {
    let mut x = entering();
    x.handle(Input::Connect {
        address: " Skribisto-Link:1?a=192.168.1.20&p=4&k=X&n=D ".into(),
        code: String::new(),
    });
    x.handle(Input::Started(Ok("op-mine".into())));
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-mine".into(),
            path: "/m".into(),
        }),
        vec![Effect::Join {
            target: JoinTarget::Payload("Skribisto-Link:1?a=192.168.1.20&p=4&k=X&n=D".into()),
            mine: "/m".into(),
        }]
    );
}

#[test]
fn joining_ends_with_the_answer_and_holds_no_session() {
    let mut x = joining();
    let effects = x.handle(Input::Joined {
        op: "op-join".into(),
        dto: LinkJoinedDto {
            outcome: JoinLinkOutcome::Received,
            peer_label: "Desk".into(),
            peer_known: true,
            peer_key: "cd34".into(),
            incoming_path: "/scratch/Novel (Desk).skrib".into(),
            relation: JoinRelation::OtherIsNewer,
            mine_fp: String::new(),
            other_fp: String::new(),
        },
    });
    assert!(effects.is_empty(), "a guest has no session to close");
    assert_eq!(ending(&x).role(), Role::Guest);
    assert_eq!(ending(&x).incoming(), Some("/scratch/Novel (Desk).skrib"));
    assert_eq!(ending(&x).peer().map(|p| p.label.as_str()), Some("Desk"));
}

#[test]
fn a_refused_join_ends_and_try_again_keeps_the_fields() {
    let mut x = joining();
    x.handle(Input::Failed {
        op: "op-join".into(),
        error: "[link-wrong-code]".into(),
        detail: String::new(),
    });
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::Join,
            ..
        }
    ));
    assert!(x.handle(Input::Again).is_empty());
    assert_eq!(
        *x.stage(),
        Stage::Entering {
            address: "192.168.1.20:41234".into(),
            code: "abcd efgh jkmn pqrs tvwx".into()
        }
    );
}

#[test]
fn a_guest_cancel_while_writing_its_copy_sends_nothing() {
    let mut x = writing_mine();
    x.handle(Input::Cancel);
    assert!(
        x.handle(Input::CopyWritten {
            op: "op-mine".into(),
            path: "/m".into(),
        })
        .is_empty()
    );
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::WriteMine,
            ..
        }
    ));
    let mut x = joining();
    x.handle(Input::Cancel);
    x.handle(Input::Cancelled {
        op: "op-join".into(),
    });
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::Join,
            ..
        }
    ));
}

#[test]
fn the_join_target_is_read_from_the_fields() {
    assert_eq!(
        join_target("skribisto-link:1?a=x", "ignored"),
        JoinTarget::Payload("skribisto-link:1?a=x".into())
    );
    assert_eq!(
        join_target(" 192.168.1.20:41234 ", " ABCD "),
        JoinTarget::Typed {
            address: "192.168.1.20:41234".into(),
            code: "ABCD".into()
        }
    );
    assert!(may_connect("SKRIBISTO-LINK:1", ""));
    assert!(!may_connect("192.168.1.20:4", " "));
    // Anything else typed in both fields is given to the backend, which reads it.
    assert!(may_connect("skribisto", "code"));
}

// ── the rules, over every stage and every input ──────────────────────────────

/// A machine at each stage the dialog can be in.
fn every_stage() -> Vec<(&'static str, Exchange)> {
    let mut merging = deciding();
    merging.handle(Input::MergeStarted);
    let mut reloading = deciding();
    reloading.handle(Input::MergeStarted);
    reloading.handle(Input::MergeEnded(MergeEnd::Merged {
        target: "/b".into(),
        shown: true,
    }));
    let mut writing_result = reloading.clone();
    writing_result.handle(Input::WindowShows { path: "/b".into() });
    writing_result.handle(Input::Started(Ok("op-result".into())));
    let mut replying = deciding();
    replying.handle(Input::SendNothing);
    replying.handle(Input::Started(Ok("op-reply".into())));
    let mut ended_host = asking();
    ended_host.handle(Input::No);
    let mut ended_guest = joining();
    ended_guest.handle(Input::Failed {
        op: "op-join".into(),
        error: "[link-timed-out]".into(),
        detail: String::new(),
    });
    let mut closed = asking();
    closed.handle(Input::Dismissed);
    let mut cancelling = serving();
    cancelling.handle(Input::Cancel);
    vec![
        ("start", Exchange::new()),
        ("showing", showing()),
        ("asking", asking()),
        ("writing offer", writing_offer()),
        ("serving", serving()),
        ("cancelling", cancelling),
        ("deciding", deciding()),
        ("merging", merging),
        ("reloading", reloading),
        ("writing result", writing_result),
        ("replying", replying),
        ("entering", entering()),
        ("writing mine", writing_mine()),
        ("joining", joining()),
        ("ended host", ended_host),
        ("ended guest", ended_guest),
        ("closed", closed),
    ]
}

/// Every input, for every operation a test machine may be running.
fn every_input() -> Vec<Input> {
    let mut inputs = vec![
        Input::ShowCode,
        Input::EnterCode,
        Input::Back,
        Input::Stop,
        Input::Yes,
        Input::No,
        Input::Cancel,
        Input::Dismissed,
        Input::CompareReceived,
        Input::SendNothing,
        Input::Again,
        Input::Connect {
            address: "192.168.1.20:41234".into(),
            code: "ABCD".into(),
        },
        Input::Prepared(Ok(("s9".into(), shown()))),
        Input::Prepared(Err("[link-busy]".into())),
        Input::Started(Ok("op-new".into())),
        Input::Started(Err("refused".into())),
        Input::MergeStarted,
        Input::MergeEnded(MergeEnd::NotMerged),
        Input::MergeEnded(MergeEnd::Merged {
            target: "/b".into(),
            shown: true,
        }),
        Input::MergeEnded(MergeEnd::Merged {
            target: "/b".into(),
            shown: false,
        }),
        Input::WindowShows { path: "/b".into() },
    ];
    for op in [
        "op-await",
        "op-offer",
        "op-serve",
        "op-result",
        "op-reply",
        "op-mine",
        "op-join",
        "op-other",
    ] {
        let op = op.to_string();
        inputs.extend([
            Input::Progress {
                op: op.clone(),
                phase: Some(Phase::Sending),
                percent: 50.0,
            },
            Input::PeerCame {
                op: op.clone(),
                peer: peer(),
            },
            Input::CopyWritten {
                op: op.clone(),
                path: "/c".into(),
            },
            Input::Served {
                op: op.clone(),
                dto: served(ServeLinkOutcome::SentMine, LinkRelation::MineIsNewer, ""),
            },
            Input::Served {
                op: op.clone(),
                dto: served(ServeLinkOutcome::Received, LinkRelation::BothChanged, "/i"),
            },
            Input::Replied {
                op: op.clone(),
                dto: LinkRepliedDto {
                    outcome: ReplyLinkOutcome::Sent,
                },
            },
            Input::Joined {
                op: op.clone(),
                dto: LinkJoinedDto::default(),
            },
            Input::Failed {
                op: op.clone(),
                error: "[link-peer-gone]".into(),
                detail: String::new(),
            },
            Input::Cancelled { op: op.clone() },
        ]);
    }
    inputs
}

/// The session is closed on every way out, once; a session is held only by a
/// stage that shows it; nothing is offered but after a yes, to that device; and
/// a closed dialog holds nothing.
#[test]
fn every_way_out_closes_the_session_and_nothing_leaves_without_the_yes() {
    let mut checked = 0;
    for (name, machine) in every_stage() {
        for input in every_input() {
            let mut x = machine.clone();
            let before_session = x.session().map(str::to_string);
            let before_stage = x.stage().clone();
            let effects = x.handle(input.clone());
            let closes: Vec<_> = effects
                .iter()
                .filter_map(|e| match e {
                    Effect::Close { session } => Some(session.clone()),
                    _ => None,
                })
                .collect();
            let context = format!("{name} + {input:?} → {effects:?}");
            match (&before_session, x.session()) {
                (Some(s), None) => {
                    assert_eq!(closes, vec![s.clone()], "{context}")
                }
                (Some(s), Some(after)) => {
                    assert_eq!(after, s, "{context}");
                    // Only a session opened unseen, never the one held.
                    assert!(
                        closes.is_empty()
                            || matches!(input, Input::Prepared(Ok(_)))
                                && closes == vec!["s9".to_string()],
                        "{context}"
                    );
                }
                // A session opened unseen is closed at once.
                (None, None) => assert!(
                    closes.is_empty()
                        || matches!(input, Input::Prepared(Ok(_)))
                            && closes == vec!["s9".to_string()],
                    "{context}"
                ),
                (None, Some(_)) => assert!(matches!(input, Input::Prepared(Ok(_))), "{context}"),
            }
            // A session is held only by a stage that shows it.
            if x.session().is_some() {
                assert!(
                    matches!(
                        x.stage(),
                        Stage::ShowingCode { .. }
                            | Stage::Asking { .. }
                            | Stage::Hosting { .. }
                            | Stage::Deciding { .. }
                            | Stage::Merging { .. }
                            | Stage::Reloading { .. }
                            | Stage::Replying { .. }
                    ),
                    "{context}: {:?}",
                    x.stage()
                );
            }
            if matches!(x.stage(), Stage::Closed | Stage::Ended(_) | Stage::Start) {
                assert_eq!(x.session(), None, "{context}");
            }
            // Nothing is offered but the copy written after the yes, to the device
            // the yes was given to.
            for effect in &effects {
                if let Effect::Serve { peer_key, .. } = effect {
                    assert!(
                        matches!(
                            &before_stage,
                            Stage::Hosting { peer: p, run }
                                if run.step == Step::WriteOffer && p.key == *peer_key
                        ) && matches!(input, Input::CopyWritten { .. }),
                        "{context}"
                    );
                }
                if let Effect::WriteCopy { .. } = effect {
                    assert!(
                        matches!(
                            (&before_stage, &input),
                            (Stage::Asking { .. }, Input::Yes)
                                | (Stage::Entering { .. }, Input::Connect { .. })
                                | (Stage::Reloading { .. }, Input::WindowShows { .. })
                        ),
                        "{context}"
                    );
                }
            }
            // Dismissed leaves nothing running and nothing open.
            if input == Input::Dismissed {
                assert_eq!(*x.stage(), Stage::Closed, "{context}");
                if let Some(op) = machine.running_op() {
                    assert!(
                        effects.contains(&Effect::Cancel { op: op.to_string() }),
                        "{context}"
                    );
                }
            }
            checked += 1;
        }
    }
    assert_eq!(checked, every_stage().len() * every_input().len());
}

/// The dialog closing, at any stage, closes the session once and stops the step
/// running; closing it again does nothing more.
#[test]
fn closing_the_dialog_at_any_stage_ends_everything_once() {
    for (name, mut x) in every_stage() {
        let running = x.running_op().map(str::to_string);
        let session = x.session().map(str::to_string);
        let effects = x.handle(Input::Dismissed);
        let mut expected = Vec::new();
        if let Some(op) = running {
            expected.push(Effect::Cancel { op });
        }
        if let Some(session) = session {
            expected.push(Effect::Close { session });
        }
        assert_eq!(effects, expected, "{name}");
        assert!(x.handle(Input::Dismissed).is_empty(), "{name}");
    }
}
