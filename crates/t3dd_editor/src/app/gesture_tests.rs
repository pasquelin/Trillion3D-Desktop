//! A continuous gesture allocates nothing once warm (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, §6 and step 1b),
//! neither by the registry nor by the journal of the events, open: each move of the pointer folded
//! into the step of its image ([`super::GestureMoves`]), the step of the camera made from it
//! ([`super::camera_step`]) and played as the window plays it ([`crate::command::Action::now`]),
//! sent ([`super::send_action`]), the boundary played and its answer read
//! ([`super::read_answer`]). What the loop of the window does besides needs a window, which a test
//! does not make: the validation of a text typed before a world is asked, which a step of the
//! camera never asks, and the calls held until their answers, which hold only a field written or
//! a place scrolled, never the camera.

use std::time::Instant;

use super::GestureMoves;
use crate::command::{Log, Source};
use crate::events_log::EventsLog;
use crate::labels::Language;
use crate::navigation::Gesture;

/// Fixed (test): the images of the drag, ten seconds of a screen that shows 120 images a second,
/// shared among the gestures of the camera.
const IMAGES: u32 = 10 * 120;

/// Fixed (test): the moves of the pointer an image folds into its step.
const MOVES_AN_IMAGE: u32 = 3;

/// Fixed (test): the gestures of the camera a drag plays, one after the other, each by its own
/// command but the dolly and the orbit, which share theirs.
const GESTURES: [Gesture; 5] = [
    Gesture::Orbit,
    Gesture::Pan,
    Gesture::Dolly,
    Gesture::Walk,
    Gesture::Look,
];

/// Fixed (test): the scale of the screen and the height of the view in pixels, as the window
/// gives them to a drag.
const SIZES: (f64, f64) = (2.0, 1_200.0);

/// The fault: each step of a continuous gesture allocated (the box of its arguments, the envelope
/// of the registry, the box of its result, the copy of its arguments for the journal of the
/// session), and each line of the journal of the events. Ten seconds of the camera dragged, the
/// journal open, several moves an image folded into one call: no allocation after the first image
/// of each gesture.
#[test]
fn a_camera_drag_allocates_nothing_per_image() -> Result<(), String> {
    let folder = t3dd_base::test_support::TestFolder::new("camera-drag");
    let path = folder.path().join("events.txt");
    let mut events = EventsLog::open(Some(&path), Instant::now())?;
    assert!(events.on(), "the journal of the events is open");
    let (mut host, mut session) = crate::test_kit::opened(0);
    let mut log = Log::of(session.settings.editor());
    let mut moves = GestureMoves::default();
    let per_gesture = IMAGES / u32::try_from(GESTURES.len()).unwrap_or(1);
    for gesture in GESTURES {
        moves.start();
        let mut played = (0.0, 0.0);
        for image in 0..per_gesture {
            let paused = session.swarm.paused();
            let counted = allocation_counter::measure(|| {
                // The pointer moves a little more each move, never back where it was played.
                for step in 1..=MOVES_AN_IMAGE {
                    let at = (
                        played.0 + f64::from(step + image % 5),
                        played.1 + f64::from(step % 2),
                    );
                    assert!(moves.moved(at, Some(played)), "an image asked");
                }
                let Some((at, folded)) = moves.take() else {
                    panic!("the last move of the image is played");
                };
                assert_eq!(folded, MOVES_AN_IMAGE, "every move is counted");
                let (step, times) =
                    super::camera_step(gesture, (played, at, folded), SIZES, &session);
                assert_eq!(times, 1, "{gesture:?}: one call an image");
                let action = step.now(&session.editor);
                played = at;
                let (name, waits) = super::send_action(
                    (&mut host, &mut log, &mut events),
                    (action, paused),
                    (Source::Mouse, true),
                    Language::English,
                );
                assert!(waits, "{name} waits for the boundary");
                assert_eq!(host.boundary(&mut session), 1, "{name} is applied");
                while let Some(envelope) = host.answer() {
                    super::read_answer(
                        (&mut host, &mut log, &mut events),
                        envelope,
                        Language::English,
                    );
                }
            })
            .count_total;
            if image > 0 {
                assert_eq!(counted, 0, "{gesture:?}, image {image}");
            }
        }
    }
    events.close(Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT);
    let written = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    assert!(
        written.contains("editor.camera.move applied"),
        "the journal wrote the calls"
    );
    let counts = host.reserve_counts();
    assert_eq!(counts.dropped, 0, "{counts:?}");
    assert!(
        counts.hits >= u64::from(IMAGES) - u64::try_from(GESTURES.len()).unwrap_or(0),
        "every image but the first of a gesture takes its kept envelope: {counts:?}"
    );
    Ok(())
}

/// Where the keys always fly, F typed at the place of E (a Colemak keyboard) flies up and frames
/// nothing; typed at its own place it frames, and flies nowhere; where the keys do not fly, it
/// frames wherever it is. Fault posed: the command read first.
#[test]
fn a_letter_moved_over_a_way_flies_before_its_command_plays() {
    use crate::command::{Action, Shortcuts};
    use crate::navigation::Way;
    use crate::settings::BoostKey;
    use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey};

    let shortcuts = Shortcuts::new();
    let key = LogicalKey::Sign("f");
    let held = KeyModifiers::NONE;
    let press = |place: KeyPlace, always: bool| {
        let mut way = None;
        let command = super::key_command(
            shortcuts.action_of(&key, Some(place), held),
            shortcuts.yields_to_flight(&key, Some(place), held),
            || {
                way = (shortcuts.way_of((Some(place), &key), held, BoostKey::Shift))
                    .filter(|_| always);
                way.is_some()
            },
        );
        (command, way)
    };
    let frames = Some(Action::FrameChosen);
    assert_eq!(press(KeyPlace::KeyE, true), (None, Some(Way::Up)));
    assert_eq!(press(KeyPlace::KeyF, true), (frames, None));
    assert_eq!(press(KeyPlace::KeyE, false), (frames, None));
}
