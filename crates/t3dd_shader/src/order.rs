//! The order of the creations of the gate (§3.8, `shader.prepare.order`) and its queue: the module
//! hands the layer a bounded count of creations at a time (`shader.prepare.in_flight`) and keeps
//! the rest here, so that a need that grows urgent can pass to the head (escalation).
//!
//! **Longest first** (Graham, *Bounds on Multiprocessing Timing Anomalies*, SIAM J. Appl. Math.
//! 17(2), 1969): with m creators, launching the longest creations first ends the gate within 4/3 of
//! the best end. The length of a creation is its measured time in the statistics of the inventory;
//! one never measured is estimated from the bytes of its artifacts, at the time per byte of the
//! measured ones of the same package (the bytes alone when none is measured), so that measured and
//! estimated lengths compare in one unit (the measured ones of every package when its own has none;
//! the bytes alone when nothing is measured at all). The programs of the engine always come first: without
//! them, no image.

use std::collections::VecDeque;

use t3dd_collections::FastMap;

use crate::recipe::RecipeId;

/// Fixed (format): the bits below the unit of an estimated length, so that a time per byte below
/// one microsecond keeps its precision.
const LENGTH_FRACTION_BITS: u32 = 20;

/// The order the creations of the gate are launched in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PrepareOrder {
    /// The longest first: the gate ends within 4/3 of the best end.
    #[default]
    LongestFirst,
    /// In the order of their first use.
    FirstUse,
    /// In the order of their declaration.
    Declared,
}

/// One creation waiting in the queue of the gate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PrepareItem {
    /// What the module knows it by: the slot of its recipe and the rank of its variant.
    pub key: u64,
    /// Its recipe, generation included: a recipe unloaded meanwhile is not the one of its slot.
    pub recipe: RecipeId,
    /// Whether it is a program of the engine.
    pub engine: bool,
    /// Its measured time of creation in microseconds, 0 if never measured.
    pub measured_micros: u64,
    /// The bytes of its artifacts.
    pub artifact_bytes: u64,
    /// The first image it was used in, 0 if never seen.
    pub first_image: u64,
    /// The rank of its declaration across the packages: the number of the loading of its package
    /// in the high half, the rank of its entry in the inventory of that package in the low half.
    pub declared: u64,
}

impl PrepareItem {
    /// The number of the loading of its package.
    fn package(&self) -> u32 {
        t3dd_base::high_half(self.declared)
    }
}

/// The estimated length of each item, in microseconds shifted by [`LENGTH_FRACTION_BITS`]: the
/// measured time, or the bytes of its artifacts at the measured time per byte of its package (of
/// every package when its own measured none); when the measured ones hold no byte, their mean
/// time, so that two units are never compared; the bytes alone when nothing is measured at all.
fn lengths(items: &[PrepareItem]) -> impl Fn(&PrepareItem) -> u128 + use<> {
    let mut per_package: FastMap<u32, (u128, u128)> = FastMap::default();
    let mut all = (0_u128, 0_u128);
    let mut measured = 0_u128;
    for item in items.iter().filter(|item| item.measured_micros > 0) {
        let micros = u128::from(item.measured_micros);
        let bytes = u128::from(item.artifact_bytes);
        let package = per_package.entry(item.package()).or_default();
        package.0 = package.0.saturating_add(micros);
        package.1 = package.1.saturating_add(bytes);
        all.0 = all.0.saturating_add(micros);
        all.1 = all.1.saturating_add(bytes);
        measured += 1;
    }
    move |item: &PrepareItem| {
        if item.measured_micros > 0 {
            return u128::from(item.measured_micros) << LENGTH_FRACTION_BITS;
        }
        let bytes = u128::from(item.artifact_bytes) << LENGTH_FRACTION_BITS;
        let (micros, measured_bytes) = per_package
            .get(&item.package())
            .copied()
            .filter(|(_, measured_bytes)| *measured_bytes > 0)
            .unwrap_or(all);
        match bytes.saturating_mul(micros).checked_div(measured_bytes) {
            Some(estimated) => estimated,
            // Times measured, but no byte to scale them by: their mean.
            None if measured > 0 => (all.0 << LENGTH_FRACTION_BITS) / measured,
            // Nothing measured: the bytes alone keep their order.
            None => bytes,
        }
    }
}

/// The queue of the creations of the gate, in the order chosen.
#[derive(Debug, Default)]
pub struct PrepareQueue {
    items: VecDeque<PrepareItem>,
}

impl PrepareQueue {
    /// The queue of `items`, put in `order`; the programs of the engine first.
    pub fn new(mut items: Vec<PrepareItem>, order: PrepareOrder) -> Self {
        match order {
            PrepareOrder::LongestFirst => {
                let length = lengths(&items);
                items.sort_by_cached_key(|item| {
                    (
                        !item.engine,
                        core::cmp::Reverse(length(item)),
                        item.declared,
                    )
                });
            }
            PrepareOrder::FirstUse => items.sort_by_key(|item| {
                (
                    !item.engine,
                    item.first_image == 0,
                    item.first_image,
                    item.declared,
                )
            }),
            PrepareOrder::Declared => items.sort_by_key(|item| (!item.engine, item.declared)),
        }
        Self {
            items: items.into(),
        }
    }

    /// The next creation to hand the layer.
    pub fn take_next(&mut self) -> Option<PrepareItem> {
        self.items.pop_front()
    }

    /// Puts `item`, just taken, back at the head: it waits there for what it needs. No
    /// allocation: its place was just freed.
    pub fn put_back(&mut self, item: PrepareItem) {
        self.items.push_front(item);
    }

    /// Moves the creation of `key` to the head: a need that grew urgent. Whether it waited here.
    pub fn escalate(&mut self, key: u64) -> bool {
        let Some(position) = self.items.iter().position(|item| item.key == key) else {
            return false;
        };
        if let Some(item) = self.items.remove(position) {
            self.items.push_front(item);
        }
        true
    }

    /// Keeps only the creations `keep` selects.
    pub fn retain(&mut self, keep: impl FnMut(&PrepareItem) -> bool) {
        self.items.retain(keep);
    }

    /// Adds `items` to those waiting, the whole queue put in `order` again.
    pub fn extend(&mut self, items: Vec<PrepareItem>, order: PrepareOrder) {
        let mut all: Vec<PrepareItem> = core::mem::take(&mut self.items).into();
        all.extend(items);
        *self = Self::new(all, order);
    }

    /// The creations waiting, in their order: what the tests read.
    #[cfg(test)]
    pub(crate) fn items(&self) -> impl Iterator<Item = &PrepareItem> {
        self.items.iter()
    }

    /// The creations still waiting.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether none waits.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::handle_at;

    use super::*;

    fn item(key: u64, engine: bool, measured_micros: u64, artifact_bytes: u64) -> PrepareItem {
        PrepareItem {
            key,
            recipe: RecipeId::from_raw(handle_at(0)),
            engine,
            measured_micros,
            artifact_bytes,
            first_image: key,
            declared: key,
        }
    }

    fn keys(mut queue: PrepareQueue) -> Vec<u64> {
        core::iter::from_fn(|| queue.take_next())
            .map(|item| item.key)
            .collect()
    }

    /// The longest first, the engine at the head; a length never measured estimated from its
    /// bytes at the measured time per byte (here 10 µs per byte).
    #[test]
    fn longest_first_with_the_engine_at_the_head() {
        let items = vec![
            item(1, false, 100, 10),
            item(2, false, 0, 50),
            item(3, true, 1, 1),
            item(4, false, 300, 30),
            item(5, false, 0, 20),
        ];
        assert_eq!(
            keys(PrepareQueue::new(items.clone(), PrepareOrder::LongestFirst)),
            vec![3, 2, 4, 5, 1]
        );
        assert_eq!(
            keys(PrepareQueue::new(items.clone(), PrepareOrder::Declared)),
            vec![3, 1, 2, 4, 5]
        );
        let mut unseen = items;
        unseen[0].first_image = 0;
        assert_eq!(
            keys(PrepareQueue::new(unseen, PrepareOrder::FirstUse)),
            vec![3, 2, 4, 5, 1]
        );
    }

    /// A length never measured is estimated at the time per byte of its own package: here 10 µs
    /// per byte in the first package, 1 µs in the second, whose unmeasured item of 200 bytes lasts
    /// 200 µs. Fault seen failing: one time per byte for every package, about 9 µs, which put that
    /// item first.
    #[test]
    fn each_package_has_its_time_per_byte() {
        let of_package = |package: u32, key: u64, micros: u64, bytes: u64| PrepareItem {
            declared: t3dd_base::word_of_halves(t3dd_base::low_half(key), package),
            ..item(key, false, micros, bytes)
        };
        let items = vec![
            of_package(1, 1, 1_000, 100),
            of_package(1, 2, 500, 50),
            of_package(2, 3, 10, 10),
            of_package(2, 4, 0, 200),
        ];
        assert_eq!(
            keys(PrepareQueue::new(items, PrepareOrder::LongestFirst)),
            vec![1, 2, 4, 3]
        );
    }

    /// Times measured on items of no byte: an item never measured takes their mean time, never its
    /// bytes. Fault seen failing: its 1 000 bytes compared with microseconds, which put it first.
    #[test]
    fn measured_times_without_bytes_are_one_unit() {
        let items = vec![
            item(1, false, 100, 0),
            item(2, false, 0, 1_000),
            item(3, false, 300, 0),
        ];
        assert_eq!(
            keys(PrepareQueue::new(items, PrepareOrder::LongestFirst)),
            vec![3, 2, 1]
        );
    }

    #[test]
    fn an_urgent_need_passes_to_the_head() {
        let mut queue = PrepareQueue::new(
            vec![
                item(1, false, 0, 3),
                item(2, false, 0, 2),
                item(3, false, 0, 1),
            ],
            PrepareOrder::LongestFirst,
        );
        assert!(queue.escalate(3));
        assert!(!queue.escalate(9));
        assert_eq!(queue.len(), 3);
        assert_eq!(keys(queue), vec![3, 1, 2]);
    }
}
