//! The set of the known unforeseen cases (§3.9): at the point of service, each case the tables
//! deposited is counted once, the first time it is seen; a case seen again only raises its count of
//! uses in fallback. Its room is reserved at the opening (`shader.unforeseen.distinct_slots`):
//! past it, a new case is counted and not captured, and nothing allocates.

use std::collections::HashMap;

use crate::recipe::{AxisValues, RecipeId};
use crate::variants::{Unforeseen, UnforeseenQueue};

/// What one emptying of the queue found.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Drained {
    /// Cases seen for the first time, captured.
    pub new_cases: u32,
    /// Cases seen for the first time with no room left: counted, not captured.
    pub not_captured: u32,
}

/// The known cases, with their uses in fallback.
#[derive(Debug)]
pub struct KnownCases {
    cases: HashMap<(RecipeId, AxisValues), u64>,
    room: usize,
    not_captured: u64,
}

impl KnownCases {
    /// A set of `room` distinct cases, all reserved now.
    pub fn new(room: usize) -> Self {
        Self {
            cases: HashMap::with_capacity(room),
            room,
            not_captured: 0,
        }
    }

    /// Empties `queue` into the set: at the point of service.
    pub fn drain(&mut self, queue: &UnforeseenQueue) -> Drained {
        let mut drained = Drained::default();
        while let Some(Unforeseen { recipe, values }) = queue.take() {
            let key = (recipe, values);
            if let Some(uses) = self.cases.get_mut(&key) {
                *uses = uses.saturating_add(1);
            } else if self.cases.len() < self.room {
                self.cases.insert(key, 1);
                drained.new_cases = drained.new_cases.saturating_add(1);
            } else {
                self.not_captured = self.not_captured.saturating_add(1);
                drained.not_captured = drained.not_captured.saturating_add(1);
            }
        }
        drained
    }

    /// The distinct cases captured (`shader.unforeseen`).
    pub fn distinct(&self) -> usize {
        self.cases.len()
    }

    /// The cases captured, each with its uses in fallback (`shader.fallback.list`).
    pub fn cases(&self) -> impl Iterator<Item = (RecipeId, AxisValues, u64)> + '_ {
        self.cases
            .iter()
            .map(|((recipe, values), uses)| (*recipe, *values, *uses))
    }

    /// The new cases counted and not captured, for lack of room.
    pub fn not_captured(&self) -> u64 {
        self.not_captured
    }

    /// Forgets the capture of the session (`shader.inventory.clear`); its room stays reserved.
    pub fn clear(&mut self) {
        self.cases.clear();
        self.not_captured = 0;
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use t3dd_base::test_support::handle_at;

    use super::*;
    use crate::variants::{UnforeseenFallback, VariantTableBuilder};

    fn recipe() -> RecipeId {
        RecipeId::from_raw(handle_at(0))
    }

    /// The uses in fallback of the case `values`, 0 if it was never captured.
    fn uses(known: &KnownCases, values: AxisValues) -> u64 {
        known
            .cases()
            .find(|(_, case, _)| *case == values)
            .map_or(0, |(_, _, uses)| uses)
    }

    /// `unforeseen_counted_once`, its part without a card: a case drawn many times is one case,
    /// its uses counted; past the room, a new case is counted and not captured.
    #[test]
    fn unforeseen_case_counted_once() {
        let queue = UnforeseenQueue::new(NonZeroUsize::new(64).unwrap_or(NonZeroUsize::MIN));
        let mut builder = VariantTableBuilder::new();
        builder.recipe(recipe(), None, None);
        let table = builder.build(UnforeseenFallback::Branching, &queue);
        let mut known = KnownCases::new(2);
        for _ in 0..5 {
            let _ = table.get(recipe(), AxisValues(1));
        }
        let _ = table.get(recipe(), AxisValues(2));
        let _ = table.get(recipe(), AxisValues(3));
        let drained = known.drain(&queue);
        assert_eq!(
            drained,
            Drained {
                new_cases: 2,
                not_captured: 1
            }
        );
        assert_eq!(known.distinct(), 2);
        assert_eq!(uses(&known, AxisValues(1)), 5);
        assert_eq!(uses(&known, AxisValues(3)), 0);
        assert_eq!(known.not_captured(), 1);
        let _ = table.get(recipe(), AxisValues(1));
        assert_eq!(known.drain(&queue), Drained::default());
        assert_eq!(uses(&known, AxisValues(1)), 6);
        known.clear();
        assert_eq!(known.distinct(), 0);
    }
}
