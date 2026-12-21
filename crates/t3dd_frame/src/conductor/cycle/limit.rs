//! `frame.tracks.limit` reloaded while the loop runs (`docs/specs/P1-coeur-du-moteur/
//! 002-boucle-d-image`, §9). A new limit waits for the reload of the port of end
//! (`COMPLETION_PORT`): node S2 of the main track tells the conductor the value that waits; when
//! the port must hold another count of lots, node S6 of the next lot of service of the main track
//! reserves it, off the steps; on the return of that lot, the conductor puts it in the place of
//! the port before, which stays registered until its lots in flight are home, gives the table of
//! the tracks and the facade the new limit, and says the port reloaded, for node S1 to push. No
//! port, nor list of ports, is reserved or dropped on the conductor's thread: a reload in a
//! steady state allocates nothing there.
//!
//! A limit lowered below the tracks that live removes none: the port keeps room for each lot
//! they may have in flight, and no track is added until fewer live than the limit.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_tasks::{CompletionPort, Scheduler};

use super::FrameConductor;
use crate::conductor::COMPLETION_PORT;
use crate::conductor::lot::PortOrder;
use crate::conductor::port::RetiredPort;
use crate::conductor::service::ServiceSource;
use crate::conductor::waiter::ConductorWaiter;
use crate::step::Waiting;

/// The reload of `frame.tracks.limit` under way: the value that waits, as the lots of service of
/// the main track told it, and the port of end ordered for it. Empty, nothing is under way and
/// no lot is asked for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct LimitReload {
    /// The value that waits for the reload.
    wait: Waiting<u16>,
    /// The order in force: a port made for another is not taken.
    generation: u64,
    /// The limit a port is ordered for.
    aimed: Option<usize>,
    /// The lots of the port ordered, until a port of them is taken: asked of each lot of service
    /// of the main track meanwhile.
    ordered: Option<NonZeroUsize>,
}

impl LimitReload {
    /// Whether a port is ordered: the next lot of service of the main track reserves it.
    #[inline]
    pub(super) fn owed(&self) -> bool {
        self.ordered.is_some()
    }

    /// The port asked of the lot of service of the main track `order` leaves in, when one is
    /// ordered: its lots, the wake of the conductor `waiter` waits by, and the places of the list
    /// of the ports replaced, `retired` of them held now, plus one. A test of an `Option` when none
    /// is.
    pub(super) fn ask_port(
        &self,
        order: &mut PortOrder,
        waiter: &dyn ConductorWaiter,
        retired: usize,
    ) {
        let Some(capacity) = self.ordered else {
            return;
        };
        order.wanted = Some((capacity, waiter.wake_handle()));
        order.generation = self.generation;
        order.retired_places = retired.saturating_add(1);
    }

    /// No port is ordered any more; one made for the order before is not taken.
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.aimed = None;
        self.ordered = None;
    }
}

impl FrameConductor {
    /// The lots the port of end holds for a limit of `limit` tracks and `stages` stages: one per
    /// track the limit admits, or per track that lives past a limit lowered, plus one per stage,
    /// one at least.
    pub(super) fn port_room(&self, limit: usize, stages: usize) -> usize {
        self.tracks_room(limit).saturating_add(stages.max(1))
    }

    /// The tracks an image takes a slot of for a limit of `limit`: one per track the limit
    /// admits, or per track that lives past a limit lowered.
    pub(super) fn tracks_room(&self, limit: usize) -> usize {
        limit.max(self.tracks.len())
    }

    /// The wait of `frame.tracks.limit` a lot of service of the main track told: a new value is
    /// reloaded, at once when the port holds the lots it needs, otherwise once a port of them is
    /// reserved. A reload said and not pushed is taken back: the registry would put in force a
    /// value the table does not hold. The end of a wait leaves the limit as it is, the order
    /// cancelled. Nothing when nothing was told.
    pub(super) fn follow_limit_wait(
        &mut self,
        told: &mut Waiting<u16>,
        services: &mut dyn ServiceSource,
    ) {
        let told = core::mem::take(told);
        if told == Waiting::Nothing {
            return;
        }
        self.limit_reload.wait.follow(told);
        let Some(limit) = self.limit_reload.wait.value().map(usize::from) else {
            self.limit_reload.cancel();
            return;
        };
        if self.limit_reload.aimed == Some(limit) {
            return;
        }
        self.unsay_common_reloaded(COMPLETION_PORT);
        self.limit_reload.cancel();
        let room = self.port_room(limit, self.held_stages);
        if room == self.port.capacity() {
            self.take_limit(limit, services);
        } else {
            self.limit_reload.aimed = Some(limit);
            self.limit_reload.ordered = NonZeroUsize::new(room);
        }
    }

    /// The port node S6 reserved, back in `order`: put in the place of the port before, then
    /// the limit it was ordered for taken. A port of an order no longer held, or too small for
    /// the tracks born and the stages added since, goes back to the lot, which drops it; a port
    /// of the right size is ordered again then. The port before stays registered while lots come
    /// back through it; otherwise it goes back to the lot. A test of an `Option` when no port
    /// came.
    pub(super) fn take_port(
        &mut self,
        order: &mut PortOrder,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) {
        let Some(fresh) = order.fresh.take() else {
            return;
        };
        let held = order.generation == self.limit_reload.generation;
        let Some(limit) = self.limit_reload.aimed.filter(|_| held) else {
            order.dropped = Some(fresh);
            return;
        };
        let room = self.port_room(limit, self.held_stages);
        if fresh.capacity() < room {
            self.limit_reload.generation = self.limit_reload.generation.wrapping_add(1);
            self.limit_reload.ordered = NonZeroUsize::new(room);
            order.dropped = Some(fresh);
            return;
        }
        let id = match scheduler.register_port(Arc::clone(&fresh) as Arc<dyn CompletionPort>) {
            Ok(id) => id,
            Err(refused) => {
                // The limit before stays in force, the value waiting: a write of another value
                // orders a port again (the same value written again leaves the wait as it is).
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    t3dd_journal::joined_text!(
                        crate::settings::FrameTracksSettings::LIMIT_NAME,
                        " stays at {}: the scheduler refused the port of end of {} lots ({})"
                    ),
                    self.tracks.limit(),
                    fresh.capacity(),
                    t3dd_base::HasErrorCode::code(&refused).as_str()
                );
                self.limit_reload.cancel();
                order.dropped = Some(fresh);
                return;
            }
        };
        fresh.take_hooks_of(&self.port);
        match self.replace_port(scheduler, fresh, id) {
            Ok(old) => order.dropped = Some(old),
            Err(retired) => {
                // The list full: the one node S6 reserved takes its ports, and the full one goes
                // back to the lot, empty. No allocation here.
                if self.retired.len() == self.retired.capacity()
                    && order.retired_room.capacity() > self.retired.len()
                {
                    order.retired_room.append(&mut self.retired);
                    core::mem::swap(&mut self.retired, &mut order.retired_room);
                }
                self.retired.push(retired);
            }
        }
        self.take_limit(limit, services);
    }

    /// A port replaced and unregistered, its lots all back, given to the lot of service of the
    /// main track `order` leaves in, whose node S6 drops it: one per lot, the next waiting for
    /// the next lot. No allocation, nor a port dropped, here; a test of a count when none waits.
    /// `retired` the ports replaced, `released` those of them unregistered. Whether one was
    /// given: something the lot does, never counted idle.
    pub(super) fn give_released_port(
        retired: &mut Vec<RetiredPort>,
        released: &mut usize,
        order: &mut PortOrder,
    ) -> bool {
        if *released == 0 || order.released.is_some() {
            return false;
        }
        let Some(at) = retired.iter().position(|port| port.released) else {
            return false;
        };
        order.released = Some(retired.swap_remove(at).port);
        *released -= 1;
        true
    }

    /// The ports replaced the conductor still holds, registered or waiting to be dropped. Read by
    /// the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn ports_replaced(&self) -> usize {
        self.retired.len()
    }

    /// The lots of the port of end ordered for a new `frame.tracks.limit` and not yet taken, when
    /// one is. Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn port_ordered(&self) -> Option<usize> {
        self.limit_reload.ordered.map(NonZeroUsize::get)
    }

    /// `limit` taken: the table of the tracks and the facade hold it, the conductor's settings
    /// say it, and the port is said reloaded, for node S1 of the next lot of the main track to
    /// push, which puts the value in force. No allocation: the list said reloaded has room for
    /// it.
    fn take_limit(&mut self, limit: usize, services: &mut dyn ServiceSource) {
        self.tracks.set_limit(limit);
        self.settings.tracks_limit = limit;
        services.tracks_limit(limit);
        self.limit_reload = LimitReload {
            generation: self.limit_reload.generation.wrapping_add(1),
            ..LimitReload::default()
        };
        self.say_common_reloaded(COMPLETION_PORT);
    }
}
