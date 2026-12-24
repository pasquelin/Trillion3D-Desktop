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

    /// Notes at `now` whether something is still `held` by another, who says to nobody when it lets it
    /// go: when it is looked at again, further and further apart, so that a scene at rest costs
    /// nothing meanwhile.
    pub fn look_again(&mut self, held: bool, now: Nanos, waits: &RetryWaits) -> Option<Nanos> {
        if !held {
            *self = Self::default();
            return None;
        }
        if self.is_due(now) {
            self.put_off(now, waits);
        }
        Some(self.due)
    }

    /// When it is asked again.
    pub fn due(&self) -> Nanos {
        self.due
    }

    /// Whether the wait of something looked at ([`Self::look_again`]) went by at `now`; not before a first look.
    pub fn is_late(&self, now: Nanos) -> bool {
        *self != Self::default() && self.is_due(now)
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

    /// What another holds is looked at further and further apart, however often the point of service
    /// comes, and from the first wait again once it was let go. Fault to see failing: looked at again
    /// at each point of service, a thousand times a second at rest.
    #[test]
    fn what_another_holds_is_looked_at_further_and_further_apart() {
        let waits = RetryWaits::new(10, 40);
        let ms = |ms| Nanos(NanoDuration::from_millis(ms).0);
        let mut retry = Retry::default();
        let mut look = |held, now| retry.look_again(held, ms(now), &waits);
        assert_eq!(look(true, 100), Some(ms(110)));
        assert_eq!(look(true, 101), Some(ms(110)), "asked for something else");
        assert_eq!(look(true, 110), Some(ms(130)));
        assert_eq!(look(true, 130), Some(ms(170)));
        assert_eq!(look(false, 131), None);
        assert_eq!(look(true, 200), Some(ms(210)));
    }

    /// The waits are those of the settings: the first one, doubled each time up to the longest,
    /// which is never under the first. Fault to see failing: the longest wait taken as it is given.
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
