//! The ring of one producer and one consumer, as the thread of the sound uses it: it never
//! waits and never allocates, on either side, and what the sound thread receives goes back
//! to the thread that made it, which alone frees it.

use core::num::NonZeroUsize;

use allocation_counter::AllocationInfo;
use t3dd_base::{Rate, RationalTime};
use t3dd_collections::SpscRing;

fn capacity(slots: usize) -> NonZeroUsize {
    NonZeroUsize::new(slots).unwrap_or(NonZeroUsize::MIN)
}

/// The rate of the sound device.
const SAMPLE_RATE: Rate = Rate::whole(48_000);
/// The rate of the simulation steps.
const STEP_RATE: Rate = Rate::whole(120);
/// Samples per step: 48000 / 120.
const SAMPLES_PER_STEP: i64 = 400;
/// Ten seconds of samples.
const SAMPLES: i64 = 480_000;

/// Nothing allocated and nothing freed.
fn untouched(info: &AllocationInfo) -> bool {
    info.count_total == 0 && info.count_current == 0
}

/// Both ends answer at once on a full and on an empty ring, then a producer and a consumer
/// run at full speed; instants dated at 48000/1 are compared exactly with steps at 120.
#[test]
fn spsc_ring_never_waits_nor_allocates() {
    let (mut ring, mut consumer) = SpscRing::new(capacity(64));

    // Empty, with no producer at work: a pop answers at once.
    assert_eq!(consumer.pop(), None);
    // Full, with no consumer at work: a push answers at once and gives the value back.
    let mut filled = 0;
    while ring
        .push(RationalTime {
            value: filled,
            rate: SAMPLE_RATE,
        })
        .is_ok()
    {
        filled += 1;
    }
    assert_eq!(filled, 64);
    let refused = RationalTime {
        value: filled,
        rate: SAMPLE_RATE,
    };
    assert_eq!(ring.push(refused), Err(refused));
    while consumer.pop().is_some() {}

    let (produced, consumed) = std::thread::scope(|scope| {
        let producer = scope.spawn(move || {
            let mut refusals = 0_u64;
            let info = allocation_counter::measure(|| {
                let mut sample = 0;
                while sample < SAMPLES {
                    match ring.push(RationalTime {
                        value: sample,
                        rate: SAMPLE_RATE,
                    }) {
                        Ok(()) => sample += 1,
                        Err(_) => {
                            refusals += 1;
                            std::hint::spin_loop();
                        }
                    }
                }
            });
            (info, refusals)
        });
        let consumer = scope.spawn(move || {
            let mut checked = 0_i64;
            let mut misordered = 0_u64;
            let mut empties = 0_u64;
            let info = allocation_counter::measure(|| {
                while checked < SAMPLES {
                    let Some(at) = consumer.pop() else {
                        empties += 1;
                        std::hint::spin_loop();
                        continue;
                    };
                    let step = at.value / SAMPLES_PER_STEP;
                    let this_step = RationalTime {
                        value: step,
                        rate: STEP_RATE,
                    };
                    let next_step = RationalTime {
                        value: step + 1,
                        rate: STEP_RATE,
                    };
                    let on_step = at.value % SAMPLES_PER_STEP == 0;
                    let in_order = at.value == checked
                        && this_step <= at
                        && at < next_step
                        && (this_step == at) == on_step;
                    if !in_order {
                        misordered += 1;
                    }
                    checked += 1;
                }
            });
            (info, checked, misordered, empties)
        });
        (producer.join(), consumer.join())
    });
    let Ok((producer_info, _refusals)) = produced else {
        panic!("the producer thread panicked");
    };
    let Ok((consumer_info, checked, misordered, _empties)) = consumed else {
        panic!("the consumer thread panicked");
    };
    assert!(untouched(&producer_info), "{producer_info:?}");
    assert!(untouched(&consumer_info), "{consumer_info:?}");
    assert_eq!(checked, SAMPLES);
    assert_eq!(misordered, 0);
}

/// A block of samples, made by the game thread and lent to the sound thread.
struct Block {
    samples: [f32; 128],
    /// The send it was last lent for.
    lent_for: u64,
    /// The send the sound thread last wrote it for.
    played_for: u64,
}

/// Blocks in flight: as many as the ring holds.
const BLOCKS: usize = 64;
/// Sends of a block to the sound thread.
const SENDS: u64 = 1_000_000;

/// A million structures sent to the sound thread and given back: the sound thread allocates
/// nothing, frees nothing and takes no lock; every block comes back.
#[test]
fn spsc_round_trip_returns_ownership() {
    let (mut to_sound, mut from_game) = SpscRing::<Box<Block>>::new(capacity(BLOCKS));
    let (mut to_game, mut from_sound) = SpscRing::<Box<Block>>::new(capacity(BLOCKS));
    let mut blocks: Vec<Box<Block>> = (0..BLOCKS)
        .map(|_| {
            Box::new(Block {
                samples: [0.0; 128],
                lent_for: 0,
                played_for: 0,
            })
        })
        .collect();

    let (sound, game) = std::thread::scope(|scope| {
        let sound = scope.spawn(move || {
            let mut played = 0_u64;
            let info = allocation_counter::measure(|| {
                while played < SENDS {
                    let Some(mut block) = from_game.pop() else {
                        std::hint::spin_loop();
                        continue;
                    };
                    block.played_for = block.lent_for;
                    block.samples[0] = block.lent_for as f32;
                    // Never dropped here: the block goes back, room is always there, since
                    // no more blocks exist than the return ring holds.
                    let mut back = block;
                    while let Err(again) = to_game.push(back) {
                        back = again;
                        std::hint::spin_loop();
                    }
                    played += 1;
                }
            });
            (info, played)
        });
        let game = scope.spawn(move || {
            let mut sent = 0_u64;
            let mut returned = 0_u64;
            let mut wrong = 0_u64;
            while returned < SENDS {
                while sent < SENDS {
                    let Some(mut block) = blocks.pop() else {
                        break;
                    };
                    sent += 1;
                    block.lent_for = sent;
                    if let Err(back) = to_sound.push(block) {
                        sent -= 1;
                        blocks.push(back);
                        break;
                    }
                }
                while let Some(block) = from_sound.pop() {
                    if block.played_for != block.lent_for {
                        wrong += 1;
                    }
                    returned += 1;
                    blocks.push(block);
                }
            }
            (blocks, returned, wrong)
        });
        (sound.join(), game.join())
    });
    let Ok((sound_info, played)) = sound else {
        panic!("the sound thread panicked");
    };
    let Ok((blocks, returned, wrong)) = game else {
        panic!("the game thread panicked");
    };
    assert!(untouched(&sound_info), "{sound_info:?}");
    assert_eq!(played, SENDS);
    assert_eq!(returned, SENDS);
    assert_eq!(wrong, 0);
    assert_eq!(blocks.len(), BLOCKS, "every block came back");
}
