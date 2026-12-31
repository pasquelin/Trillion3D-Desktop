//! What a module emits its own topics through (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7, §4): a handle made
//! at its preparation (`PrepareContext::emitter`), for one topic its sets of commands declare
//! and for one life of the module.
//!
//! An event says an instant — a device plugged in, a device gone —, which a client sees come
//! without reading a list again; what lasts stays a fact the module publishes.
//!
//! The handle opens nothing and publishes nothing durable, so it may be shared: it is `Clone`,
//! `Send` and `Sync`, kept in the running state of the module, on one of its threads, or in the
//! state of the module in the world, where its commands reach it. It holds the frozen registry
//! of the commands, the topic, and where the life of the module is read. An emission reads that
//! life without a lock, then emits on the main track, at step 0 and for no invocation, as the
//! host says the changes of the modules: nothing allocated, no lock taken, allowed anywhere, a
//! step included. A life that ended emits nothing. The life is read once, before the emission:
//! a call that read it just before the stop may emit once after it, which a client takes for an
//! event close to the stop, never for a false one.

use std::sync::Arc;

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{EventPayload, InvocationId, Registry, TopicId};

use crate::host::ModuleBoard;

/// What emits one topic of a module for one life of it. Clonable, `Send` and `Sync`.
#[derive(Clone)]
pub struct TopicEmitter {
    /// The frozen registry of the commands, shared.
    commands: Arc<Registry>,
    /// The topic, found once in the registry.
    topic: TopicId,
    /// The board of the host, the place of the module on it, and the life the handle was made
    /// for: where the life is read.
    board: Arc<ModuleBoard>,
    place: usize,
    instance: u32,
}

impl TopicEmitter {
    /// The emitter of `topic`, found in `commands`, for the life `instance` of the module at
    /// `place` on `board`.
    pub(crate) fn new(
        commands: Arc<Registry>,
        topic: TopicId,
        board: Arc<ModuleBoard>,
        (place, instance): (usize, u32),
    ) -> Self {
        Self {
            commands,
            topic,
            board,
            place,
            instance,
        }
    }

    /// Emits the topic with `payload`, while the life it was made for lives: whether an event
    /// was recorded. A life that ended emits nothing and gives `false`; so does a topic nobody
    /// listens to, for two atomic loads in all — the life, then the listeners of the topic.
    /// Otherwise, after those two loads, a fixed record into a queue without a lock. Never
    /// allocates.
    pub fn emit(&self, payload: EventPayload) -> bool {
        let lives = self
            .board
            .entries
            .get(self.place)
            .is_some_and(|entry| entry.lives(self.instance));
        lives && emit_for_module(&self.commands, self.topic, payload)
    }
}

/// Emits `topic` with `payload` as every event of a module is emitted — by its emitter, or by
/// the host saying its changes: on the main track, at step 0, for no invocation. Whether an
/// event was recorded. Never allocates.
pub(crate) fn emit_for_module(registry: &Registry, topic: TopicId, payload: EventPayload) -> bool {
    registry.emit(
        topic,
        TrackId::MAIN,
        TickIndex(0),
        InvocationId::NONE,
        payload,
    )
}

impl core::fmt::Debug for TopicEmitter {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TopicEmitter")
            .field("topic", &self.topic)
            .field("place", &self.place)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}
