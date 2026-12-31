//! How much less than its share of the upload ring a scene sends, once an image found no room there
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.17,
//! precision 25).

/// Fixed (structure): the most images between two tries of one halving less: a ring that stays short
/// loses one image among as many at most, and one that has room again is found within a few times as many.
const MOST_PATIENCE: u32 = 256;
/// Fixed (structure): how many times longer, or shorter, the patience gets at once.
const TIMES: u32 = 2;

/// The halvings of what an image may send. One more after an image refused; one less once images left
/// whole, how many of them doubling each time less was found too soon, and halving each time it held: a
/// load without an end finds the size that holds, and does not go back and forth between two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Squeeze {
    halvings: u32,
    /// The images that left whole since the last change.
    whole: u32,
    /// The images that leave whole before one halving less.
    patience: u32,
    /// Whether the last change was one halving less, not known yet to hold.
    eased: bool,
    /// The last image counted.
    last: u64,
}

impl Default for Squeeze {
    fn default() -> Self {
        Self {
            halvings: 0,
            whole: 0,
            patience: 1,
            eased: false,
            last: 0,
        }
    }
}

impl Squeeze {
    /// The halvings of the image to come.
    pub(crate) fn halvings(&self) -> u32 {
        self.halvings
    }

    /// An image found no room: the next one sends half as much, down to `most` halvings.
    pub(crate) fn refused(&mut self, most: u32) {
        if core::mem::take(&mut self.eased) {
            self.patience = self.patience.saturating_mul(TIMES).min(MOST_PATIENCE);
        }
        self.halvings = self.halvings.saturating_add(1).min(most);
        self.whole = 0;
    }

    /// The image `serial` left whole; said again, it counts once.
    pub(crate) fn left_whole(&mut self, serial: u64) {
        if core::mem::replace(&mut self.last, serial) == serial {
            return;
        }
        self.whole = self.whole.saturating_add(1);
        if self.whole < self.patience {
            return;
        }
        self.whole = 0;
        if core::mem::take(&mut self.eased) {
            self.patience = (self.patience / TIMES).max(1);
        }
        if self.halvings > 0 {
            self.halvings -= 1;
            self.eased = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring that has room for two halvings, then for all: what an image may send comes back, and the
    /// tries that fail grow rare. Faults seen failing: the halvings kept until the load ends, and one
    /// less tried after each image that left whole.
    #[test]
    fn what_an_image_sends_comes_back_without_going_back_and_forth() {
        const IMAGES: u64 = 256;
        const MOST: u32 = 8;
        let mut squeeze = Squeeze::default();
        let mut refused = 0;
        for image in 1..=IMAGES {
            if squeeze.halvings() < 2 {
                squeeze.refused(MOST);
                refused += 1;
            } else {
                squeeze.left_whole(image);
                squeeze.left_whole(image);
            }
        }
        assert!(refused <= 2 + IMAGES.ilog2(), "{refused} images refused");
        // The room comes back: within as many images as it was short.
        let mut taken = 0;
        while squeeze.halvings() > 0 && taken < 4 * IMAGES {
            taken += 1;
            squeeze.left_whole(IMAGES + taken);
        }
        assert_eq!(squeeze.halvings(), 0);
        // A first refusal is tried again at once.
        let mut squeeze = Squeeze::default();
        squeeze.refused(MOST);
        squeeze.left_whole(1);
        assert_eq!(squeeze.halvings(), 0);
    }

    /// A ring full for long, then free: no halving past the last useful one, and the way back takes a few
    /// images. Then one short for ever: the tries stay rare, and never stop. A size that held is not a try
    /// that failed. Faults seen failing: the halvings counted without end; the patience doubled after a
    /// size that held; the patience without a bound.
    #[test]
    fn a_ring_full_for_long_is_forgotten_once_it_has_room() {
        const MOST: u32 = 3;
        const IMAGES: u64 = 16_384;
        let mut squeeze = Squeeze::default();
        for _ in 0..IMAGES {
            squeeze.refused(MOST);
        }
        assert_eq!(squeeze.halvings(), MOST);
        let mut image = 0;
        let mut leave = |squeeze: &mut Squeeze, count: u64| {
            for _ in 0..count {
                image += 1;
                squeeze.left_whole(image);
            }
        };
        // One more once the full size is there: it held.
        leave(&mut squeeze, u64::from(MOST) + 1);
        assert_eq!((squeeze.halvings(), squeeze.eased), (0, false));
        squeeze.refused(MOST);
        assert_eq!((squeeze.halvings(), squeeze.patience), (1, 1));

        let mut refused = 0;
        for _ in 0..IMAGES {
            if squeeze.halvings() == 0 {
                squeeze.refused(MOST);
                refused += 1;
            } else {
                leave(&mut squeeze, 1);
            }
        }
        let most = IMAGES / u64::from(MOST_PATIENCE);
        assert!(refused >= most / 2 && refused <= most + 16, "{refused}");
        // The size holds from here on: the patience comes back to the least.
        leave(&mut squeeze, 2 * u64::from(MOST_PATIENCE));
        assert_eq!(squeeze.halvings(), 0);
        assert_eq!(squeeze.patience, MOST_PATIENCE / 2);
    }
}
