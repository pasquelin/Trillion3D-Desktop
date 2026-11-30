//! The self-test (`--self-test`): the preview changes its own window, through the window
//! library, as a person would by hand, and checks what it shows. Several rounds of sizes (smaller,
//! larger, odd in points, very small, back to the start), then minimized and restored, hidden and
//! shown, then ten times the entities of the world and back, made off the image while the images
//! go on, then the starting size again. Then the panel: through the very functions the events of
//! the mouse and of the keys call, with positions and clicks given, it points at a button (seen
//! lighter, no cross over it), holds it down (seen lit), releases it (the world paused), and clicks
//! every button in turn (the world started again, ten times the entities and back, the next
//! pattern and back, the panel hidden, then shown again by its key); a button held down and
//! released off it does nothing; no click on the panel leaves a mark; at last it clicks the button
//! that quits. Before it, in the 3D view, with the world paused: it puts the camera back and notes
//! the view, turns the camera by a key and by a drag of the mouse, brings it closer by the wheel,
//! takes it farther by a key, and checks that the view changes each time; then puts the camera back
//! and checks that the view is the one noted, pixel for pixel (by a fingerprint of the view).
//!
//! It fails, and the preview ends with a code other than 0, when: an image is composed or presented
//! at another size than the window's; a size asked is not reached in time; the surface gives no
//! image more than a few times in a row; an image is presented while the window is hidden; the loop
//! spins while there is nothing to show; the images do not come back once the window shows again;
//! the panel spills over the image or its buttons overlap, at any size; a click does not do what
//! its button says, or does something when released off it; or the bridge refuses anything (the
//! error ends the preview by itself).
//!
//! This module decides, from values; the loop of events applies its orders and reports to it.

use std::time::{Duration, Instant};

use winit::dpi::{LogicalSize, PhysicalSize, Size};
use winit::keyboard::KeyCode;

use crate::card::Pattern;
use crate::command::{Action, Answer};
use crate::press::Look;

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

/// The drag of the mouse across the view that turns the camera, in pixels: across, and down.
const DRAG_PIXELS: (f64, f64) = (120.0, 40.0);

/// The lines of the wheel that bring the camera closer.
const WHEEL_LINES: f32 = 2.0;

/// The row of the list the test clicks, among those shown.
const LIST_ROW: usize = 2;

/// What the loop of events does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Order {
    /// Asks this of the window, through the window library.
    Window(WindowOrder),
    /// Makes a world of this many entities, as the keys `+` and `-` do.
    Entities(u64),
    /// Plays this with the mouse or the keys, through the functions their events call.
    Gesture(Gesture),
}

/// What the loop of events asks of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WindowOrder {
    /// Asks the window for this inner size.
    Resize(Size),
    /// Minimizes the window, or restores it.
    Minimize(bool),
    /// Shows the window, or hides it.
    Show(bool),
}

/// What the loop of events plays as a person would with the mouse and the keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gesture {
    /// Moves the mouse to this place.
    Point(Target),
    /// Presses the left button of the mouse where it is.
    Press,
    /// Releases the left button of the mouse where it is.
    Release,
    /// Moves the mouse to the middle of the button of this action, presses and releases there.
    Click(Action),
    /// Presses the key at this place of the keyboard, whose command plays this action.
    Key(KeyCode, Action),
    /// Moves the mouse to the middle of the view, presses, moves by this many pixels across and
    /// down, releases.
    Drag(f64, f64),
    /// Moves the mouse to the middle of the view, turns the wheel by this many lines.
    Wheel(f32),
    /// Clicks the row of this rank among those the list shows: its entity is to be chosen.
    ChooseRow(usize),
    /// Clicks in the view where the entity nearest the eye among those in it is seen: it is to
    /// be chosen.
    ChooseNearest,
    /// Presses on the axis x of the entity chosen, drags along it, releases: the entity moves.
    DragAxis,
}

/// A place the mouse is moved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// The middle of the button of this action.
    Button(Action),
    /// The middle of the part of the image the panel leaves.
    Away,
    /// The middle of the view in space.
    View,
}

/// What the loop of events saw as it presented an image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Seen {
    /// The size of the image composed, in pixels.
    pub(crate) composed: PhysicalSize<u32>,
    /// The size of the images of the surface, in pixels.
    pub(crate) surface: PhysicalSize<u32>,
    /// The inner size of the window, in pixels.
    pub(crate) window: PhysicalSize<u32>,
    /// Whether the window shows anything.
    pub(crate) showing: bool,
    /// The entities of the world drawn, and whether another is being made.
    pub(crate) entities: u64,
    pub(crate) making: bool,
    /// Whether the world is paused, and the steps it played.
    pub(crate) paused: bool,
    pub(crate) steps: u64,
    /// The pattern drawn.
    pub(crate) pattern: Pattern,
    /// Whether the panel is drawn, and what its check of the layout found.
    pub(crate) panel: bool,
    pub(crate) layout: Result<(), &'static str>,
    /// How the button [`SelfTest::watched`] names looks in the image, read from its pixels.
    pub(crate) look: Option<Look>,
    /// Whether the cross of the mouse is drawn, and the marks the clicks left.
    pub(crate) cross: bool,
    pub(crate) marks: usize,
    /// The last command the band says, and its answer.
    pub(crate) last: Option<(Action, Answer)>,
    /// A fingerprint of what the view in space shows, when it is drawn.
    pub(crate) view: Option<u64>,
    /// Whether the list is drawn.
    pub(crate) list: bool,
    /// The number of the entity chosen, and of the entity the fiche shows.
    pub(crate) chosen: Option<u32>,
    pub(crate) shown: Option<u32>,
    /// Whether the tool of the mouse moves the entity chosen.
    pub(crate) moving: bool,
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
    /// Images where the button of this action looks so; under the mouse or held down, no cross
    /// over it.
    Look(Action, Look),
    /// Images where the world is paused and does not move, or plays and moves.
    Paused(bool),
    /// Images of this pattern.
    Pattern(Pattern),
    /// Images where the panel is drawn, or not.
    Panel(bool),
    /// Images where the list is drawn, or not.
    List(bool),
    /// Images where the tool of the mouse moves the entity chosen, or chooses.
    Tool(bool),
    /// Images where the entity the loop of events said it clicked is chosen, and the fiche shows
    /// it.
    Chosen,
    /// Images where nothing changed: the entities, the pattern and the panel as at the start, the
    /// world playing, no world being made, the cross drawn.
    Calm,
    /// Images where the band says the command of this action refused, and nothing changed.
    Refused(Action),
    /// Images of the view in space, the world paused, all the same: the view is noted.
    ViewNoted,
    /// Images of the view in space, the world paused, other than the last image before the order.
    ViewChanged,
    /// Images of the view in space, the world paused, the same as the view noted.
    ViewBack,
    /// The preview asked to quit.
    Quit,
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
    /// Turns of the loop while nothing was shown, in this step; and whether the turn under way was
    /// woken by an event of the machine (its mouse), which is not a spin.
    idle_turns: u32,
    woken: bool,
    /// Sizes reached, for the line of the end.
    sizes_reached: u32,
    /// The size of the window at the start: the last step comes back to it.
    start: PhysicalSize<u32>,
    /// A failure seen in a report, given at the next turn.
    failure: Option<String>,
    /// The steps of the world at the first image held, in this step.
    held_steps: Option<u64>,
    /// The entities and the pattern at the start: a calm image shows them.
    start_entities: u64,
    start_pattern: Pattern,
    /// The fingerprint of the view noted, of the last image presented, and of the last image
    /// before the order of the step under way.
    noted_view: Option<u64>,
    latest_view: Option<u64>,
    view_before: Option<u64>,
    /// The number of the entity the loop of events clicked, to be chosen.
    to_choose: Option<u32>,
}

impl SelfTest {
    /// The test of a window of `start` pixels at `scale` pixels to the point, its world of
    /// `entities` entities, showing `pattern`. Off the image: it allocates its list of steps once.
    pub(crate) fn new(
        start: PhysicalSize<u32>,
        scale: f64,
        entities: u64,
        pattern: Pattern,
        now: Instant,
    ) -> Self {
        let pixels =
            |(width, height): (f64, f64)| LogicalSize::new(width, height).to_physical::<u32>(scale);
        let resize_points = |points: (f64, f64)| Step {
            order: Order::Window(WindowOrder::Resize(Size::Logical(LogicalSize::new(
                points.0, points.1,
            )))),
            expect: Expect::Size(pixels(points)),
        };
        let back = Step {
            order: Order::Window(WindowOrder::Resize(Size::Physical(start))),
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
            (WindowOrder::Minimize(true), WindowOrder::Minimize(false)),
            (WindowOrder::Show(false), WindowOrder::Show(true)),
        ] {
            steps.push(Step {
                order: Order::Window(hide),
                expect: Expect::Hidden,
            });
            steps.push(Step {
                order: Order::Window(show),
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
        let step = |gesture, expect| Step {
            order: Order::Gesture(gesture),
            expect,
        };
        let pointed = |action| Gesture::Point(Target::Button(action));
        steps.extend([
            step(
                pointed(Action::TogglePause),
                Expect::Look(Action::TogglePause, Look::Hovered),
            ),
            step(
                Gesture::Press,
                Expect::Look(Action::TogglePause, Look::Pressed),
            ),
            step(Gesture::Release, Expect::Paused(true)),
            step(Gesture::Click(Action::TogglePause), Expect::Paused(false)),
            step(Gesture::Click(Action::MoreEntities), Expect::Entities(more)),
            step(
                Gesture::Click(Action::FewerEntities),
                Expect::Entities(entities),
            ),
            // Already the fewest: the band says the command refused.
            step(
                Gesture::Click(Action::FewerEntities),
                Expect::Refused(Action::FewerEntities),
            ),
            step(
                Gesture::Click(Action::NextPattern),
                Expect::Pattern(pattern.next()),
            ),
            step(
                Gesture::Click(Action::NextPattern),
                Expect::Pattern(pattern.next().next()),
            ),
            step(
                Gesture::Click(Action::NextPattern),
                Expect::Pattern(pattern),
            ),
            // Held down, then dragged off before the release: nothing.
            step(
                pointed(Action::MoreEntities),
                Expect::Look(Action::MoreEntities, Look::Hovered),
            ),
            step(
                Gesture::Press,
                Expect::Look(Action::MoreEntities, Look::Pressed),
            ),
            step(
                Gesture::Point(Target::Away),
                Expect::Look(Action::MoreEntities, Look::Resting),
            ),
            step(Gesture::Release, Expect::Calm),
            step(Gesture::Click(Action::TogglePanel), Expect::Panel(false)),
            step(
                Gesture::Key(KeyCode::KeyH, Action::TogglePanel),
                Expect::Panel(true),
            ),
            step(Gesture::Click(Action::ToggleList), Expect::List(false)),
            step(
                Gesture::Key(KeyCode::KeyL, Action::ToggleList),
                Expect::List(true),
            ),
            // The edits of the bar of tools: made, undone, redone, removed.
            step(
                Gesture::Click(Action::CreateEntity),
                Expect::Entities(entities + 1),
            ),
            step(Gesture::Click(Action::Undo), Expect::Entities(entities)),
            step(Gesture::Click(Action::Redo), Expect::Entities(entities + 1)),
            step(
                Gesture::Click(Action::RemoveEntity),
                Expect::Entities(entities),
            ),
        ]);
        if pattern == Pattern::Space {
            steps.extend([
                step(Gesture::Click(Action::TogglePause), Expect::Paused(true)),
                // An entity chosen by the list, then by the view; the fiche shows each.
                step(Gesture::ChooseRow(LIST_ROW), Expect::Chosen),
                step(Gesture::ChooseNearest, Expect::Chosen),
                step(
                    Gesture::Key(KeyCode::KeyC, Action::ResetCamera),
                    Expect::ViewNoted,
                ),
                step(
                    Gesture::Key(KeyCode::KeyD, Action::TurnRight),
                    Expect::ViewChanged,
                ),
                step(
                    Gesture::Drag(DRAG_PIXELS.0, DRAG_PIXELS.1),
                    Expect::ViewChanged,
                ),
                step(Gesture::Wheel(WHEEL_LINES), Expect::ViewChanged),
                step(
                    Gesture::Key(KeyCode::KeyX, Action::Farther),
                    Expect::ViewChanged,
                ),
                step(
                    Gesture::Key(KeyCode::KeyC, Action::ResetCamera),
                    Expect::ViewBack,
                ),
                // The entity chosen moved along an axis, undone; coloured again, moved by a key,
                // both undone: the view as noted.
                step(Gesture::Click(Action::MoveTool), Expect::Tool(true)),
                step(Gesture::DragAxis, Expect::ViewChanged),
                step(Gesture::Click(Action::Undo), Expect::ViewBack),
                step(Gesture::Click(Action::RecolourEntity), Expect::ViewChanged),
                step(
                    Gesture::Key(KeyCode::BracketRight, Action::RaiseValue),
                    Expect::ViewChanged,
                ),
                step(Gesture::Click(Action::Undo), Expect::ViewChanged),
                step(Gesture::Click(Action::Undo), Expect::ViewBack),
                step(Gesture::Click(Action::ChooseTool), Expect::Tool(false)),
                step(Gesture::Click(Action::TogglePause), Expect::Paused(false)),
            ]);
        }
        steps.extend([
            step(
                pointed(Action::Quit),
                Expect::Look(Action::Quit, Look::Hovered),
            ),
            step(Gesture::Click(Action::Quit), Expect::Quit),
        ]);
        Self {
            steps,
            step: 0,
            applied: false,
            since: now,
            held: 0,
            misses_in_a_row: 0,
            idle_turns: 0,
            woken: false,
            sizes_reached: 0,
            start,
            failure: None,
            held_steps: None,
            start_entities: entities,
            start_pattern: pattern,
            noted_view: None,
            latest_view: None,
            view_before: None,
            to_choose: None,
        }
    }

    /// The loop of events clicked the entity of number `number` (in the list or in the view): it
    /// is to be chosen, and shown by the fiche.
    pub(crate) fn clicked_entity(&mut self, number: u32) {
        self.to_choose = Some(number);
    }

    /// The step under way, once its order is given.
    fn current(&self) -> Option<Step> {
        self.steps.get(self.step).copied().filter(|_| self.applied)
    }

    /// The action of the button whose look the step under way watches, if it watches one.
    pub(crate) fn watched(&self) -> Option<Action> {
        match self.current()?.expect {
            Expect::Look(action, _) => Some(action),
            _ => None,
        }
    }

    /// The preview asked to quit, by the click the last step gave: the step is done. Asked at
    /// any other step, the test fails.
    pub(crate) fn quit_asked(&mut self) {
        match self.current() {
            Some(Step {
                expect: Expect::Quit,
                ..
            }) => self.advance(),
            _ => self.fail("the preview was asked to quit before the last step".to_owned()),
        }
    }

    /// Whether every step is done.
    pub(crate) fn done(&self) -> bool {
        self.step >= self.steps.len()
    }

    /// The loop was woken by an event of the machine (its mouse moved): this turn is not a spin.
    pub(crate) fn woken_by_the_machine(&mut self) {
        self.woken = true;
    }

    /// A failure the loop of events saw while it applied an order.
    pub(crate) fn report(&mut self, reason: String) {
        self.fail(reason);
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
        let woken = std::mem::take(&mut self.woken);
        let Some(step) = self.steps.get(self.step).copied() else {
            return Next::Passed;
        };
        if !self.applied {
            self.applied = true;
            self.since = now;
            self.held = 0;
            self.held_steps = None;
            self.idle_turns = 0;
            self.view_before = self.latest_view;
            self.to_choose = None;
            if step.expect == Expect::ViewNoted {
                self.noted_view = None;
            }
            return Next::Apply(step.order);
        }
        let elapsed = now - self.since;
        match step.expect {
            Expect::Hidden => {
                if !showing && !woken {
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
            Expect::Look(..)
            | Expect::Paused(_)
            | Expect::Pattern(_)
            | Expect::Panel(_)
            | Expect::List(_)
            | Expect::Tool(_)
            | Expect::Chosen
            | Expect::Calm
            | Expect::Refused(_)
            | Expect::ViewNoted
            | Expect::ViewChanged
            | Expect::ViewBack
                if elapsed >= SETTLE_TIMEOUT && self.held < HOLD_IMAGES =>
            {
                Next::Failed(format!(
                    "the window did not show {:?} in time ({} images)",
                    step.expect, self.held
                ))
            }
            Expect::Quit if elapsed >= SETTLE_TIMEOUT => {
                Next::Failed("the button that quits did not quit".to_owned())
            }
            Expect::Size(_)
            | Expect::Shown
            | Expect::Look(..)
            | Expect::Paused(_)
            | Expect::Pattern(_)
            | Expect::Panel(_)
            | Expect::List(_)
            | Expect::Tool(_)
            | Expect::Chosen
            | Expect::Calm
            | Expect::Refused(_)
            | Expect::ViewNoted
            | Expect::ViewChanged
            | Expect::ViewBack
            | Expect::Quit => Next::WaitUntil(self.since + SETTLE_TIMEOUT),
            Expect::Entities(_) => Next::WaitUntil(self.since + WORLD_TIMEOUT),
        }
    }

    /// An image presented, and what the loop of events saw as it was made.
    pub(crate) fn presented(&mut self, seen: &Seen) {
        self.misses_in_a_row = 0;
        let (composed, surface, window) = (seen.composed, seen.surface, seen.window);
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
        if !seen.showing {
            self.fail("an image was presented while the window was hidden".to_owned());
            return;
        }
        if let Err(reason) = seen.layout {
            self.fail(format!("at {}x{}: {reason}", surface.width, surface.height));
            return;
        }
        if seen.marks > 0 {
            self.fail("a click of the test left a mark".to_owned());
            return;
        }
        self.latest_view = seen.view;
        let Some(step) = self.current() else {
            return;
        };
        // A click or a key: the band says its command, done or refused as the step expects.
        let played = match step.order {
            Order::Gesture(Gesture::Click(action) | Gesture::Key(_, action)) => Some(action),
            Order::Gesture(Gesture::DragAxis) => Some(Action::MoveEntity),
            _ => None,
        };
        let refused = matches!(step.expect, Expect::Refused(_));
        let answered = played.is_none_or(|action| {
            matches!(seen.last, Some((last, answer)) if last == action && answer.is_err() == refused)
        });
        let held = answered
            && match step.expect {
                Expect::Size(size) => size == surface,
                Expect::Shown => true,
                Expect::Entities(count) => count == seen.entities,
                Expect::Look(_, look) => {
                    seen.look == Some(look) && (look == Look::Resting || !seen.cross)
                }
                Expect::Paused(paused) => {
                    let first = *self.held_steps.get_or_insert(seen.steps);
                    if paused && seen.steps != first {
                        self.fail("the world moved while paused".to_owned());
                        return;
                    }
                    if !paused && self.held + 1 >= HOLD_IMAGES && seen.steps <= first {
                        self.fail("the world did not move once started again".to_owned());
                        return;
                    }
                    seen.paused == paused
                }
                Expect::Pattern(pattern) => seen.pattern == pattern,
                Expect::Panel(drawn) => seen.panel == drawn,
                Expect::List(drawn) => seen.list == drawn,
                Expect::Tool(moving) => seen.moving == moving,
                Expect::Chosen => {
                    self.to_choose.is_some()
                        && seen.chosen == self.to_choose
                        && seen.shown == self.to_choose
                }
                Expect::Calm => {
                    let calm = seen.entities == self.start_entities
                        && !seen.making
                        && !seen.paused
                        && seen.pattern == self.start_pattern
                        && seen.panel
                        // The cross is drawn over a flat pattern, not over the view in space.
                        && (seen.cross || seen.pattern == Pattern::Space)
                        && seen.last.map(|(action, _)| action) != Some(Action::MoreEntities);
                    if !calm {
                        self.fail(format!("a button released off it did something: {seen:?}"));
                        return;
                    }
                    true
                }
                Expect::Refused(_) => seen.entities == self.start_entities && !seen.making,
                Expect::ViewNoted => {
                    let Some(view) = seen.view.filter(|_| seen.paused) else {
                        return;
                    };
                    if *self.noted_view.get_or_insert(view) != view {
                        self.fail(
                            "the view changed with the world paused and the camera still"
                                .to_owned(),
                        );
                        return;
                    }
                    true
                }
                Expect::ViewChanged => {
                    seen.paused && seen.view.is_some() && seen.view != self.view_before
                }
                Expect::ViewBack => {
                    seen.paused && seen.view.is_some() && seen.view == self.noted_view
                }
                Expect::Hidden | Expect::Quit => false,
            };
        if held {
            self.held += 1;
            if self.held >= HOLD_IMAGES {
                if matches!(step.expect, Expect::Size(_)) {
                    self.sizes_reached += 1;
                }
                self.advance();
            }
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

    /// A window, a world and a panel that do what they are told, as the preview should.
    #[derive(Debug)]
    struct Obedient {
        size: PhysicalSize<u32>,
        showing: bool,
        entities: u64,
        paused: bool,
        steps: u64,
        pattern: Pattern,
        panel: bool,
        /// The button under the mouse, the one held, and whether the mouse is on the image.
        hovered: Option<Action>,
        pressed: Option<Action>,
        away: bool,
        last: Option<(Action, Answer)>,
        /// What the button of the mouse released over a button does: `false` for a preview whose
        /// buttons do nothing.
        buttons_work: bool,
        /// The camera of the view: its turn, its height and its distance, in steps.
        camera: (i64, i64, i64),
        /// Whether the list is drawn, the entity chosen, and the tool that moves.
        moving: bool,
        list: bool,
        chosen: Option<u32>,
        /// The edits to undo and to redo: the change of the entities each made.
        done: Vec<i64>,
        undone: Vec<i64>,
    }

    impl Obedient {
        fn new() -> Self {
            Self {
                size: START,
                showing: true,
                entities: 400,
                paused: false,
                steps: 0,
                pattern: Pattern::Space,
                panel: true,
                hovered: None,
                pressed: None,
                away: false,
                last: None,
                buttons_work: true,
                camera: (0, 0, 0),
                moving: false,
                list: true,
                chosen: None,
                done: Vec::new(),
                undone: Vec::new(),
            }
        }

        fn act(&mut self, test: &mut SelfTest, action: Action) {
            if !self.buttons_work {
                return;
            }
            let mut answer = Ok(());
            match action {
                Action::TogglePause => self.paused = !self.paused,
                Action::MoreEntities => self.entities *= ENTITY_FACTOR,
                Action::FewerEntities if self.entities == 400 => {
                    answer = Err(crate::command::Refusal::Fewest(400));
                }
                Action::FewerEntities => self.entities /= ENTITY_FACTOR,
                Action::NextPattern => self.pattern = self.pattern.next(),
                Action::TogglePanel => self.panel = !self.panel,
                Action::Quit => test.quit_asked(),
                Action::ResetCamera => self.camera = (0, 0, 0),
                Action::TurnLeft => self.camera.0 += 1,
                Action::TurnRight => self.camera.0 -= 1,
                Action::TiltUp => self.camera.1 += 1,
                Action::TiltDown => self.camera.1 -= 1,
                Action::Closer => self.camera.2 += 1,
                Action::Farther => self.camera.2 -= 1,
                Action::ToggleList => self.list = !self.list,
                Action::CreateEntity => self.edit(1),
                Action::RemoveEntity => self.edit(-1),
                Action::ChooseTool | Action::MoveTool => self.moving = action == Action::MoveTool,
                Action::MoveEntity | Action::RecolourEntity | Action::RaiseValue => {
                    self.edit(0);
                    self.camera.1 += 100;
                }
                Action::LowerValue | Action::NextValue => {}
                Action::Undo => {
                    if let Some(change) = self.done.pop() {
                        self.entities = self.entities.saturating_add_signed(-change);
                        self.undone.push(change);
                        if change == 0 {
                            self.camera.1 -= 100;
                        }
                    }
                }
                Action::Redo => {
                    if let Some(change) = self.undone.pop() {
                        self.entities = self.entities.saturating_add_signed(change);
                        self.done.push(change);
                    }
                }
            }
            self.last = Some((action, answer));
        }

        fn edit(&mut self, change: i64) {
            self.entities = self.entities.saturating_add_signed(change);
            self.done.push(change);
            self.undone.clear();
        }

        fn apply(&mut self, test: &mut SelfTest, order: Order) {
            match order {
                Order::Window(WindowOrder::Resize(Size::Physical(asked))) => self.size = asked,
                Order::Window(WindowOrder::Resize(Size::Logical(asked))) => {
                    self.size = asked.to_physical(2.0);
                }
                Order::Window(WindowOrder::Minimize(hidden)) => self.showing = !hidden,
                Order::Window(WindowOrder::Show(shown)) => self.showing = shown,
                Order::Entities(count) => self.entities = count,
                Order::Gesture(Gesture::Point(Target::Button(action))) => {
                    self.hovered = Some(action);
                    self.away = false;
                }
                Order::Gesture(Gesture::Point(Target::Away | Target::View)) => {
                    self.hovered = None;
                    self.away = true;
                }
                Order::Gesture(Gesture::Press) => self.pressed = self.hovered,
                Order::Gesture(Gesture::Release) => {
                    let pressed = self.pressed.take();
                    if let Some(action) = pressed.filter(|_| self.hovered == pressed) {
                        self.act(test, action);
                    }
                }
                Order::Gesture(Gesture::Click(action)) => {
                    self.hovered = Some(action);
                    self.away = false;
                    self.act(test, action);
                }
                Order::Gesture(Gesture::Key(_, action)) => self.act(test, action),
                Order::Gesture(Gesture::Drag(..)) => self.camera.0 -= 1,
                Order::Gesture(Gesture::Wheel(_)) => self.camera.2 += 1,
                Order::Gesture(Gesture::ChooseRow(rank)) => {
                    let number = u32::try_from(rank).unwrap_or_default();
                    test.clicked_entity(number);
                    self.chosen = Some(number);
                }
                Order::Gesture(Gesture::DragAxis) => self.act(test, Action::MoveEntity),
                Order::Gesture(Gesture::ChooseNearest) => {
                    test.clicked_entity(99);
                    self.chosen = Some(99);
                }
            }
        }

        /// An image: the world steps unless paused; the look of the button watched.
        fn present(&mut self, test: &mut SelfTest) {
            if !self.paused {
                self.steps += 1;
            }
            let look = test.watched().map(|action| {
                match (self.hovered == Some(action), self.pressed == Some(action)) {
                    (true, true) => Look::Pressed,
                    (true, false) => Look::Hovered,
                    (false, _) => Look::Resting,
                }
            });
            let size = self.size;
            let (turn, height, distance) = self.camera;
            let moving = if self.paused { 0 } else { self.steps };
            let view = (self.pattern == Pattern::Space)
                .then(|| (turn * 31 + height * 17 + distance).unsigned_abs() ^ (moving << 32));
            test.presented(&Seen {
                composed: size,
                surface: size,
                window: size,
                showing: self.showing,
                entities: self.entities,
                making: false,
                paused: self.paused,
                steps: self.steps,
                pattern: self.pattern,
                panel: self.panel,
                layout: Ok(()),
                look,
                cross: self.away,
                marks: 0,
                last: self.last,
                view,
                list: self.list,
                chosen: self.chosen,
                shown: self.chosen,
                moving: self.moving,
            });
        }

        /// Plays the test to its end: `Ok` if it passed, the reason if it failed.
        fn play(&mut self) -> Result<SelfTest, String> {
            let mut now = Instant::now();
            let mut test = SelfTest::new(START, 2.0, self.entities, self.pattern, now);
            for _ in 0..100_000 {
                now += Duration::from_millis(8);
                match test.next(now, self.showing) {
                    Next::Apply(order) => self.apply(&mut test, order),
                    // Shown, an image per turn; hidden, the loop sleeps until the instant given.
                    Next::WaitUntil(until) => {
                        if self.showing {
                            self.present(&mut test);
                        } else {
                            now = until;
                        }
                    }
                    Next::Passed => return Ok(test),
                    Next::Failed(reason) => return Err(reason),
                }
            }
            Err("the test never ended".to_owned())
        }
    }

    #[test]
    fn a_window_that_obeys_passes() -> Result<(), String> {
        let mut obedient = Obedient::new();
        let test = obedient.play()?;
        assert!(test.done());
        assert_eq!(test.sizes_reached(), (ROUNDS * 5 + 1) as u32);
        assert_eq!(test.check_end(obedient.size), Ok(()));
        assert_eq!(obedient.entities, 400);
        assert_eq!(obedient.pattern, Pattern::Space);
        assert_eq!(obedient.camera, (0, 0, 0), "the camera put back");
        assert!(obedient.panel && obedient.list && !obedient.paused);
        Ok(())
    }

    #[test]
    fn buttons_that_do_nothing_fail() {
        let mut obedient = Obedient::new();
        obedient.buttons_work = false;
        assert!(obedient.play().is_err());
    }

    #[test]
    fn a_click_released_off_its_button_that_plays_fails() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
        // Up to the step of the release off the button.
        test.step = test
            .steps
            .iter()
            .position(|step| step.expect == Expect::Calm)
            .unwrap_or_default();
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        let seen = Seen {
            composed: START,
            surface: START,
            window: START,
            showing: true,
            entities: 4000,
            making: false,
            paused: false,
            steps: 1,
            pattern: Pattern::Card,
            panel: true,
            layout: Ok(()),
            look: None,
            cross: true,
            marks: 0,
            last: None,
            view: None,
            list: true,
            chosen: None,
            shown: None,
            moving: false,
        };
        test.presented(&seen);
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn quitting_before_the_last_step_fails() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        test.quit_asked();
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    fn seen_at(window: PhysicalSize<u32>) -> Seen {
        Seen {
            composed: START,
            surface: START,
            window,
            showing: true,
            entities: 400,
            making: false,
            paused: false,
            steps: 0,
            pattern: Pattern::Card,
            panel: true,
            layout: Ok(()),
            look: None,
            cross: false,
            marks: 0,
            last: None,
            view: None,
            list: true,
            chosen: None,
            shown: None,
            moving: false,
        }
    }

    #[test]
    fn an_image_of_the_wrong_size_fails() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        test.presented(&seen_at(PhysicalSize::new(2560, 1598)));
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn a_panel_that_spills_over_or_a_mark_fails() {
        let now = Instant::now();
        for seen in [
            Seen {
                layout: Err("the panel spills over the image"),
                ..seen_at(START)
            },
            Seen {
                marks: 1,
                ..seen_at(START)
            },
        ] {
            let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
            assert!(matches!(test.next(now, true), Next::Apply(_)));
            test.presented(&seen);
            assert!(matches!(test.next(now, true), Next::Failed(_)));
        }
    }

    #[test]
    fn a_loop_that_spins_hidden_fails_unless_the_mouse_of_the_machine_woke_it() {
        for woken in [false, true] {
            let mut now = Instant::now();
            let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
            test.step = test
                .steps
                .iter()
                .position(|step| step.expect == Expect::Hidden)
                .unwrap_or_default();
            assert!(matches!(test.next(now, true), Next::Apply(_)));
            let mut last = Next::Passed;
            // A hundred turns a second, hidden, for the time the window stays hidden.
            for _ in 0..160 {
                now += Duration::from_millis(10);
                if woken {
                    test.woken_by_the_machine();
                }
                last = test.next(now, false);
                if !matches!(last, Next::WaitUntil(_)) {
                    break;
                }
            }
            assert_eq!(matches!(last, Next::Failed(_)), !woken, "woken: {woken}");
        }
    }

    #[test]
    fn a_size_never_reached_fails() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        test.presented(&seen_at(START));
        let later = now + SETTLE_TIMEOUT;
        assert!(matches!(test.next(later, true), Next::Failed(_)));
    }

    #[test]
    fn refused_images_in_a_row_fail() {
        let now = Instant::now();
        let mut test = SelfTest::new(START, 2.0, 400, Pattern::Card, now);
        for _ in 0..=MAX_MISSES_IN_A_ROW {
            test.missed();
        }
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn the_end_must_be_the_starting_size() {
        let test = SelfTest::new(START, 2.0, 400, Pattern::Card, Instant::now());
        assert!(test.check_end(START).is_ok());
        assert!(test.check_end(PhysicalSize::new(1, 1)).is_err());
    }
}
