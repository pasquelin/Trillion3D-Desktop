//! The door of the injection: what it refuses without writing, the devices it names, the
//! touches and texts it carries, and the board of an injected device put back in the order of
//! the queue by the boundary.

use core::num::{NonZeroU16, NonZeroUsize};
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use t3dd_base::{HasErrorCode, Nanos, RawHandle};
use t3dd_collections::intern;

use super::{InjectedEvent, InjectionPort, InputError, PushRefusal};
use crate::board::BoardShape;
use crate::codes;
use crate::devices::{DeviceKind, InputDeviceId, InputPath};
use crate::producer::ProducerKind;
use crate::record::{InputKind, InputRecord, NO_WINDOW, RecordFlags, TouchPhase};
use crate::ring::{EventTime, FocusRules, InputRings, InputShared, RingSizes, StampRules};
use crate::settings::Background;

type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the looks a writer of the tests gives the other before it fails. Only
/// a writer that never comes reaches it: a slow machine does not change the result.
const LOOKS: usize = 100_000_000;

/// Rings of `records` records over a board of four slots, two places of fingers, and a door
/// of `injected` injected devices.
fn injection(records: usize, injected: usize) -> Outcome<(InputRings, InjectionPort)> {
    let sizes = RingSizes {
        records: NonZeroUsize::new(records).ok_or("records")?,
        touch_points: NonZeroU16::new(2).ok_or("places")?,
    };
    let shape = BoardShape {
        slots: NonZeroU16::new(4).ok_or("slots")?,
        button_codes: NonZeroU16::new(64).ok_or("codes")?,
        axes: NonZeroU16::new(4).ok_or("axes")?,
    };
    let focus = FocusRules {
        release: true,
        background: Background::Ignore,
    };
    let shared = Arc::new(InputShared::new(
        shape,
        StampRules::new(true, 50),
        focus,
        sizes,
        0,
    ));
    let mut rings = InputRings::new(shared, sizes);
    let names = (0..injected)
        .map(|n| intern(&format!("agent-{n}")))
        .collect::<Result<Vec<_>, _>>()?;
    let port = rings
        .open_injection(&names)
        .ok_or("the injection opens once")?
        .map_err(|error| format!("{error:?}"))?;
    Ok((rings, port))
}

/// A key of `code`, pressed or not, at `at`.
fn key(code: u16, down: bool, at: u64) -> InjectedEvent<'static> {
    InjectedEvent::bare(
        InputKind::Key,
        code,
        [f64::from(u8::from(down)), 0.0],
        Nanos(at),
    )
}

/// The records a boundary at `now` hands over.
fn drained(rings: &mut InputRings, now: u64) -> Vec<InputRecord> {
    let mut seen = Vec::new();
    rings.drain(Nanos(now), &mut |record| seen.push(*record));
    seen
}

#[test]
fn injection_refuses_without_writing() -> Outcome {
    let (rings, port) = injection(2, 1)?;
    let shared = rings.shared();
    let slot = port.devices().first().ok_or("a device")?.slot();
    let touch = InjectedEvent {
        phase: Some(TouchPhase::Start),
        ..InjectedEvent::bare(InputKind::Touch, 2, [0.0, 0.0], Nanos(1))
    };
    let long = InjectedEvent {
        text: Some("a text longer than one record carries"),
        ..InjectedEvent::bare(InputKind::Text, 0, [0.0, 0.0], Nanos(1))
    };
    let empty = InjectedEvent {
        text: Some(""),
        ..InjectedEvent::bare(InputKind::Text, 0, [0.0, 0.0], Nanos(1))
    };
    for (event, refusal) in [
        (
            key(0, true, 1).with_kind(InputKind::Attach),
            InputError::KindNotInjectable,
        ),
        (
            key(0, true, 1).with_kind(InputKind::Detach),
            InputError::KindNotInjectable,
        ),
        (
            key(0, true, 1).with_kind(InputKind::Touch),
            InputError::MissingArgument,
        ),
        (
            key(0, true, 1).with_kind(InputKind::Text),
            InputError::MissingArgument,
        ),
        (long, InputError::TextTooLong),
        // An empty piece is no keystroke.
        (empty, InputError::MissingArgument),
        (key(64, true, 1), InputError::UnknownCode),
        (
            key(0, true, 1).with_kind(InputKind::Axis).with_code(4),
            InputError::UnknownCode,
        ),
        // A finger past the places of a ring.
        (touch, InputError::UnknownCode),
    ] {
        assert_eq!(
            port.push(&event),
            Err(PushRefusal::Refused(refusal)),
            "{event:?}"
        );
    }
    assert!(shared.injection.is_empty());
    // The queue full: refused, and the slot is not written.
    for code in 0..2 {
        port.push(&key(code, true, 1))
            .map_err(|error| format!("{error:?}"))?;
    }
    assert_eq!(port.push(&key(2, true, 1)), Err(PushRefusal::QueueFull));
    assert!(shared.board.is_held(slot, 1));
    assert!(!shared.board.is_held(slot, 2));
    // No injection in flight once each call returned, refused or not.
    assert_eq!(shared.injections.in_flight.load(Ordering::Relaxed), 0);
    assert_eq!(shared.injections.accepted.load(Ordering::Relaxed), 2);
    Ok(())
}

impl InjectedEvent<'static> {
    /// This event, of `kind`.
    const fn with_kind(self, kind: InputKind) -> Self {
        Self { kind, ..self }
    }

    /// This event, on `code`.
    const fn with_code(self, code: u16) -> Self {
        Self { code, ..self }
    }
}

#[test]
fn unknown_device_refused_by_name() -> Outcome {
    let (mut rings, port) = injection(8, 2)?;
    let [first, second] = *port.devices() else {
        return Err("two injected devices".into());
    };
    // A real device, whose axes have one writer: never injected into.
    let mut window = rings.open_producer(ProducerKind::Window).ok_or("open")?;
    let keyboard = window
        .attach(
            DeviceKind::Keyboard,
            InputPath::WindowEvents,
            intern("keyboard")?,
            NO_WINDOW,
            EventTime::received(Nanos(1)),
        )
        .map_err(|refusal| format!("{refusal:?}"))?;
    // An injected device of another generation: the handle is stale.
    let raw = first.raw();
    let stale = InputDeviceId::from_raw(RawHandle::new(
        raw.index(),
        raw.generation().saturating_add(1),
    ));
    for device in [keyboard, stale] {
        let event = InjectedEvent {
            device: Some(device),
            ..key(3, true, 2)
        };
        assert_eq!(
            port.push(&event),
            Err(PushRefusal::Refused(InputError::UnknownDevice))
        );
        assert_eq!(InputError::UnknownDevice.code(), codes::UNKNOWN_DEVICE);
    }
    let shared = Arc::clone(rings.shared());
    assert!(!shared.board.is_held(keyboard.slot(), 3));
    assert!(!shared.board.is_held(first.slot(), 3));
    // The second injected device takes its own events; without a device, the first.
    let event = InjectedEvent {
        device: Some(second),
        ..key(3, true, 2)
    };
    port.push(&event).map_err(|error| format!("{error:?}"))?;
    port.push(&key(4, true, 2))
        .map_err(|error| format!("{error:?}"))?;
    assert!(shared.board.is_held(second.slot(), 3));
    assert!(!shared.board.is_held(second.slot(), 4));
    assert!(shared.board.is_held(first.slot(), 4));
    let devices: Vec<u32> = drained(&mut rings, 3)
        .iter()
        .filter(|record| record.flags.contains(RecordFlags::INJECTED))
        .map(|record| record.device)
        .collect();
    assert_eq!(devices, [second.compact(), first.compact()]);
    Ok(())
}

#[test]
fn injected_touch_and_text_take_the_real_path() -> Outcome {
    let (mut rings, port) = injection(8, 1)?;
    let device = *port.devices().first().ok_or("a device")?;
    let touch = InjectedEvent {
        phase: Some(TouchPhase::Start),
        pressure: Some(0.5),
        ..InjectedEvent::bare(InputKind::Touch, 1, [10.0, 20.0], Nanos(2))
    };
    let text = InjectedEvent {
        text: Some("hé"),
        ..InjectedEvent::bare(InputKind::Text, 0, [0.0, 0.0], Nanos(3))
    };
    port.push(&touch).map_err(|error| format!("{error:?}"))?;
    port.push(&text).map_err(|error| format!("{error:?}"))?;
    let seen = drained(&mut rings, 4);
    let [touched, typed] = seen.as_slice() else {
        return Err(format!("two records: {seen:?}").into());
    };
    // The touch: its place, phase, position and pressure, as a real finger's.
    assert_eq!(touched.kind, InputKind::Touch);
    assert_eq!(touched.code, 1);
    assert_eq!(
        touched.touch_value(),
        Some((TouchPhase::Start, [10.0, 20.0], Some(0.5)))
    );
    // The text: a whole keystroke, never a piece that waits for its end.
    assert_eq!(typed.text(), Some("hé"));
    assert!(!typed.flags.contains(RecordFlags::TEXT_CONTINUES));
    for record in [touched, typed] {
        assert_eq!(record.device, device.compact());
        assert!(record.flags.contains(RecordFlags::INJECTED));
    }
    // The board keeps neither: the slot is not advanced.
    assert_eq!(rings.shared().board.newest_at(device.slot()), Nanos(0));
    Ok(())
}

/// Waits for `step` to reach `at`, for at most `LOOKS` looks: whether it came.
fn wait_for(step: &AtomicUsize, at: usize) -> bool {
    for _ in 0..LOOKS {
        if step.load(Ordering::Acquire) == at {
            return true;
        }
        std::thread::yield_now();
    }
    false
}

/// Injects `event` on a thread of its own, its stages played in the order of `step`: it
/// starts at `start`; once its record is in the queue, it sets `queued` and waits for
/// `resume` before it writes the board; it sets `done` at its end.
fn writer(
    port: &Arc<InjectionPort>,
    step: &Arc<AtomicUsize>,
    event: InjectedEvent<'static>,
    order: [usize; 4],
) -> std::thread::JoinHandle<bool> {
    let [start, queued, resume, done] = order;
    let port = Arc::clone(port);
    let step = Arc::clone(step);
    std::thread::spawn(move || {
        if !wait_for(&step, start) {
            return false;
        }
        let mut waited = true;
        let pushed = port.check(&event).map(|checked| {
            port.write(&checked, || {
                step.store(queued, Ordering::Release);
                waited = wait_for(&step, resume);
            })
        });
        step.store(done, Ordering::Release);
        waited && matches!(pushed, Ok(Ok(_)))
    })
}

#[test]
fn concurrent_injections_agree_within_one_step() -> Outcome {
    // (a) A press and a release of the same key, queued press first, release first on the
    // board: the board says held, the queue released.
    let (mut rings, port) = injection(8, 1)?;
    let slot = port.devices().first().ok_or("a device")?.slot();
    let port = Arc::new(port);
    let step = Arc::new(AtomicUsize::new(0));
    let press = writer(&port, &step, key(5, true, 1), [0, 1, 3, 4]);
    let release = writer(&port, &step, key(5, false, 2), [1, 2, 2, 3]);
    assert!(release.join().map_err(|_| "the release")?);
    assert!(press.join().map_err(|_| "the press")?);
    let board = &rings.shared().board;
    assert!(
        board.is_held(slot, 5),
        "the race left the board in the other order"
    );
    drained(&mut rings, 3);
    assert!(
        !rings.shared().board.is_held(slot, 5),
        "one step after, the order of the queue"
    );
    // (b) A press in flight while the boundary reads: the correction waits for it, then
    // comes at the next step.
    step.store(10, Ordering::Release);
    let press = writer(&port, &step, key(6, true, 4), [10, 11, 14, 15]);
    let release = writer(&port, &step, key(6, false, 5), [11, 12, 12, 13]);
    assert!(
        wait_for(&step, 13),
        "the release ends while the press waits"
    );
    // The press is queued, not yet on the board: the boundary takes both records and puts the
    // correction off.
    drained(&mut rings, 6);
    step.store(14, Ordering::Release);
    assert!(release.join().map_err(|_| "the release")?);
    assert!(press.join().map_err(|_| "the press")?);
    assert!(
        rings.shared().board.is_held(slot, 6),
        "the late press wrote the board"
    );
    drained(&mut rings, 7);
    assert!(
        !rings.shared().board.is_held(slot, 6),
        "the correction put off came"
    );
    Ok(())
}

#[test]
fn injected_time_never_goes_back() -> Outcome {
    let (mut rings, port) = injection(8, 1)?;
    // Two writers: the later in the queue dated earlier. The boundary raises it as it takes
    // it, before it compares the heads, so that a gesture never lasts less than nothing.
    port.push(&key(1, true, 10))
        .map_err(|error| format!("{error:?}"))?;
    port.push(&key(1, false, 5))
        .map_err(|error| format!("{error:?}"))?;
    port.push(&key(2, true, 12))
        .map_err(|error| format!("{error:?}"))?;
    let seen: Vec<(u16, u64)> = drained(&mut rings, 20)
        .iter()
        .map(|record| (record.code, record.at_ns))
        .collect();
    assert_eq!(seen, [(1, 10), (1, 10), (2, 12)]);
    Ok(())
}

#[test]
fn finished_injection_is_never_undone() -> Outcome {
    let (mut rings, port) = injection(8, 1)?;
    let slot = port.devices().first().ok_or("a device")?.slot();
    port.push(&key(1, true, 1))
        .map_err(|error| format!("{error:?}"))?;
    // An injection that finishes between the take of the queue and the read of the counts:
    // the boundary hands the first record over, and the second is written meanwhile.
    let mut pushed = None;
    rings.drain(Nanos(2), &mut |record| {
        if record.code == 1 {
            pushed = Some(port.push(&key(9, true, 1)));
        }
    });
    assert_eq!(pushed.map(|pushed| pushed.is_ok()), Some(true));
    let board = &rings.shared().board;
    assert!(board.is_held(slot, 1));
    assert!(
        board.is_held(slot, 9),
        "the finished injection stays on the board"
    );
    // The next step takes its record: nothing to correct, nothing undone.
    let seen = drained(&mut rings, 3);
    assert_eq!(seen.len(), 1);
    let board = &rings.shared().board;
    assert!(board.is_held(slot, 1) && board.is_held(slot, 9));
    // An injection dated after the instant of the boundary (a replay by `at_ns`): its slot is
    // written at once; the boundary takes its record from the queue but does not hand it
    // over, so it is not counted, and the correction waits for it.
    port.push(&key(7, true, 100))
        .map_err(|error| format!("{error:?}"))?;
    assert!(drained(&mut rings, 4).is_empty());
    assert!(
        rings.shared().board.is_held(slot, 7),
        "the injection dated ahead stays on the board"
    );
    // Handed over when its time comes: the board is what its record said.
    let seen = drained(&mut rings, 100);
    assert_eq!(
        seen.iter().map(|record| record.code).collect::<Vec<_>>(),
        [7]
    );
    assert!(rings.shared().board.is_held(slot, 7));
    Ok(())
}
