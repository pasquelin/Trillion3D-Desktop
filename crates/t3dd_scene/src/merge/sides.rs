//! The sides of a merge, and the one rule that chooses between them: what both wrote the same,
//! or one alone changed, is taken; two different changes are a conflict.

use crate::diff::tree::MAX_SIDES;

/// A tree of a merge.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Side {
    /// The version both authors started from.
    Base,
    /// The version the merge keeps when both changed the same thing.
    Ours,
    /// The version merged into ours.
    Theirs,
}

impl Side {
    /// The value of this side among those of the three trees, in the order of the walk.
    pub(crate) fn of<T: Copy>(self, [base, ours, theirs]: &[T; MAX_SIDES]) -> T {
        match self {
            Self::Base => *base,
            Self::Ours => *ours,
            Self::Theirs => *theirs,
        }
    }

    /// The other author; the base has none, and answers itself.
    pub(crate) fn other(self) -> Self {
        match self {
            Self::Base => Self::Base,
            Self::Ours => Self::Theirs,
            Self::Theirs => Self::Ours,
        }
    }
}

/// What the rule gives for one element.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pick {
    /// Both hold the same: nothing to choose.
    Same,
    /// This side alone changed it.
    Changed(Side),
    /// Both changed it, differently.
    Conflict,
}

/// The rule, `same` saying whether two sides hold the same (absent both, or equal).
pub(crate) fn pick(same: impl Fn(Side, Side) -> bool) -> Pick {
    if same(Side::Ours, Side::Theirs) {
        Pick::Same
    } else if same(Side::Base, Side::Ours) {
        Pick::Changed(Side::Theirs)
    } else if same(Side::Base, Side::Theirs) {
        Pick::Changed(Side::Ours)
    } else {
        Pick::Conflict
    }
}

/// The elements of a list whose order the format keeps, in the order of the merged list. Each
/// side gives the ranks of its elements in its order, and `kept` says, by rank, which are in the
/// result. The order is ours, or theirs when they alone moved what both hold; what the other
/// side alone holds comes after the element it follows there. And whether both moved them,
/// differently.
pub(crate) fn merged_order(sides: [&[usize]; MAX_SIDES], kept: &[bool]) -> (Vec<usize>, bool) {
    let held = |side: Side| {
        let mut held = vec![false; kept.len()];
        for &rank in side.of(&sides) {
            if let Some(slot) = held.get_mut(rank) {
                *slot = true;
            }
        }
        held
    };
    let [base, ours, theirs] = [held(Side::Base), held(Side::Ours), held(Side::Theirs)];
    let in_all = |rank: &usize| {
        [&base, &ours, &theirs]
            .into_iter()
            .all(|held| held.get(*rank).copied().unwrap_or(false))
    };
    let common = |side: Side| side.of(&sides).iter().copied().filter(in_all);
    let order = pick(|a, b| common(a).eq(common(b)));
    let first = match order {
        Pick::Changed(side) => side,
        Pick::Same | Pick::Conflict => Side::Ours,
    };
    let is_kept = |rank: &usize| kept.get(*rank).copied().unwrap_or(false);
    let in_first = if first == Side::Ours { &ours } else { &theirs };
    // What the other side alone holds, each run of it after the element it follows there.
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); kept.len()];
    let mut merged = Vec::with_capacity(kept.len());
    let mut last = None;
    for rank in first.other().of(&sides).iter().copied().filter(is_kept) {
        if in_first.get(rank).copied().unwrap_or(false) {
            last = Some(rank);
        } else if let Some(run) = last.and_then(|last| after.get_mut(last)) {
            run.push(rank);
        } else {
            merged.push(rank);
        }
    }
    for rank in first.of(&sides).iter().copied().filter(is_kept) {
        merged.push(rank);
        if let Some(run) = after.get_mut(rank) {
            merged.append(run);
        }
    }
    (merged, order == Pick::Conflict)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_follows_the_side_that_moved_and_keeps_what_each_added() {
        let all = [true; 6];
        let base: &[usize] = &[0, 1, 2];
        // Theirs alone moved 2 first; ours added 3 after 1, theirs 4 after 2.
        let (order, both) = merged_order([base, &[0, 1, 3, 2], &[2, 4, 0, 1]], &all);
        assert_eq!((order, both), (vec![2, 4, 0, 1, 3], false));
        // What only the other side holds, before everything.
        let (order, both) = merged_order([base, base, &[5, 0, 1, 2]], &all);
        assert_eq!((order, both), (vec![5, 0, 1, 2], false));
        // Both moved them, differently: ours, and it is said.
        let (order, both) = merged_order([base, &[1, 0, 2], &[2, 1, 0]], &all);
        assert_eq!((order, both), (vec![1, 0, 2], true));
        // An element a side took away is not in the result.
        let (order, both) = merged_order(
            [base, &[0, 2], base],
            &[true, false, true, false, false, false],
        );
        assert_eq!((order, both), (vec![0, 2], false));
    }
}
