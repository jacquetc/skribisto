// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! How long a tip has left. Pure: every instant is passed in.
//!
//! ## Time is charged only while the tip can be read
//!
//! A tip pauses while the pointer rests on it, while the keyboard focus is on
//! one of its buttons, and while distraction-free mode has the whole status bar
//! put away. The first two are the same courtesy a message gets anywhere else
//! in this application, and the second is what makes a timed message acceptable
//! to a reader who needs longer (WCAG 2.2.1). The third is plain honesty: a
//! minute that passed with the tip out of sight was not a minute it was shown.
//!
//! ## Why it charges whole intervals rather than tracking the edges
//!
//! [`TipClock::advance`] is called whenever anything looks at the clock: on a
//! frame, and whenever a pause begins or ends. Each call charges the interval
//! since the previous one, **under the pause state that held during it**, then
//! records the new state. So a pause that begins is settled at the moment it
//! begins, and one that ends starts the charge again from that moment.
//!
//! The alternative, a counter of who is holding the tip paused, has to be
//! released by every holder on every path, and a holder that goes away without
//! saying so (a window closed with the pointer over the tip) leaves the tip
//! paused for good. Here a holder that disappears is simply no longer true the
//! next time the question is asked.

use std::time::{Duration, Instant};

/// What the clock asks for after an [`advance`](TipClock::advance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// Running: look again at this instant, when the tip is due to leave.
    Sleep(Instant),
    /// Paused: nothing is due. Whatever ends the pause must ask again.
    Paused,
    /// The tip has had its time.
    Expired,
}

/// One tip's remaining time.
#[derive(Debug, Clone)]
pub struct TipClock {
    remaining: Duration,
    last: Instant,
    was_paused: bool,
}

impl TipClock {
    /// A clock for a tip shown at `now` that may stay for `dwell`.
    pub fn start(now: Instant, dwell: Duration) -> Self {
        Self {
            remaining: dwell,
            last: now,
            was_paused: false,
        }
    }

    /// Charge the time since the last call, then answer for the state now.
    ///
    /// `paused` is whether anything holds the tip at `now`; it governs the
    /// interval that starts here, not the one that just ended.
    pub fn advance(&mut self, now: Instant, paused: bool) -> Tick {
        if !self.was_paused {
            let elapsed = now.saturating_duration_since(self.last);
            self.remaining = self.remaining.saturating_sub(elapsed);
        }
        self.last = now;
        self.was_paused = paused;
        if self.remaining.is_zero() {
            Tick::Expired
        } else if paused {
            Tick::Paused
        } else {
            Tick::Sleep(now + self.remaining)
        }
    }

    /// What is left, as of the last [`advance`](Self::advance).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn remaining(&self) -> Duration {
        self.remaining
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_running_tip_asks_to_be_woken_when_it_is_due() {
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        assert_eq!(clock.advance(t0, false), Tick::Sleep(t0 + MINUTE));
        assert_eq!(
            clock.advance(t0 + secs(20), false),
            Tick::Sleep(t0 + MINUTE)
        );
    }

    #[test]
    fn it_expires_once_its_time_has_passed() {
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        assert_eq!(clock.advance(t0 + MINUTE, false), Tick::Expired);
    }

    #[test]
    fn a_late_look_still_expires_it() {
        // The window was asleep past the deadline: nothing woke it on time.
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        assert_eq!(clock.advance(t0 + secs(600), false), Tick::Expired);
    }

    #[test]
    fn time_spent_paused_is_not_charged() {
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        // Ten seconds shown, then the pointer rests on it for five minutes.
        assert_eq!(clock.advance(t0 + secs(10), true), Tick::Paused);
        assert_eq!(clock.remaining(), secs(50));
        assert_eq!(clock.advance(t0 + secs(310), true), Tick::Paused);
        assert_eq!(clock.remaining(), secs(50));
        // The pointer leaves: fifty seconds are left from that moment.
        assert_eq!(
            clock.advance(t0 + secs(310), false),
            Tick::Sleep(t0 + secs(360))
        );
    }

    #[test]
    fn the_time_before_a_pause_is_charged_when_the_pause_begins() {
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        // No look between the start and the pause: the 59 seconds still count.
        assert_eq!(clock.advance(t0 + secs(59), true), Tick::Paused);
        assert_eq!(clock.remaining(), secs(1));
    }

    #[test]
    fn a_tip_whose_time_ran_out_before_a_pause_began_does_not_linger() {
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        assert_eq!(clock.advance(t0 + secs(61), true), Tick::Expired);
    }

    #[test]
    fn a_pause_that_ended_unannounced_costs_only_the_gap() {
        // Whoever held the tip went away without a look at the clock (a window
        // closed with the pointer on the tip). The gap until the next look is
        // treated as paused, and the tip then runs on normally.
        let t0 = Instant::now();
        let mut clock = TipClock::start(t0, MINUTE);
        assert_eq!(clock.advance(t0 + secs(10), true), Tick::Paused);
        assert_eq!(
            clock.advance(t0 + secs(40), false),
            Tick::Sleep(t0 + secs(90))
        );
    }

    #[test]
    fn a_clock_that_goes_backwards_charges_nothing() {
        let t0 = Instant::now() + secs(100);
        let mut clock = TipClock::start(t0, MINUTE);
        assert_eq!(
            clock.advance(t0 - secs(5), false),
            Tick::Sleep(t0 - secs(5) + MINUTE)
        );
    }
}
