//! The instances new to the card that wait for an image to admit them, in the order of the records of
//! placement (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! §3.17, precision 25).
//!
//! Every record of placement the lots take has a rank, counted since the scene was made. An instance
//! keeps that of the first record of the step that brought it, its mark. Before it is admitted, no
//! record from its mark on is applied: its first placement would come after, and take its place. The
//! records before its mark speak of whoever had its index: once it is drawn, none is left to apply.

use std::collections::VecDeque;

use crate::scene::at;

/// An instance new to the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Newcomer {
    /// Its slot.
    pub slot: u32,
    /// The rank of the first record of the step that brought it.
    pub mark: u32,
    /// The image that brought it: what rests since is not given out while it waits.
    pub image: u64,
}

/// The newcomers, the first record they wait for first. Nothing allocates but [`Self::reserve`].
#[derive(Debug, Default)]
pub struct Entering {
    /// The rank of the first record the card does not have.
    landed: u32,
    /// The rank of the next record a lot takes.
    next: u32,
    waiting: VecDeque<Newcomer>,
    /// Those the image under way takes to the card.
    admitted: Vec<Newcomer>,
}

impl Entering {
    /// Makes room for `slots` slots. Off the image.
    pub fn reserve(&mut self, slots: u32) {
        let slots = at(slots);
        self.waiting
            .reserve_exact(slots.saturating_sub(self.waiting.len()));
        self.admitted
            .reserve_exact(slots.saturating_sub(self.admitted.len()));
    }

    /// The bytes its lists hold.
    pub fn bytes(&self) -> usize {
        (self.waiting.capacity() + self.admitted.capacity()) * size_of::<Newcomer>()
    }

    /// The card has the records before `landed`, and the next one a lot takes is `next`.
    pub fn follow(&mut self, landed: u32, next: u32) {
        self.landed = landed;
        self.next = next;
    }

    /// The mark of the instances of the step to come.
    pub fn next(&self) -> u32 {
        self.next
    }

    /// The mark of an instance whose placement is on the card, elsewhere: the records the card has are
    /// in it, the others must find it in its slot.
    pub fn landed(&self) -> u32 {
        self.landed
    }

    /// The records still to apply before that of rank `mark`; none for a rank the card is past. The
    /// ranks wrap: no lot holds half of them.
    pub fn ahead(&self, mark: u32) -> u32 {
        // Negative: a rank the card is past.
        let ahead = mark.wrapping_sub(self.landed).cast_signed();
        u32::try_from(ahead).unwrap_or(0)
    }

    /// Those that wait, the dead ones not taken out yet included.
    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// Whether none waits.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// The first one.
    pub fn first(&self) -> Option<&Newcomer> {
        self.waiting.front()
    }

    /// Those that come before or with the step of `mark`.
    pub fn through(&self, mark: u32) -> usize {
        let ahead = self.ahead(mark);
        self.waiting
            .partition_point(|held| self.ahead(held.mark) <= ahead)
    }

    /// Puts `newcomer` in the last place; [`Self::sort`] is due when its mark is not the last one.
    pub fn push(&mut self, newcomer: Newcomer) {
        self.waiting.push_back(newcomer);
    }

    /// Takes the first one out.
    pub fn pop(&mut self) -> Option<Newcomer> {
        self.waiting.pop_front()
    }

    /// The image under way takes `newcomer` to the card.
    pub fn note_admitted(&mut self, newcomer: Newcomer) {
        self.admitted.push(newcomer);
    }

    /// The card has those admitted.
    pub fn landed_all(&mut self) {
        self.admitted.clear();
    }

    /// Takes back one of those admitted, the last first; those `put` back are to be sorted.
    pub fn take_back(&mut self) -> Option<Newcomer> {
        self.admitted.pop()
    }

    /// Puts `newcomer` back in the first place.
    pub fn put_back(&mut self, newcomer: Newcomer) {
        self.waiting.push_front(newcomer);
    }

    /// Puts them in the order of their marks, those of one mark in that of their images. Allocates
    /// nothing; one look at each when they are in order.
    pub fn sort(&mut self) {
        let landed = Self {
            landed: self.landed,
            ..Self::default()
        };
        let key = |held: &Newcomer| (landed.ahead(held.mark), held.image);
        if !self.waiting.iter().is_sorted_by_key(key) {
            self.waiting.make_contiguous().sort_unstable_by_key(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The newcomers stay in the order of the records they wait for, the ranks past their end
    /// included, and a mark the card is past waits for nothing. Fault to see failing: the ranks
    /// compared as numbers.
    #[test]
    fn newcomers_wait_in_the_order_of_the_records() {
        let mut entering = Entering::default();
        entering.reserve(4);
        let start = u32::MAX - 2;
        entering.follow(start, start.wrapping_add(8));
        let marks = [start.wrapping_add(5), start, start.wrapping_add(3)];
        for (slot, mark) in (0..).zip(marks) {
            entering.push(Newcomer {
                slot,
                mark,
                image: 1,
            });
        }
        entering.sort();
        let order: Vec<u32> = entering.waiting.iter().map(|held| held.slot).collect();
        assert_eq!(order, [1, 2, 0]);
        assert_eq!(marks.map(|mark| entering.ahead(mark)), [5, 0, 3]);
        assert_eq!(marks.map(|mark| entering.through(mark)), [3, 1, 2]);
        entering.follow(start.wrapping_add(4), start.wrapping_add(8));
        assert_eq!(marks.map(|mark| entering.ahead(mark)), [1, 0, 0]);
    }
}
