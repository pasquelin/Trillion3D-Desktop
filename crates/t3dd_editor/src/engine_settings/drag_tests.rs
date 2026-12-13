//! A value the window of settings sends straight to the session (`EngineSettings::set`, one call
//! in flight a line) allocates nothing once warm (docs/design/editeur-reglages.md §6,
//! docs/design/editeur.md step 1b): its arguments are written in those the window keeps and lent,
//! its envelope given back once its answer is read. And a step waiting for a line whose choices
//! changed is not sent.

use std::fmt::Write as _;

use t3dd_settings::SettingValue;

use super::{EngineSettings, Level, Step, schema_of};
use crate::test_kit::{PATIENCE, host_turn};

/// Fixed (test): the setting the values are given, a whole number of the engine's own.
const DRAGGED: &str = "history.max_steps";

/// Fixed (test): the values given it, one after the other, each answered before the next (one
/// call in flight a line, §3.3), and the first of them sent before the count, while the reserve
/// of the window takes its envelope.
const VALUES: std::ops::Range<u64> = 300..500;
const WARM: u64 = 4;

/// The fault: each value sent straight to the session allocated (its arguments in JSON, the box
/// the registry read them in, its envelope, the box of its result) and its answer read (the
/// envelope dropped). Two hundred values given by `EngineSettings::set`, each sent and its answer
/// read as the window does: no allocation once the first are sent. (The slider of the window of
/// settings itself sends at its release and at Apply, `config.rs`; this is the path of every such
/// sending.) The events of the topics the window follows are read at a wake apart, with a page of
/// their own (docs/design/editeur-reglages.md, amendment 6, point 10), outside the count.
#[test]
fn a_settings_drag_allocates_nothing_per_value() {
    let mut turn = host_turn();
    let (mut settings, mut link) = turn.settings();
    assert!(settings.serve_until(&mut link, PATIENCE, |settings| !settings.waits()));
    let Some(key) = settings.key(DRAGGED) else {
        panic!("{DRAGGED} has a line");
    };
    let mut words = String::with_capacity(8);
    for value in VALUES {
        if value == VALUES.start + WARM {
            // The setting the drag writes is noted already, to be cleared when the link goes.
            link.note_no_lent_call();
        }
        words.clear();
        let _ = write!(words, "{value}");
        let sent = allocation_counter::measure(|| {
            assert_eq!(settings.set(DRAGGED, &words), Ok(()));
            settings.send_calls(&mut link);
        })
        .count_total;
        let mut answered = false;
        let read = allocation_counter::measure(|| {
            answered = crate::test_kit::until(PATIENCE, || {
                settings.take_answers(&mut link);
                assert!(
                    settings.rechecks.table().is_empty(),
                    "no reading before a save"
                );
                !settings.waits()
            });
        })
        .count_total;
        assert!(answered, "the value {value} is answered");
        assert_eq!(settings.value(key), Some(&SettingValue::Unsigned(value)));
        if value >= VALUES.start + WARM {
            assert_eq!(sent, 0, "the value {value} sent");
            assert_eq!(read, 0, "the answer of the value {value} read");
        }
        // The events of the write, read at a wake of their own.
        settings.serve(&mut link);
    }
    let counts = link.reserve_counts();
    assert_eq!(counts.dropped, 0, "{counts:?}");
    assert!(
        counts.hits >= VALUES.end - VALUES.start - WARM,
        "every value sent once warm takes its kept envelope: {counts:?}"
    );
}

/// Fixed (test): a setting of choices of the editor's own, and its schema with its declared
/// choices, then with others.
const CHOSEN: &str = "editor.look.reduce_motion";
const DECLARED: &str = r#"{"$defs": {"editor.look.reduce_motion": {"type": "string", "enum": ["system", "on", "off"]}}}"#;
const OTHERS: &str =
    r#"{"$defs": {"editor.look.reduce_motion": {"type": "string", "enum": ["off", "on"]}}}"#;

/// The fault: a choice waiting to be sent, named by its rank, was sent after a schema came whose
/// choices of its line are others: another variant written. It is not sent, its line no longer
/// waits for it, and what it carried leaves the queue.
#[test]
fn a_choice_waiting_is_not_sent_when_its_choices_change() {
    let mut settings = EngineSettings::without_host(String::new());
    let schema = |text: &str| match schema_of(text) {
        Ok(schema) => schema,
        Err(why) => panic!("a schema: {why}"),
    };
    settings.install(schema(DECLARED));
    let Some(key) = settings.key(CHOSEN) else {
        panic!("{CHOSEN} has a line");
    };
    assert_eq!(
        settings.line(key).map(|line| line.choices.len()),
        Some(3),
        "its declared choices"
    );
    settings.give(key, Step::Write(Level::Trial, SettingValue::Choice(2)));
    assert_eq!(steps(&settings), 1, "the choice waits to be sent");
    // The same choices again: it still waits.
    settings.install(schema(DECLARED));
    assert_eq!(steps(&settings), 1, "the same choices keep it");
    settings.install(schema(OTHERS));
    let Some(key) = settings.key(CHOSEN) else {
        panic!("{CHOSEN} has a line");
    };
    assert_eq!(steps(&settings), 0, "not sent");
    // The line waits for nothing: a value given now is sent at once.
    settings.give(key, Step::Write(Level::Trial, SettingValue::Signed(1)));
    assert_eq!(steps(&settings), 1, "sent at once");
}

/// The steps of lines waiting to be sent in the queue of `settings`.
fn steps(settings: &EngineSettings) -> usize {
    settings
        .outbox
        .iter()
        .filter(|(_, carried, ..)| matches!(carried, super::Carried::Step(..)))
        .count()
}
