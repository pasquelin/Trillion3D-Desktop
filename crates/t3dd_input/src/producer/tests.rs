//! The ring of a producer lent to each life of its thread.

use core::num::{NonZeroU16, NonZeroUsize};
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_collections::{NameId, intern};
use t3dd_tasks::{CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, Scheduler};

use super::{InputProducer, LentRing, ProducerKind};
use crate::board::BoardShape;
use crate::devices::{DeviceKind, InputDeviceId, InputPath};
use crate::record::{InputKind, NO_WINDOW};
use crate::ring::{EventTime, FocusRules, InputRings, InputShared, ProducerRing, RingSizes};
use crate::ring::{StampRules, Written};
use crate::settings::Background;
use crate::test_support::threads_only_scheduler;

type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the looks the test gives a life of a thread to end. Only a life that
/// never ends reaches it: a slow machine does not change the result.
const LOOKS: usize = 100_000_000;

/// A producer of one life: without a device, it attaches a keyboard; then it presses its key;
/// one panics once it wrote.
struct Life {
    key: u16,
    device: Option<InputDeviceId>,
    name: NameId,
    panics: bool,
    wrote: Arc<AtomicBool>,
}

impl InputProducer for Life {
    fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext) {
        let time = EventTime::received(Nanos(u64::from(self.key)));
        let device = self.device.or_else(|| {
            out.attach(
                DeviceKind::Keyboard,
                InputPath::Platform,
                self.name,
                NO_WINDOW,
                time,
            )
            .ok()
        });
        let written =
            device.map(|device| out.front(device, NO_WINDOW, InputKind::Key, self.key, true, time));
        self.wrote
            .store(written == Some(Written::Pushed), Ordering::Release);
        if self.panics {
            panic!("a producer of the trial panics once it wrote");
        }
        while !stop.should_stop() {
            std::thread::yield_now();
        }
    }
}

/// Runs one life of the thread of `lent` on `scheduler`, the producer pressing `key` on
/// `device` (a keyboard it attaches when `None`), until it ends: whether it wrote.
fn one_life(
    scheduler: &Scheduler,
    lent: &LentRing,
    (key, device): (u16, Option<InputDeviceId>),
    panics: bool,
) -> Outcome<bool> {
    let wrote = Arc::new(AtomicBool::new(false));
    let producer = Box::new(Life {
        key,
        device,
        name: intern("kit keyboard")?,
        panics,
        wrote: Arc::clone(&wrote),
    });
    let spec = DedicatedSpec {
        name: "t3dd-input-life",
        role: DedicatedRole::Peripheral { clock: false },
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    };
    let thread = scheduler.spawn_dedicated(spec, lent.body(producer))?;
    let mut looks = 0;
    while !(wrote.load(Ordering::Acquire) || thread.is_finished()) && looks < LOOKS {
        std::thread::yield_now();
        looks += 1;
    }
    thread.request_stop();
    while !thread.is_finished() && looks < LOOKS {
        std::thread::yield_now();
        looks += 1;
    }
    if looks >= LOOKS {
        return Err("a life of the thread does not end".into());
    }
    Ok(wrote.load(Ordering::Acquire))
}

#[test]
fn ring_lent_to_each_life_of_its_thread() -> Outcome {
    let scheduler = threads_only_scheduler()?;
    let sizes = RingSizes {
        records: NonZeroUsize::new(16).ok_or("records")?,
        touch_points: NonZeroU16::new(2).ok_or("places")?,
    };
    let shape = BoardShape {
        slots: NonZeroU16::new(2).ok_or("slots")?,
        button_codes: NonZeroU16::new(64).ok_or("codes")?,
        axes: NonZeroU16::new(2).ok_or("axes")?,
    };
    let focus = FocusRules {
        release: true,
        background: Background::Ignore,
    };
    let kind = ProducerKind::platform(0).ok_or("a producer of the kit")?;
    let shared = Arc::new(InputShared::new(
        shape,
        StampRules::new(true, 50),
        focus,
        sizes,
        1,
    ));
    let mut rings = InputRings::new(Arc::clone(&shared), sizes);
    // The ring opens once, for the life of the module.
    let lent = LentRing::new(rings.open_producer(kind).ok_or("the ring opens")?);
    assert!(rings.open_producer(kind).is_none());
    assert!(one_life(&scheduler, &lent, (1, None), false)?);
    assert!(lent.is_home(), "the ring comes back when the life ends");
    let keyboard = shared.devices.view_slot(0).ok_or("the keyboard")?.id;
    // A life that panics gives the ring back too.
    assert!(one_life(&scheduler, &lent, (2, Some(keyboard)), true)?);
    assert!(
        lent.is_home(),
        "the ring comes back from a life that panics"
    );
    // The next life writes the keyboard the first attached, and the counts go on.
    assert!(one_life(&scheduler, &lent, (3, Some(keyboard)), false)?);
    let status = shared.producer_status(kind);
    assert!(status.open, "the ring exists between two lives");
    // The attach and three keys.
    assert_eq!(status.pushed, 4);
    let mut keys = Vec::new();
    rings.drain(Nanos(10), &mut |record| {
        if record.kind == InputKind::Key {
            keys.push(record.code);
        }
    });
    assert_eq!(keys, [1, 2, 3]);
    scheduler.stop();
    Ok(())
}
