//! The record of what the scene node applied, and at which step
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md
//! §3.15, « le rejeu »): the order of the groups is the same at each run, the step each is made
//! at is not — the node cuts by the clock. Each passage that moved something writes one record
//! of fixed size into a ring its track alone writes, read from any thread without a lock. A
//! passage that did nothing writes nothing: a scene at rest costs nothing.

use core::num::NonZeroUsize;

use t3dd_base::{TickIndex, pair_of_word, word_of_pair};
use t3dd_collections::{FixedRecord, RingReader, SequencedRing};
use t3dd_ecs::{EcsError, World};

use crate::project::resource::SceneWorld;

/// What one passage of the scene node did (`t3dd.scene.slice.v1`, three words).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SliceRecord {
    /// The last step the track played before it: the next one sees what it applied.
    pub tick: TickIndex,
    /// The handles reserved.
    pub reserved: u32,
    /// The groups applied.
    pub groups: u32,
    /// The entities destroyed.
    pub destroyed: u32,
    /// The works ended.
    pub finished: u32,
}

impl FixedRecord for SliceRecord {
    /// Fixed (format): the words of a record of `t3dd.scene.slice.v1`: the step, the handles and
    /// the groups, the entities destroyed and the works ended.
    const WORDS: usize = 3;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let words = [
            self.tick.0,
            word_of_pair([self.reserved, self.groups]),
            word_of_pair([self.destroyed, self.finished]),
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let mut words = words.iter().copied();
        let mut word = || words.next().unwrap_or_default();
        let tick = TickIndex(word());
        let [reserved, groups] = pair_of_word(word());
        let [destroyed, finished] = pair_of_word(word());
        Self {
            tick,
            reserved,
            groups,
            destroyed,
            finished,
        }
    }
}

/// Keeps from now on the record of what the scene node does in `world`, its last `passages`
/// ones: as many as the steps of the history of the track (`frame.history.span_ms`), the node
/// passing once per step at most. What reads it, from any thread. Called again, it reserves a
/// ring anew and what the first held is left to its readers.
///
/// # Errors
///
/// `UnknownType` when the scene is not installed in `world` (`install`).
pub fn record_slices(
    world: &mut World,
    passages: NonZeroUsize,
) -> Result<RingReader<SliceRecord>, EcsError> {
    let mut state = world.resource_mut::<SceneWorld>()?;
    let ring = SequencedRing::new(passages);
    let reader = ring.reader();
    state.slices = Some(ring);
    Ok(reader)
}
