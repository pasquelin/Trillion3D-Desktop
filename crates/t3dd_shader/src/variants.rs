//! The table of the variants (§3.9): what a draw that finds a combination it did not ask reads,
//! without an allocation and without a lock. A value of the module, built off the image (by a
//! work of the background) and published at a point of service; the owners keep the one they were
//! given until the next.
//!
//! **The lookup is an open addressing with linear probing** over a table of a power of two, filled
//! at most to one half: a lookup reads one or two neighbouring slots of one cache line on average,
//! hashed by the one mixer of the engine. Exact keys (a recipe and the word of its values) need no
//! ordering; a sorted array with a binary search would read log₂ n far slots.
//!
//! **The chain of fallback**: the specialized variant if it is ready; else, under the setting
//! `shader.unforeseen.fallback`, the variant with branches of its recipe, then the neutral matter
//! of its family and pass, each only when ready; else nothing, and the pass is skipped with its
//! group. A combination the table does not hold is an unforeseen case: it is deposited in a
//! bounded queue the module empties at its point of service, and a full queue loses the deposit,
//! counted, never a wait.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_alloc::CacheAligned;
use t3dd_base::mix;
use t3dd_collections::BoundedQueue;
use t3dd_gpu::PipelineId;

use crate::recipe::{AxisValues, PipelineQuality, RecipeId, Resolved};

/// What a draw falls back to when its specialized variant is not ready
/// (`shader.unforeseen.fallback`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum UnforeseenFallback {
    /// The variant with branches of its recipe, then the neutral matter: the same image.
    #[default]
    Branching,
    /// The neutral matter of its family and pass.
    Neutral,
    /// Nothing: the pass is skipped with its group.
    Skip,
}

impl UnforeseenFallback {
    /// Its word, as the settings and the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Branching => "branching",
            Self::Neutral => "neutral",
            Self::Skip => "skip",
        }
    }
}

/// What a lookup missed: nothing, its specialized variant (answered by a fallback), or everything
/// (its pass skipped).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Miss {
    None,
    Fallback,
    Skipped,
}

impl Miss {
    /// What it adds to the counters: the lookups answered by a fallback, and those skipped.
    fn counts(self) -> (u64, u64) {
        match self {
            Self::None => (0, 0),
            Self::Fallback => (1, 0),
            Self::Skipped => (0, 1),
        }
    }
}

/// A pipeline the table may give, and whether it is ready.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Candidate {
    /// The pipeline.
    pub pipeline: PipelineId,
    /// Whether its creation ended and it may be drawn with.
    pub ready: bool,
}

impl Candidate {
    /// Itself, when ready.
    fn when_ready(self, quality: PipelineQuality) -> Option<Resolved> {
        self.ready.then_some(Resolved {
            pipeline: self.pipeline,
            quality,
        })
    }
}

/// An unforeseen case: a combination a draw asked that the table does not hold.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Unforeseen {
    /// Its recipe.
    pub recipe: RecipeId,
    /// Its values.
    pub values: AxisValues,
}

/// The queue the tables deposit their unforeseen cases in, shared by every table the module
/// publishes and emptied at its point of service.
pub struct UnforeseenQueue {
    queue: BoundedQueue<Unforeseen>,
    dropped: AtomicU64,
    /// The lookups answered by a fallback (the variant with branches or the neutral matter): alone
    /// on its line, written by every thread that draws.
    fallbacks: CacheAligned<AtomicU64>,
    /// The lookups answered by nothing ready: each a pass skipped with its group; alone on its
    /// line too.
    skipped: CacheAligned<AtomicU64>,
}

impl UnforeseenQueue {
    /// A queue of `slots` places, all reserved now (`shader.unforeseen.queue_slots`).
    pub fn new(slots: NonZeroUsize) -> Arc<Self> {
        Arc::new(Self {
            queue: BoundedQueue::new(slots),
            dropped: AtomicU64::new(0),
            fallbacks: CacheAligned(AtomicU64::new(0)),
            skipped: CacheAligned(AtomicU64::new(0)),
        })
    }

    /// Deposits a case; full, the deposit is lost and counted. Never waits, never allocates.
    pub(crate) fn deposit(&self, case: Unforeseen) {
        if self.queue.push(case).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The oldest case deposited, if any: at the point of service.
    pub fn take(&self) -> Option<Unforeseen> {
        self.queue.pop()
    }

    /// The deposits lost to a full queue since the module opened (`shader.unforeseen.dropped`).
    pub(crate) fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Adds the misses of one lookup or one list: each counter written only when it moves.
    fn add_misses(&self, fallbacks: u64, skipped: u64) {
        if fallbacks > 0 {
            self.fallbacks.fetch_add(fallbacks, Ordering::Relaxed);
        }
        if skipped > 0 {
            self.skipped.fetch_add(skipped, Ordering::Relaxed);
        }
    }

    /// The lookups answered by a fallback since the module opened (`shader.fallback_used`).
    pub(crate) fn fallbacks(&self) -> u64 {
        self.fallbacks.load(Ordering::Relaxed)
    }

    /// The passes skipped since the module opened: lookups answered by nothing ready.
    pub(crate) fn skipped(&self) -> u64 {
        self.skipped.load(Ordering::Relaxed)
    }
}

/// The fallbacks of one recipe.
#[derive(Clone, Copy, Debug)]
struct RecipeRow {
    /// The word of its handle, 0 for a slot no recipe holds.
    recipe: u64,
    /// Its variant with branches.
    branching: Option<Candidate>,
    /// The neutral matter of its family and pass.
    neutral: Option<Candidate>,
}

/// Fixed (structure): the slots of the probing per variant held, at least: a table at most half
/// full, so that a linear probing meets an empty slot within a few steps.
const SLOTS_PER_VARIANT: usize = 2;

/// Fixed (structure): the word of a slot of the probing that no key holds. A handle's word is
/// never 0, its generation starting at 1.
const EMPTY: u64 = 0;

/// One slot of the probing.
#[derive(Clone, Copy, Debug)]
struct Slot {
    recipe: u64,
    values: u64,
    candidate: Candidate,
}

/// What a table holds, shared by the owners that read it.
struct Snapshot {
    /// The slots of the probing; their count a power of two, at most half full.
    slots: Box<[Option<Slot>]>,
    /// The recipes, at the index of their handle.
    recipes: Box<[RecipeRow]>,
    /// The fallback chosen.
    fallback: UnforeseenFallback,
    /// Whether a combination it does not hold is deposited (`shader.inventory.capture`).
    capture: bool,
    /// The specialized variants it holds.
    variants: usize,
}

/// The first slot `recipe` and `values` probe, among `mask + 1`.
fn first_slot(recipe: u64, values: u64, mask: usize) -> usize {
    let hash = mix::finalize(mix::mix_into(recipe, values));
    // The low bits of the mixed word: the mask keeps no more than the width of an index.
    usize::try_from(hash & u64::try_from(mask).unwrap_or(u64::MAX)).unwrap_or(0)
}

/// A table of the variants: `Send + Sync`, cheap to hold, read without a lock.
#[derive(Clone)]
pub struct VariantTable {
    snapshot: Arc<Snapshot>,
    unforeseen: Arc<UnforeseenQueue>,
}

impl core::fmt::Debug for VariantTable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("VariantTable")
            .field("variants", &self.snapshot.variants)
            .field("recipes", &self.snapshot.recipes.len())
            .finish_non_exhaustive()
    }
}

/// Whether a list chosen by the card is ready to be drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ListFill {
    /// Every slot holds a ready pipeline.
    Ready,
    /// This slot has none: the pass is skipped with its group, counted.
    NotReady {
        /// The first slot without a ready pipeline.
        slot: u32,
    },
}

impl VariantTable {
    /// The pipeline to draw `values` of `recipe` with, by the chain of fallback; `None` when
    /// nothing is ready (or the recipe is gone): the pass is skipped with its group. A
    /// combination the table does not hold is deposited as unforeseen while the capture is on.
    /// No allocation, no lock.
    pub fn get(&self, recipe: RecipeId, values: AxisValues) -> Option<Resolved> {
        let (answer, miss) = self.lookup(recipe, values);
        // Counted on a miss only, one relaxed add: no lock, no allocation.
        let (fallbacks, skipped) = miss.counts();
        self.unforeseen.add_misses(fallbacks, skipped);
        answer
    }

    /// The chain of [`Self::get`], its unforeseen case deposited, its miss said rather than
    /// counted: a list counts its misses once (`fill_list`).
    /// The recipe gone: nothing, and no miss.
    fn lookup(&self, recipe: RecipeId, values: AxisValues) -> (Option<Resolved>, Miss) {
        let Some((answer, held)) = self.chain(recipe, values) else {
            return (None, Miss::None);
        };
        if answer.is_some_and(|resolved| resolved.quality == PipelineQuality::Specialized) {
            return (answer, Miss::None);
        }
        if !held && self.snapshot.capture {
            self.unforeseen.deposit(Unforeseen { recipe, values });
        }
        let miss = if answer.is_some() {
            Miss::Fallback
        } else {
            Miss::Skipped
        };
        (answer, miss)
    }

    /// What [`Self::get`] answers for `values` of `recipe`, read only: nothing deposited, nothing
    /// counted (`shader.fallback.list`).
    pub(crate) fn resolve(&self, recipe: RecipeId, values: AxisValues) -> Option<Resolved> {
        self.chain(recipe, values).and_then(|(answer, _)| answer)
    }

    /// The chain of fallback for `values` of `recipe`: the answer, and whether the table holds
    /// that combination; `None` for a recipe gone.
    fn chain(&self, recipe: RecipeId, values: AxisValues) -> Option<(Option<Resolved>, bool)> {
        let snapshot = &*self.snapshot;
        let raw = recipe.raw();
        let row = usize::try_from(raw.index())
            .ok()
            .and_then(|index| snapshot.recipes.get(index))
            .filter(|row| row.recipe == raw.to_word())?;
        let found = self.find(raw.to_word(), values.0);
        if let Some(resolved) =
            found.and_then(|candidate| candidate.when_ready(PipelineQuality::Specialized))
        {
            return Some((Some(resolved), true));
        }
        let branching = || {
            row.branching
                .and_then(|candidate| candidate.when_ready(PipelineQuality::Branching))
        };
        let neutral = || {
            row.neutral
                .and_then(|candidate| candidate.when_ready(PipelineQuality::Neutral))
        };
        let answer = match snapshot.fallback {
            UnforeseenFallback::Branching => branching().or_else(neutral),
            UnforeseenFallback::Neutral => neutral(),
            UnforeseenFallback::Skip => None,
        };
        Some((answer, found.is_some()))
    }

    /// Fills `out` for a list of pipelines the card chooses from: each slot the best ready
    /// pipeline of its recipe and values, at the same index, by the chain of [`Self::get`]. A slot
    /// with none, or an `out` shorter than `slots`, makes the list not ready. No allocation.
    pub fn fill_list(&self, slots: &[(RecipeId, AxisValues)], out: &mut [PipelineId]) -> ListFill {
        // The misses of the list counted here, then added once: one add per list on the counters
        // every drawing thread writes, not one per slot.
        let mut fallbacks = 0;
        let mut skipped = 0;
        let mut fill = ListFill::Ready;
        for (index, (recipe, values)) in slots.iter().enumerate() {
            let place = out.get_mut(index);
            let (answer, miss) = self.lookup(*recipe, *values);
            let (fallback, skip) = miss.counts();
            fallbacks += fallback;
            skipped += skip;
            match (place, answer) {
                (Some(place), Some(resolved)) => *place = resolved.pipeline,
                _ => {
                    fill = ListFill::NotReady {
                        slot: t3dd_base::saturated_u32(index),
                    };
                    break;
                }
            }
        }
        self.unforeseen.add_misses(fallbacks, skipped);
        fill
    }

    /// The specialized variants it holds: what the tests count.
    #[cfg(test)]
    pub(crate) fn variants(&self) -> usize {
        self.snapshot.variants
    }

    /// The candidate of a key, by the probing.
    fn find(&self, recipe: u64, values: u64) -> Option<Candidate> {
        let slots = &self.snapshot.slots;
        let mask = slots.len().wrapping_sub(1);
        let mut index = first_slot(recipe, values, mask);
        // At most half full: the probing meets an empty slot before it walks the whole table.
        for _ in 0..slots.len() {
            match slots.get(index).copied().flatten() {
                None => return None,
                Some(slot) if slot.recipe == recipe && slot.values == values => {
                    return Some(slot.candidate);
                }
                Some(_) => index = (index + 1) & mask,
            }
        }
        None
    }
}

/// What a table is built from, off the image: each recipe with its fallbacks, each specialized
/// variant with its pipeline.
#[derive(Debug, Default)]
pub struct VariantTableBuilder {
    recipes: Vec<RecipeRow>,
    variants: Vec<Slot>,
}

impl VariantTableBuilder {
    /// An empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares `recipe` with its variant with branches and its neutral matter.
    pub fn recipe(
        &mut self,
        recipe: RecipeId,
        branching: Option<Candidate>,
        neutral: Option<Candidate>,
    ) {
        let raw = recipe.raw();
        let Ok(index) = usize::try_from(raw.index()) else {
            return;
        };
        if self.recipes.len() <= index {
            self.recipes.resize(
                index + 1,
                RecipeRow {
                    recipe: EMPTY,
                    branching: None,
                    neutral: None,
                },
            );
        }
        self.recipes[index] = RecipeRow {
            recipe: raw.to_word(),
            branching,
            neutral,
        };
    }

    /// Declares the specialized variant of `values` of `recipe`.
    pub fn variant(&mut self, recipe: RecipeId, values: AxisValues, candidate: Candidate) {
        self.variants.push(Slot {
            recipe: recipe.raw().to_word(),
            values: values.0,
            candidate,
        });
    }

    /// The table, its slots twice its variants at least, every variant placed once (the last
    /// declared of a key wins), sharing `unforeseen` with the tables before it, into which it
    /// deposits the combinations it does not hold when `capture` is on.
    pub fn build(
        self,
        fallback: UnforeseenFallback,
        capture: bool,
        unforeseen: &Arc<UnforeseenQueue>,
    ) -> VariantTable {
        let count = self
            .variants
            .len()
            .max(1)
            .saturating_mul(SLOTS_PER_VARIANT)
            .checked_next_power_of_two()
            .unwrap_or(1 << (usize::BITS - 1));
        let mask = count - 1;
        let mut slots = vec![None::<Slot>; count].into_boxed_slice();
        let mut variants = 0;
        for variant in self.variants {
            let mut index = first_slot(variant.recipe, variant.values, mask);
            loop {
                match &mut slots[index] {
                    place @ None => {
                        *place = Some(variant);
                        variants += 1;
                        break;
                    }
                    Some(held)
                        if held.recipe == variant.recipe && held.values == variant.values =>
                    {
                        *held = variant;
                        break;
                    }
                    Some(_) => index = (index + 1) & mask,
                }
            }
        }
        VariantTable {
            snapshot: Arc::new(Snapshot {
                slots,
                recipes: self.recipes.into_boxed_slice(),
                fallback,
                capture,
                variants,
            }),
            unforeseen: Arc::clone(unforeseen),
        }
    }
}

#[cfg(test)]
mod tests;
