//! The rule of `present.images_in_flight = auto`
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md`
//! §3.12): one image in flight while the work of an image holds in a refresh, the least latency;
//! two once the rate is not held, the processor then prepares an image while the card draws the
//! one before. Looked at once per refresh of the display, on the thread of the conductor, from the
//! instant it is given: no clock read here, no shared word, no allocation.

use t3dd_base::{NanoDuration, Nanos};

use crate::settings::InFlightReason;

/// What the rule reads of its settings and of the display.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AutoRules {
    /// The most time the known work of an image takes for one image in flight.
    pub(crate) budget: NanoDuration,
    /// `present.in_flight.hysteresis_ms`.
    pub(crate) hysteresis: NanoDuration,
    /// `present.in_flight.auto_lost_refreshes`.
    pub(crate) lost_refreshes: u32,
}

/// One refresh of the display, as the stage sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Refresh {
    /// Its instant.
    pub(crate) now: Nanos,
    /// Whether the refresh before it was still waiting for an image in flight: missed.
    pub(crate) missed: bool,
    /// The images in flight.
    pub(crate) in_flight: u32,
    /// The known work of the last image, once per image: the processor, and the card where it
    /// says its time.
    pub(crate) work: Option<NanoDuration>,
}

/// The state of the rule for one output.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AutoInFlight {
    /// Why the images in flight are as many as they are: one of the three reasons of `auto`.
    reason: InFlightReason,
    /// The last switch, or the last sign that two are needed; the origin before one.
    held_from: Nanos,
    /// The refreshes missed and the images too long since `counted_from`, at one image in flight.
    over: u32,
    counted_from: Nanos,
}

impl Default for AutoInFlight {
    /// One image in flight, nothing counted.
    fn default() -> Self {
        Self {
            reason: InFlightReason::AutoOne,
            held_from: Nanos(0),
            over: 0,
            counted_from: Nanos(0),
        }
    }
}

impl AutoInFlight {
    /// Why the images in flight are as many as they are.
    pub(crate) fn reason(&self) -> InFlightReason {
        self.reason
    }

    /// Takes one refresh: whether the images in flight changed.
    pub(crate) fn take(&mut self, refresh: &Refresh, rules: &AutoRules) -> bool {
        let long = refresh.work.is_some_and(|work| work > rules.budget);
        let since = |from: Nanos| refresh.now.0.saturating_sub(from.0);
        if self.reason != InFlightReason::AutoOne {
            // An image still in flight at a refresh is one a single image would have missed.
            if long || refresh.missed || refresh.in_flight != 0 {
                self.held_from = refresh.now;
                return false;
            }
            if since(self.held_from) < rules.hysteresis.0 {
                return false;
            }
            return self.switch(InFlightReason::AutoOne, refresh.now);
        }
        if !(long || refresh.missed) {
            return false;
        }
        if self.over == 0 || since(self.counted_from) > rules.hysteresis.0 {
            self.over = 0;
            self.counted_from = refresh.now;
        }
        self.over += 1;
        if self.over < rules.lost_refreshes || since(self.held_from) < rules.hysteresis.0 {
            return false;
        }
        let reason = if refresh.missed {
            InFlightReason::AutoTwoMissed
        } else {
            InFlightReason::AutoTwoLong
        };
        self.switch(reason, refresh.now)
    }

    /// Goes to `reason` at `now`, the count started again.
    fn switch(&mut self, reason: InFlightReason, now: Nanos) -> bool {
        self.reason = reason;
        self.held_from = now;
        self.over = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the period of a display at 120 Hz.
    const PERIOD: u64 = 8_333_333;
    /// Fixed (test): the rules of the declared defaults at that period.
    const RULES: AutoRules = AutoRules {
        budget: NanoDuration(PERIOD / 10 * 9),
        hysteresis: NanoDuration(500_000_000),
        lost_refreshes: 3,
    };
    /// Fixed (test): the refreshes of the hysteresis, and one.
    const HELD: u64 = RULES.hysteresis.0 / PERIOD + 1;

    /// The rule under a simulated clock, one refresh after the other.
    #[derive(Default)]
    struct Sim {
        auto: AutoInFlight,
        refreshes: u64,
        switches: u32,
    }

    impl Sim {
        /// Runs `count` refreshes alike.
        fn run(&mut self, count: u64, missed: bool, in_flight: u32, work: Option<u64>) {
            for _ in 0..count {
                self.refreshes += 1;
                let refresh = Refresh {
                    now: Nanos(self.refreshes * PERIOD),
                    missed,
                    in_flight,
                    work: work.map(NanoDuration),
                };
                self.switches += u32::from(self.auto.take(&refresh, &RULES));
            }
        }
    }

    /// `auto` keeps one image while the work holds, goes to two once refreshes are missed again and
    /// again, stays there while an image is still in flight at a refresh, and comes back to one
    /// after the whole hysteresis without one. Faults seen failing: a switch at the first refresh
    /// missed; a return without the hysteresis; two kept for ever.
    #[test]
    fn in_flight_auto_switches_with_hysteresis() {
        let mut sim = Sim::default();
        sim.run(HELD, false, 0, Some(PERIOD / 4));
        assert_eq!(sim.auto.reason(), InFlightReason::AutoOne);
        // Two refreshes missed are an incident; the third makes a rate not held.
        sim.run(2, true, 1, None);
        assert_eq!(sim.switches, 0);
        sim.run(1, true, 1, None);
        assert_eq!(sim.auto.reason(), InFlightReason::AutoTwoMissed);
        // Late at every refresh: two, as long as it lasts.
        sim.run(HELD * 3, false, 1, None);
        assert_eq!(sim.switches, 1);
        // On time again: back to one after the hysteresis, not before.
        sim.run(HELD - 2, false, 0, None);
        assert_eq!(sim.switches, 1);
        sim.run(2, false, 0, None);
        assert_eq!(sim.auto.reason(), InFlightReason::AutoOne);
        assert_eq!(sim.switches, 2);
    }

    /// Refreshes missed far apart never add up. Fault seen failing: a count that is never started
    /// again.
    #[test]
    fn refreshes_missed_far_apart_do_not_switch() {
        let mut sim = Sim::default();
        sim.run(HELD, false, 0, None);
        for _ in 0..10 {
            sim.run(1, true, 1, None);
            sim.run(HELD, false, 0, None);
        }
        assert_eq!(sim.switches, 0);
    }

    /// Known work past the share of the period asks two images before a refresh is missed; work
    /// just under it keeps one. Fault seen failing: the work not read.
    #[test]
    fn work_past_the_budget_takes_two_images() {
        let mut sim = Sim::default();
        sim.run(HELD, false, 0, Some(RULES.budget.0));
        assert_eq!(sim.switches, 0);
        sim.run(3, false, 0, Some(RULES.budget.0 + 1));
        assert_eq!(sim.auto.reason(), InFlightReason::AutoTwoLong);
    }

    /// Two switches are never closer than the hysteresis, whatever the refreshes say. Fault seen
    /// failing: the time since the last switch not read.
    #[test]
    fn two_switches_are_an_hysteresis_apart() {
        let mut sim = Sim::default();
        sim.run(HELD, false, 0, None);
        sim.run(3, true, 1, None);
        sim.run(HELD, false, 0, None);
        assert_eq!(
            (sim.auto.reason(), sim.switches),
            (InFlightReason::AutoOne, 2)
        );
        sim.run(HELD / 2, true, 1, None);
        assert_eq!(sim.switches, 2);
        sim.run(HELD, true, 1, None);
        assert_eq!(sim.switches, 3);
    }
}
