//! A close held back by the scene, every order of its events: the real decisions, played on a disk
//! and an editor of the test. Each test says the fault it catches.

use super::*;
use std::collections::{HashSet, VecDeque};

/// Fixed (test): the notice of a close that waits.
const NOTICE: Duration = Duration::from_secs(2);

/// Fixed (test): how many events follow one another, at most.
const DEPTH: usize = 8;

/// What happens to the editor, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// The window is asked to quit, or to close the tab of the scene.
    Quit,
    CloseScene,
    /// A terminal closes the editor: as it is, its changes forgotten, or without waiting too.
    Close,
    CloseForgets,
    CloseUnwaited,
    /// A terminal gives up the close.
    Cancel,
    Save,
    Change,
    /// The disk answers the oldest saving.
    Written,
    Refused,
    /// The person answers the question shown.
    Answer(Keep),
    /// The notice passes.
    Time,
    Nothing,
}

const EVENTS: [Event; 14] = [
    Event::Quit,
    Event::CloseScene,
    Event::Close,
    Event::CloseForgets,
    Event::CloseUnwaited,
    Event::Cancel,
    Event::Save,
    Event::Change,
    Event::Written,
    Event::Refused,
    Event::Answer(Keep::Save),
    Event::Answer(Keep::Discard),
    Event::Answer(Keep::Stay),
    Event::Time,
];

/// The editor, its disk, and what the person said, followed apart from the decisions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct World {
    leaves: Leaves,
    close: Option<CloseCall>,
    given_up: bool,
    /// The calls the window sent, played at the next boundary: what closes the editor (its changes
    /// forgotten, the disk not waited for), or gives up its close.
    calls: Vec<Option<(bool, bool)>>,
    ask: bool,
    at: Instant,
    /// The state of the scene, the one written, and the savings the disk has not answered.
    change: u64,
    saved: u64,
    disk: VecDeque<(u64, u64)>,
    next_save: u64,
    last_save: Option<u64>,
    exited: bool,
    /// The last state whose changes the person, or a terminal, said to forget.
    consent: Option<u64>,
    /// Whether the last word on quitting was to stay, or to quit and nothing said otherwise.
    cancelled: bool,
    wants: bool,
    /// Whether the question shown was given up by a terminal.
    withdrawn: bool,
}

impl World {
    fn new(ask: bool) -> Self {
        Self {
            leaves: Leaves::default(),
            close: None,
            given_up: false,
            calls: Vec::new(),
            ask,
            at: Instant::now(),
            change: 1,
            saved: 0,
            disk: VecDeque::new(),
            next_save: 0,
            last_save: None,
            exited: false,
            consent: None,
            cancelled: false,
            wants: false,
            withdrawn: false,
        }
    }

    fn unsaved(&self) -> bool {
        self.change != self.saved
    }

    fn now(&self) -> Now {
        Now {
            unsaved: self.unsaved(),
            ask: self.ask,
            writing: !self.disk.is_empty(),
            closing: self.close.is_some(),
            last_save: self.last_save,
        }
    }

    fn quit_asked(&mut self) {
        (self.wants, self.cancelled) = (true, false);
    }

    /// What the command of the close does, not refused.
    fn closed(&mut self, forgets: bool, unwaited: bool) {
        if forgets {
            self.consent = Some(self.change);
        }
        self.close = Some(CloseCall {
            forgets: forgets.then_some(Point::Edit(self.change)),
            unwaited,
        });
    }

    fn cancel(&mut self) {
        (self.close, self.given_up) = (None, true);
        (self.wants, self.cancelled) = (false, true);
        self.withdrawn = self.quits_shown();
    }

    /// Whether the question shown is about quitting.
    fn quits_shown(&self) -> bool {
        let shown = self.leaves.shown.as_ref();
        shown.is_some_and(|shown| shown.leaving.as_ref().is_some_and(Leaving::quits))
    }

    fn does(&mut self, next: CloseNext) {
        match next {
            CloseNext::Nothing | CloseNext::Show(_) => {}
            CloseNext::GiveUp => self.calls.push(None),
            CloseNext::Save(after) => {
                let id = self.next_save;
                self.next_save += 1;
                self.disk.push_back((id, self.change));
                self.last_save = Some(id);
                if let Some(leaving) = after {
                    self.leaves.after(id, leaving);
                }
            }
            CloseNext::Leave(leaving, discard) => {
                assert!(discard || !self.unsaved(), "its command refuses: {self:?}");
                if leaving.quits() {
                    let unwaited = leaving == Leaving::QuitUnwaited;
                    self.calls.push(Some((discard, unwaited)));
                } else {
                    // Another scene, as its file holds it.
                    self.change += 1;
                    (self.saved, self.last_save) = (self.change, None);
                }
            }
        }
    }

    /// The turns of the loop, the window showing nothing, until it sleeps: `event` comes at the
    /// first boundary, after the questions of its turn. False when it cannot happen now.
    fn turns(&mut self, event: Event) -> bool {
        let mut event = Some(event);
        for _ in 0..DEPTH {
            let _due = self.leaves.follow_wait(&self.now(), self.at, NOTICE);
            if self.leaves.shown.is_none() {
                let next = self.leaves.show(&self.now());
                self.does(next);
            }
            if let Some(event) = event.take()
                && !self.happens(event)
            {
                return false;
            }
            for call in std::mem::take(&mut self.calls) {
                match call {
                    Some((forgets, unwaited)) => self.closed(forgets, unwaited),
                    None => self.cancel(),
                }
            }
            if std::mem::take(&mut self.given_up) {
                self.leaves.given_up();
            }
            let writing = !self.disk.is_empty();
            let unsaved = self.unsaved().then_some(Point::Edit(self.change));
            match close_step(&mut self.close, writing, unsaved) {
                CloseStep::Stay => {}
                CloseStep::Ask => {
                    let next = self.leaves.leave(Leaving::Quit, &self.now());
                    self.does(next);
                }
                CloseStep::Exit => {
                    self.exited = true;
                    return true;
                }
            }
            let free = self.leaves.shown.is_none();
            if self.calls.is_empty() && !self.leaves.turns_again(&self.now(), free) {
                return true;
            }
        }
        panic!("the loop never sleeps: {self:?}");
    }

    /// Plays `event`, then the turns of the loop; false when it cannot happen now.
    fn play(&mut self, event: Event) -> bool {
        match event {
            // The person and the time come before the questions of the turn; a call of a
            // terminal and the disk, at its boundary.
            Event::Answer(_) | Event::Time | Event::Quit | Event::CloseScene => {
                self.happens(event) && self.turns(Event::Nothing)
            }
            _ => self.turns(event),
        }
    }

    /// What `event` does; false when it cannot happen now.
    fn happens(&mut self, event: Event) -> bool {
        match event {
            Event::Quit | Event::CloseScene => {
                let leaving = if event == Event::Quit {
                    self.quit_asked();
                    Leaving::Quit
                } else {
                    Leaving::CloseScene
                };
                let next = self.leaves.leave(leaving, &self.now());
                self.does(next);
            }
            Event::Close if self.unsaved() => return false,
            Event::Close | Event::CloseForgets | Event::CloseUnwaited => {
                self.quit_asked();
                self.closed(event != Event::Close, event == Event::CloseUnwaited);
            }
            Event::Cancel => self.cancel(),
            Event::Save => self.does(CloseNext::Save(None)),
            Event::Change => self.change += 1,
            Event::Written | Event::Refused => {
                let Some((id, state)) = self.disk.pop_front() else {
                    return false;
                };
                let last = self.last_save.take_if(|last| *last == id).is_some();
                if event == Event::Written {
                    if last {
                        self.saved = state;
                    }
                    let next = self.leaves.saved(id, &self.now());
                    self.does(next);
                } else {
                    // The log says it: the editor stays open.
                    self.close = None;
                    of_saving(&mut self.leaves.after_save, id);
                    self.wants = false;
                }
            }
            Event::Answer(answer) => {
                if self.leaves.shown.is_none() {
                    return false;
                }
                if !std::mem::take(&mut self.withdrawn) && self.quits_shown() {
                    self.quit_asked();
                    if answer == Keep::Stay {
                        (self.wants, self.cancelled) = (false, true);
                    }
                }
                let next = self.leaves.answered(answer, &self.now());
                self.does(next);
            }
            Event::Time => self.at += NOTICE,
            Event::Nothing => {}
        }
        true
    }

    /// What must hold once the loop sleeps, after `events`.
    fn check(&self, events: &[Event]) {
        let leaves = &self.leaves;
        if self.exited {
            assert!(!self.cancelled, "closed once given up: {events:?}");
            assert!(
                !self.unsaved() || self.consent == Some(self.change),
                "changes lost without a word: {events:?}"
            );
            return;
        }
        assert!(
            leaves.asked.is_empty() || leaves.shown.is_some(),
            "a question never shown: {events:?}"
        );
        let after = leaves.after_save.as_ref().map(|(_, leaving)| leaving);
        let goes_on = leaves.asked.iter().chain(after).any(Leaving::quits);
        assert!(
            !self.wants || goes_on || self.close.is_some() || self.quits_shown(),
            "a close forgotten without a word: {events:?}"
        );
        let due = leaves.since.is_some_and(|since| since + NOTICE <= self.at);
        assert!(!due || leaves.told, "a wait never told: {events:?}");
    }
}

/// `events` played from a scene changed, the person asked.
fn played(events: &[Event]) -> World {
    let mut world = World::new(true);
    for event in events {
        assert!(world.play(*event), "{event:?} of {events:?}");
        world.check(events);
    }
    world
}

/// Every order of the events, the person asked before a close or not: no change lost without a
/// word, no question lost, no close once given up, and a loop that sleeps.
#[test]
fn every_order_of_a_close_loses_nothing() {
    for ask in [true, false] {
        let world = World::new(ask);
        let mut known = HashSet::from([world.clone()]);
        let mut worlds = vec![(world, Vec::new())];
        for _ in 0..DEPTH {
            let mut next = Vec::new();
            for (world, events) in &worlds {
                for event in EVENTS {
                    let mut world = world.clone();
                    if !world.play(event) {
                        continue;
                    }
                    let mut events = events.clone();
                    events.push(event);
                    world.check(&events);
                    if !world.exited && !known.contains(&world) {
                        known.insert(world.clone());
                        next.push((world, events));
                    }
                }
            }
            worlds = next;
        }
        assert!(!worlds.is_empty(), "orders of {DEPTH} events");
    }
}

/// The disk silent, the window showing nothing: the question is shown at the turn its notice
/// passes, and the wait is followed at the turn it begins. The fault: the question asked after the
/// turn that shows them, the loop asleep.
#[test]
fn a_wait_is_told_at_the_turn_its_notice_passes() {
    let world = played(&[Event::Save, Event::CloseForgets]);
    assert!(world.leaves.since.is_some(), "the loop wakes for it");
    let world = played(&[Event::Save, Event::CloseForgets, Event::Time]);
    assert!(world.leaves.shown.is_some_and(|shown| shown.waits));
}

/// The scene changed while the saving that closes it is written: the person is asked again, for
/// the editor and for the tab alike. The fault: the command refused, and nothing asked again.
#[test]
fn a_change_made_during_the_saving_that_closes_is_asked_about() {
    for close in [Event::Quit, Event::CloseScene] {
        let save = Event::Answer(Keep::Save);
        let world = played(&[close, save, Event::Change, Event::Written]);
        assert!(world.leaves.shown.is_some_and(|shown| !shown.waits));
    }
}

/// The notice of a wait comes while another question is shown: it is shown next. The fault: the
/// wait was said told, its question shown never.
#[test]
fn a_wait_told_behind_another_question_is_shown_after_it() {
    let events = [
        Event::CloseScene,
        Event::Save,
        Event::CloseForgets,
        Event::Time,
    ];
    let mut world = played(&events);
    assert!(
        world
            .leaves
            .shown
            .as_ref()
            .is_some_and(|shown| !shown.waits)
    );
    assert!(world.play(Event::Answer(Keep::Stay)));
    assert!(world.leaves.shown.is_some_and(|shown| shown.waits));
}

/// The close given up by a terminal while its question is shown, then the disk written: « Wait »
/// closes nothing. The fault: the editor closed.
#[test]
fn a_question_given_up_closes_nothing() {
    let mut world = played(&[
        Event::Save,
        Event::CloseForgets,
        Event::Time,
        Event::Cancel,
        Event::Written,
        Event::Answer(Keep::Save),
    ]);
    assert!(!world.exited);
    assert!(world.play(Event::Quit) && world.exited, "asked anew");
}

/// Closing a scene with changes not saved asks first; with `editor.scene_file.ask_on_close`
/// off, it saves then closes, as macOS does, and never forgets the changes; with nothing to
/// lose, it closes at once.
/// Fault caught: off, the changes were forgotten without a word.
#[test]
fn closing_a_changed_scene_without_asking_saves_it() {
    assert_eq!(closing_of(true, true), Closing::Ask);
    assert_eq!(closing_of(true, false), Closing::SaveThenClose);
    assert_eq!(closing_of(false, true), Closing::Close);
    assert_eq!(closing_of(false, false), Closing::Close);
}
