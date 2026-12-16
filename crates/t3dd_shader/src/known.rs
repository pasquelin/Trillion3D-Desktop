//! The set of the known unforeseen cases (§3.9): at the point of service, each case the tables
//! deposited is counted once, the first time it is seen; a case seen again only raises its count of
//! uses in fallback. Its room is reserved at the opening (`shader.unforeseen.distinct_slots`):
//! past it, a new case is counted and not captured, and nothing allocates.

use std::collections::HashMap;

use t3dd_collections::NameId;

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

/// The known cases, each with its uses in fallback. A case is known by the name of its recipe, not
/// by its handle: a package loaded again is the same case, counted once.
#[derive(Debug)]
pub struct KnownCases {
    cases: HashMap<(NameId, AxisValues), u64>,
    room: usize,
    not_captured: u64,
}

impl KnownCases {
    /// A set of `room` distinct cases, reserved now when the capture is on (`capture`), at its
    /// first turning on otherwise: a shipped game that captures nothing reserves nothing.
    pub fn new(room: usize, capture: bool) -> Self {
        let mut known = Self {
            cases: HashMap::new(),
            room,
            not_captured: 0,
        };
        if capture {
            known.reserve();
        }
        known
    }

    /// Reserves the room of the capture, once: at the point of service that turns it on.
    pub fn reserve(&mut self) {
        self.cases
            .reserve(self.room.saturating_sub(self.cases.len()));
    }

    /// Empties `queue` into the set: at the point of service. `name_of` names the recipe of a case;
    /// a case whose recipe was unloaded meanwhile is let go.
    pub fn drain(
        &mut self,
        queue: &UnforeseenQueue,
        name_of: impl Fn(RecipeId) -> Option<NameId>,
    ) -> Drained {
        let mut drained = Drained::default();
        while let Some(Unforeseen { recipe, values }) = queue.take() {
            // A case whose recipe is gone is let go before any room is looked at: never counted
            // as not captured.
            let Some(name) = name_of(recipe) else {
                continue;
            };
            let key = (name, values);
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

    /// The cases captured, each with the name of its recipe and its uses in fallback
    /// (`shader.fallback.list`, `shader.inventory.export`).
    pub fn cases(&self) -> impl Iterator<Item = (NameId, AxisValues, u64)> + '_ {
        self.cases
            .iter()
            .map(|((name, values), uses)| (*name, *values, *uses))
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

    /// The name of every recipe of the tests.
    fn named(_: RecipeId) -> Option<NameId> {
        t3dd_collections::intern("draw").ok()
    }

    /// `unforeseen_counted_once`, its part without a card: a case drawn many times is one case,
    /// its uses counted; past the room, a new case is counted and not captured.
    #[test]
    fn unforeseen_case_counted_once() {
        let queue = UnforeseenQueue::new(NonZeroUsize::new(64).unwrap_or(NonZeroUsize::MIN));
        let mut builder = VariantTableBuilder::new();
        builder.recipe(recipe(), None, None);
        let table = builder.build(UnforeseenFallback::Branching, true, &queue);
        let mut known = KnownCases::new(2, true);
        for _ in 0..5 {
            let _ = table.get(recipe(), AxisValues(1));
        }
        let _ = table.get(recipe(), AxisValues(2));
        let _ = table.get(recipe(), AxisValues(3));
        let drained = known.drain(&queue, named);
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
        assert_eq!(known.drain(&queue, named), Drained::default());
        assert_eq!(uses(&known, AxisValues(1)), 6);
        known.clear();
        assert_eq!(known.distinct(), 0);
    }

    /// A case of a recipe gone is let go, even with no room left; a recipe loaded again under a new
    /// handle is the same case. Fault seen failing: the gone case counted as not captured, and the
    /// same case captured twice, once per handle.
    #[test]
    fn a_case_is_known_by_its_recipe_name() {
        let queue = UnforeseenQueue::new(NonZeroUsize::new(64).unwrap_or(NonZeroUsize::MIN));
        let again = RecipeId::from_raw(handle_at(1));
        let gone = RecipeId::from_raw(handle_at(2));
        let mut builder = VariantTableBuilder::new();
        for recipe in [recipe(), again, gone] {
            builder.recipe(recipe, None, None);
        }
        let table = builder.build(UnforeseenFallback::Branching, true, &queue);
        let mut known = KnownCases::new(1, true);
        let _ = table.get(recipe(), AxisValues(1));
        let _ = table.get(again, AxisValues(1));
        let _ = table.get(gone, AxisValues(1));
        let name_of = |recipe: RecipeId| (recipe != gone).then(|| named(recipe)).flatten();
        assert_eq!(
            known.drain(&queue, name_of),
            Drained {
                new_cases: 1,
                not_captured: 0
            }
        );
        assert_eq!(known.distinct(), 1);
        assert_eq!(uses(&known, AxisValues(1)), 2);
        assert_eq!(known.not_captured(), 0);
    }
}
