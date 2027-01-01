//! The compare of the two worlds of a pair while it plays, under `frame.pairing.compare`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): node 1 of each side takes
//! the fingerprints of its world as it opens a step, before anything of the step is played, and
//! writes them in a ring of its own; `frame.pairing.status` compares the last step both wrote. No
//! lock: one writer per ring. The ring is made at the first step that needs it, never again while
//! the pair keeps its bounds; off, one word is read per step.

use core::num::NonZeroUsize;
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use t3dd_base::TickIndex;
use t3dd_collections::{ContentHash, FixedRecord, RingRead, RingReader, SequencedRing};
use t3dd_ecs::{ResourceScope, World};

use super::check::fingerprints_into;
use crate::history::PrintRecord;
use crate::settings::{FramePairingSettings, read_copy};

/// Fixed (format): the rank that closes the records of a step.
const END: u64 = u64::MAX;

/// Fixed (structure): the steps a ring holds past the lead of the mirror: the one the authority
/// opens, and the one the mirror may be writing.
const STEPS_PAST_THE_LEAD: usize = 2;

/// The fingerprint of one name at a step; `END` for its rank closes the step.
#[derive(Clone, Copy)]
struct NamedPrint {
    rank: u64,
    print: PrintRecord,
}

impl FixedRecord for NamedPrint {
    const WORDS: usize = 1 + PrintRecord::WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        if let Some((rank, print)) = out.split_first_mut() {
            *rank = self.rank;
            self.print.to_words(print);
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let (rank, print) = words.split_first().unwrap_or((&END, &[]));
        Self {
            rank: *rank,
            print: PrintRecord::from_words(print),
        }
    }
}

/// What a side wrote, for a reader of any thread: none while the setting is off.
#[derive(Default)]
pub(super) struct PostedPrints(ArcSwapOption<Posted>);

/// The ring of a side, and the names its records give by their rank.
struct Posted {
    names: Arc<[&'static str]>,
    ring: RingReader<NamedPrint>,
}

impl Posted {
    /// The last step written whole.
    fn last(&self) -> Option<u64> {
        let newest = self.ring.newest();
        (1..=newest)
            .rev()
            .map_while(|number| match self.ring.get(number) {
                RingRead::Record(record) => Some(record),
                RingRead::NotYet | RingRead::Overwritten => None,
            })
            .find(|record| record.rank == END)
            .map(|record| record.print.tick)
    }

    /// The fingerprints of the step `tick`, each with its name, sorted by name; none when the ring
    /// no longer holds the step whole.
    fn of_step(&self, tick: u64) -> Option<Vec<(&'static str, ContentHash)>> {
        let mut found = Vec::with_capacity(self.names.len());
        let mut whole = false;
        // The records overwritten come first: what is left of a step cut by them has no first name.
        let mut first = None;
        let _ = self.ring.read_after(0, |_, record| {
            if record.print.tick != tick {
                return;
            }
            first = first.or(Some(record.rank));
            if record.rank == END {
                whole = first == Some(0);
            } else if let Some(name) = usize::try_from(record.rank)
                .ok()
                .and_then(|rank| self.names.get(rank))
            {
                found.push((*name, record.print.hash));
            }
        });
        whole.then_some(found)
    }
}

/// The two worlds of a pair at a step both opened.
pub(super) struct ComparedWorlds {
    /// The step: what is compared is the state it starts from.
    pub(super) tick: TickIndex,
    pub(super) authority: Vec<(&'static str, ContentHash)>,
    pub(super) mirror: Vec<(&'static str, ContentHash)>,
}

/// The last step both sides wrote; none while one of them wrote none, or after a step one of the
/// rings lost since: read it again.
pub(super) fn last_compared(
    authority: &PostedPrints,
    mirror: &PostedPrints,
) -> Option<ComparedWorlds> {
    let (authority, mirror) = (authority.0.load(), mirror.0.load());
    let (authority, mirror) = (authority.as_ref()?, mirror.as_ref()?);
    let tick = authority.last()?.min(mirror.last()?);
    Some(ComparedWorlds {
        tick: TickIndex(tick),
        authority: authority.of_step(tick)?,
        mirror: mirror.of_step(tick)?,
    })
}

/// What node 1 of a side keeps to write its fingerprints.
#[derive(Default)]
pub(super) struct StepPrints {
    /// The version of the copies of the settings at the last look; none before any.
    looked_at: Option<u64>,
    /// `frame.pairing.compare`, as the copies said it then.
    on: bool,
    writer: Option<Writer>,
}

/// The ring of a side, and the room of its walk.
struct Writer {
    names: Arc<[&'static str]>,
    ring: SequencedRing<NamedPrint>,
    room: Vec<(&'static str, ContentHash)>,
}

impl StepPrints {
    /// The step `tick` opens in `world`: its fingerprints written when the setting is on.
    pub(super) fn open(
        &mut self,
        tick: TickIndex,
        world: &World,
        lead: u32,
        posted: &PostedPrints,
    ) {
        let version = Some(world.settings_changed_at().0);
        if self.looked_at != version {
            self.looked_at = version;
            self.on = read_copy(world, FramePairingSettings::DECL, |copy| {
                copy.read(FramePairingSettings::COMPARE.field).as_bool()
            })
            .unwrap_or_default();
            if !self.on && self.writer.take().is_some() {
                posted.0.store(None);
            }
        }
        if self.on {
            self.take(tick, world, lead, posted);
        }
    }

    /// Writes the fingerprints of `world` at `tick`. A world that refuses a borrow leaves the step
    /// out: a reader never sees it.
    fn take(&mut self, tick: TickIndex, world: &World, lead: u32, posted: &PostedPrints) {
        let writer = self.writer.get_or_insert_with(|| {
            let names = compared_names(world);
            let steps = usize::try_from(lead)
                .unwrap_or(usize::MAX)
                .saturating_add(STEPS_PAST_THE_LEAD);
            // One record per name, and the one that closes the step.
            let records = names.len().saturating_add(1).saturating_mul(steps);
            let ring = SequencedRing::new(NonZeroUsize::new(records).unwrap_or(NonZeroUsize::MIN));
            posted.0.store(Some(Arc::new(Posted {
                names: Arc::clone(&names),
                ring: ring.reader(),
            })));
            Writer {
                names,
                ring,
                room: Vec::new(),
            }
        });
        if fingerprints_into(world, &mut writer.room).is_err() {
            return;
        }
        let of = |rank, hash| NamedPrint {
            rank,
            print: PrintRecord { tick: tick.0, hash },
        };
        // Both lists are sorted by name; a resource taken out of the world leaves its name without a
        // record, which the record of its absence replaces.
        for (rank, name) in writer.names.iter().enumerate() {
            let hash = writer
                .room
                .binary_search_by_key(name, |(held, _)| *held)
                .ok()
                .and_then(|at| writer.room.get(at))
                .map_or(ContentHash::of(&[]), |(_, hash)| *hash);
            let _ = writer
                .ring
                .push(of(u64::try_from(rank).unwrap_or(END), hash));
        }
        let _ = writer.ring.push(of(END, ContentHash::of(&[])));
    }
}

/// The names `world` is compared on, sorted: its types but the cosmetic ones, and its resources of
/// the simulation.
fn compared_names(world: &World) -> Arc<[&'static str]> {
    let types = world.types();
    let components = types
        .keys()
        .filter_map(|key| types.decl(key).ok())
        .filter(|decl| !decl.cosmetic)
        .map(|decl| decl.desc.stable_name);
    let resources = types.resources();
    let simulated = resources
        .keys()
        .filter_map(|key| resources.decl(key))
        .filter(|decl| matches!(decl.scope, ResourceScope::Simulation(_)))
        .map(|decl| decl.desc.stable_name);
    let mut names: Vec<&'static str> = components.chain(simulated).collect();
    names.sort_unstable();
    names.into()
}

#[cfg(test)]
mod tests {
    use t3dd_base::TickIndex;
    use t3dd_base::test_support::{Outcome, allocations_of};
    use t3dd_ecs::ReflectedValues;
    use t3dd_ecs::TestWorld;
    use t3dd_ecs::spatial::Placement;
    use t3dd_ecs::test_support::test_rules;
    use t3dd_math::WorldPosition;

    use super::{PostedPrints, StepPrints, last_compared};
    use crate::pairing::check::differing;

    /// Fixed (test): the lead of the mirror.
    const LEAD: u32 = 2;

    /// The last step both sides opened is the one compared, the mirror ahead or not, and what parts
    /// the worlds is named. Once its ring is made, a step allocates nothing.
    #[test]
    fn the_last_step_both_opened_is_compared() -> Outcome {
        let world = || TestWorld::new(&[], &[], &test_rules());
        let (truth, mut copy) = (world()?, world()?);
        let (of_truth, of_copy) = (PostedPrints::default(), PostedPrints::default());
        let (mut authority, mut mirror) = (StepPrints::default(), StepPrints::default());
        assert!(last_compared(&of_truth, &of_copy).is_none(), "off");
        for tick in 0..2 {
            mirror.take(TickIndex(tick), &copy, LEAD, &of_copy);
        }
        authority.take(TickIndex(0), &truth, LEAD, &of_truth);
        let equal = last_compared(&of_truth, &of_copy).ok_or("the step 0 is common")?;
        assert_eq!(equal.tick, TickIndex(0));
        assert!(!equal.authority.is_empty());
        assert!(differing(&equal.authority, &equal.mirror).is_empty());

        let _ = copy.create_now(&mut ReflectedValues(&[(
            <Placement as t3dd_ecs::Component>::DECL,
            &Placement {
                position: WorldPosition::from_array([1.0, 0.0, 0.0]),
                ..Placement::default()
            },
        )]))?;
        mirror.take(TickIndex(2), &copy, LEAD, &of_copy);
        let allocations = allocations_of!(|| {
            for tick in 1..=2 {
                authority.take(TickIndex(tick), &truth, LEAD, &of_truth);
            }
        });
        assert_eq!(allocations, 0, "the ring is made once");
        let parted = last_compared(&of_truth, &of_copy).ok_or("the step 2 is common")?;
        assert_eq!(parted.tick, TickIndex(2));
        let names = differing(&parted.authority, &parted.mirror);
        assert!(
            names.contains(&<Placement as t3dd_ecs::Component>::DECL.desc.stable_name),
            "{names:?}"
        );
        Ok(())
    }
}
