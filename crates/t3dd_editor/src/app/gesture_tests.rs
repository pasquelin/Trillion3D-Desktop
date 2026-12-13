//! A continuous gesture allocates nothing once warm (docs/design/editeur.md, §6 and step 1b): each
//! of its steps sent by [`super::send_action`], the boundary played and its answer read by
//! [`super::read_answer`], as the loop of the window calls them; the moves of the pointer folded
//! into a step (`play_gesture_moves`, on the window) are left out. Its arguments are lent, its
//! envelopes given back.

use crate::command::{Log, Source};
use crate::events_log::EventsLog;
use crate::labels::Language;
use crate::navigation::Gesture;

/// Fixed (test): the images of the drag, ten seconds at 120 images a second (the screen of the
/// machine of measure), shared among the gestures of the camera.
const IMAGES: u32 = 1_200;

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
/// session). Ten seconds of the camera dragged, one call an image sent by `send_action`, the
/// boundary played and the answer read by `read_answer`: no allocation after the first image of
/// each gesture.
#[test]
fn a_camera_drag_allocates_nothing_per_image() {
    let (mut host, mut session) = crate::test_kit::opened(0);
    let mut log = Log::of(session.settings.editor());
    let mut events = EventsLog::off();
    let per_gesture = IMAGES / u32::try_from(GESTURES.len()).unwrap_or(1);
    for gesture in GESTURES {
        for image in 0..per_gesture {
            // A move of the pointer a little more each image, never back where it was.
            let moved = (f64::from(image % 7 + 1), f64::from(image % 5) - 2.0);
            let rules = session.settings.followed().navigation.now();
            let action = gesture.action(moved, SIZES, &session.editor.camera, rules);
            let paused = session.swarm.paused();
            let counted = allocation_counter::measure(|| {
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
    let counts = host.reserve_counts();
    assert_eq!(counts.dropped, 0, "{counts:?}");
    assert!(
        counts.hits >= u64::from(IMAGES) - u64::try_from(GESTURES.len()).unwrap_or(0),
        "every image but the first of a gesture takes its kept envelope: {counts:?}"
    );
}
