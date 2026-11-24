//! The counter-based generator gives the published values, the same bits on every machine,
//! whatever the order and the number of threads of the draws: the one random generator of
//! the engine, shared by the world, the effects and the generation, and by the graphics
//! card, which must find the same values.

use std::error::Error;
use std::thread;

use t3dd_math::draw;

type TestResult = Result<(), Box<dyn Error>>;

/// The fixture: the published vectors, the first cases and the fold of every case.
const FIXTURE: &str = include_str!("fixtures/counter_draw.txt");

/// The number of keys and counters of the fixture.
const CASES: u64 = 10_000;

/// The start and the multiplier of the fold of every word (those of FNV-1a on 64 bits).
const FOLD_START: u64 = 0xCBF2_9CE4_8422_2325;
const FOLD_MULTIPLIER: u64 = 0x0000_0100_0000_01B3;

/// Case `i` of the fixture: a key and a counter spread over all their bits.
fn case(i: u64) -> (u64, u128) {
    let key = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    let counter = (u128::from(i.wrapping_mul(0xBF58_476D_1CE4_E5B9)) << 64)
        | u128::from(i ^ 0x94D0_49BB_1331_11EB);
    (key, counter)
}

fn hex_u32(text: &str) -> Result<u32, Box<dyn Error>> {
    Ok(u32::from_str_radix(text, 16)?)
}

fn words(fields: &[&str]) -> Result<[u32; 4], Box<dyn Error>> {
    match fields {
        [a, b, c, d] => Ok([hex_u32(a)?, hex_u32(b)?, hex_u32(c)?, hex_u32(d)?]),
        _ => Err(format!("four words expected, found {fields:?}").into()),
    }
}

#[test]
fn counter_random_matches_fixture() -> TestResult {
    let mut published = 0;
    let mut first_cases = 0;
    let mut digest = None;
    for line in FIXTURE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.as_slice() {
            ["philox4x32", "10", rest @ ..] if rest.len() == 10 => {
                let counter_words = words(&rest[0..4])?;
                let key = u64::from(hex_u32(rest[4])?) | (u64::from(hex_u32(rest[5])?) << 32);
                let counter = counter_words
                    .iter()
                    .enumerate()
                    .fold(0_u128, |c, (i, w)| c | (u128::from(*w) << (32 * i)));
                assert_eq!(draw::block(key, counter), words(&rest[6..10])?, "{line}");
                published += 1;
            }
            ["case", index, rest @ ..] => {
                let (key, counter) = case(index.parse()?);
                assert_eq!(draw::block(key, counter), words(rest)?, "{line}");
                first_cases += 1;
            }
            ["digest", value] => digest = Some(u64::from_str_radix(value, 16)?),
            _ => return Err(format!("line not understood: {line}").into()),
        }
    }
    assert_eq!(published, 3);
    assert!(first_cases > 0);
    let mut fold = FOLD_START;
    for i in 0..CASES {
        let (key, counter) = case(i);
        for w in draw::block(key, counter) {
            fold = (fold ^ u64::from(w)).wrapping_mul(FOLD_MULTIPLIER);
        }
    }
    assert_eq!(Some(fold), digest);
    Ok(())
}

/// A 64-bit draw for `i`: the key and the index of a stream, as an engine user builds them.
fn draw_for(i: u64) -> u64 {
    draw::word(draw::child_key(0x0123_4567_89AB_CDEF, i % 7), i / 7, i)
}

/// The draws of `order`, made by `threads` threads, each with its share; returned in the
/// rank of each draw.
fn draws_in(order: &[u64], threads: usize) -> Vec<u64> {
    let mut found = vec![0_u64; order.len()];
    let share = order.len().div_ceil(threads);
    let parts: Vec<Vec<(u64, u64)>> = thread::scope(|scope| {
        let workers: Vec<_> = order
            .chunks(share)
            .map(|part| scope.spawn(move || part.iter().map(|&i| (i, draw_for(i))).collect()))
            .collect();
        // A worker that panicked passes its panic on: no share of the draws goes missing.
        workers
            .into_iter()
            .map(|w| {
                w.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    for (i, value) in parts.into_iter().flatten() {
        if let Some(slot) = usize::try_from(i).ok().and_then(|at| found.get_mut(at)) {
            *slot = value;
        }
    }
    found
}

#[test]
fn counter_draw_order_independent() {
    const COUNT: u64 = 4_096;
    // A stride with no factor in common with the count visits every rank once, out of order.
    const STRIDE: u64 = 2_053;
    let in_order: Vec<u64> = (0..COUNT).collect();
    let shuffled: Vec<u64> = (0..COUNT).map(|i| (i * STRIDE) % COUNT).collect();
    let reference = draws_in(&in_order, 1);
    for threads in [1, 2, 8] {
        assert_eq!(draws_in(&shuffled, threads), reference, "{threads} threads");
        assert_eq!(draws_in(&in_order, threads), reference, "{threads} threads");
    }
}
