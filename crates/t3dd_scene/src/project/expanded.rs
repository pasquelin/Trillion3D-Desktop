//! The list of the objects projected on demand (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.20), sorted, changed by
//! steps that the node takes under its budget: the roots of a partial projection merged in, the
//! objects of a removal taken out. A step moves a whole range of the list at once (one
//! `copy_within`), between two objects merged or taken out: the clock of the passage is read
//! once per range, never once per element. Between two steps the list is half done; nothing
//! reads it then, the node doing one work at a time.

use t3dd_base::StableId;

/// The merge of sorted roots, without a double, into the sorted list, in place: first the
/// roots that go in kept at the front and counted, then the list grown once, then, from the
/// back, each range of the list above a root moved once, and the root put below it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Merge {
    /// The roots read up to `next`, those that go in kept up to `kept`: `fresh` of them are not
    /// in the list yet.
    Counting {
        next: usize,
        kept: usize,
        fresh: usize,
    },
    /// The list read down from `read`, written down from `write`, the roots taken down from
    /// `from`.
    Moving {
        read: usize,
        write: usize,
        from: usize,
    },
}

impl Merge {
    /// A merge not begun.
    pub(crate) fn new() -> Self {
        Self::Counting {
            next: 0,
            kept: 0,
            fresh: 0,
        }
    }

    /// One step of the merge of `added` — sorted, without a double — into the sorted `into`,
    /// the roots `goes_in` refuses taken out of `added` first, each asked once. Whether it is
    /// done. A step reads one root (a search of the list), or moves the range of the list above
    /// one root and puts it below; the list is grown once, by the roots that go in.
    pub(crate) fn step(
        &mut self,
        into: &mut Vec<StableId>,
        added: &mut Vec<StableId>,
        goes_in: impl Fn(StableId) -> bool,
    ) -> bool {
        match *self {
            Self::Counting { next, kept, fresh } => {
                let Some(&id) = added.get(next) else {
                    added.truncate(kept);
                    if fresh == 0 {
                        return true;
                    }
                    let old = into.len();
                    into.resize(old + fresh, StableId::from_bits(0));
                    *self = Self::Moving {
                        read: old,
                        write: old + fresh,
                        from: kept,
                    };
                    return false;
                };
                *self = if goes_in(id) {
                    if let Some(slot) = added.get_mut(kept) {
                        *slot = id;
                    }
                    Self::Counting {
                        next: next + 1,
                        kept: kept + 1,
                        fresh: fresh + usize::from(into.binary_search(&id).is_err()),
                    }
                } else {
                    Self::Counting {
                        next: next + 1,
                        kept,
                        fresh,
                    }
                };
            }
            Self::Moving { read, write, from } => {
                let Some((at, id)) = from
                    .checked_sub(1)
                    .and_then(|at| Some((at, *added.get(at)?)))
                else {
                    return true;
                };
                // The range of the list above `id`, moved up at once to its place.
                let below = into
                    .get(..read)
                    .map_or(0, |kept| kept.partition_point(|&other| other <= id));
                let above = read - below;
                into.copy_within(below..read, write - above);
                let write = write - above;
                // An identity already there is kept once: it is the last below.
                let present = below
                    .checked_sub(1)
                    .and_then(|last| into.get(last))
                    .is_some_and(|&last| last == id);
                let write = if present {
                    write
                } else {
                    if let Some(slot) = into.get_mut(write - 1) {
                        *slot = id;
                    }
                    write - 1
                };
                *self = Self::Moving {
                    read: below,
                    write,
                    from: at,
                };
            }
        }
        false
    }
}

/// The objects `taken` — sorted, without a double — taken out of the sorted list, in place:
/// from the first place one of them could be, each range of the list between two of them moved
/// down at once, the list cut at the end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Compaction {
    /// The list read from here.
    read: usize,
    /// Kept up to here.
    write: usize,
    /// The next of `taken` to look for.
    at: usize,
}

impl Compaction {
    /// The taking of `taken` out of `list` begun: nothing below the first of them moves.
    pub(crate) fn new(list: &[StableId], taken: &[StableId]) -> Self {
        let start = taken
            .first()
            .map_or(list.len(), |&first| list.partition_point(|&id| id < first));
        Self {
            read: start,
            write: start,
            at: 0,
        }
    }

    /// One step of the taking of `taken` out of `list`: the range up to the next of them moved
    /// down, that one skipped; at the end, the rest moved and the list cut. Whether it is done.
    pub(crate) fn step(&mut self, list: &mut Vec<StableId>, taken: &[StableId]) -> bool {
        let end = list.len();
        let (until, found) = match taken.get(self.at) {
            Some(&next) => {
                let until = self.read
                    + list
                        .get(self.read..)
                        .map_or(0, |rest| rest.partition_point(|&id| id < next));
                (until, list.get(until) == Some(&next))
            }
            None => (end, false),
        };
        list.copy_within(self.read..until, self.write);
        self.write += until - self.read;
        self.read = until + usize::from(found);
        self.at += 1;
        if self.at > taken.len() {
            list.truncate(self.write);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(bits: &[u128]) -> Vec<StableId> {
        bits.iter().copied().map(StableId::from_bits).collect()
    }

    /// Merges `added` into `into` step by step: the count of steps.
    fn merge(
        into: &mut Vec<StableId>,
        mut added: Vec<StableId>,
        goes_in: impl Fn(StableId) -> bool + Copy,
    ) -> usize {
        let mut merge = Merge::new();
        let mut steps = 1;
        while !merge.step(into, &mut added, goes_in) {
            steps += 1;
        }
        steps
    }

    /// Takes `taken` out of `list` step by step: the count of steps.
    fn compact(list: &mut Vec<StableId>, taken: &[StableId]) -> usize {
        let mut compaction = Compaction::new(list, taken);
        let mut steps = 1;
        while !compaction.step(list, taken) {
            steps += 1;
        }
        steps
    }

    #[test]
    fn a_merge_by_steps_keeps_the_order_and_each_identity_once() {
        let every = |_: StableId| true;
        let mut into = ids(&[2, 5, 9]);
        merge(&mut into, ids(&[1, 5, 6, 10]), every);
        assert_eq!(into, ids(&[1, 2, 5, 6, 9, 10]));
        merge(&mut into, ids(&[2, 9]), every);
        assert_eq!(into, ids(&[1, 2, 5, 6, 9, 10]));
        let mut empty = Vec::new();
        merge(&mut empty, ids(&[3, 4]), every);
        assert_eq!(empty, ids(&[3, 4]));
        // A root left out does not go in.
        let mut some = ids(&[4]);
        merge(&mut some, ids(&[1, 2, 3]), |id| {
            id != StableId::from_bits(2)
        });
        assert_eq!(some, ids(&[1, 3, 4]));
    }

    #[test]
    fn a_merge_moves_long_ranges_in_one_step_each() {
        // A long list and three roots: one step per root read, one to grow the list, one per
        // root moved in — never one per element of the list.
        let long: Vec<u128> = (0..10_000).map(|bits| bits * 10).collect();
        let mut into = ids(&long);
        let steps = merge(&mut into, ids(&[5, 50_005, 99_995]), |_| true);
        assert_eq!(steps, 3 + 1 + 3 + 1);
        let mut expected = long;
        expected.extend([5, 50_005, 99_995]);
        expected.sort_unstable();
        assert_eq!(into, ids(&expected));
    }

    #[test]
    fn a_compaction_by_steps_takes_out_only_what_is_taken() {
        let mut list = ids(&[1, 2, 3, 4, 5]);
        compact(&mut list, &ids(&[2, 4, 7]));
        assert_eq!(list, ids(&[1, 3, 5]));
        let mut list = ids(&[1, 2]);
        compact(&mut list, &ids(&[0, 9]));
        assert_eq!(list, ids(&[1, 2]));
    }

    #[test]
    fn a_compaction_moves_long_ranges_in_one_step_each() {
        // A long list: one taken in the middle, one at the very end. One step per object
        // taken, one for the rest — never one per element; nothing below the first moves.
        let long: Vec<u128> = (0..10_000).collect();
        let mut list = ids(&long);
        let steps = compact(&mut list, &ids(&[5_000, 9_999]));
        assert_eq!(steps, 2 + 1);
        let expected: Vec<u128> = long
            .into_iter()
            .filter(|bits| *bits != 5_000 && *bits != 9_999)
            .collect();
        assert_eq!(list, ids(&expected));
    }
}
