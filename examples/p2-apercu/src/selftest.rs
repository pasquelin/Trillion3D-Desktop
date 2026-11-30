//! The self-test (`--self-test`): the preview changes its own window, through the window
//! library, as a person would by hand, and checks what it shows. Several rounds of sizes (smaller,
//! larger, odd in points, very small, back to the start), then minimized and restored, hidden and
//! shown, then ten times the entities of the world and back, made off the image while the images
//! go on, then the starting size again.
//!
//! It fails, and the preview ends with a code other than 0, when: an image is composed or presented
//! at another size than the window's; a size asked is not reached in time; the surface gives no
//! image more than a few times in a row; an image is presented while the window is hidden; the loop
//! spins while there is nothing to show; the images do not come back once the window shows again;
//! or the bridge refuses anything (the error ends the preview by itself).
//!
//! This module decides, from values; the loop of events applies its orders and reports to it.

use std::time::{Duration, Instant};

use winit::dpi::{LogicalSize, PhysicalSize, Size};

/// The rounds of sizes.
const ROUNDS: usize = 3;

/// The smaller size, in points.
const SMALLER_POINTS: (f64, f64) = (640.0, 400.0);

/// The larger size, in points.
const LARGER_POINTS: (f64, f64) = (1440.0, 900.0);

/// The odd size, in points: odd on both sides. The system sizes a window in whole points, so on a
/// screen of one pixel to the point it is odd in pixels too; on a screen of two, a size odd in
/// pixels cannot happen (asked 1001x701 pixels, the system gives 1002x702).
const ODD_POINTS: (f64, f64) = (777.0, 555.0);

/// The very small size, in points.
const TINY_POINTS: (f64, f64) = (160.0, 100.0);

/// The images presented at a size reached before the next order: enough for the surface to have
/// turned over all its images at that size.
const HOLD_IMAGES: u32 = 30;

/// How long a size asked may take to be reached, or the images to come back.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(3);

/// How long a world of other entities may take to be made and taken.
const WORLD_TIMEOUT: Duration = Duration::from_secs(10);

/// The factor of the entities the test asks.
const ENTITY_FACTOR: u64 = 10;

/// How long the window stays minimized or hidden.
const HIDDEN_HOLD: Duration = Duration::from_millis(1500);

/// The images the surface may refuse in a row before the test fails.
const MAX_MISSES_IN_A_ROW: u32 = 3;

/// The turns of the loop of events a second allowed while nothing is shown: above, it spins.
const MAX_IDLE_TURNS_PER_SECOND: f64 = 30.0;

/// What the loop of events does to the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Order {
    /// Asks the window for this inner size.
    Resize(Size),
    /// Minimizes the window, or restores it.
    Minimize(bool),
    /// Shows the window, or hides it.
    Show(bool),
    /// Makes a world of this many entities, as the keys `+` and `-` do.
    Entities(u64),
}

/// What a step waits for once its order is given.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Expect {
    /// Images presented at this size, in pixels.
    Size(PhysicalSize<u32>),
    /// Nothing presented for a while: the window is hidden.
    Hidden,
    /// Images presented again.
    Shown,
    /// Images presented with a world of this many entities.
    Entities(u64),
}

/// One step: an order, and what it waits for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    order: Order,
    expect: Expect,
}

/// What the loop of events is to do now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Next {
    /// Give this order to the window.
    Apply(Order),
    /// Nothing until this instant, at the latest.
    WaitUntil(Instant),
    /// The test passed.
    Passed,
    /// The test failed, for this reason.
    Failed(String),
}

/// The state of the self-test.
#[derive(Debug)]
pub(crate) struct SelfTest {
    steps: Vec<Step>,
    /// The step under way, and whether its order was given.
    step: usize,
    applied: bool,
    /// When the order of the step was given.
    since: Instant,
    /// Images presented at the size expected, in this step.
    held: u32,
    /// Images the surface refused in a row.
    misses_in_a_row: u32,
    /// Turns of the loop while nothing was shown, in this step.
    idle_turns: u32,
    /// Sizes reached, for the line of the end.
    sizes_reached: u32,
    /// The size of the window at the start: the last step comes back to it.
    start: PhysicalSize<u32>,
    /// A failure seen in a report, given at the next turn.
    failure: Option<String>,
}

impl SelfTest {
    /// The test of a window of `start` pixels at `scale` pixels to the point, its world of
    /// `entities` entities. Off the image: it allocates its list of steps once.
    pub(crate) fn new(start: PhysicalSize<u32>, scale: f64, entities: u64, now: Instant) -> Self {
        let pixels =
            |(width, height): (f64, f64)| LogicalSize::new(width, height).to_physical::<u32>(scale);
        let resize_points = |points: (f64, f64)| Step {
            order: Order::Resize(Size::Logical(LogicalSize::new(points.0, points.1))),
            expect: Expect::Size(pixels(points)),
        };
        let back = Step {
            order: Order::Resize(Size::Physical(start)),
            expect: Expect::Size(start),
        };
        let mut steps = Vec::new();
        for _ in 0..ROUNDS {
            steps.push(resize_points(SMALLER_POINTS));
            steps.push(resize_points(LARGER_POINTS));
            steps.push(resize_points(ODD_POINTS));
            steps.push(resize_points(TINY_POINTS));
            steps.push(back);
        }
        for (hide, show) in [
            (Order::Minimize(true), Order::Minimize(false)),
            (Order::Show(false), Order::Show(true)),
        ] {
            steps.push(Step {
                order: hide,
                expect: Expect::Hidden,
            });
            steps.push(Step {
                order: show,
                expect: Expect::Shown,
            });
        }
        let more = entities.saturating_mul(ENTITY_FACTOR);
        for count in [more, entities] {
            steps.push(Step {
                order: Order::Entities(count),
                expect: Expect::Entities(count),
            });
        }
        steps.push(back);
        Self {
            steps,
            step: 0,
            applied: false,
            since: now,
            held: 0,
            misses_in_a_row: 0,
            idle_turns: 0,
            sizes_reached: 0,
            start,
            failure: None,
        }
    }

    /// The size the window comes back to at the end.
    pub(crate) fn start_size(&self) -> PhysicalSize<u32> {
        self.start
    }

    /// The sizes reached so far.
    pub(crate) fn sizes_reached(&self) -> u32 {
        self.sizes_reached
    }

    /// The steps done so far, and their count.
    pub(crate) fn progress(&self) -> (usize, usize) {
        (self.step, self.steps.len())
    }

    /// What to do now, at a turn of the loop of events; `showing` says whether the window shows
    /// anything (visible, not minimized, not of size zero).
    pub(crate) fn next(&mut self, now: Instant, showing: bool) -> Next {
        if let Some(reason) = self.failure.take() {
            return Next::Failed(reason);
        }
        let Some(step) = self.steps.get(self.step).copied() else {
            return Next::Passed;
        };
        if !self.applied {
            self.applied = true;
            self.since = now;
            self.held = 0;
            self.idle_turns = 0;
            return Next::Apply(step.order);
        }
        let elapsed = now - self.since;
        match step.expect {
            Expect::Hidden => {
                if !showing {
                    self.idle_turns += 1;
                }
                if elapsed >= HIDDEN_HOLD {
                    let rate = f64::from(self.idle_turns) / elapsed.as_secs_f64();
                    if rate > MAX_IDLE_TURNS_PER_SECOND {
                        return Next::Failed(format!(
                            "the loop turned {rate:.0} times a second with nothing to show"
                        ));
                    }
                    if showing {
                        return Next::Failed(
                            "the window still shows after it was hidden".to_owned(),
                        );
                    }
                    self.advance();
                    return self.next(now, showing);
                }
                Next::WaitUntil(self.since + HIDDEN_HOLD)
            }
            Expect::Size(size) if elapsed >= SETTLE_TIMEOUT && self.held < HOLD_IMAGES => {
                Next::Failed(format!(
                    "the size {}x{} was not shown in time ({} images at it)",
                    size.width, size.height, self.held
                ))
            }
            Expect::Shown if elapsed >= SETTLE_TIMEOUT && self.held == 0 => {
                Next::Failed("the images did not come back once the window showed".to_owned())
            }
            Expect::Entities(count) if elapsed >= WORLD_TIMEOUT && self.held < HOLD_IMAGES => {
                Next::Failed(format!(
                    "a world of {count} entities was not shown in time ({} images with it)",
                    self.held
                ))
            }
            Expect::Size(_) | Expect::Shown => Next::WaitUntil(self.since + SETTLE_TIMEOUT),
            Expect::Entities(_) => Next::WaitUntil(self.since + WORLD_TIMEOUT),
        }
    }

    /// An image presented: `composed` the size of the image composed, `surface` the size of the
    /// images of the surface, `window` the inner size of the window, all in pixels, read as the
    /// image was made; `entities` the entities of the world drawn in it.
    pub(crate) fn presented(
        &mut self,
        composed: PhysicalSize<u32>,
        surface: PhysicalSize<u32>,
        window: PhysicalSize<u32>,
        showing: bool,
        entities: u64,
    ) {
        self.misses_in_a_row = 0;
        if composed != surface || surface != window {
            self.fail(format!(
                "an image of {}x{} for a surface of {}x{} in a window of {}x{}",
                composed.width,
                composed.height,
                surface.width,
                surface.height,
                window.width,
                window.height
            ));
            return;
        }
        if !showing {
            self.fail("an image was presented while the window was hidden".to_owned());
            return;
        }
        let Some(step) = self.steps.get(self.step).copied() else {
            return;
        };
        if !self.applied {
            return;
        }
        match step.expect {
            Expect::Size(size) if size == surface => {
                self.held += 1;
                if self.held >= HOLD_IMAGES {
                    self.sizes_reached += 1;
                    self.advance();
                }
            }
            Expect::Shown => {
                self.held += 1;
                if self.held >= HOLD_IMAGES {
                    self.advance();
                }
            }
            Expect::Entities(count) if count == entities => {
                self.held += 1;
                if self.held >= HOLD_IMAGES {
                    self.advance();
                }
            }
            Expect::Size(_) | Expect::Hidden | Expect::Entities(_) => {}
        }
    }

    /// The surface gave no image.
    pub(crate) fn missed(&mut self) {
        self.misses_in_a_row += 1;
        if self.misses_in_a_row > MAX_MISSES_IN_A_ROW {
            self.fail(format!(
                "the surface gave no image {} times in a row",
                self.misses_in_a_row
            ));
        }
    }

    /// The image composed at the end, `size` pixels: the starting size.
    pub(crate) fn check_end(&self, size: PhysicalSize<u32>) -> Result<(), String> {
        if size == self.start {
            Ok(())
        } else {
            Err(format!(
                "the last image is {}x{}, not the starting {}x{}",
                size.width, size.height, self.start.width, self.start.height
            ))
        }
    }

    fn advance(&mut self) {
        self.step += 1;
        self.applied = false;
    }

    fn fail(&mut self, reason: String) {
        self.failure.get_or_insert(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: PhysicalSize<u32> = PhysicalSize::new(2560, 1600);

    /// Plays the test to its end as a window that does what it is told would.
    #[test]
    fn a_window_that_obeys_passes() {
        let mut now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, now);
        let mut size = START;
        let mut showing = true;
        let mut entities = 400;
        for _ in 0..10_000 {
            now += Duration::from_millis(8);
            match test.next(now, showing) {
                Next::Apply(Order::Resize(Size::Physical(asked))) => size = asked,
                Next::Apply(Order::Resize(Size::Logical(asked))) => size = asked.to_physical(2.0),
                Next::Apply(Order::Minimize(hidden)) => showing = !hidden,
                Next::Apply(Order::Show(shown)) => showing = shown,
                Next::Apply(Order::Entities(count)) => entities = count,
                // Shown, an image per turn; hidden, the loop sleeps until the instant given.
                Next::WaitUntil(until) => {
                    if showing {
                        test.presented(size, size, size, showing, entities);
                    } else {
                        now = until;
                    }
                }
                Next::Passed => {
                    assert_eq!(test.sizes_reached(), (ROUNDS * 5 + 1) as u32);
                    assert_eq!(test.check_end(size), Ok(()));
                    assert_eq!(entities, 400);
                    return;
                }
                Next::Failed(reason) => panic!("{reason}"),
            }
        }
        panic!("the test never ended");
    }

    #[test]
    fn an_image_of_the_wrong_size_fails() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, now);
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        test.presented(START, START, PhysicalSize::new(2560, 1598), true, 400);
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn a_size_never_reached_fails() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, now);
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        test.presented(START, START, START, true, 400);
        let later = now + SETTLE_TIMEOUT;
        assert!(matches!(test.next(later, true), Next::Failed(_)));
    }

    #[test]
    fn refused_images_in_a_row_fail() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, now);
        for _ in 0..=MAX_MISSES_IN_A_ROW {
            test.missed();
        }
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn the_end_must_be_the_starting_size() {
        let test = SelfTest::new(START, 2.0, 400, Instant::now());
        assert!(test.check_end(START).is_ok());
        assert!(test.check_end(PhysicalSize::new(1, 1)).is_err());
    }
}
