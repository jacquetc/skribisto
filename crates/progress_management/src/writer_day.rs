// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The day a progress row is filed under: today on the writer's calendar, carried as
//! midnight UTC (the encoding every day of the history uses; see `figures`).
//!
//! The one source of that day for this program: the window's recorder and the merge
//! of two copies both take it from here, so that a merge files today's row under the
//! very day the window goes on filling. The writer's calendar is the machine's time
//! zone, as jiff reads it ([`zone`]); the window reads the zone of every date it
//! shows from here too.
//!
//! A test sets the zone, or the day itself, for its own thread ([`override_zone`],
//! [`override_today`]): what reads the day on that thread then reads that one. An
//! operation that runs on another thread takes the day when it is made, on the
//! caller's thread (`copy_management`'s merge does).
//!
//! Hand-written, not generated.

use chrono::{DateTime, NaiveDate, Utc};
use jiff::tz::TimeZone;
use std::cell::RefCell;

thread_local! {
    static ZONE: RefCell<Option<TimeZone>> = const { RefCell::new(None) };
    static TODAY: RefCell<Option<NaiveDate>> = const { RefCell::new(None) };
}

/// The writer's time zone: the machine's, or the one a test set on this thread.
pub fn zone() -> TimeZone {
    ZONE.with(|z| z.borrow().clone())
        .unwrap_or_else(TimeZone::system)
}

/// The calendar day `at` falls on in `zone`. `None` past what a date can hold.
pub fn date_in(zone: &TimeZone, at: DateTime<Utc>) -> Option<NaiveDate> {
    let ts = jiff::Timestamp::new(at.timestamp(), at.timestamp_subsec_nanos() as i32).ok()?;
    let date = ts.to_zoned(zone.clone()).date();
    NaiveDate::from_ymd_opt(
        i32::from(date.year()),
        u32::try_from(date.month()).ok()?,
        u32::try_from(date.day()).ok()?,
    )
}

/// Today on the writer's calendar: the day a test set on this thread, or the day it
/// is now in [`zone`].
pub fn today() -> NaiveDate {
    TODAY
        .with(|t| *t.borrow())
        .or_else(|| date_in(&zone(), Utc::now()))
        .unwrap_or_else(|| Utc::now().date_naive())
}

/// `day` as the history carries it: midnight UTC.
pub fn key(day: NaiveDate) -> DateTime<Utc> {
    day.and_hms_opt(0, 0, 0)
        .expect("midnight is a valid time")
        .and_utc()
}

/// [`today`] as the history carries it.
pub fn today_key() -> DateTime<Utc> {
    key(today())
}

/// Puts back the zone a test replaced, when it goes out of scope.
#[must_use = "the override ends when the guard is dropped"]
pub struct ZoneGuard {
    previous: Option<TimeZone>,
}

impl Drop for ZoneGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ZONE.with(|z| *z.borrow_mut() = previous);
    }
}

/// Make [`zone`] answer `zone` on this thread until the guard drops. For tests.
pub fn override_zone(zone: TimeZone) -> ZoneGuard {
    ZoneGuard {
        previous: ZONE.with(|z| z.borrow_mut().replace(zone)),
    }
}

/// Puts back the day a test replaced, when it goes out of scope.
#[must_use = "the override ends when the guard is dropped"]
pub struct TodayGuard {
    previous: Option<NaiveDate>,
}

impl Drop for TodayGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        TODAY.with(|t| *t.borrow_mut() = previous);
    }
}

/// Make [`today`] answer `day` on this thread until the guard drops. For tests.
pub fn override_today(day: NaiveDate) -> TodayGuard {
    TodayGuard {
        previous: TODAY.with(|t| t.borrow_mut().replace(day)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One instant, two calendars: a zone fourteen hours ahead and one twelve behind
    /// put 2026-11-10T12:00Z on two different days, and the override is per thread.
    #[test]
    fn the_day_is_the_writers_zone_s_and_a_test_can_set_either() {
        let at = DateTime::parse_from_rfc3339("2026-11-10T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let ahead = TimeZone::fixed(jiff::tz::offset(14));
        let behind = TimeZone::fixed(jiff::tz::offset(-12));
        assert_eq!(date_in(&ahead, at), NaiveDate::from_ymd_opt(2026, 11, 11));
        assert_eq!(date_in(&behind, at), NaiveDate::from_ymd_opt(2026, 11, 10));
        {
            let _zone = override_zone(ahead.clone());
            assert_eq!(zone(), ahead);
            let day = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
            let _day = override_today(day);
            assert_eq!(today(), day);
            assert_eq!(today_key().to_rfc3339(), "2026-01-02T00:00:00+00:00");
        }
        assert_eq!(zone(), TimeZone::system());
    }
}
