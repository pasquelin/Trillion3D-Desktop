//! The order of the creations of the gate (§3.8, `shader.prepare.order`) and its queue: the module
//! hands the layer a bounded count of creations at a time (`shader.prepare.in_flight`) and keeps
//! the rest here, so that a need that grows urgent can pass to the head (escalation).
//!
//! **Longest first** (Graham, *Bounds on Multiprocessing Timing Anomalies*, SIAM J. Appl. Math.
//! 17(2), 1969): with m creators, launching the longest creations first ends the gate within 4/3 of
//! the best end. The length of a creation is its measured time in the statistics of the inventory;
//! one never measured is estimated from the bytes of its artifacts, at the time per byte of the
//! measured ones of the same package (the bytes alone when none is measured), so that measured and
//! estimated lengths compare in one unit. The programs of the engine always come first: without
//! them, no image.

use std::collections::VecDeque;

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
    /// What the module knows it by (the rank of its entry in the inventory).
    pub key: u64,
    /// Whether it is a program of the engine.
    pub engine: bool,
    /// Its measured time of creation in microseconds, 0 if never measured.
    pub measured_micros: u64,
    /// The bytes of its artifacts.
    pub artifact_bytes: u64,
    /// The first image it was used in, 0 if never seen.
    pub first_image: u64,
    /// The rank of its declaration.
    pub declared: u32,
}

/// The estimated length of each item, in one unit: measured microseconds, or bytes at the
/// measured time per byte; the bytes alone when nothing is measured.
fn lengths(items: &[PrepareItem]) -> impl Fn(&PrepareItem) -> u128 + use<> {
    let (micros, bytes) = items.iter().filter(|item| item.measured_micros > 0).fold(
        (0_u128, 0_u128),
        |(micros, bytes), item| {
            (
                micros + u128::from(item.measured_micros),
                bytes + u128::from(item.artifact_bytes),
            )
        },
    );
    move |item: &PrepareItem| {
        if micros == 0 || bytes == 0 {
            // Nothing measured: the bytes, scaled as the measured would be, keep their order.
            u128::from(item.artifact_bytes)
        } else if item.measured_micros > 0 {
            u128::from(item.measured_micros) * bytes
        } else {
            u128::from(item.artifact_bytes) * micros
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
    use super::*;

    fn item(key: u64, engine: bool, measured_micros: u64, artifact_bytes: u64) -> PrepareItem {
        PrepareItem {
            key,
            engine,
            measured_micros,
            artifact_bytes,
            first_image: key,
            declared: u32::try_from(key).unwrap_or(u32::MAX),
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
