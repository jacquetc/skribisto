// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the exchange dialog says, and nothing more than the backend established.
//!
//! Two pure maps, each a table the tests pin cell by cell:
//!
//! - [`refusal`]: a failed step and its tag → a [`Refusal`], one sentence each.
//!   A tag is worded by its step where its meaning differs by step or by role: a
//!   guest is never told to show a new code, a time limit that ran out while
//!   nobody came is not one that ran out during an exchange.
//! - [`outcome`]: a role, an outcome and a relation → a [`Said`].
//!
//! Every tag `link_management` can answer with has a sentence of its own: there is
//! no generic sentence for a tagged case. An error with no tag (a step that could
//! not even start) is said with its own text.

use frontend::link_management::{
    BUSY_TAG, CANCELLED_AFTER_SENT_TAG, CANCELLED_TAG, COPY_CHANGED_TAG, COPY_TOO_LARGE_TAG,
    COPY_UNREADABLE_TAG, ENDED_WITHOUT_RESULT_TAG, EXPIRED_TAG, FRAME_TOO_LARGE_TAG,
    HANDSHAKE_REFUSED_TAG, LOCAL_ERROR_TAG, NO_ALLOWED_ADDRESS_TAG, NO_PLACE_TAG,
    NO_PRIVATE_ADDRESS_TAG, NO_SESSION_TAG, NOT_A_CODE_TAG, NOT_AN_ADDRESS_TAG, NOT_CONFIRMED_TAG,
    NOT_PRIVATE_TAG, OTHER_PROJECT_TAG, OTHER_VERSION_TAG, PEER_DECLINED_TAG, PEER_GONE_TAG,
    RECEIPT_UNCONFIRMED_TAG, SESSION_CLOSED_TAG, STATE_UNREADABLE_TAG, TIMED_OUT_TAG,
    TOO_MANY_ATTEMPTS_TAG, TOO_MANY_CONNECTIONS_TAG, TRANSFER_DAMAGED_TAG, UNANSWERED_TAG,
    UNEXPECTED_MESSAGE_TAG, UNREACHABLE_TAG, WRONG_CODE_TAG, WRONG_STEP_TAG,
};
use frontend::link_management::{
    JoinLinkOutcome, JoinRelation, LinkRelation, ReplyLinkOutcome, ServeLinkOutcome,
};
use teksilo::prelude::*;

use super::state::{Role, Step};

/// Minutes in a time limit of the backend, as said.
pub(crate) fn minutes(limit: std::time::Duration) -> i64 {
    (limit.as_secs() / 60) as i64
}

/// How a failed step is said. One sentence per variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Refusal {
    /// A cancel that reached a step with nothing to stop (a synchronous one).
    CancelledNothing,
    /// The host stopped waiting for a device.
    CancelledAwait,
    /// The host cancelled while its copy was being written, before the exchange.
    CancelledWriteOffer,
    /// The host cancelled its exchange.
    CancelledServe,
    /// The host cancelled the writing of the merged project.
    CancelledWriteResult,
    /// The host cancelled its answer to the other device.
    CancelledReply,
    /// The guest cancelled while its copy was being written.
    CancelledWriteMine,
    /// The guest cancelled its exchange.
    CancelledJoin,
    CancelledAfterSent,
    ReceiptUnconfirmed,
    ResultReceiptUnconfirmed,
    NoSessionHost,
    NoSession,
    Busy,
    SessionClosedHost,
    SessionClosedGuest,
    SessionClosed,
    TooManyAttemptsHost,
    TooManyAttemptsGuest,
    TooManyConnectionsHost,
    TooManyConnectionsGuest,
    HandshakeRefused,
    CopyChangedHost,
    CopyChangedGuest,
    ResultChanged,
    EndedWithoutResult,
    LocalError,
    OtherProject,
    ExpiredHost,
    ExpiredGuest,
    WrongCode,
    Unreachable,
    TimedOut,
    PeerGoneServe,
    PeerGoneReply,
    PeerGoneJoin,
    FrameTooLarge,
    TransferDamaged,
    UnexpectedMessage,
    NotPrivate,
    NoPrivateAddress,
    NotAnAddress,
    NoAllowedAddress,
    NotACode,
    OtherVersion,
    CopyTooLarge,
    CopyUnreadable,
    ResultUnreadable,
    StateUnreadable,
    NoPlace,
    NotConfirmed,
    WrongStep,
    /// The other device's writer chose not to go on.
    PeerDeclined,
    /// The host's: the guest's writer did not answer in time.
    UnansweredHost,
    /// The guest's: this writer did not answer in time, and the host stopped
    /// waiting.
    UnansweredGuest,
    /// The guest's: the host closed its session while this writer decided.
    HostLeftBeforeAnswer,
    /// The guest's: the connection was lost while this writer decided.
    LostBeforeAnswer,
}

impl Refusal {
    /// Every sentence, for the tests that read each in every locale.
    #[cfg(test)]
    pub(crate) const ALL: [Refusal; 57] = [
        Refusal::CancelledNothing,
        Refusal::CancelledAwait,
        Refusal::CancelledWriteOffer,
        Refusal::CancelledServe,
        Refusal::CancelledWriteResult,
        Refusal::CancelledReply,
        Refusal::CancelledWriteMine,
        Refusal::CancelledJoin,
        Refusal::CancelledAfterSent,
        Refusal::ReceiptUnconfirmed,
        Refusal::ResultReceiptUnconfirmed,
        Refusal::NoSessionHost,
        Refusal::NoSession,
        Refusal::Busy,
        Refusal::SessionClosedHost,
        Refusal::SessionClosedGuest,
        Refusal::SessionClosed,
        Refusal::TooManyAttemptsHost,
        Refusal::TooManyAttemptsGuest,
        Refusal::TooManyConnectionsHost,
        Refusal::TooManyConnectionsGuest,
        Refusal::HandshakeRefused,
        Refusal::CopyChangedHost,
        Refusal::CopyChangedGuest,
        Refusal::ResultChanged,
        Refusal::EndedWithoutResult,
        Refusal::LocalError,
        Refusal::OtherProject,
        Refusal::ExpiredHost,
        Refusal::ExpiredGuest,
        Refusal::WrongCode,
        Refusal::Unreachable,
        Refusal::TimedOut,
        Refusal::PeerGoneServe,
        Refusal::PeerGoneReply,
        Refusal::PeerGoneJoin,
        Refusal::FrameTooLarge,
        Refusal::TransferDamaged,
        Refusal::UnexpectedMessage,
        Refusal::NotPrivate,
        Refusal::NoPrivateAddress,
        Refusal::NotAnAddress,
        Refusal::NoAllowedAddress,
        Refusal::NotACode,
        Refusal::OtherVersion,
        Refusal::CopyTooLarge,
        Refusal::CopyUnreadable,
        Refusal::ResultUnreadable,
        Refusal::StateUnreadable,
        Refusal::NoPlace,
        Refusal::NotConfirmed,
        Refusal::WrongStep,
        Refusal::PeerDeclined,
        Refusal::UnansweredHost,
        Refusal::UnansweredGuest,
        Refusal::HostLeftBeforeAnswer,
        Refusal::LostBeforeAnswer,
    ];

    /// The sentence. `subject` is what follows the tag (an address, a path), when
    /// the sentence names one.
    pub(crate) fn said(self, subject: &str) -> LocalizedString {
        let subject = subject.to_string();
        match self {
            Refusal::CancelledNothing => tr!(exchange_cancelled_nothing()),
            Refusal::CancelledAwait => tr!(exchange_cancelled_await()),
            Refusal::CancelledWriteOffer => tr!(exchange_cancelled_write_offer()),
            Refusal::CancelledServe => tr!(exchange_cancelled_serve()),
            Refusal::CancelledWriteResult => tr!(exchange_cancelled_write_result()),
            Refusal::CancelledReply => tr!(exchange_cancelled_reply()),
            Refusal::CancelledWriteMine => tr!(exchange_cancelled_write_mine()),
            Refusal::CancelledJoin => tr!(exchange_cancelled_join()),
            Refusal::CancelledAfterSent => tr!(exchange_refused_cancelled_after_sent()),
            Refusal::ReceiptUnconfirmed => tr!(exchange_refused_receipt_unconfirmed()),
            Refusal::ResultReceiptUnconfirmed => {
                tr!(exchange_refused_result_receipt_unconfirmed())
            }
            Refusal::NoSessionHost => tr!(exchange_refused_no_session_host()),
            Refusal::NoSession => tr!(exchange_refused_no_session()),
            Refusal::Busy => tr!(exchange_refused_busy()),
            Refusal::SessionClosedHost => tr!(exchange_refused_session_closed_host()),
            Refusal::SessionClosedGuest => tr!(exchange_refused_session_closed_guest()),
            Refusal::SessionClosed => tr!(exchange_refused_session_closed()),
            Refusal::TooManyAttemptsHost => tr!(exchange_refused_too_many_attempts_host(
                attempts = i64::from(frontend::link_management::MAX_FAILED_ATTEMPTS)
            )),
            Refusal::TooManyAttemptsGuest => tr!(exchange_refused_too_many_attempts_guest()),
            Refusal::TooManyConnectionsHost => tr!(exchange_refused_too_many_connections_host()),
            Refusal::TooManyConnectionsGuest => {
                tr!(exchange_refused_too_many_connections_guest())
            }
            Refusal::HandshakeRefused => tr!(exchange_refused_handshake_refused()),
            Refusal::CopyChangedHost => tr!(exchange_refused_copy_changed_host()),
            Refusal::CopyChangedGuest => tr!(exchange_refused_copy_changed_guest()),
            Refusal::ResultChanged => tr!(exchange_refused_result_changed()),
            Refusal::EndedWithoutResult => tr!(exchange_refused_ended_without_result()),
            Refusal::LocalError => tr!(exchange_refused_local_error()),
            Refusal::OtherProject => tr!(exchange_refused_other_project()),
            Refusal::ExpiredHost => tr!(exchange_refused_expired_host(
                minutes = minutes(frontend::link_management::LISTEN_FOR)
            )),
            Refusal::ExpiredGuest => tr!(exchange_refused_expired_guest()),
            Refusal::WrongCode => tr!(exchange_refused_wrong_code()),
            Refusal::Unreachable => tr!(exchange_refused_unreachable(address = subject)),
            Refusal::TimedOut => tr!(exchange_refused_timed_out()),
            Refusal::PeerGoneServe => tr!(exchange_refused_peer_gone_serve()),
            Refusal::PeerGoneReply => tr!(exchange_refused_peer_gone_reply()),
            Refusal::PeerGoneJoin => tr!(exchange_refused_peer_gone_join()),
            Refusal::FrameTooLarge => tr!(exchange_refused_frame_too_large()),
            Refusal::TransferDamaged => tr!(exchange_refused_transfer_damaged()),
            Refusal::UnexpectedMessage => tr!(exchange_refused_unexpected_message()),
            Refusal::NotPrivate => tr!(exchange_refused_not_private(address = subject)),
            Refusal::NoPrivateAddress => tr!(exchange_refused_no_private_address()),
            Refusal::NotAnAddress => tr!(exchange_refused_not_an_address(address = subject)),
            Refusal::NoAllowedAddress => tr!(exchange_refused_no_allowed_address()),
            Refusal::NotACode => tr!(exchange_refused_not_a_code()),
            Refusal::OtherVersion => tr!(exchange_refused_other_version()),
            Refusal::CopyTooLarge => tr!(exchange_refused_copy_too_large()),
            Refusal::CopyUnreadable => tr!(exchange_refused_copy_unreadable()),
            Refusal::ResultUnreadable => tr!(exchange_refused_result_unreadable()),
            Refusal::StateUnreadable => tr!(exchange_refused_state_unreadable(path = subject)),
            Refusal::NoPlace => tr!(exchange_refused_no_place()),
            Refusal::NotConfirmed => tr!(exchange_refused_not_confirmed()),
            Refusal::WrongStep => tr!(exchange_refused_wrong_step()),
            Refusal::PeerDeclined => tr!(exchange_refused_peer_declined()),
            Refusal::UnansweredHost => tr!(exchange_refused_unanswered_host(
                minutes = minutes(frontend::link_management::GUEST_CONFIRM_LIMIT)
            )),
            Refusal::UnansweredGuest => tr!(exchange_refused_unanswered_guest(
                minutes = minutes(frontend::link_management::GUEST_CONFIRM_LIMIT)
            )),
            Refusal::HostLeftBeforeAnswer => tr!(exchange_refused_host_left_before_answer()),
            Refusal::LostBeforeAnswer => tr!(exchange_refused_lost_before_answer()),
        }
    }
}

/// How a step that stopped at the writer's request is said.
pub(crate) fn cancelled(step: Step) -> Refusal {
    match step {
        Step::Prepare | Step::List | Step::Forget => Refusal::CancelledNothing,
        Step::Await => Refusal::CancelledAwait,
        Step::WriteOffer => Refusal::CancelledWriteOffer,
        Step::Serve => Refusal::CancelledServe,
        Step::WriteResult => Refusal::CancelledWriteResult,
        Step::Reply => Refusal::CancelledReply,
        Step::WriteMine => Refusal::CancelledWriteMine,
        Step::Reach | Step::Confirm | Step::Join => Refusal::CancelledJoin,
    }
}

/// Every tag `link_management` answers with.
pub(crate) const LINK_TAGS: [&str; 35] = [
    CANCELLED_TAG,
    CANCELLED_AFTER_SENT_TAG,
    RECEIPT_UNCONFIRMED_TAG,
    NO_SESSION_TAG,
    BUSY_TAG,
    SESSION_CLOSED_TAG,
    TOO_MANY_ATTEMPTS_TAG,
    TOO_MANY_CONNECTIONS_TAG,
    HANDSHAKE_REFUSED_TAG,
    COPY_CHANGED_TAG,
    ENDED_WITHOUT_RESULT_TAG,
    LOCAL_ERROR_TAG,
    OTHER_PROJECT_TAG,
    EXPIRED_TAG,
    WRONG_CODE_TAG,
    UNREACHABLE_TAG,
    TIMED_OUT_TAG,
    PEER_GONE_TAG,
    FRAME_TOO_LARGE_TAG,
    TRANSFER_DAMAGED_TAG,
    UNEXPECTED_MESSAGE_TAG,
    NOT_PRIVATE_TAG,
    NO_PRIVATE_ADDRESS_TAG,
    NOT_AN_ADDRESS_TAG,
    NO_ALLOWED_ADDRESS_TAG,
    NOT_A_CODE_TAG,
    OTHER_VERSION_TAG,
    COPY_TOO_LARGE_TAG,
    COPY_UNREADABLE_TAG,
    STATE_UNREADABLE_TAG,
    NO_PLACE_TAG,
    NOT_CONFIRMED_TAG,
    WRONG_STEP_TAG,
    PEER_DECLINED_TAG,
    UNANSWERED_TAG,
];

/// How the tag `tag`, answered by `step`, is said. `None` for a text that is not
/// a link tag.
pub(crate) fn refusal(step: Step, tag: &str) -> Option<Refusal> {
    let guest = step.role() == Some(Role::Guest);
    Some(match tag {
        t if t == CANCELLED_TAG => cancelled(step),
        t if t == CANCELLED_AFTER_SENT_TAG => Refusal::CancelledAfterSent,
        t if t == RECEIPT_UNCONFIRMED_TAG => {
            if step == Step::Reply {
                Refusal::ResultReceiptUnconfirmed
            } else {
                Refusal::ReceiptUnconfirmed
            }
        }
        t if t == NO_SESSION_TAG => {
            if step.role() == Some(Role::Host) {
                Refusal::NoSessionHost
            } else {
                Refusal::NoSession
            }
        }
        t if t == BUSY_TAG => Refusal::Busy,
        // What ends the guest's question on its own is said as such; a reach that
        // finds nothing listening keeps the sentence of a closed or stale code.
        t if t == SESSION_CLOSED_TAG && step == Step::Confirm => Refusal::HostLeftBeforeAnswer,
        t if t == PEER_GONE_TAG && step == Step::Confirm => Refusal::LostBeforeAnswer,
        t if t == SESSION_CLOSED_TAG => match step.role() {
            Some(Role::Host) => Refusal::SessionClosedHost,
            Some(Role::Guest) => Refusal::SessionClosedGuest,
            None => Refusal::SessionClosed,
        },
        t if t == TOO_MANY_ATTEMPTS_TAG => {
            if guest {
                Refusal::TooManyAttemptsGuest
            } else {
                Refusal::TooManyAttemptsHost
            }
        }
        t if t == TOO_MANY_CONNECTIONS_TAG => {
            if guest {
                Refusal::TooManyConnectionsGuest
            } else {
                Refusal::TooManyConnectionsHost
            }
        }
        t if t == HANDSHAKE_REFUSED_TAG => Refusal::HandshakeRefused,
        t if t == COPY_CHANGED_TAG => match step {
            Step::Reply | Step::WriteResult => Refusal::ResultChanged,
            _ if guest => Refusal::CopyChangedGuest,
            _ => Refusal::CopyChangedHost,
        },
        t if t == ENDED_WITHOUT_RESULT_TAG => Refusal::EndedWithoutResult,
        t if t == LOCAL_ERROR_TAG => Refusal::LocalError,
        t if t == OTHER_PROJECT_TAG => Refusal::OtherProject,
        t if t == EXPIRED_TAG => {
            if guest {
                Refusal::ExpiredGuest
            } else {
                Refusal::ExpiredHost
            }
        }
        t if t == WRONG_CODE_TAG => Refusal::WrongCode,
        t if t == UNREACHABLE_TAG => Refusal::Unreachable,
        t if t == TIMED_OUT_TAG => Refusal::TimedOut,
        t if t == PEER_GONE_TAG => match step {
            Step::Reply | Step::WriteResult => Refusal::PeerGoneReply,
            _ if guest => Refusal::PeerGoneJoin,
            _ => Refusal::PeerGoneServe,
        },
        t if t == FRAME_TOO_LARGE_TAG => Refusal::FrameTooLarge,
        t if t == TRANSFER_DAMAGED_TAG => Refusal::TransferDamaged,
        t if t == UNEXPECTED_MESSAGE_TAG => Refusal::UnexpectedMessage,
        t if t == NOT_PRIVATE_TAG => Refusal::NotPrivate,
        t if t == NO_PRIVATE_ADDRESS_TAG => Refusal::NoPrivateAddress,
        t if t == NOT_AN_ADDRESS_TAG => Refusal::NotAnAddress,
        t if t == NO_ALLOWED_ADDRESS_TAG => Refusal::NoAllowedAddress,
        t if t == NOT_A_CODE_TAG => Refusal::NotACode,
        t if t == OTHER_VERSION_TAG => Refusal::OtherVersion,
        t if t == COPY_TOO_LARGE_TAG => Refusal::CopyTooLarge,
        t if t == COPY_UNREADABLE_TAG => {
            if matches!(step, Step::Reply | Step::WriteResult) {
                Refusal::ResultUnreadable
            } else {
                Refusal::CopyUnreadable
            }
        }
        t if t == STATE_UNREADABLE_TAG => Refusal::StateUnreadable,
        t if t == NO_PLACE_TAG => Refusal::NoPlace,
        t if t == NOT_CONFIRMED_TAG => Refusal::NotConfirmed,
        t if t == WRONG_STEP_TAG => Refusal::WrongStep,
        t if t == PEER_DECLINED_TAG => Refusal::PeerDeclined,
        t if t == UNANSWERED_TAG => {
            if guest {
                Refusal::UnansweredGuest
            } else {
                Refusal::UnansweredHost
            }
        }
        _ => return None,
    })
}

/// The tag `error` opens with, among the link tags, and what follows it (an
/// address, a path, an id; empty for none).
pub(crate) fn link_tag_of(error: &str) -> Option<(&'static str, String)> {
    LINK_TAGS.iter().find_map(|tag| {
        if let Some(subject) = frontend::common::refusal_tags::path_after(error, tag) {
            Some((*tag, subject))
        } else if frontend::common::refusal_tags::opens(error, tag) {
            Some((*tag, String::new()))
        } else {
            None
        }
    })
}

/// What is said of a step that failed with `error` (its whole account `detail`):
/// the sentence, and the reason under it when the sentence words a failure of
/// this computer whose cause the account gives.
pub(crate) fn failure(step: Step, error: &str, detail: &str) -> (LocalizedString, Option<String>) {
    if error == super::FLUSH_FAILED {
        // The editors could not hand their text over: nothing was written.
        return (tr!(copies_flush_failed()), None);
    }
    if let Some((tag, subject)) = link_tag_of(error)
        && let Some(refusal) = refusal(step, tag)
    {
        let reason = matches!(refusal, Refusal::LocalError)
            .then(|| frontend::common::refusal_tags::reason_after(detail, tag))
            .flatten();
        return (refusal.said(&subject), reason);
    }
    if step.writes_a_copy() {
        return (crate::copies::share_failed(error), None);
    }
    // A failure of the copies' own reading or comparison, inside an exchange.
    if let Some(said) = crate::copies::failure_said(error) {
        return (said, crate::copies::reason_said(error, detail));
    }
    (
        tr!(exchange_failed_untagged(error = error.to_string())),
        None,
    )
}

/// How an ending of an exchange is said. One sentence per variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Said {
    Same,
    SentFirst,
    SentNewer,
    Sent,
    ReceivedNewer,
    ReceivedBoth,
    ReceivedNoCommon,
    Received,
    PeerEnded,
    OtherProject,
    TheirsNeedsNewer,
    TheirsUnreadable,
    ReceivedPeerLeft,
    SentUnreadable,
    SentNotTaken,
    PeerLeft,
    GuestDeclined,
    NoResultGuest,
    PeerNeedsNewer,
    PeerCannotRead,
    NotTakenHeld,
    NotTakenOther,
    ResultSent,
    NothingSent,
    ResultUnreadable,
    ResultNotTaken,
    /// The host merged here and sent nothing back.
    NothingSentMerged,
    /// A result nobody filled in: it claims nothing.
    Unsaid,
}

impl Said {
    #[cfg(test)]
    pub(crate) const ALL: [Said; 28] = [
        Said::Same,
        Said::SentFirst,
        Said::SentNewer,
        Said::Sent,
        Said::ReceivedNewer,
        Said::ReceivedBoth,
        Said::ReceivedNoCommon,
        Said::Received,
        Said::PeerEnded,
        Said::OtherProject,
        Said::TheirsNeedsNewer,
        Said::TheirsUnreadable,
        Said::ReceivedPeerLeft,
        Said::SentUnreadable,
        Said::SentNotTaken,
        Said::PeerLeft,
        Said::GuestDeclined,
        Said::NoResultGuest,
        Said::PeerNeedsNewer,
        Said::PeerCannotRead,
        Said::NotTakenHeld,
        Said::NotTakenOther,
        Said::ResultSent,
        Said::NothingSent,
        Said::ResultUnreadable,
        Said::ResultNotTaken,
        Said::NothingSentMerged,
        Said::Unsaid,
    ];

    /// The sentence, about the device `peer`.
    pub(crate) fn said(self, peer: &str) -> LocalizedString {
        let peer = display_label(peer);
        match self {
            Said::Same => tr!(exchange_said_same(peer = peer)),
            Said::SentFirst => tr!(exchange_said_sent_first(peer = peer)),
            Said::SentNewer => tr!(exchange_said_sent_newer(peer = peer)),
            Said::Sent => tr!(exchange_said_sent(peer = peer)),
            Said::ReceivedNewer => tr!(exchange_said_received_newer(peer = peer)),
            Said::ReceivedBoth => tr!(exchange_said_received_both(peer = peer)),
            Said::ReceivedNoCommon => tr!(exchange_said_received_no_common(peer = peer)),
            Said::Received => tr!(exchange_said_received(peer = peer)),
            Said::PeerEnded => tr!(exchange_said_peer_ended(peer = peer)),
            Said::OtherProject => tr!(exchange_said_other_project(peer = peer)),
            Said::TheirsNeedsNewer => tr!(exchange_said_theirs_needs_newer(peer = peer)),
            Said::TheirsUnreadable => tr!(exchange_said_theirs_unreadable(peer = peer)),
            Said::ReceivedPeerLeft => tr!(exchange_said_received_peer_left(peer = peer)),
            Said::SentUnreadable => tr!(exchange_said_sent_unreadable(peer = peer)),
            Said::SentNotTaken => tr!(exchange_said_sent_not_taken(peer = peer)),
            Said::PeerLeft => tr!(exchange_said_peer_left(peer = peer)),
            Said::GuestDeclined => tr!(exchange_said_guest_declined(peer = peer)),
            Said::NoResultGuest => tr!(exchange_said_no_result_guest(peer = peer)),
            Said::PeerNeedsNewer => tr!(exchange_said_peer_needs_newer(peer = peer)),
            Said::PeerCannotRead => tr!(exchange_said_peer_cannot_read(peer = peer)),
            Said::NotTakenHeld => tr!(exchange_said_not_taken_held(peer = peer)),
            Said::NotTakenOther => tr!(exchange_said_not_taken_other(peer = peer)),
            Said::ResultSent => tr!(exchange_said_result_sent(peer = peer)),
            Said::NothingSent => tr!(exchange_said_nothing_sent(peer = peer)),
            Said::ResultUnreadable => tr!(exchange_said_result_unreadable(peer = peer)),
            Said::ResultNotTaken => tr!(exchange_said_result_not_taken(peer = peer)),
            Said::NothingSentMerged => tr!(exchange_said_nothing_sent_merged(peer = peer)),
            Said::Unsaid => tr!(exchange_said_unsaid()),
        }
    }
}

/// A device's label as it is shown: the label it gave, or a name for a device
/// that gave none.
pub(crate) fn display_label(label: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        tr!(exchange_unnamed_device()).resolve_now()
    } else {
        label.to_string()
    }
}

/// The host's exchange ended with `outcome`, the two standing as `relation`.
pub(crate) fn served(outcome: &ServeLinkOutcome, relation: &LinkRelation) -> Said {
    use LinkRelation as R;
    use ServeLinkOutcome as O;
    match outcome {
        O::Failed => Said::Unsaid,
        O::Identical => Said::Same,
        O::SentMine => match relation {
            R::None => Said::SentFirst,
            R::MineIsNewer => Said::SentNewer,
            _ => Said::Sent,
        },
        O::Received => match relation {
            R::OtherIsNewer => Said::ReceivedNewer,
            R::BothChanged => Said::ReceivedBoth,
            R::NoCommonState => Said::ReceivedNoCommon,
            _ => Said::Received,
        },
        O::PeerDeclined => Said::PeerEnded,
        O::DifferentProject => Said::OtherProject,
        O::ReceivedUnreadable => match relation {
            R::OtherNeedsNewerVersion => Said::TheirsNeedsNewer,
            _ => Said::TheirsUnreadable,
        },
        O::ReceivedPeerLeft => Said::ReceivedPeerLeft,
        O::SentUnreadable => Said::SentUnreadable,
        O::SentNotTaken => Said::SentNotTaken,
        O::PeerLeft => Said::PeerLeft,
    }
}

/// The host's answer to the other device ended with `outcome`, the project here
/// holding the two brought together when `merged`.
pub(crate) fn replied(outcome: &ReplyLinkOutcome, merged: bool) -> Said {
    match outcome {
        ReplyLinkOutcome::Failed => Said::Unsaid,
        ReplyLinkOutcome::Sent => Said::ResultSent,
        ReplyLinkOutcome::NothingSent if merged => Said::NothingSentMerged,
        ReplyLinkOutcome::NothingSent => Said::NothingSent,
        ReplyLinkOutcome::SentUnreadable => Said::ResultUnreadable,
        ReplyLinkOutcome::SentNotTaken => Said::ResultNotTaken,
    }
}

/// The guest's exchange ended with `outcome`, the two standing as `relation`
/// (seen from this side).
pub(crate) fn joined(outcome: &JoinLinkOutcome, relation: &JoinRelation) -> Said {
    use JoinLinkOutcome as O;
    use JoinRelation as R;
    match outcome {
        O::Failed => Said::Unsaid,
        O::Identical => Said::Same,
        O::SentMine => match relation {
            R::MineIsNewer => Said::SentNewer,
            _ => Said::Sent,
        },
        O::Received => match relation {
            R::OtherIsNewer => Said::ReceivedNewer,
            R::BothChanged => Said::ReceivedBoth,
            R::NoCommonState => Said::ReceivedNoCommon,
            _ => Said::Received,
        },
        O::Declined => Said::GuestDeclined,
        O::DifferentProject => Said::OtherProject,
        O::NoResult => Said::NoResultGuest,
        O::PeerCouldNotRead => match relation {
            R::OtherNeedsNewerVersion => Said::PeerNeedsNewer,
            _ => Said::PeerCannotRead,
        },
        O::ReceivedNotTaken => match relation {
            R::DifferentProject => Said::NotTakenOther,
            _ => Said::NotTakenHeld,
        },
        O::ReceivedUnreadable => match relation {
            R::OtherNeedsNewerVersion => Said::TheirsNeedsNewer,
            _ => Said::TheirsUnreadable,
        },
    }
}

#[cfg(test)]
mod tests;
