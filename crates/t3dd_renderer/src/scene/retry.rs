//! When what the memory of the card refused is asked again: further and further apart, by the clock,
//! so that a scene at rest asks it too.

use t3dd_base::{NanoDuration, Nanos};

/// Fixed (math): each wait lasts twice the one before.
const APART_GROWTH: u64 = 2;

/// The bounds of a wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetryWaits {
    least: NanoDuration,
    most: NanoDuration,
}

impl RetryWaits {
    /// From `render.scene.retry_least_ms`, the first wait after a refusal, to
    /// `render.scene.retry_most_ms`, the longest one, never under the first.
    pub fn new(least_ms: u32, most_ms: u32) -> Self {
        Self {
            least: NanoDuration::from_millis(least_ms.into()),
            most: NanoDuration::from_millis(most_ms.max(least_ms).into()),
        }
    }
}

/// The wait before something refused is asked again, twice as long each time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Retry {
    apart: NanoDuration,
    due: Nanos,
}

impl Retry {
    /// Refused at `now`: asked again after twice the wait of before.
    pub fn put_off(&mut self, now: Nanos, waits: &RetryWaits) {
        self.apart = NanoDuration(
            self.apart
                .0
                .saturating_mul(APART_GROWTH)
                .clamp(waits.least.0, waits.most.0),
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

    /// Whether the longest wait went by since, however slow the images: a refusal now is a first one.
    pub fn is_over(&self, now: Nanos, waits: &RetryWaits) -> bool {
        now >= self.due.saturating_add(waits.most)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The waits are those of the settings: the first one, doubled each time up to the longest, which
    /// is never under the first. Fault to see failing: the longest wait taken as it is given.
    #[test]
    fn the_settings_say_the_waits() {
        let lasts = |waits: RetryWaits| {
            let mut retry = Retry::default();
            let mut now = Nanos(0);
            [(); 4].map(|()| {
                let before = now;
                retry.put_off(now, &waits);
                now = retry.due();
                NanoDuration(now.0 - before.0)
            })
        };
        let of = |ms: [u64; 4]| ms.map(NanoDuration::from_millis);
        assert_eq!(lasts(RetryWaits::new(10, 35)), of([10, 20, 35, 35]));
        assert_eq!(lasts(RetryWaits::new(50, 1)), of([50; 4]));
    }
}
