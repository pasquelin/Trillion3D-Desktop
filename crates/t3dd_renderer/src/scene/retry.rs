//! When what the memory of the card refused is asked again: further and further apart, by the clock,
//! so that a scene at rest asks it too.

use t3dd_base::{NanoDuration, Nanos};

/// Fixed (structure): the first wait after a refusal, some images long.
const APART_LEAST: NanoDuration = NanoDuration::from_millis(100);
/// Fixed (structure): the longest wait: what another module gave back is seen within a few seconds.
const APART_MOST: NanoDuration = NanoDuration::from_millis(4_000);

/// The wait before something refused is asked again, twice as long each time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Retry {
    apart: NanoDuration,
    due: Nanos,
}

impl Retry {
    /// Refused at `now`: asked again after twice the wait of before.
    pub fn put_off(&mut self, now: Nanos) {
        self.apart = NanoDuration(
            self.apart
                .0
                .saturating_mul(2)
                .clamp(APART_LEAST.0, APART_MOST.0),
        );
        self.due = now.saturating_add(self.apart);
    }

    /// When it is asked again.
    pub fn due(&self) -> Nanos {
        self.due
    }

    /// Whether it is asked again at `now`.
    pub fn is_due(&self, now: Nanos) -> bool {
        now >= self.due
    }

    /// Whether as long as the last wait went by since, nothing refused: the next refusal is a first
    /// one.
    pub fn is_over(&self, now: Nanos) -> bool {
        now >= self.due.saturating_add(self.apart)
    }
}
