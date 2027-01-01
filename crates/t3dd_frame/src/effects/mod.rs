//! Effects a step emits to the outside, a sound, a burst of particles, a vibration: what a system
//! emits them through (`EffectOutbox`), and, under the option `rollback`, what keeps a step played
//! again from sending them twice (`EffectLedger`) and tells a module that plays them what a correction
//! changed (`EffectBook`)
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15).
//!
//! An effect is an event of presentation (`#[event(presentation)]`): the world ranges it with its
//! step. Without the option, its key is left and nothing of the ledger is compiled.

#[cfg(feature = "rollback")]
mod book;
#[cfg(feature = "rollback")]
mod ledger;

use t3dd_base::StableId;
use t3dd_ecs::{EcsError, Event, EventOutbox, NeedBuild, RunCtx, SystemNeed};

#[cfg(feature = "rollback")]
pub use book::{EffectBook, EffectId, EffectTold};
#[cfg(feature = "rollback")]
pub(crate) use book::{close, forget_after, judge, open, opened};
#[cfg(feature = "rollback")]
pub use ledger::{EffectCounts, EffectLedger, EffectVerdict, LedgerSpec};

/// What a system emits its effects of the type `E` through.
pub struct EffectOutbox<'a, 'w, E> {
    events: EventOutbox<'a, 'w, E>,
}

impl<E: Event> EffectOutbox<'_, '_, E> {
    /// Emits `value`, the effect `key` of its type in this step: the same key each time the step is
    /// played, the rank of an entity for instance. Two effects of one key in one step are told apart
    /// by their order. Without the option `rollback`, the key is left, at no cost.
    #[inline]
    pub fn emit(&mut self, key: u64, value: E) {
        // Fixed (format): the session part of a key a game chose; no identity of an entity has it.
        self.events.send_from(StableId::from_parts(0, key), value);
    }
}

impl<'x, 'y, E: Event> SystemNeed for EffectOutbox<'x, 'y, E> {
    type State = <EventOutbox<'x, 'y, E> as SystemNeed>::State;
    type Item<'a, 'b>
        = EffectOutbox<'a, 'b, E>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        if !E::DECL.presentation {
            return Err(EcsError::DeclarationRefused {
                ty: E::DECL.desc.stable_name,
                reason: "an effect is an event of presentation: write `#[event(presentation)]` on it",
            });
        }
        <EventOutbox<'x, 'y, E> as SystemNeed>::build(need)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let events = <EventOutbox<'x, 'y, E> as SystemNeed>::fetch(state, ctx)?;
        Ok(EffectOutbox { events })
    }
}
