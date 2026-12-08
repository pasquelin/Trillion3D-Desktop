//! The list of the objects projected on demand (docs/design/scene.md §3.20), sorted, changed by
//! steps of constant work that the node takes under its budget: the roots of a partial
//! projection merged in, the objects of a removal taken out. Between two steps the list is
//! half done; nothing reads it then, the node doing one work at a time.

use t3dd_base::StableId;

/// The merge of sorted roots, without a double, into the sorted list, in place: first the
/// roots that go in counted, then the list grown once, then each element moved once, from the
/// back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Merge {
    /// The roots counted up to `next`: `fresh` go in.
    Counting { next: usize, fresh: usize },
    /// The list read down from `read`, written down from `write`, the roots taken down from
    /// `from`.
    Moving {
        read: usize,
        write: usize,
        from: usize,
    },
    /// Merged.
    Done,
}

impl Merge {
    /// A merge not begun.
    pub(crate) fn new() -> Self {
        Self::Counting { next: 0, fresh: 0 }
    }

    /// One step of the merge of `added` — sorted, without a double — into the sorted `into`,
    /// the roots `goes_in` refuses left out. Whether it is done. Constant work, but for the
    /// growing of the list once, by the roots that go in.
    pub(crate) fn step(
        &mut self,
        into: &mut Vec<StableId>,
        added: &[StableId],
        goes_in: &dyn Fn(StableId) -> bool,
    ) -> bool {
        match *self {
            Self::Counting { next, fresh } => {
                *self = match added.get(next) {
                    Some(&id) => Self::Counting {
                        next: next + 1,
                        fresh: fresh + usize::from(goes_in(id) && into.binary_search(&id).is_err()),
                    },
                    None if fresh == 0 => Self::Done,
                    None => {
                        let old = into.len();
                        into.resize(old + fresh, StableId::from_bits(0));
                        Self::Moving {
                            read: old,
                            write: old + fresh,
                            from: added.len(),
                        }
                    }
                };
            }
            Self::Moving { read, write, from } => {
                *self = match from
                    .checked_sub(1)
                    .and_then(|at| Some((at, *added.get(at)?)))
                {
                    None => Self::Done,
                    Some((at, id)) if !goes_in(id) => Self::Moving {
                        read,
                        write,
                        from: at,
                    },
                    Some((at, id)) => {
                        match read.checked_sub(1).and_then(|last| into.get(last).copied()) {
                            // Every identity above `id` is moved already: one equal to it is
                            // the last kept.
                            Some(last) if last == id => Self::Moving {
                                read,
                                write,
                                from: at,
                            },
                            Some(last) if last > id => {
                                into.swap(read - 1, write - 1);
                                Self::Moving {
                                    read: read - 1,
                                    write: write - 1,
                                    from,
                                }
                            }
                            _ => {
                                if let Some(slot) = into.get_mut(write - 1) {
                                    *slot = id;
                                }
                                Self::Moving {
                                    read,
                                    write: write - 1,
                                    from: at,
                                }
                            }
                        }
                    }
                };
            }
            Self::Done => {}
        }
        matches!(self, Self::Done)
    }
}

/// The objects `taken` — sorted — taken out of the sorted list, in place: each element read
/// once, those kept written down at `write`, the list cut at the end.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Compaction {
    read: usize,
    write: usize,
}

impl Compaction {
    /// One step of the taking of `taken` out of `list`. Whether it is done. Constant work, but
    /// for a search in `taken`.
    pub(crate) fn step(&mut self, list: &mut Vec<StableId>, taken: &[StableId]) -> bool {
        let Some(&id) = list.get(self.read) else {
            list.truncate(self.write);
            return true;
        };
        if taken.binary_search(&id).is_err() {
            if let Some(slot) = list.get_mut(self.write) {
                *slot = id;
            }
            self.write += 1;
        }
        self.read += 1;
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
        added: &[StableId],
        goes_in: &dyn Fn(StableId) -> bool,
    ) -> usize {
        let mut merge = Merge::new();
        let mut steps = 1;
        while !merge.step(into, added, goes_in) {
            steps += 1;
        }
        steps
    }

    #[test]
    fn a_merge_by_steps_keeps_the_order_and_each_identity_once() {
        let every = |_| true;
        let mut into = ids(&[2, 5, 9]);
        let steps = merge(&mut into, &ids(&[1, 5, 6, 10]), &every);
        assert_eq!(into, ids(&[1, 2, 5, 6, 9, 10]));
        assert!(steps <= 4 + 1 + 4 + 3 + 1, "{steps} steps");
        merge(&mut into, &ids(&[2, 9]), &every);
        assert_eq!(into, ids(&[1, 2, 5, 6, 9, 10]));
        let mut empty = Vec::new();
        merge(&mut empty, &ids(&[3, 4]), &every);
        assert_eq!(empty, ids(&[3, 4]));
        // A root left out does not go in.
        let mut some = ids(&[4]);
        merge(&mut some, &ids(&[1, 2, 3]), &|id| {
            id != StableId::from_bits(2)
        });
        assert_eq!(some, ids(&[1, 3, 4]));
    }

    #[test]
    fn a_compaction_by_steps_takes_out_only_what_is_taken() {
        let mut list = ids(&[1, 2, 3, 4, 5]);
        let mut compaction = Compaction::default();
        let mut steps = 1;
        while !compaction.step(&mut list, &ids(&[2, 4, 7])) {
            steps += 1;
        }
        assert_eq!(list, ids(&[1, 3, 5]));
        assert_eq!(steps, 6, "one step per element, then the cut");
    }
}
