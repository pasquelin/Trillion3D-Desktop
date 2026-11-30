//! The tracks a source holds places on: noted only where the queue of a track took one of its
//! game actions, each once, and its end marked there when the source is forgotten.

use t3dd_command::MAIN_TRACK;

use super::*;

/// Fixed (structure): the tracks nobody opened the game actions of the test aim at.
const UNOPENED: u64 = 64;

/// The number of the last call of the test: after every other.
const LAST: u64 = 3 + UNOPENED;

#[test]
fn a_source_ends_on_the_tracks_of_its_game_actions_alone() -> Outcome {
    let main = MAIN_TRACK.to_raw();
    let other = main + 3;
    let (registry, _main, _other) = two_tracks(other)?;
    let mut stepped = Stepped::open_on(registry, LinkSettings::default())?;
    let start = Instant::now();
    let mut raw = stepped.raw()?;
    // Two game actions on the other track; a command of the whole session asked there; game
    // actions on tracks nobody opened, refused; then a quick call.
    let on = |track: u16| move |call: &mut ClientCall<'_>| call.track = Some(track);
    let mut sent = hello(&stepped.token);
    for id in 0..2 {
        push_call_with(&mut sent, id, "probe.step.run", r#"{"bytes":1}"#, on(other));
    }
    push_call_with(&mut sent, 2, "command.status", "{}", on(other));
    for track in 0..UNOPENED {
        let id = 3 + track;
        let aimed = other + 1 + u16::try_from(track)?;
        push_call_with(&mut sent, id, "probe.step.run", r#"{"bytes":1}"#, on(aimed));
    }
    push_call(&mut sent, LAST, "command.status", "{}");
    send_raw(&mut raw, &sent)?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    welcomed(&mut raw)?;
    loop {
        match wire::read_to_client(&read_raw(&mut raw)?)? {
            ToClient::Answer { id: LAST, .. } => break,
            ToClient::Answer { .. } | ToClient::Refused { .. } => {}
            other => return Err(format!("{other:?}").into()),
        }
    }
    // One track noted, once: the one whose queue took its game actions.
    assert_eq!(stepped.endpoint.tracks_noted(), 1);
    // Its connection waits for the answers of its game actions, at the boundary: the loop
    // ends, every source is forgotten, and its end is marked on that track alone. Two game
    // actions and the mark take three places there, none on the main track.
    drop(raw);
    stepped.endpoint.close_every_connection();
    let places = u64::from(TRACK_PLACES);
    assert_eq!(places_left(&mut stepped, start, other)?, places - 3);
    assert_eq!(places_left(&mut stepped, start, main)?, places);
    Ok(())
}
