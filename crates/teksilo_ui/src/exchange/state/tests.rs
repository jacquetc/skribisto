// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Every transition and every exit of the exchange dialog, both roles, and the
//! rules of the module doc walked over every stage and every input.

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

const OFFER: &str = "/scratch/offer.skrib";

/// A host writing the copy it will offer, as `op-offer`.
fn readying() -> Exchange {
    let mut x = Exchange::new();
    assert_eq!(
        x.handle(Input::ShowCode),
        vec![Effect::WriteCopy {
            label: String::new()
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-offer".into()))).is_empty());
    assert_eq!(
        x.session(),
        None,
        "nothing listens before the copy is written"
    );
    x
}

/// A host that showed its code, with the wait running as `op-await`.
fn showing() -> Exchange {
    let mut x = readying();
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-offer".into(),
            path: OFFER.into(),
        }),
        vec![Effect::Prepare]
    );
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

/// A host exchanging, as `op-serve`.
fn serving() -> Exchange {
    let mut x = asking();
    assert_eq!(
        x.handle(Input::Yes),
        vec![Effect::Serve {
            session: "s1".into(),
            peer_key: "ab12".into(),
            offered: OFFER.into(),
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
        peer_copy_size: 2_400_000,
    }
}

const CAME: &str = "/scratch/Novel (Laptop).skrib";

/// A host whose guest waits for the result of a merge.
fn deciding() -> Exchange {
    let mut x = serving();
    assert!(
        x.handle(Input::Served {
            op: "op-serve".into(),
            dto: served(ServeLinkOutcome::Received, LinkRelation::BothChanged, CAME),
        })
        .is_empty(),
        "the session stays open while the other device waits"
    );
    x
}

/// A host that merged, its window showing the merged project: the merged copy is
/// being written as `op-result`.
fn writing_result() -> Exchange {
    let mut x = deciding();
    x.handle(Input::CompareReceived);
    x.handle(Input::MergeStarted);
    assert_eq!(
        x.handle(Input::MergeEnded(MergeEnd::Merged {
            target: "/books/Novel.skrib".into(),
            shown: true,
        })),
        vec![Effect::LookAtWindow]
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
        vec![Effect::Check {
            target: JoinTarget::Typed {
                address: "192.168.1.20:41234".into(),
                code: "abcd efgh jkmn pqrs tvwx".into(),
            }
        }]
    );
    assert_eq!(*x.stage(), Stage::Checking);
    assert_eq!(
        x.handle(Input::Checked(Ok(()))),
        vec![Effect::WriteCopy {
            label: String::new()
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-mine".into()))).is_empty());
    x
}

/// The host a guest reaches.
fn desk() -> Peer {
    Peer {
        label: "Desk".into(),
        known: false,
        known_as: String::new(),
        key: "cd34".into(),
    }
}

/// A guest reaching the host, as `op-reach`, its copy written.
fn reaching() -> Exchange {
    let mut x = writing_mine();
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-mine".into(),
            path: "/scratch/mine.skrib".into(),
        }),
        vec![Effect::Reach {
            target: JoinTarget::Typed {
                address: "192.168.1.20:41234".into(),
                code: "abcd efgh jkmn pqrs tvwx".into(),
            },
            mine: "/scratch/mine.skrib".into(),
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-reach".into()))).is_empty());
    x
}

/// A guest that reached the host: its writer is asked, the session held.
fn confirming() -> Exchange {
    let mut x = reaching();
    assert!(
        x.handle(Input::Reached {
            op: "op-reach".into(),
            session: "link-g".into(),
            peer: desk(),
        })
        .is_empty()
    );
    assert_eq!(
        *x.stage(),
        Stage::Confirming {
            peer: desk(),
            unsent: None
        }
    );
    assert_eq!(x.session(), Some("link-g"));
    x
}

/// A guest exchanging, as `op-join`, its writer having said yes.
fn joining() -> Exchange {
    let mut x = confirming();
    assert_eq!(
        x.handle(Input::Send),
        vec![Effect::Join {
            session: "link-g".into(),
            peer_key: "cd34".into(),
        }]
    );
    assert!(x.handle(Input::Started(Ok("op-join".into()))).is_empty());
    x
}

fn joined(outcome: JoinLinkOutcome, relation: JoinRelation, incoming: &str) -> LinkJoinedDto {
    LinkJoinedDto {
        outcome,
        peer_label: "Desk".into(),
        peer_known: true,
        peer_key: "cd34".into(),
        incoming_path: incoming.into(),
        relation,
        mine_fp: String::new(),
        other_fp: String::new(),
        peer_copy_size: 2_400_000,
    }
}

/// A guest that received a newer version.
fn guest_received() -> Exchange {
    let mut x = joining();
    x.handle(Input::Joined {
        op: "op-join".into(),
        dto: joined(
            JoinLinkOutcome::Received,
            JoinRelation::OtherIsNewer,
            "/scratch/Novel (Desk).skrib",
        ),
    });
    x
}

/// A host whose yes sent nothing, refused with `error` before the other device
/// was taken: asked again, the session open.
fn asked_again(error: &str) -> Exchange {
    let mut x = serving();
    assert!(
        x.handle(Input::Failed {
            op: "op-serve".into(),
            error: error.into(),
            detail: String::new(),
        })
        .is_empty(),
        "nothing is closed"
    );
    x
}

/// A host whose merged project was refused with `error` before the other device
/// was taken back.
fn result_not_sent(error: &str) -> Exchange {
    let mut x = writing_result();
    x.handle(Input::CopyWritten {
        op: "op-result".into(),
        path: "/scratch/merged.skrib".into(),
    });
    x.handle(Input::Started(Ok("op-reply".into())));
    assert!(
        x.handle(Input::Failed {
            op: "op-reply".into(),
            error: error.into(),
            detail: String::new(),
        })
        .is_empty(),
        "nothing is closed"
    );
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
fn the_host_copy_is_written_before_the_code_is_shown() {
    let x = readying();
    assert!(matches!(x.stage(), Stage::Readying { run } if run.step == Step::WriteOffer));
    let x = showing();
    assert_eq!(x.session(), Some("s1"));
    match x.stage() {
        Stage::ShowingCode {
            shown: s,
            wait,
            tried,
        } => {
            assert!(!tried);
            assert_eq!(*s, shown());
            assert_eq!(wait.step, Step::Await);
            assert_eq!(wait.op.as_deref(), Some("op-await"));
        }
        other => panic!("{other:?}"),
    }
}

/// A copy that could not be written refuses before any session opens: nothing
/// listened, nobody was asked.
#[test]
fn a_host_copy_refused_ends_before_anything_listens() {
    let mut x = readying();
    let effects = x.handle(Input::Failed {
        op: "op-offer".into(),
        error: "[shared-copy-source-not-saved]".into(),
        detail: String::new(),
    });
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::WriteOffer,
            ..
        }
    ));
    assert_eq!(x.session(), None);
}

#[test]
fn a_cancel_while_the_host_copy_is_written_sends_nothing_and_opens_nothing() {
    let mut x = readying();
    assert_eq!(
        x.handle(Input::Cancel),
        vec![Effect::Cancel {
            op: "op-offer".into()
        }]
    );
    // Written before the cancel reached it: no session is asked for.
    assert!(
        x.handle(Input::CopyWritten {
            op: "op-offer".into(),
            path: OFFER.into(),
        })
        .is_empty()
    );
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::WriteOffer,
            ..
        }
    ));
    // Cancelled while the session was being opened: it is closed at once.
    let mut x = readying();
    x.handle(Input::CopyWritten {
        op: "op-offer".into(),
        path: OFFER.into(),
    });
    x.handle(Input::Cancel);
    let effects = x.handle(Input::Prepared(Ok(("s1".into(), shown()))));
    assert_eq!(effects, vec![close("s1")]);
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::WriteOffer,
            ..
        }
    ));
    assert_eq!(x.session(), None);
}

#[test]
fn a_session_that_could_not_open_ends_with_its_refusal_and_nothing_to_close() {
    let mut x = readying();
    x.handle(Input::CopyWritten {
        op: "op-offer".into(),
        path: OFFER.into(),
    });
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
    let mut x = readying();
    x.handle(Input::CopyWritten {
        op: "op-offer".into(),
        path: OFFER.into(),
    });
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
    let mut x = readying();
    x.handle(Input::CopyWritten {
        op: "op-offer".into(),
        path: OFFER.into(),
    });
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

/// The device is asked about; the codes are not kept once it came.
#[test]
fn a_device_that_came_is_asked_about_and_the_codes_are_not_kept() {
    let x = asking();
    assert_eq!(
        *x.stage(),
        Stage::Asking {
            peer: peer(),
            unsent: None
        }
    );
    assert_eq!(x.session(), Some("s1"));
    assert!(
        !format!("{x:?}").contains("ABCD"),
        "no code in what is kept"
    );
}

#[test]
fn the_codes_are_never_in_a_debug_text() {
    let x = showing();
    let debug = format!("{x:?}");
    assert!(!debug.contains("ABCD-EFGH"), "{debug}");
    assert!(!debug.contains("modules"), "{debug}");
    assert!(debug.contains("192.168.1.20:41234"));
}

#[test]
fn an_answer_of_another_operation_is_ignored() {
    let mut x = showing();
    for input in [
        Input::PeerCame {
            op: "op-other".into(),
            peer: peer(),
        },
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
fn yes_offers_the_copy_written_to_that_device_and_to_no_other() {
    let x = serving();
    assert!(matches!(
        x.stage(),
        Stage::Hosting { peer: p, run } if *p == peer() && run.step == Step::Serve
    ));
}

#[test]
fn nothing_is_offered_without_the_yes() {
    let mut x = showing();
    assert!(x.handle(Input::Yes).is_empty());
    assert!(matches!(x.stage(), Stage::ShowingCode { .. }));
    let mut x = asking();
    for input in [
        Input::CompareReceived,
        Input::SendMerged,
        Input::SendNothing,
    ] {
        assert!(x.handle(input).is_empty());
        assert!(matches!(x.stage(), Stage::Asking { .. }));
    }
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
    let mut x = serving();
    x.handle(Input::Served {
        op: "op-serve".into(),
        dto: served(ServeLinkOutcome::Received, LinkRelation::OtherIsNewer, CAME),
    });
    assert_eq!(ending(&x).incoming(), Some(CAME));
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
}

#[test]
fn compare_and_decide_hands_the_copy_to_the_comparison_and_waits() {
    let mut x = deciding();
    assert_eq!(
        x.handle(Input::CompareReceived),
        vec![Effect::Review {
            incoming: CAME.into(),
            from: "Laptop".into()
        }]
    );
    assert!(matches!(x.stage(), Stage::Deciding { .. }));
    assert_eq!(x.session(), Some("s1"));
}

#[test]
fn send_nothing_back_replies_with_nothing_and_says_the_two_stay_apart() {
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
            merged: false,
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
    // Entering Reloading asks the window to look at once: it may show it already.
    assert_eq!(
        x.handle(Input::MergeEnded(MergeEnd::Merged {
            target: "/books/Novel.skrib".into(),
            shown: true,
        })),
        vec![Effect::LookAtWindow]
    );
    assert!(matches!(x.stage(), Stage::Reloading { .. }));
    assert!(
        x.handle(Input::WindowShows {
            path: "/books/Other.skrib".into()
        })
        .is_empty()
    );
    let mut x = writing_result();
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
            merged: true,
            ..
        }
    ));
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
    // Nothing can be sent from it, nor compared again; nothing sent stays possible.
    assert!(x.handle(Input::SendMerged).is_empty());
    assert!(x.handle(Input::CompareReceived).is_empty());
    assert_eq!(
        x.handle(Input::SendNothing),
        vec![Effect::Reply {
            session: "s1".into(),
            result: String::new()
        }]
    );
    x.handle(Input::Started(Ok("op-reply".into())));
    x.handle(Input::Replied {
        op: "op-reply".into(),
        dto: LinkRepliedDto {
            outcome: ReplyLinkOutcome::NothingSent,
        },
    });
    // The ending says the merge is here.
    assert!(matches!(
        ending(&x),
        Ending::Replied {
            outcome: ReplyLinkOutcome::NothingSent,
            merged: true,
            ..
        }
    ));
}

/// After a merge whose sending did not happen, the merged project can be sent
/// again, and the comparison is not offered against the merged project.
#[test]
fn after_a_merge_the_merged_project_can_be_sent_again() {
    // The writing failed.
    let mut x = writing_result();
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
    assert!(x.handle(Input::CompareReceived).is_empty());
    assert_eq!(
        x.handle(Input::SendMerged),
        vec![Effect::WriteCopy {
            label: "Laptop".into()
        }]
    );
    assert!(
        matches!(x.stage(), Stage::Replying { run, with_result: true, merged: true, .. } if run.step == Step::WriteResult)
    );
    // The writing was cancelled.
    let mut x = writing_result();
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
            merged: true,
            note: Some(DecideNote::ResultCancelled),
            ..
        }
    ));
    assert_eq!(
        x.handle(Input::SendMerged),
        vec![Effect::WriteCopy {
            label: "Laptop".into()
        }]
    );
    // Written before the cancel reached it: nothing is sent, asked again.
    let mut x = writing_result();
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
            merged: true,
            note: Some(DecideNote::ResultCancelled),
            ..
        }
    ));
    // Before any merge, nothing merged can be sent.
    let mut x = deciding();
    assert!(x.handle(Input::SendMerged).is_empty());
}

/// Every way out after a merge says the merge is in this project.
#[test]
fn every_ending_after_a_merge_says_the_merge_is_here() {
    let mut x = writing_result();
    x.handle(Input::CopyWritten {
        op: "op-result".into(),
        path: "/scratch/result.skrib".into(),
    });
    x.handle(Input::Started(Ok("op-reply".into())));
    let mut failed = x.clone();
    failed.handle(Input::Failed {
        op: "op-reply".into(),
        error: "[link-peer-gone]".into(),
        detail: String::new(),
    });
    assert!(ending(&failed).merged());
    assert_eq!(ending(&failed).incoming(), None);
    let mut cancelled = x.clone();
    cancelled.handle(Input::Cancel);
    cancelled.handle(Input::Cancelled {
        op: "op-reply".into(),
    });
    assert!(ending(&cancelled).merged());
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
            merged: false,
            ..
        }
    ));
    assert_eq!(ending(&x).incoming(), Some(CAME));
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
    let mut x = Exchange::new();
    x.handle(Input::ShowCode);
    assert!(x.handle(Input::Cancel).is_empty());
    assert_eq!(
        x.handle(Input::Started(Ok("op-offer".into()))),
        vec![Effect::Cancel {
            op: "op-offer".into()
        }]
    );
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
fn a_new_code_after_an_ending_writes_the_copy_again_then_opens_a_new_session() {
    let mut x = asking();
    x.handle(Input::No);
    assert_eq!(
        x.handle(Input::Again),
        vec![Effect::WriteCopy {
            label: String::new()
        }]
    );
    x.handle(Input::Started(Ok("op-offer-2".into())));
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-offer-2".into(),
            path: OFFER.into(),
        }),
        vec![Effect::Prepare]
    );
    assert_eq!(
        x.handle(Input::Prepared(Ok(("s2".into(), shown())))),
        vec![Effect::Await {
            session: "s2".into()
        }]
    );
    assert_eq!(x.session(), Some("s2"));
}

// ── a copy that came ─────────────────────────────────────────────────────────

/// The copy that came goes to the comparison; the dialog goes once it started.
#[test]
fn the_copy_that_came_goes_to_the_comparison_and_the_dialog_closes_once_it_started() {
    let mut x = guest_received();
    assert_eq!(
        x.handle(Input::CompareReceived),
        vec![Effect::Compare {
            incoming: "/scratch/Novel (Desk).skrib".into(),
            from: "Desk".into()
        }]
    );
    assert!(matches!(x.stage(), Stage::Comparing { .. }));
    assert_eq!(x.handle(Input::CompareStarted), vec![Effect::Dismiss]);
    assert!(matches!(x.stage(), Stage::HandedOver { .. }));
    assert!(!x.is_live());
}

/// Closing, or starting again, from an ending that holds a copy that came asks
/// first; the question can go back, compare, or leave.
#[test]
fn leaving_a_copy_that_came_asks_first() {
    let mut x = guest_received();
    let held = ending(&x).clone();
    assert!(x.handle(Input::Close).is_empty());
    assert_eq!(
        *x.stage(),
        Stage::ConfirmLeave {
            ending: held.clone(),
            then: Leave::Close
        }
    );
    assert!(x.handle(Input::Back).is_empty());
    assert_eq!(*x.stage(), Stage::Ended(held.clone()));
    x.handle(Input::Close);
    assert_eq!(
        x.handle(Input::Leave),
        vec![
            Effect::Release {
                incoming: "/scratch/Novel (Desk).skrib".into()
            },
            Effect::Dismiss
        ]
    );
    assert_eq!(*x.stage(), Stage::Closed);
    // Compare from the question.
    let mut x = guest_received();
    x.handle(Input::Close);
    assert_eq!(
        x.handle(Input::CompareReceived),
        vec![Effect::Compare {
            incoming: "/scratch/Novel (Desk).skrib".into(),
            from: "Desk".into()
        }]
    );
    // An ending with nothing that came closes at once.
    let mut x = asking();
    x.handle(Input::No);
    assert_eq!(x.handle(Input::Close), vec![Effect::Dismiss]);
    // Starting again over a copy that came asks too (a reply that failed keeps it).
    let mut x = deciding();
    x.handle(Input::SendNothing);
    x.handle(Input::Started(Ok("op-reply".into())));
    x.handle(Input::Failed {
        op: "op-reply".into(),
        error: "[link-peer-gone]".into(),
        detail: String::new(),
    });
    assert!(x.handle(Input::Again).is_empty());
    assert!(matches!(
        x.stage(),
        Stage::ConfirmLeave {
            then: Leave::Again,
            ..
        }
    ));
    // The copy is let go first, then the new copy is written: a new exchange
    // gets a scratch folder of its own.
    assert_eq!(
        x.handle(Input::Leave),
        vec![
            Effect::Release {
                incoming: "/scratch/Novel (Laptop).skrib".into()
            },
            Effect::WriteCopy {
                label: String::new()
            }
        ]
    );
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

/// An address and a code that do not read are refused before a copy of the
/// project is written.
#[test]
fn what_does_not_read_is_refused_before_anything_is_written() {
    let mut x = entering();
    x.handle(Input::Connect {
        address: "not an address".into(),
        code: "x".into(),
    });
    let effects = x.handle(Input::Checked(Err("[link-not-a-code]".into())));
    assert!(effects.is_empty(), "{effects:?}");
    assert!(matches!(
        ending(&x),
        Ending::Refused { step: Step::Join, error, .. } if error == "[link-not-a-code]"
    ));
    // Try again gives back what was typed.
    x.handle(Input::Again);
    assert_eq!(
        *x.stage(),
        Stage::Entering {
            address: "not an address".into(),
            code: "x".into()
        }
    );
}

#[test]
fn a_pasted_code_is_given_whole() {
    let mut x = entering();
    x.handle(Input::Connect {
        address: " Skribisto-Link:1?a=192.168.1.20&p=4&k=X&n=D ".into(),
        code: String::new(),
    });
    assert_eq!(
        x.handle(Input::Checked(Ok(()))),
        vec![Effect::WriteCopy {
            label: String::new()
        }]
    );
    x.handle(Input::Started(Ok("op-mine".into())));
    assert_eq!(
        x.handle(Input::CopyWritten {
            op: "op-mine".into(),
            path: "/m".into(),
        }),
        vec![Effect::Reach {
            target: JoinTarget::Payload("Skribisto-Link:1?a=192.168.1.20&p=4&k=X&n=D".into()),
            mine: "/m".into(),
        }]
    );
}

#[test]
fn joining_ends_with_the_answer_holds_no_session_and_forgets_the_code() {
    let x = guest_received();
    assert_eq!(ending(&x).role(), Role::Guest);
    assert_eq!(ending(&x).incoming(), Some("/scratch/Novel (Desk).skrib"));
    assert_eq!(ending(&x).peer().map(|p| p.label.as_str()), Some("Desk"));
    assert!(
        !format!("{x:?}").contains("abcd efgh"),
        "the code is not kept"
    );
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
            taken: false,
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

/// Once the join reports it waits for the result of a merge, the host has taken
/// this device's version; a failure after that says so. Before, it does not.
#[test]
fn a_failure_after_the_host_took_this_version_says_so() {
    for (percent, taken) in [(60.0, false), (JOIN_WAITS_FOR_MERGE_AT, true)] {
        let mut x = joining();
        x.handle(Input::Progress {
            op: "op-join".into(),
            phase: Some(Phase::Waiting),
            percent,
        });
        x.handle(Input::Failed {
            op: "op-join".into(),
            error: "[link-timed-out]".into(),
            detail: String::new(),
        });
        assert!(
            matches!(ending(&x), Ending::Refused { taken: t, .. } if *t == taken),
            "{percent}"
        );
    }
    // Receiving the result is not waiting for it: still taken from before.
    let mut x = joining();
    x.handle(Input::Progress {
        op: "op-join".into(),
        phase: Some(Phase::Receiving),
        percent: 80.0,
    });
    x.handle(Input::Failed {
        op: "op-join".into(),
        error: "[link-peer-gone]".into(),
        detail: String::new(),
    });
    assert!(matches!(ending(&x), Ending::Refused { taken: false, .. }));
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
    // Anything else typed in both fields is read before anything is written.
    assert!(may_connect("skribisto", "code"));
}

// ── nothing sent, the other device still waits ───────────────────────────────

/// The serve refusals the backend raises before it takes the other device (its
/// copy changed or does not read, or the device named is not the one that came):
/// the session stays open, the writer is asked again and told why, and a new
/// yes writes the copy again before it is offered.
#[test]
fn a_yes_that_sent_nothing_asks_again_and_writes_the_copy_again() {
    for tag in SERVE_STILL_WAITS {
        let error = format!("{tag} /scratch/offer.skrib");
        let mut x = asked_again(&error);
        assert_eq!(
            *x.stage(),
            Stage::Asking {
                peer: peer(),
                unsent: Some(error.clone())
            },
            "{tag}"
        );
        assert_eq!(x.session(), Some("s1"), "{tag}");
        assert_eq!(
            x.handle(Input::Yes),
            vec![Effect::WriteCopy {
                label: "Laptop".into()
            }],
            "{tag}: written again"
        );
        x.handle(Input::Started(Ok("op-offer".into())));
        assert_eq!(
            x.handle(Input::CopyWritten {
                op: "op-offer".into(),
                path: "/scratch/offer 2.skrib".into(),
            }),
            vec![Effect::Serve {
                session: "s1".into(),
                peer_key: "ab12".into(),
                offered: "/scratch/offer 2.skrib".into(),
            }],
            "{tag}: the new copy, to the same device"
        );
        // A no after a yes that sent nothing still closes and says no.
        let mut no = asked_again(&error);
        assert_eq!(no.handle(Input::No), vec![close("s1")], "{tag}");
    }
}

/// Every other failure of a serve ends the exchange and closes the session.
#[test]
fn a_serve_failure_after_the_device_was_taken_ends() {
    for error in [
        "[link-peer-gone]",
        "[link-timed-out]",
        "[link-local-error]: disk",
        "[link-session-closed]",
        "[link-transfer-damaged]",
        "[link-receipt-unconfirmed]",
        "[link-wrong-step] s1",
    ] {
        let mut x = serving();
        let effects = x.handle(Input::Failed {
            op: "op-serve".into(),
            error: error.into(),
            detail: String::new(),
        });
        assert_eq!(effects, vec![close("s1")], "{error}");
        assert!(
            matches!(x.stage(), Stage::Ended(Ending::Refused { .. })),
            "{error}"
        );
    }
}

/// Writing the copy again fails, or is cancelled: the first is said with the
/// other device still waiting; the second ends the exchange as a cancel of it.
#[test]
fn writing_the_copy_again_fails_or_is_cancelled() {
    let mut x = asked_again("[link-copy-unreadable] /scratch/offer.skrib");
    x.handle(Input::Yes);
    x.handle(Input::Started(Ok("op-offer".into())));
    assert!(
        x.handle(Input::Failed {
            op: "op-offer".into(),
            error: "disk full".into(),
            detail: String::new(),
        })
        .is_empty()
    );
    assert!(matches!(
        x.stage(),
        Stage::Asking {
            unsent: Some(e),
            ..
        } if e == "disk full"
    ));
    x.handle(Input::Yes);
    x.handle(Input::Started(Ok("op-offer-2".into())));
    x.handle(Input::Cancel);
    let effects = x.handle(Input::Cancelled {
        op: "op-offer-2".into(),
    });
    assert_eq!(effects, vec![close("s1")]);
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::Serve,
            ..
        }
    ));
}

/// The reply refusals raised before the other device is taken back (the merged
/// project changed, does not read, or is of another project): back to the
/// decision with the merge kept and *Send the merged project* offered again.
#[test]
fn a_merged_project_that_was_not_sent_can_be_sent_again() {
    for tag in REPLY_STILL_WAITS {
        let error = format!("{tag} /scratch/merged.skrib");
        let mut x = result_not_sent(&error);
        assert!(
            matches!(
                x.stage(),
                Stage::Deciding {
                    merged: true,
                    note: Some(DecideNote::ResultNotSent { error: e }),
                    ..
                } if *e == error
            ),
            "{tag}: {:?}",
            x.stage()
        );
        assert_eq!(x.session(), Some("s1"), "{tag}");
        assert_eq!(
            x.handle(Input::SendMerged),
            vec![Effect::WriteCopy {
                label: "Laptop".into()
            }],
            "{tag}"
        );
    }
    // Any other failure of the reply ends it.
    let mut x = writing_result();
    x.handle(Input::CopyWritten {
        op: "op-result".into(),
        path: "/scratch/merged.skrib".into(),
    });
    x.handle(Input::Started(Ok("op-reply".into())));
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-reply".into(),
            error: "[link-peer-gone]".into(),
            detail: String::new(),
        }),
        vec![close("s1")]
    );
}

/// `still_waits` is exactly the backend's list, by step.
#[test]
fn only_these_failures_leave_the_other_device_waiting() {
    for tag in super::super::wording::LINK_TAGS {
        let error = format!("{tag} x");
        assert_eq!(
            still_waits(Step::Serve, &error),
            SERVE_STILL_WAITS.contains(&tag),
            "serve {tag}"
        );
        assert_eq!(
            still_waits(Step::Reply, &error),
            REPLY_STILL_WAITS.contains(&tag),
            "reply {tag}"
        );
        assert_eq!(
            still_waits(Step::Join, &error),
            JOIN_STILL_WAITS.contains(&tag),
            "join {tag}"
        );
        for step in [Step::Reach, Step::Await, Step::WriteOffer, Step::Prepare] {
            assert!(!still_waits(step, &error), "{step:?} {tag}");
        }
    }
}

// ── the comparison of what came ──────────────────────────────────────────────

/// *Compare and decide…* on an ending keeps the dialog until the comparison has
/// started; then the dialog goes and the ending is kept for when it opens again.
#[test]
fn the_dialog_goes_only_once_the_comparison_has_started() {
    let mut x = guest_received();
    let came = ending(&x).clone();
    assert_eq!(
        x.handle(Input::CompareReceived),
        vec![Effect::Compare {
            incoming: "/scratch/Novel (Desk).skrib".into(),
            from: "Desk".into(),
        }]
    );
    assert_eq!(
        *x.stage(),
        Stage::Comparing {
            ending: came.clone()
        }
    );
    assert_eq!(x.handle(Input::CompareStarted), vec![Effect::Dismiss]);
    assert_eq!(
        *x.stage(),
        Stage::HandedOver {
            ending: came.clone()
        }
    );
    assert_eq!(x.unleft(), Some(&came), "kept for the next opening");
    // Its dismissal, after, changes nothing.
    assert!(x.handle(Input::Dismissed).is_empty());
    assert_eq!(x.unleft(), Some(&came));
}

/// A comparison that does not start is said on the ending, which stays.
#[test]
fn a_comparison_that_did_not_start_is_said_on_the_ending() {
    let mut x = guest_received();
    let came = ending(&x).clone();
    x.handle(Input::CompareReceived);
    assert!(
        x.handle(Input::CompareRefused("Save the project first.".into()))
            .is_empty()
    );
    assert_eq!(*x.stage(), Stage::Ended(came));
    assert_eq!(x.ended_note(), Some("Save the project first."));
    // Trying again clears it.
    x.handle(Input::CompareReceived);
    assert_eq!(x.ended_note(), None);
    // From the decision, it is a note there, and the session stays.
    let mut d = deciding();
    d.handle(Input::CompareRefused("Save the project first.".into()));
    assert!(matches!(
        d.stage(),
        Stage::Deciding {
            note: Some(DecideNote::NotCompared { why }),
            ..
        } if why == "Save the project first."
    ));
    assert_eq!(d.session(), Some("s1"));
}

/// The machine a new dialog installs on an ending not left (`Exchange::showing`)
/// hears that its copy was used like the one that handed it over: the card stops
/// offering it, and its folder is let go. Shown again, or being left, alike.
#[test]
fn a_copy_used_while_its_ending_is_shown_again_is_let_go() {
    let came = ending(&guest_received()).clone();
    let path = came.incoming().unwrap().to_string();
    let mut shown = Exchange::showing(came.clone());
    assert_eq!(
        shown.handle(Input::ReceivedUsed { path: path.clone() }),
        vec![Effect::Release {
            incoming: path.clone()
        }]
    );
    assert_eq!(*shown.stage(), Stage::Ended(came.without_incoming()));
    assert_eq!(shown.unleft(), None);
    assert_eq!(shown.handle(Input::Close), vec![Effect::Dismiss]);
    let mut leaving = Exchange::showing(came.clone());
    leaving.handle(Input::Close);
    assert_eq!(
        leaving.handle(Input::ReceivedUsed { path: path.clone() }),
        vec![Effect::Release { incoming: path }]
    );
    assert_eq!(*leaving.stage(), Stage::Ended(came.without_incoming()));
    // On the decision, a use never lets the folder go: the reply is written there.
    let mut d = deciding();
    assert!(
        d.handle(Input::ReceivedUsed { path: CAME.into() })
            .is_empty()
    );
    assert!(matches!(d.stage(), Stage::Deciding { .. }));
}

/// The copy that came is no longer there when it is to be compared: the ending
/// comes back without it, and says so.
#[test]
fn a_copy_that_is_gone_is_said_and_no_longer_offered() {
    let mut x = guest_received();
    let came = ending(&x).clone();
    x.handle(Input::CompareReceived);
    assert!(x.handle(Input::CopyGone).is_empty());
    assert_eq!(*x.stage(), Stage::Ended(came.without_incoming()));
    assert_eq!(x.ended_note(), Some(COPY_GONE));
    assert_eq!(x.unleft(), None);
    // Closing then asks nothing: nothing is left to leave.
    assert_eq!(x.handle(Input::Close), vec![Effect::Dismiss]);
}

/// The ending kept after the comparison started: shown again until its copy is
/// used or left, then let go.
#[test]
fn a_copy_that_came_is_let_go_once_used_or_left() {
    let mut x = guest_received();
    x.handle(Input::CompareReceived);
    x.handle(Input::CompareStarted);
    let came = x.unleft().cloned().unwrap();
    // Another copy's use changes nothing.
    assert!(
        x.handle(Input::ReceivedUsed { path: "/z".into() })
            .is_empty()
    );
    assert_eq!(
        x.handle(Input::ReceivedUsed {
            path: "/scratch/Novel (Desk).skrib".into()
        }),
        vec![Effect::Release {
            incoming: "/scratch/Novel (Desk).skrib".into()
        }]
    );
    assert_eq!(x.unleft(), None);
    // Shown again, then left: let go.
    let mut again = Exchange::showing(came);
    again.handle(Input::Close);
    assert_eq!(
        again.handle(Input::Leave),
        vec![
            Effect::Release {
                incoming: "/scratch/Novel (Desk).skrib".into()
            },
            Effect::Dismiss
        ]
    );
    assert_eq!(again.unleft(), None);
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
    let mut merged_deciding = writing_result();
    merged_deciding.handle(Input::Cancel);
    merged_deciding.handle(Input::Cancelled {
        op: "op-result".into(),
    });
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
    let mut confirm = guest_received();
    confirm.handle(Input::Close);
    let mut closed = asking();
    closed.handle(Input::Dismissed);
    let mut cancelling = serving();
    cancelling.handle(Input::Cancel);
    let mut checking = entering();
    checking.handle(Input::Connect {
        address: "192.168.1.20:41234".into(),
        code: "ABCD".into(),
    });
    let asked_again = asked_again("[link-copy-changed] /scratch/offer.skrib");
    let mut rewriting = asked_again.clone();
    rewriting.handle(Input::Yes);
    rewriting.handle(Input::Started(Ok("op-offer".into())));
    let mut comparing = guest_received();
    comparing.handle(Input::CompareReceived);
    let mut not_compared = comparing.clone();
    not_compared.handle(Input::CompareRefused("not saved".into()));
    let mut handed = comparing.clone();
    handed.handle(Input::CompareStarted);
    let shown_again = Exchange::showing(ending(&guest_received()).clone());
    let mut confirming_again = joining();
    // The one failure of a join that still asks the writer again.
    confirming_again.handle(Input::Failed {
        op: "op-join".into(),
        error: "[link-not-confirmed] \"link-g\"".into(),
        detail: String::new(),
    });
    assert!(
        matches!(
            confirming_again.stage(),
            Stage::Confirming {
                unsent: Some(_),
                ..
            }
        ),
        "{:?}",
        confirming_again.stage()
    );
    let mut rewriting_mine = confirming_again.clone();
    rewriting_mine.handle(Input::Send);
    rewriting_mine.handle(Input::Started(Ok("op-join".into())));
    let mut withheld = confirming();
    withheld.handle(Input::DontSend);
    vec![
        ("start", Exchange::new()),
        ("readying", readying()),
        ("showing", showing()),
        ("asking", asking()),
        ("asked again", asked_again),
        ("rewriting offer", rewriting),
        ("serving", serving()),
        ("cancelling", cancelling),
        ("deciding", deciding()),
        ("merging", merging),
        ("reloading", reloading),
        ("writing result", writing_result()),
        ("merged deciding", merged_deciding),
        ("replying", replying),
        ("entering", entering()),
        ("checking", checking),
        ("writing mine", writing_mine()),
        ("reaching", reaching()),
        ("confirming", confirming()),
        ("confirming again", confirming_again.clone()),
        ("asked again, then yes", rewriting_mine),
        ("withheld", withheld),
        ("joining", joining()),
        ("ended host", ended_host),
        ("ended guest", ended_guest),
        ("received", guest_received()),
        ("comparing", comparing),
        ("not compared", not_compared),
        ("handed over", handed),
        ("shown again", shown_again),
        (
            "result not sent",
            result_not_sent("[link-other-project] /r"),
        ),
        ("confirm leave", confirm),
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
        Input::Close,
        Input::Leave,
        Input::Dismissed,
        Input::CompareReceived,
        Input::SendMerged,
        Input::SendNothing,
        Input::Again,
        Input::Connect {
            address: "192.168.1.20:41234".into(),
            code: "ABCD".into(),
        },
        Input::Checked(Ok(())),
        Input::Checked(Err("[link-not-a-code]".into())),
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
        Input::CompareStarted,
        Input::CompareRefused("not saved".into()),
        Input::CopyGone,
        Input::ReceivedUsed {
            path: "/scratch/Novel (Desk).skrib".into(),
        },
        Input::ReceivedUsed { path: "/z".into() },
        Input::Send,
        Input::DontSend,
    ];
    for op in [
        "op-offer",
        "op-await",
        "op-serve",
        "op-result",
        "op-reply",
        "op-mine",
        "op-reach",
        "op-join",
        "op-other",
    ] {
        let op = op.to_string();
        inputs.extend([
            Input::Progress {
                op: op.clone(),
                phase: Some(Phase::Waiting),
                percent: 70.0,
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
            Input::Failed {
                op: op.clone(),
                error: "[link-copy-changed] /c".into(),
                detail: String::new(),
            },
            Input::Failed {
                op: op.clone(),
                error: "[link-other-project] /c".into(),
                detail: String::new(),
            },
            Input::Cancelled { op: op.clone() },
            Input::Reached {
                op: op.clone(),
                session: "link-g9".into(),
                peer: desk(),
            },
        ]);
    }
    inputs
}

/// The session is closed on every way out, once; a session is held only by a
/// stage that shows it; nothing is offered but after a yes, to that device, and
/// no copy is written but where one is asked for; a closed dialog holds nothing.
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
                    Effect::Close { session } | Effect::Withhold { session } => {
                        Some(session.clone())
                    }
                    _ => None,
                })
                .collect();
            let context = format!("{name} + {input:?} → {effects:?}");
            let unseen =
                matches!(input, Input::Prepared(Ok(_))) && closes == vec!["s9".to_string()];
            match (&before_session, x.session()) {
                (Some(s), None) => assert_eq!(closes, vec![s.clone()], "{context}"),
                (Some(s), Some(after)) => {
                    assert_eq!(after, s, "{context}");
                    assert!(closes.is_empty() || unseen, "{context}");
                }
                (None, None) => assert!(closes.is_empty() || unseen, "{context}"),
                (None, Some(_)) => {
                    assert!(
                        matches!(input, Input::Prepared(Ok(_)) | Input::Reached { .. }),
                        "{context}"
                    )
                }
            }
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
                            | Stage::Confirming { .. }
                            | Stage::Joining { peer: Some(_), .. }
                    ),
                    "{context}: {:?}",
                    x.stage()
                );
            }
            if matches!(
                x.stage(),
                Stage::Closed
                    | Stage::Ended(_)
                    | Stage::Start
                    | Stage::ConfirmLeave { .. }
                    | Stage::Comparing { .. }
            ) {
                assert_eq!(x.session(), None, "{context}");
            }
            // The dialog goes only once the comparison has started, never with it.
            assert!(
                !(effects.contains(&Effect::Dismiss)
                    && effects.iter().any(|e| matches!(e, Effect::Compare { .. }))),
                "{context}"
            );
            for effect in &effects {
                if let Effect::Serve { peer_key, .. } = effect {
                    // After the yes to that device: at once, or once its copy is
                    // written again after a yes that sent nothing.
                    assert!(
                        (matches!(&before_stage, Stage::Asking { peer: p, .. } if p.key == *peer_key)
                            && input == Input::Yes)
                            || (matches!(&before_stage, Stage::Hosting { peer: p, run } if p.key == *peer_key && run.step == Step::WriteOffer)
                                && matches!(input, Input::CopyWritten { .. })),
                        "{context}"
                    );
                }
                if let Effect::Join { peer_key, .. } = effect {
                    // After the guest's yes to that host: at once, or once its copy
                    // is written again after a yes that sent nothing.
                    assert!(
                        (matches!(&before_stage, Stage::Confirming { peer: p, .. } if p.key == *peer_key)
                            && input == Input::Send)
                            || (matches!(&before_stage, Stage::Joining { peer: Some(p), run } if p.key == *peer_key && run.step == Step::WriteMine)
                                && matches!(input, Input::CopyWritten { .. })),
                        "{context}"
                    );
                }
                if let Effect::Release { .. } = effect {
                    assert!(
                        matches!(
                            input,
                            Input::Leave | Input::Dismissed | Input::ReceivedUsed { .. }
                        ),
                        "{context}"
                    );
                }
                if let Effect::WriteCopy { .. } = effect {
                    assert!(
                        matches!(
                            (&before_stage, &input),
                            (Stage::Start, Input::ShowCode)
                                | (Stage::Ended(_), Input::Again)
                                | (Stage::ConfirmLeave { .. }, Input::Leave)
                                | (Stage::Checking, Input::Checked(Ok(())))
                                | (Stage::Reloading { .. }, Input::WindowShows { .. })
                                | (Stage::Deciding { merged: true, .. }, Input::SendMerged)
                                | (
                                    Stage::Asking {
                                        unsent: Some(_),
                                        ..
                                    },
                                    Input::Yes
                                )
                                | (
                                    Stage::Confirming {
                                        unsent: Some(_),
                                        ..
                                    },
                                    Input::Send
                                )
                        ),
                        "{context}"
                    );
                }
                if let Effect::Review { .. } = effect {
                    assert!(
                        matches!(&before_stage, Stage::Deciding { merged: false, .. }),
                        "{context}"
                    );
                }
            }
            if input == Input::Dismissed {
                // Closed; or, with the copy handed to the comparison, still
                // handed over (the comparison goes on).
                if matches!(
                    before_stage,
                    Stage::Comparing { .. } | Stage::HandedOver { .. }
                ) {
                    assert!(matches!(x.stage(), Stage::HandedOver { .. }), "{context}");
                } else {
                    assert_eq!(*x.stage(), Stage::Closed, "{context}");
                }
                // A running step is asked to stop; a reach, whose session may come
                // all the same, is abandoned (stopped, and its session closed).
                if let Some(run) = machine.running()
                    && let Some(op) = run.op.clone()
                {
                    let stopped = if run.step == Step::Reach {
                        Effect::Abandon { op }
                    } else {
                        Effect::Cancel { op }
                    };
                    assert!(effects.contains(&stopped), "{context}");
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
        let left = match x.stage() {
            Stage::Ended(e) | Stage::ConfirmLeave { ending: e, .. } => {
                e.incoming().map(str::to_string)
            }
            _ => None,
        };
        let reaching = x.running().is_some_and(|r| r.step == Step::Reach);
        let effects = x.handle(Input::Dismissed);
        let mut expected = Vec::new();
        if let Some(op) = running {
            expected.push(if reaching {
                Effect::Abandon { op }
            } else {
                Effect::Cancel { op }
            });
        }
        if let Some(session) = session {
            expected.push(Effect::Close { session });
        }
        // Closed by its window: a copy that came is left with it.
        if let Some(incoming) = left {
            expected.push(Effect::Release { incoming });
        }
        assert_eq!(effects, expected, "{name}");
        assert!(x.handle(Input::Dismissed).is_empty(), "{name}");
        assert!(!x.is_live(), "{name}");
    }
}

// ── the guest's yes ──────────────────────────────────────────────────────────

/// The guest's no closes the session it holds (which tells the host no), ends
/// with the no, says whether the host was told once close_link has said, and
/// keeps the fields for a try again.
#[test]
fn the_guests_no_closes_its_session_and_keeps_the_fields() {
    for told in [true, false] {
        let mut x = confirming();
        assert_eq!(
            x.handle(Input::DontSend),
            vec![Effect::Withhold {
                session: "link-g".into()
            }]
        );
        assert_eq!(
            ending(&x),
            &Ending::Withheld {
                peer: desk(),
                told: None
            }
        );
        assert!(x.handle(Input::Withheld { told }).is_empty());
        assert_eq!(
            ending(&x),
            &Ending::Withheld {
                peer: desk(),
                told: Some(told)
            }
        );
        // Said once.
        x.handle(Input::Withheld { told: !told });
        assert_eq!(
            ending(&x),
            &Ending::Withheld {
                peer: desk(),
                told: Some(told)
            }
        );
    }
    let mut x = confirming();
    x.handle(Input::DontSend);
    assert_eq!(ending(&x).role(), Role::Guest);
    assert_eq!(x.session(), None);
    assert!(super::super::view::offers_again(ending(&x)));
    x.handle(Input::Again);
    assert_eq!(
        *x.stage(),
        Stage::Entering {
            address: "192.168.1.20:41234".into(),
            code: "abcd efgh jkmn pqrs tvwx".into()
        }
    );
}

/// Nothing is offered before the yes: the reach answers with the host, and only
/// Send starts the exchange, for that host's key.
#[test]
fn nothing_is_offered_before_the_guests_yes() {
    let mut x = reaching();
    // Neither answer means anything before the host is reached.
    assert!(x.handle(Input::Send).is_empty());
    assert!(x.handle(Input::DontSend).is_empty());
    assert!(matches!(x.stage(), Stage::Joining { run, peer: None } if run.step == Step::Reach));
    let x = joining();
    assert!(
        matches!(x.stage(), Stage::Joining { run, peer: Some(p) } if run.step == Step::Join && *p == desk())
    );
}

/// The dialog closed while the guest's writer decides: the session is closed,
/// which tells the host no.
#[test]
fn closing_the_dialog_while_the_guest_decides_closes_its_session() {
    let mut x = confirming();
    assert_eq!(
        x.handle(Input::Dismissed),
        vec![Effect::Close {
            session: "link-g".into()
        }]
    );
    assert_eq!(*x.stage(), Stage::Closed);
}

/// A reach cancelled while it ran: when it answers anyway, its session is closed
/// at once and the ending is a cancel.
#[test]
fn a_reach_answered_after_its_cancel_is_closed_at_once() {
    let mut x = reaching();
    assert_eq!(
        x.handle(Input::Cancel),
        vec![Effect::Cancel {
            op: "op-reach".into()
        }]
    );
    let effects = x.handle(Input::Reached {
        op: "op-reach".into(),
        session: "link-g".into(),
        peer: desk(),
    });
    assert_eq!(
        effects,
        vec![Effect::Close {
            session: "link-g".into()
        }]
    );
    assert!(matches!(
        ending(&x),
        Ending::Cancelled {
            step: Step::Reach,
            ..
        }
    ));
    assert_eq!(x.session(), None);
}

/// A yes that sent nothing (the key was not the host's reached): the writer is
/// asked again, the session kept, and the next yes is said again.
#[test]
fn a_join_that_sent_nothing_asks_again() {
    use frontend::link_management::NOT_CONFIRMED_TAG;
    let mut x = joining();
    let error = format!("{NOT_CONFIRMED_TAG} \"link-g\"");
    assert!(
        x.handle(Input::Failed {
            op: "op-join".into(),
            error: error.clone(),
            detail: error.clone(),
        })
        .is_empty(),
        "nothing closed"
    );
    assert_eq!(
        *x.stage(),
        Stage::Confirming {
            peer: desk(),
            unsent: Some(error)
        }
    );
    assert_eq!(
        x.handle(Input::Send),
        vec![Effect::Join {
            session: "link-g".into(),
            peer_key: "cd34".into(),
        }]
    );
    // Any other failure of the join ends the exchange, the session closed.
    let mut x = joining();
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-join".into(),
            error: "[link-peer-gone]".into(),
            detail: String::new(),
        }),
        vec![Effect::Close {
            session: "link-g".into()
        }]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused {
            step: Step::Join,
            peer: Some(_),
            ..
        }
    ));
}

/// The host's wait says when a device is in and its writer decides.
#[test]
fn the_hosts_wait_says_when_the_guest_decides() {
    let mut x = showing();
    let op = x.running_op().unwrap().to_string();
    x.handle(Input::Progress {
        op,
        phase: Phase::of(frontend::link_management::linking::PHASE_PEER_DECIDING),
        percent: 20.0,
    });
    assert_eq!(x.running().unwrap().phase, Phase::PeerDeciding);
}

/// The size the other device announced is kept with an ending that holds what
/// came, and not with one that holds nothing.
#[test]
fn the_size_of_what_came_is_kept_with_its_ending() {
    let x = guest_received();
    assert_eq!(ending(&x).incoming_size(), Some(2_400_000));
    assert_eq!(ending(&x).without_incoming().incoming_size(), None);
}

/// The guest's session ended on its own while its writer decided: the card is
/// taken down for an ending that says why, the session let go; an end of another
/// session is not this one's.
#[test]
fn a_guest_session_that_ends_on_its_own_ends_the_question() {
    let mut x = confirming();
    let other = "[link-session-closed] \"link-other\"".to_string();
    assert!(
        x.handle(Input::GuestEnded {
            session: "link-other".into(),
            error: other,
        })
        .is_empty()
    );
    assert!(matches!(x.stage(), Stage::Confirming { .. }));
    let said = "[link-session-closed] \"link-g\"".to_string();
    assert_eq!(
        x.handle(Input::GuestEnded {
            session: "link-g".into(),
            error: said.clone(),
        }),
        vec![Effect::Close {
            session: "link-g".into()
        }]
    );
    assert_eq!(
        ending(&x),
        &Ending::Refused {
            step: Step::Confirm,
            error: said.clone(),
            detail: said,
            incoming: String::new(),
            peer: Some(desk()),
            merged: false,
            taken: false,
        }
    );
}

/// The dialog dismissed while it reaches the host: the reach is abandoned, so the
/// session it hands back all the same is closed.
#[test]
fn a_reach_the_dialog_leaves_is_abandoned() {
    let mut x = reaching();
    assert_eq!(
        x.handle(Input::Dismissed),
        vec![Effect::Abandon {
            op: "op-reach".into()
        }]
    );
    assert_eq!(*x.stage(), Stage::Closed);
}

/// A device of another version tried to connect: the code stays up, says so, and
/// the wait goes on in the same session; nothing is closed.
#[test]
fn another_versions_attempt_leaves_the_code_up() {
    let mut x = showing();
    let error = "[link-other-version]".to_string();
    assert_eq!(
        x.handle(Input::Failed {
            op: "op-await".into(),
            error: error.clone(),
            detail: error,
        }),
        vec![Effect::Await {
            session: "s1".into()
        }]
    );
    assert!(matches!(
        x.stage(),
        Stage::ShowingCode { tried: true, wait, .. } if wait.step == Step::Await && wait.op.is_none()
    ));
    assert_eq!(x.session(), Some("s1"));
    x.handle(Input::Started(Ok("op-await-2".into())));
    x.handle(Input::PeerCame {
        op: "op-await-2".into(),
        peer: peer(),
    });
    assert!(matches!(x.stage(), Stage::Asking { .. }));
}

/// The end of a guest's session told before the reach that opened it answered is
/// kept, and takes the question down as soon as that reach installs the session;
/// one of another session is not.
#[test]
fn a_guest_end_told_before_the_reach_answered_is_kept() {
    let mut x = reaching();
    let said = "[link-session-closed] \"link-g\"".to_string();
    assert!(
        x.handle(Input::GuestEnded {
            session: "link-g".into(),
            error: said.clone(),
        })
        .is_empty()
    );
    assert_eq!(
        x.handle(Input::Reached {
            op: "op-reach".into(),
            session: "link-g".into(),
            peer: desk(),
        }),
        vec![Effect::Close {
            session: "link-g".into()
        }]
    );
    assert!(matches!(
        ending(&x),
        Ending::Refused { step: Step::Confirm, error, .. } if *error == said
    ));
    let mut x = reaching();
    x.handle(Input::GuestEnded {
        session: "link-other".into(),
        error: "[link-session-closed] \"link-other\"".into(),
    });
    x.handle(Input::Reached {
        op: "op-reach".into(),
        session: "link-g".into(),
        peer: desk(),
    });
    assert!(matches!(x.stage(), Stage::Confirming { .. }));
}
