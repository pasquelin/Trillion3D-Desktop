//! The one sorter of the events of a host, as its service loop holds it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! amendments 64, 65 and 66): written once for both hosts. The loop takes it at its birth and
//! sorts with it at each lot, after the last emitter of the lot; where it decides to sleep, it
//! sorts without a lot what another thread emitted, two passes at rest at least an interval
//! apart; the end of the stop sorts what its last look told. A host without a track counts its
//! passes at rest in its state; a host with a conductor sorts at rest at the end of each cycle.

use t3dd_base::{EngineError, Nanos};
use t3dd_command::{EventSorter, Registry};

use crate::boot::error;

/// What a look of the sorter at rest did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RestPass {
    /// No event waits.
    Idle,
    /// Events wait, their pass due at this instant, the end of the interval.
    Waiting(Nanos),
    /// The pass ran.
    Sorted,
}

/// The sorter of a host, and when its next pass at rest may come.
pub(crate) struct HostSorter {
    /// The one sorter of the registry of the host.
    sorter: EventSorter,
    /// When the next pass at rest may come: `None` before the first.
    next_at_rest: Option<Nanos>,
}

impl HostSorter {
    /// The one sorter of `commands`, taken by the loop of its host at its birth, no pass at rest
    /// run yet.
    ///
    /// # Errors
    ///
    /// The sorter taken already: no other part of a host takes it, so a registry just built
    /// always gives it.
    pub(crate) fn taken(commands: &Registry) -> Result<Self, EngineError> {
        let sorter = commands
            .event_sorter()
            .ok_or_else(|| error::part("the sorter of the events", &"taken already"))?;
        Ok(Self {
            sorter,
            next_at_rest: None,
        })
    }

    /// The pass of a lot, after its last emitter, whatever the interval: what the lot emitted is
    /// numbered in it, and its readers woken; so is what another thread emitted since the last
    /// pass. One atomic read when nothing was emitted; nothing allocates once a topic has its
    /// ring.
    pub(crate) fn sort(&mut self, commands: &Registry) {
        let _sorted = commands.sort_events(&mut self.sorter);
    }

    /// Whether events wait for the sorter and their pass at rest may come at the instant `now`
    /// reads: the interval since the last pass at rest ended. One atomic read when none wait,
    /// the clock not read.
    pub(crate) fn due_at_rest(&self, commands: &Registry, now: impl FnOnce() -> Nanos) -> bool {
        commands.events_pending() && self.next_at_rest.is_none_or(|due| due <= now())
    }

    /// The pass at rest, without a lot, when it is due (`due_at_rest`): the events another
    /// thread emitted since the last pass numbered, and the endpoint woken for their readers; the
    /// next pass at rest no sooner than `event.sort_interval_us` after its end, `now` read again,
    /// so that an emitter faster than a pass never keeps a core at work. It never sleeps. One
    /// atomic read when no event waits, and one more, with the clock, while their pass is not
    /// due; the interval read from `commands` only by a pass.
    pub(crate) fn sort_at_rest(
        &mut self,
        commands: &Registry,
        now: impl Fn() -> Nanos,
    ) -> RestPass {
        if !commands.events_pending() {
            return RestPass::Idle;
        }
        if let Some(due) = self.next_at_rest
            && due > now()
        {
            return RestPass::Waiting(due);
        }
        self.sort(commands);
        self.next_at_rest = Some(now().saturating_add(commands.event_sort_interval()));
        RestPass::Sorted
    }

    /// When the loop wakes of itself for the events that wait, their pass at rest not due yet:
    /// the end of the interval; `None` when no event waits, or before the first pass at rest,
    /// which is due at once.
    pub(crate) fn next_at_rest(&self, commands: &Registry) -> Option<Nanos> {
        self.next_at_rest.filter(|_| commands.events_pending())
    }

    /// The end of the interval of the last pass at rest while it runs: an emitter is active, and
    /// a wake before that end brings no pass. Once past, forgotten — a pass is due at once, as
    /// before the first —, so that the clock is read again only after a pass: nothing is read
    /// while no event comes.
    pub(crate) fn active_until(&mut self, now: impl FnOnce() -> Nanos) -> Option<Nanos> {
        let due = self.next_at_rest?;
        if due > now() {
            return Some(due);
        }
        self.next_at_rest = None;
        None
    }
}
