//! A value the window of settings sends straight to the session (`EngineSettings::set`, one call
//! in flight a line) allocates nothing once warm (docs/design/editeur-reglages.md §6,
//! docs/design/editeur.md step 1b): its arguments are written in those the window keeps and lent,
//! its envelope given back once its answer is read.

use std::fmt::Write as _;

use t3dd_settings::SettingValue;

use crate::test_kit::host_turn;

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
///
/// What is counted is the thread of the window, the counter of allocations being a counter of
/// the thread that measures: the gate, the copy of the arguments into the journal of the session
/// (made by the gate, on the thread that calls) and the answer read. The thread of the host (the
/// boundary that applies `setting.set`, its handler, the event `setting.changed`) is counted by
/// no test of the editor: the call of the registry alone, boundary and journal comprised, by
/// `a_local_call_allocates_nothing_once_warm` (`t3dd_command`, `src/tests/local.rs`), which plays
/// the boundary on the thread that measures, and the writing in place in the ring of the journal by
/// `the_ring_turns_and_every_kept_entry_reads_back` (same file).
#[test]
fn a_settings_drag_allocates_nothing_per_value() {
    let mut turn = host_turn();
    let (mut settings, mut link) = turn.settings();
    assert!(settings.serve_until(&mut link, |settings| !settings.waits()));
    let Some(key) = settings.key(t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME)
    else {
        panic!(
            "{} has a line",
            t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME
        );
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
            assert_eq!(
                settings.set(
                    t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME,
                    &words
                ),
                Ok(())
            );
            settings.send_calls(&mut link);
        })
        .count_total;
        let mut answered = false;
        let read = allocation_counter::measure(|| {
            answered = crate::test_kit::until(|| {
                settings.take_answers(&mut link);
                assert!(!link.holds(), "no reading of the session before a save");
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
