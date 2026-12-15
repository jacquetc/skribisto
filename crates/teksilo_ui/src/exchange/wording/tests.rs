// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The wording, pinned cell by cell: every (step × tag) to its sentence, every
//! (role × outcome × relation) to its sentence, and every sentence to its English
//! words; and every sentence read in English and in French.

use super::*;
use crate::test_support::{with_real_messages, with_shipped_messages};
use frontend::link_management::linking::TAGS;

use Refusal as R;

/// The steps of the columns below, in order.
const STEPS: [Step; 9] = [
    Step::Prepare,
    Step::Await,
    Step::Serve,
    Step::Reply,
    Step::Join,
    Step::Reach,
    Step::Confirm,
    Step::List,
    Step::Forget,
];

/// Each tag, and its sentence when answered by Prepare, Await, Serve, Reply,
/// Join, Reach, Confirm (the guest's question ending on its own), List and Forget. Where a cell differs from its row's others, the
/// meaning differs by step or by role: a guest is never told to show a new code.
const TABLE: [(&str, [Refusal; 9]); 35] = [
    (
        CANCELLED_TAG,
        [
            R::CancelledNothing,
            R::CancelledAwait,
            R::CancelledServe,
            R::CancelledReply,
            R::CancelledJoin,
            R::CancelledJoin,
            R::CancelledJoin,
            R::CancelledNothing,
            R::CancelledNothing,
        ],
    ),
    (CANCELLED_AFTER_SENT_TAG, [R::CancelledAfterSent; 9]),
    (
        RECEIPT_UNCONFIRMED_TAG,
        [
            R::ReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
            R::ResultReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
            R::ReceiptUnconfirmed,
        ],
    ),
    (
        NO_SESSION_TAG,
        [
            R::NoSessionHost,
            R::NoSessionHost,
            R::NoSessionHost,
            R::NoSessionHost,
            R::NoSession,
            R::NoSession,
            R::NoSession,
            R::NoSession,
            R::NoSession,
        ],
    ),
    (BUSY_TAG, [R::Busy; 9]),
    (
        SESSION_CLOSED_TAG,
        [
            R::SessionClosedHost,
            R::SessionClosedHost,
            R::SessionClosedHost,
            R::SessionClosedHost,
            R::SessionClosedGuest,
            R::SessionClosedGuest,
            R::HostLeftBeforeAnswer,
            R::SessionClosed,
            R::SessionClosed,
        ],
    ),
    (
        TOO_MANY_ATTEMPTS_TAG,
        [
            R::TooManyAttemptsHost,
            R::TooManyAttemptsHost,
            R::TooManyAttemptsHost,
            R::TooManyAttemptsHost,
            R::TooManyAttemptsGuest,
            R::TooManyAttemptsGuest,
            R::TooManyAttemptsGuest,
            R::TooManyAttemptsHost,
            R::TooManyAttemptsHost,
        ],
    ),
    (
        TOO_MANY_CONNECTIONS_TAG,
        [
            R::TooManyConnectionsHost,
            R::TooManyConnectionsHost,
            R::TooManyConnectionsHost,
            R::TooManyConnectionsHost,
            R::TooManyConnectionsGuest,
            R::TooManyConnectionsGuest,
            R::TooManyConnectionsGuest,
            R::TooManyConnectionsHost,
            R::TooManyConnectionsHost,
        ],
    ),
    (HANDSHAKE_REFUSED_TAG, [R::HandshakeRefused; 9]),
    (
        COPY_CHANGED_TAG,
        [
            R::CopyChangedHost,
            R::CopyChangedHost,
            R::CopyChangedHost,
            R::ResultChanged,
            R::CopyChangedGuest,
            R::CopyChangedGuest,
            R::CopyChangedGuest,
            R::CopyChangedHost,
            R::CopyChangedHost,
        ],
    ),
    (ENDED_WITHOUT_RESULT_TAG, [R::EndedWithoutResult; 9]),
    (LOCAL_ERROR_TAG, [R::LocalError; 9]),
    (OTHER_PROJECT_TAG, [R::OtherProject; 9]),
    (
        EXPIRED_TAG,
        [
            R::ExpiredHost,
            R::ExpiredHost,
            R::ExpiredHost,
            R::ExpiredHost,
            R::ExpiredGuest,
            R::ExpiredGuest,
            R::ExpiredGuest,
            R::ExpiredHost,
            R::ExpiredHost,
        ],
    ),
    (WRONG_CODE_TAG, [R::WrongCode; 9]),
    (UNREACHABLE_TAG, [R::Unreachable; 9]),
    (TIMED_OUT_TAG, [R::TimedOut; 9]),
    (
        PEER_GONE_TAG,
        [
            R::PeerGoneServe,
            R::PeerGoneServe,
            R::PeerGoneServe,
            R::PeerGoneReply,
            R::PeerGoneJoin,
            R::PeerGoneJoin,
            R::LostBeforeAnswer,
            R::PeerGoneServe,
            R::PeerGoneServe,
        ],
    ),
    (FRAME_TOO_LARGE_TAG, [R::FrameTooLarge; 9]),
    (TRANSFER_DAMAGED_TAG, [R::TransferDamaged; 9]),
    (UNEXPECTED_MESSAGE_TAG, [R::UnexpectedMessage; 9]),
    (NOT_PRIVATE_TAG, [R::NotPrivate; 9]),
    (NO_PRIVATE_ADDRESS_TAG, [R::NoPrivateAddress; 9]),
    (NOT_AN_ADDRESS_TAG, [R::NotAnAddress; 9]),
    (NO_ALLOWED_ADDRESS_TAG, [R::NoAllowedAddress; 9]),
    (NOT_A_CODE_TAG, [R::NotACode; 9]),
    (OTHER_VERSION_TAG, [R::OtherVersion; 9]),
    (COPY_TOO_LARGE_TAG, [R::CopyTooLarge; 9]),
    (
        COPY_UNREADABLE_TAG,
        [
            R::CopyUnreadable,
            R::CopyUnreadable,
            R::CopyUnreadable,
            R::ResultUnreadable,
            R::CopyUnreadable,
            R::CopyUnreadable,
            R::CopyUnreadable,
            R::CopyUnreadable,
            R::CopyUnreadable,
        ],
    ),
    (STATE_UNREADABLE_TAG, [R::StateUnreadable; 9]),
    (NO_PLACE_TAG, [R::NoPlace; 9]),
    (NOT_CONFIRMED_TAG, [R::NotConfirmed; 9]),
    (WRONG_STEP_TAG, [R::WrongStep; 9]),
    (PEER_DECLINED_TAG, [R::PeerDeclined; 9]),
    (
        UNANSWERED_TAG,
        [
            R::UnansweredHost,
            R::UnansweredHost,
            R::UnansweredHost,
            R::UnansweredHost,
            R::UnansweredGuest,
            R::UnansweredGuest,
            R::UnansweredGuest,
            R::UnansweredHost,
            R::UnansweredHost,
        ],
    ),
];

/// Every tag of the backend's exchange has a row, and a sentence at every step:
/// no tagged case falls to a generic sentence.
#[test]
fn every_tag_of_the_backend_is_in_the_table() {
    let rows: Vec<&str> = TABLE.iter().map(|(tag, _)| *tag).collect();
    for tag in TAGS {
        assert!(rows.contains(tag), "{tag} has no row");
        for step in STEPS {
            assert!(refusal(step, tag).is_some(), "{tag} at {step:?}");
        }
    }
    assert_eq!(rows.len(), TAGS.len());
    assert_eq!(LINK_TAGS.len(), TAGS.len());
    for tag in LINK_TAGS {
        assert!(TAGS.contains(&tag), "{tag}");
    }
}

#[test]
fn every_step_and_tag_has_its_sentence() {
    for (tag, row) in TABLE {
        for (step, expected) in STEPS.iter().zip(row) {
            assert_eq!(refusal(*step, tag), Some(expected), "{tag} at {step:?}");
        }
    }
    // The steps that write a copy word a tag as the step they belong to does.
    assert_eq!(
        refusal(Step::WriteResult, PEER_GONE_TAG),
        Some(R::PeerGoneReply)
    );
    assert_eq!(
        refusal(Step::WriteMine, COPY_CHANGED_TAG),
        Some(R::CopyChangedGuest)
    );
    assert_eq!(
        refusal(Step::WriteOffer, COPY_CHANGED_TAG),
        Some(R::CopyChangedHost)
    );
    assert_eq!(refusal(Step::Join, "[copies-busy]"), None);
}

/// A guest's sentence never tells it to show a code: it is not the side that
/// shows one.
#[test]
fn a_guest_is_never_told_to_show_a_new_code() {
    with_real_messages(|| {
        for (tag, row) in TABLE {
            let said = row[4].said("x").resolve_now();
            assert!(!said.contains("Show a"), "{tag}: {said}");
        }
    });
}

/// Every sentence, in English, as it is read.
const REFUSALS: [(Refusal, &str); 57] = [
    (Refusal::CancelledNothing, "Cancelled. Nothing was changed."),
    (
        Refusal::CancelledAwait,
        "Stopped waiting for another device. The code no longer works.",
    ),
    (
        Refusal::CancelledWriteOffer,
        "Cancelled before the code was shown. Nothing was sent.",
    ),
    (
        Refusal::CancelledServe,
        "Cancelled before this project's copy reached the other device whole. Nothing it sent is kept here.",
    ),
    (
        Refusal::CancelledWriteResult,
        "Writing the merged project was cancelled. Nothing was sent.",
    ),
    (
        Refusal::CancelledReply,
        "Cancelled before the answer reached the other device whole. The exchange is over.",
    ),
    (
        Refusal::CancelledWriteMine,
        "Cancelled before anything was sent. This project was not changed.",
    ),
    (
        Refusal::CancelledJoin,
        "Cancelled. The other device did not take this computer's version, nothing it sent is kept here, and this project was not changed.",
    ),
    (
        Refusal::CancelledAfterSent,
        "Cancelled, but only after the other device had received this computer's version whole and said it takes it. Nothing came back, and this project was not changed.",
    ),
    (
        Refusal::ReceiptUnconfirmed,
        "This project's copy was sent whole, but the other device did not confirm it received it: it may or may not have it. Nothing here was changed.",
    ),
    (
        Refusal::ResultReceiptUnconfirmed,
        "The merged project was sent whole, but the other device did not confirm it received it: it may or may not have it.",
    ),
    (
        Refusal::NoSessionHost,
        "This exchange is no longer open on this computer. Show a new code to exchange again.",
    ),
    (
        Refusal::NoSession,
        "This exchange is no longer open on this computer.",
    ),
    (
        Refusal::Busy,
        "Another exchange is already open in Skribisto, perhaps in another window. Finish or close it first.",
    ),
    (
        Refusal::SessionClosedHost,
        "The session has ended: it was closed, its exchange is over, or its time ran out. Show a new code to exchange again.",
    ),
    (
        Refusal::SessionClosedGuest,
        "The other device ended the exchange, or nothing listens there with this code any more. Nothing came from it, and this project was not changed.",
    ),
    (Refusal::SessionClosed, "The session has ended."),
    (
        Refusal::TooManyAttemptsHost,
        "3 attempts to connect failed, so the session was closed: a device without the code may have tried. Show a new code to try again.",
    ),
    (
        Refusal::TooManyAttemptsGuest,
        "The other device closed its session after too many failed attempts. A new code is needed there.",
    ),
    (
        Refusal::TooManyConnectionsHost,
        "So many connections came that the session was closed. Show a new code to try again.",
    ),
    (
        Refusal::TooManyConnectionsGuest,
        "The other device closed its session after too many connections. A new code is needed there.",
    ),
    (
        Refusal::HandshakeRefused,
        "The device at that address did not open the exchange: it is not showing this code, or its answer was changed on the way. This does not mean the code is wrong. Nothing was sent.",
    ),
    (
        Refusal::CopyChangedHost,
        "Nothing was sent: this project's copy changed while it was being copied.",
    ),
    (
        Refusal::CopyChangedGuest,
        "Nothing was sent: this project's copy changed while it was being copied. Try again.",
    ),
    (
        Refusal::ResultChanged,
        "Nothing was sent: the merged project changed while it was being copied.",
    ),
    (
        Refusal::EndedWithoutResult,
        "The other device received this computer's version whole and said it takes it, then ended the exchange without sending an answer. Nothing came back, and this project was not changed.",
    ),
    (
        Refusal::LocalError,
        "Something failed on this computer (a file, a connection, or its source of random numbers), so the exchange stopped.",
    ),
    (
        Refusal::OtherProject,
        "Nothing was sent: the merged project is not a copy of the other device's project.",
    ),
    (
        Refusal::ExpiredHost,
        "No device came in the 10 minutes the code worked. Show a new code to try again.",
    ),
    (
        Refusal::ExpiredGuest,
        "The session on the other device ran out of time. A new code is needed there.",
    ),
    (
        Refusal::WrongCode,
        "Whatever answered at that address refused the code. That does not prove the code is wrong: check the code and the address against the other device, then try again.",
    ),
    (
        Refusal::Unreachable,
        "No answer from 192.168.1.20:41234. The address or its port may be mistyped, the two devices may not be on the same network, a firewall may block the connection, or the network may keep its devices apart. This is not a wrong code.",
    ),
    (
        Refusal::TimedOut,
        "The other device stopped answering for too long, so the exchange stopped.",
    ),
    (
        Refusal::PeerGoneServe,
        "The connection to the other device ended in the middle of the exchange. Nothing it sent is kept here.",
    ),
    (
        Refusal::PeerGoneReply,
        "The other device was gone before the answer reached it whole.",
    ),
    (
        Refusal::PeerGoneJoin,
        "The connection to the other device ended in the middle of the exchange. Nothing it sent is kept here, and this project was not changed.",
    ),
    (
        Refusal::FrameTooLarge,
        "The other device sent more than a message may hold, so the exchange stopped. Nothing of it was kept.",
    ),
    (
        Refusal::TransferDamaged,
        "What came from the other device did not hold together: cut short, too long, or changed on the way. Nothing of it was kept.",
    ),
    (
        Refusal::UnexpectedMessage,
        "The other device sent something the exchange does not expect at that point, so the exchange stopped.",
    ),
    (
        Refusal::NotPrivate,
        "192.168.1.20:41234 is not on a private local network, so nothing was sent to it. An exchange only connects within a home or office network.",
    ),
    (
        Refusal::NoPrivateAddress,
        "This computer has no address on a private local network to listen on. Connect it to the same network as the other device, then show a new code.",
    ),
    (
        Refusal::NotAnAddress,
        "0.0.0.0 is not one address this computer can listen on, so no code was shown.",
    ),
    (
        Refusal::NoAllowedAddress,
        "None of the addresses this computer was allowed to listen on is its own, or none of them could be used, so no code was shown.",
    ),
    (
        Refusal::NotACode,
        "What was entered does not read as an address and a code. Check them against the other device.",
    ),
    (
        Refusal::OtherVersion,
        "The other device uses another version of the exchange. Update Skribisto on both devices, then try again.",
    ),
    (
        Refusal::CopyTooLarge,
        "A copy in this exchange is larger than a project may be, so the exchange stopped. Nothing of it was kept.",
    ),
    (
        Refusal::CopyUnreadable,
        "Nothing was sent: this project's copy for the other device could not be read back.",
    ),
    (
        Refusal::ResultUnreadable,
        "Nothing was sent: the merged project's copy could not be read back.",
    ),
    (
        Refusal::StateUnreadable,
        "The file that holds this computer's identity for exchanges cannot be read: /s/device-key. It was left as it is, and nothing was sent.",
    ),
    (
        Refusal::NoPlace,
        "Nothing was done: Skribisto has no folder on this computer to keep what an exchange needs.",
    ),
    (
        Refusal::NotConfirmed,
        "Nothing was sent: the device in the session is not the one you said yes to.",
    ),
    (
        Refusal::WrongStep,
        "Nothing was done: the session is no longer at that step.",
    ),
    (
        Refusal::PeerDeclined,
        "The other device declined: its writer chose not to send its copy. Nothing was sent either way, and the session is closed.",
    ),
    (
        Refusal::UnansweredHost,
        "The other device's writer did not say within 10 minutes whether it sends its copy, so the session closed. Nothing was sent.",
    ),
    (
        Refusal::UnansweredGuest,
        "You did not answer within 10 minutes, so the other device stopped waiting and closed its session. Nothing was sent.",
    ),
    (
        Refusal::HostLeftBeforeAnswer,
        "The other device closed its session before you answered. Nothing was sent.",
    ),
    (
        Refusal::LostBeforeAnswer,
        "The connection to the other device was lost before you answered. Nothing was sent.",
    ),
];

const SAIDS: [(Said, &str); 28] = [
    (
        Said::Same,
        "Laptop and this computer hold the same version of this project. Nothing was sent.",
    ),
    (
        Said::SentFirst,
        "Laptop had no copy of this project. It received this computer's version whole and said it takes it: nothing is replaced there until its writer decides.",
    ),
    (
        Said::SentNewer,
        "This computer's version was the newer. Laptop received it whole and said it takes it: nothing is replaced there until its writer decides.",
    ),
    (
        Said::Sent,
        "Laptop received this computer's version whole and said it takes it: nothing is replaced there until its writer decides.",
    ),
    (
        Said::ReceivedNewer,
        "Laptop has a newer version of this project, and it is on this computer now. Nothing is replaced until you choose.",
    ),
    (
        Said::ReceivedBoth,
        "The version Laptop sent is on this computer. It and this project were both changed: nothing is replaced until you choose.",
    ),
    (
        Said::ReceivedNoCommon,
        "The version Laptop sent is on this computer, but neither file records a state the other went through. Nothing is replaced until you choose.",
    ),
    (
        Said::Received,
        "The version Laptop sent is on this computer. Nothing is replaced until you choose.",
    ),
    (
        Said::PeerEnded,
        "Laptop ended the exchange before any copy was sent. Nothing was changed.",
    ),
    (
        Said::OtherProject,
        "Laptop holds another project, not a copy of this one. Nothing was sent either way.",
    ),
    (
        Said::TheirsNeedsNewer,
        "The copy Laptop sent was written by a newer version of Skribisto, so it cannot be read here. It was not kept.",
    ),
    (
        Said::TheirsUnreadable,
        "The copy Laptop sent does not read as a project here. It was not kept.",
    ),
    (
        Said::ReceivedPeerLeft,
        "The version Laptop sent is on this computer, but Laptop was gone before the exchange could go on: nothing more was sent to it. Exchange again later to send it what you decide. Nothing here is replaced until you choose.",
    ),
    (
        Said::SentUnreadable,
        "This computer's version reached Laptop whole, but Laptop said it cannot read it, so it did not take it.",
    ),
    (
        Said::SentNotTaken,
        "This computer's version reached Laptop whole, and Laptop did not take it: it said it holds that version or a later one, or another project.",
    ),
    (
        Said::PeerLeft,
        "Laptop left before the exchange finished. Nothing was sent to it, and nothing it sent is kept here.",
    ),
    (
        Said::GuestDeclined,
        "Laptop said no, or closed its session, before anything was sent. This project was not changed.",
    ),
    (
        Said::NoResultGuest,
        "Laptop received this computer's version and sent nothing back. This project was not changed.",
    ),
    (
        Said::PeerNeedsNewer,
        "Laptop cannot read this computer's version: it needs a newer version of Skribisto. Nothing was changed here.",
    ),
    (
        Said::PeerCannotRead,
        "Laptop could not read this computer's version. Nothing was changed here.",
    ),
    (
        Said::NotTakenHeld,
        "The version Laptop sent came, but this computer holds that version or a later one, so it was not kept.",
    ),
    (
        Said::NotTakenOther,
        "The version Laptop sent came, but it is another project, so it was not kept.",
    ),
    (
        Said::ResultSent,
        "The merged project reached Laptop whole, and Laptop said it takes it: nothing is replaced there until its writer decides.",
    ),
    (
        Said::NothingSent,
        "Laptop was told that nothing comes back: the two versions stay apart.",
    ),
    (
        Said::ResultUnreadable,
        "The merged project reached Laptop whole, but Laptop said it cannot read it, so it did not take it.",
    ),
    (
        Said::ResultNotTaken,
        "The merged project reached Laptop whole, and Laptop did not take it: it said it holds that version or a later one.",
    ),
    (
        Said::NothingSentMerged,
        "This project holds the two versions brought together. Laptop was told that nothing comes back: nothing was sent to it.",
    ),
    (
        Said::Unsaid,
        "The exchange ended without saying what was done.",
    ),
];

#[test]
fn every_refusal_reads_as_pinned() {
    with_real_messages(|| {
        for (refusal, english) in REFUSALS {
            let subject = match refusal {
                R::Unreachable | R::NotPrivate => "192.168.1.20:41234",
                R::NotAnAddress => "0.0.0.0",
                R::StateUnreadable => "/s/device-key",
                _ => "",
            };
            assert_eq!(refusal.said(subject).resolve_now(), english, "{refusal:?}");
        }
        let listed: Vec<_> = REFUSALS.iter().map(|(r, _)| *r).collect();
        assert_eq!(listed, Refusal::ALL);
    });
}

#[test]
fn every_outcome_reads_as_pinned() {
    with_real_messages(|| {
        for (said, english) in SAIDS {
            assert_eq!(said.said("Laptop").resolve_now(), english, "{said:?}");
        }
        let listed: Vec<_> = SAIDS.iter().map(|(s, _)| *s).collect();
        assert_eq!(listed, Said::ALL);
        // A device that gave no name is named as such, never as nothing.
        assert!(
            Said::Same
                .said("  ")
                .resolve_now()
                .starts_with("A device with no name")
        );
    });
}

/// Every sentence reads in English and in French, as a sentence of its own:
/// not its message id, not left in English, no placeholder left.
#[test]
fn every_sentence_reads_in_english_and_in_french() {
    let mut english = Vec::new();
    with_real_messages(|| {
        for r in Refusal::ALL {
            english.push(r.said("192.168.1.20:41234").resolve_now());
        }
        for s in Said::ALL {
            english.push(s.said("Laptop").resolve_now());
        }
    });
    let mut french = Vec::new();
    with_shipped_messages("fr-FR", || {
        for r in Refusal::ALL {
            french.push(r.said("192.168.1.20:41234").resolve_now());
        }
        for s in Said::ALL {
            french.push(s.said("Laptop").resolve_now());
        }
    });
    for (en, fr) in english.iter().zip(&french) {
        for text in [en, fr] {
            assert!(!text.starts_with("exchange-"), "{text}");
            assert!(!text.contains('{') && !text.contains('['), "{text}");
            assert!(text.len() > 10, "{text}");
        }
        assert_ne!(en, fr, "left in English: {en}");
    }
}

/// The relations, in the order of the rows below.
const LINK_RELATIONS: [LinkRelation; 9] = [
    LinkRelation::None,
    LinkRelation::Identical,
    LinkRelation::OtherIsNewer,
    LinkRelation::MineIsNewer,
    LinkRelation::BothChanged,
    LinkRelation::NoCommonState,
    LinkRelation::DifferentProject,
    LinkRelation::OtherUnreadable,
    LinkRelation::OtherNeedsNewerVersion,
];

const JOIN_RELATIONS: [JoinRelation; 9] = [
    JoinRelation::None,
    JoinRelation::Identical,
    JoinRelation::OtherIsNewer,
    JoinRelation::MineIsNewer,
    JoinRelation::BothChanged,
    JoinRelation::NoCommonState,
    JoinRelation::DifferentProject,
    JoinRelation::OtherUnreadable,
    JoinRelation::OtherNeedsNewerVersion,
];

use Said as S;

/// The host: each outcome, and its sentence for each relation (None, Identical,
/// OtherIsNewer, MineIsNewer, BothChanged, NoCommonState, DifferentProject,
/// OtherUnreadable, OtherNeedsNewerVersion).
#[test]
fn every_host_outcome_and_relation_has_its_sentence() {
    use ServeLinkOutcome as O;
    let table: [(O, [Said; 9]); 11] = [
        (O::Failed, [S::Unsaid; 9]),
        (O::Identical, [S::Same; 9]),
        (
            O::SentMine,
            [
                S::SentFirst,
                S::Sent,
                S::Sent,
                S::SentNewer,
                S::Sent,
                S::Sent,
                S::Sent,
                S::Sent,
                S::Sent,
            ],
        ),
        (
            O::Received,
            [
                S::Received,
                S::Received,
                S::ReceivedNewer,
                S::Received,
                S::ReceivedBoth,
                S::ReceivedNoCommon,
                S::Received,
                S::Received,
                S::Received,
            ],
        ),
        (O::PeerDeclined, [S::PeerEnded; 9]),
        (O::DifferentProject, [S::OtherProject; 9]),
        (
            O::ReceivedUnreadable,
            [
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsNeedsNewer,
            ],
        ),
        (O::ReceivedPeerLeft, [S::ReceivedPeerLeft; 9]),
        (O::SentUnreadable, [S::SentUnreadable; 9]),
        (O::SentNotTaken, [S::SentNotTaken; 9]),
        (O::PeerLeft, [S::PeerLeft; 9]),
    ];
    for (outcome, row) in table {
        for (relation, expected) in LINK_RELATIONS.iter().zip(row) {
            assert_eq!(
                served(&outcome, relation),
                expected,
                "{outcome:?} {relation:?}"
            );
        }
    }
}

#[test]
fn every_guest_outcome_and_relation_has_its_sentence() {
    use JoinLinkOutcome as O;
    let table: [(O, [Said; 9]); 10] = [
        (O::Failed, [S::Unsaid; 9]),
        (O::Identical, [S::Same; 9]),
        (
            O::SentMine,
            [
                S::Sent,
                S::Sent,
                S::Sent,
                S::SentNewer,
                S::Sent,
                S::Sent,
                S::Sent,
                S::Sent,
                S::Sent,
            ],
        ),
        (
            O::Received,
            [
                S::Received,
                S::Received,
                S::ReceivedNewer,
                S::Received,
                S::ReceivedBoth,
                S::ReceivedNoCommon,
                S::Received,
                S::Received,
                S::Received,
            ],
        ),
        (O::Declined, [S::GuestDeclined; 9]),
        (O::DifferentProject, [S::OtherProject; 9]),
        (O::NoResult, [S::NoResultGuest; 9]),
        (
            O::PeerCouldNotRead,
            [
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerCannotRead,
                S::PeerNeedsNewer,
            ],
        ),
        (
            O::ReceivedNotTaken,
            [
                S::NotTakenHeld,
                S::NotTakenHeld,
                S::NotTakenHeld,
                S::NotTakenHeld,
                S::NotTakenHeld,
                S::NotTakenHeld,
                S::NotTakenOther,
                S::NotTakenHeld,
                S::NotTakenHeld,
            ],
        ),
        (
            O::ReceivedUnreadable,
            [
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsUnreadable,
                S::TheirsNeedsNewer,
            ],
        ),
    ];
    for (outcome, row) in table {
        for (relation, expected) in JOIN_RELATIONS.iter().zip(row) {
            assert_eq!(
                joined(&outcome, relation),
                expected,
                "{outcome:?} {relation:?}"
            );
        }
    }
}

#[test]
fn every_reply_outcome_has_its_sentence() {
    use ReplyLinkOutcome as O;
    for (outcome, expected) in [
        (O::Failed, S::Unsaid),
        (O::Sent, S::ResultSent),
        (O::NothingSent, S::NothingSent),
        (O::SentUnreadable, S::ResultUnreadable),
        (O::SentNotTaken, S::ResultNotTaken),
    ] {
        assert_eq!(replied(&outcome, false), expected, "{outcome:?}");
    }
    // Merged here and nothing sent: said so, never "the two stay apart".
    assert_eq!(replied(&O::NothingSent, true), S::NothingSentMerged);
    for outcome in [O::Failed, O::Sent, O::SentUnreadable, O::SentNotTaken] {
        assert_eq!(
            replied(&outcome, true),
            replied(&outcome, false),
            "{outcome:?}"
        );
    }
}

/// A failure is said by its tag and its step, with what followed the tag; the
/// reason under it only for a failure of this computer; a copy that could not be
/// written as the copies say it; an error with no tag with its own text.
#[test]
fn a_failure_is_said_by_its_step_and_its_tag() {
    use frontend::common::refusal_tags::with_path;
    with_real_messages(|| {
        let (said, reason) = failure(
            Step::Join,
            &with_path(UNREACHABLE_TAG, "192.168.1.20:41234"),
            "",
        );
        assert_eq!(said.resolve_now(), REFUSALS[31].1);
        assert_eq!(reason, None);
        let detail = format!("{LOCAL_ERROR_TAG}: writing in the scratch folder: disk full");
        let (said, reason) = failure(Step::Serve, LOCAL_ERROR_TAG, &detail);
        assert_eq!(said.resolve_now(), REFUSALS[26].1);
        assert_eq!(
            reason.as_deref(),
            Some("writing in the scratch folder: disk full")
        );
        let (said, _) = failure(Step::WriteOffer, "[shared-copy-source-not-saved]", "");
        assert_eq!(
            said.resolve_now(),
            crate::copies::share_failed("[shared-copy-source-not-saved]").resolve_now()
        );
        let (said, _) = failure(Step::WriteMine, super::super::FLUSH_FAILED, "");
        assert_eq!(said.resolve_now(), tr!(copies_flush_failed()).resolve_now());
        let (said, _) = failure(Step::Join, "join_link: the manager refused", "");
        assert!(
            said.resolve_now()
                .ends_with("join_link: the manager refused")
        );
        // A tag inside a path is no tag.
        let forged = with_path(BUSY_TAG, "/home/tav/[link-wrong-code]");
        assert_eq!(link_tag_of(&forged).map(|(t, _)| t), Some(BUSY_TAG));
    });
}

/// Every string of the dialog, not only its sentences, reads in French as French:
/// the two files hold the same `exchange-*` keys, and each French value differs
/// from the English one but where the English is a placeholder to type.
#[test]
fn every_string_of_the_dialog_is_french_in_french() {
    fn keys(text: &str) -> std::collections::BTreeMap<String, String> {
        text.lines()
            .filter_map(|line| line.split_once(" = "))
            .filter(|(key, _)| {
                key.starts_with("exchange-") || key.starts_with("copies-keep-received")
            })
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }
    let en = keys(include_str!("../../../locales/en-US/main.ftl"));
    let fr = keys(include_str!("../../../locales/fr-FR/main.ftl"));
    assert_eq!(
        en.keys().collect::<Vec<_>>(),
        fr.keys().collect::<Vec<_>>(),
        "the same keys"
    );
    let same: Vec<_> = en
        .iter()
        .filter(|(key, value)| fr[*key] == **value)
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        same,
        [
            "exchange-address-placeholder",
            "exchange-code-label",
            "exchange-code-placeholder",
            "exchange-typed-code-label"
        ],
        "left in English"
    );
}

/// The guest's note on how long the exchange may wait says the two limits of the
/// host as the backend has them: the time to say yes, then the time the exchange
/// stays open after that yes. Not one figure for every answer.
#[test]
fn the_guest_is_told_the_host_limits_as_the_backend_has_them() {
    let (first, then) = (
        minutes(frontend::link_management::CONFIRM_LIMIT),
        minutes(frontend::link_management::REVIEW_LIMIT),
    );
    assert_ne!(first, then);
    with_real_messages(|| {
        assert_eq!(
            super::super::view::joining_limits().resolve_now(),
            format!(
                "The other device has up to {first} minutes to say yes, then the exchange stays open up to {then} minutes after that yes."
            )
        );
    });
    with_shipped_messages("fr-FR", || {
        assert_eq!(
            super::super::view::joining_limits().resolve_now(),
            format!(
                "L’autre appareil a jusqu’à {first} minutes pour dire oui, puis l’échange reste ouvert jusqu’à {then} minutes après ce oui."
            )
        );
    });
}

/// The `exchange-*` and `copies-keep-received-*` strings of a locale file, by key.
fn dialog_strings(text: &str) -> std::collections::BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once(" = "))
        .filter(|(key, _)| key.starts_with("exchange-") || key.starts_with("copies-keep-received"))
        .map(|(key, value)| (key.to_string(), value.to_lowercase()))
        .collect()
}

/// Each side named in English is the same side in French, in both directions:
/// this computer, this device, here; the other device, another device, there.
/// A French sentence that says "cet appareil" where the English says the other
/// device, or that names no side where the English names one, fails here.
#[test]
fn every_string_names_the_same_side_in_english_and_in_french() {
    let en = dialog_strings(include_str!("../../../locales/en-US/main.ftl"));
    let fr = dialog_strings(include_str!("../../../locales/fr-FR/main.ftl"));
    let word = |text: &str, w: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|token| token == w)
    };
    let mut wrong = Vec::new();
    for (key, e) in &en {
        let f = &fr[key];
        let rules: [(&str, bool, bool); 8] = [
            (
                "this computer → cet ordinateur",
                e.contains("this computer"),
                f.contains("cet ordinateur"),
            ),
            (
                "cet ordinateur → this computer",
                f.contains("cet ordinateur"),
                e.contains("this computer"),
            ),
            (
                "other device → autre appareil",
                e.contains("other device"),
                f.contains("autre appareil"),
            ),
            (
                "autre appareil → other/another device",
                f.contains("autre appareil"),
                e.contains("other device") || e.contains("another device"),
            ),
            (
                "cet appareil → this device",
                f.contains("cet appareil"),
                e.contains("this device"),
            ),
            (
                "there → y / l’autre appareil",
                word(e, "there"),
                f.contains("autre appareil") || word(f, "y"),
            ),
            ("here → ici", word(e, "here"), word(f, "ici")),
            ("ici → here", word(f, "ici"), word(e, "here")),
        ];
        for (rule, when, then) in rules {
            if when && !then {
                wrong.push(format!("{key}: {rule}\n  en: {e}\n  fr: {f}"));
            }
        }
        // Sent and received go the same way.
        if e.contains("sent") && !f.contains("envoy") {
            wrong.push(format!("{key}: sent → envoyé\n  en: {e}\n  fr: {f}"));
        }
        if e.contains("received") && !f.contains("reçu") {
            wrong.push(format!("{key}: received → reçu\n  en: {e}\n  fr: {f}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A guest whose host's session closed is sent to the other device for a new
/// code, in English and in French, never to this one; the host is told to show
/// one itself.
#[test]
fn a_new_code_is_asked_of_the_side_that_shows_codes() {
    let tags = [TOO_MANY_ATTEMPTS_TAG, TOO_MANY_CONNECTIONS_TAG, EXPIRED_TAG];
    let read = |step: Step| -> Vec<String> {
        tags.iter()
            .map(|tag| {
                refusal(step, tag)
                    .unwrap()
                    .said("x")
                    .resolve_now()
                    .to_lowercase()
            })
            .collect()
    };
    for (locale, other, this, show) in [
        (
            "en-US",
            "other device",
            ["this device", "this computer"],
            "show a new code",
        ),
        (
            "fr-FR",
            "l’autre appareil",
            ["cet appareil", "cet ordinateur"],
            "affichez un nouveau code",
        ),
    ] {
        let read_both = std::cell::RefCell::new((Vec::new(), Vec::new()));
        let fill = || *read_both.borrow_mut() = (read(Step::Join), read(Step::Await));
        if locale == "en-US" {
            with_real_messages(fill)
        } else {
            with_shipped_messages(locale, fill)
        }
        let (guest, host) = read_both.into_inner();
        for said in &guest {
            let new_code = said
                .split(". ")
                .find(|s| s.contains("new code") || s.contains("nouveau code"))
                .unwrap_or_else(|| panic!("{locale}: no new code in {said}"));
            assert!(
                new_code.contains(other) || new_code.contains("there"),
                "{locale}: {said}"
            );
            for this in this {
                assert!(!new_code.contains(this), "{locale}: {said}");
            }
            assert!(!said.contains(show), "{locale}: {said}");
        }
        for said in &host {
            assert!(said.contains(show), "{locale}: {said}");
        }
    }
}
