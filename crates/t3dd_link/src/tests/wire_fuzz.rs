//! `malformed_wire_never_panics`: bytes drawn from a seed written here, and the bytes of real
//! messages cut and flipped, through every reader of the wire.

use crate::wire::{self, CallHeader, Hello, WIRE};

/// Fixed (structure): the seed of the draws, written so that a failure replays.
const SEED: u64 = 0x005e_ed0f_114b;
/// Fixed (structure): the draws of random bytes.
const DRAWS: usize = 20_000;
/// Fixed (structure): the longest message drawn.
const LONGEST: usize = 96;

/// The next number of a generator of the kind xorshift: enough to scatter bytes.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// Every reader of the wire, on `bytes`: none may panic.
fn read_all(bytes: &[u8]) {
    let _whole = wire::whole_message(bytes, u64::from(u32::MAX));
    let _small = wire::whole_message(bytes, 8);
    let _host = wire::read_to_host(bytes);
    let _client = wire::read_to_client(bytes);
    if let Some(Ok(span)) = wire::whole_message(bytes, u64::from(u32::MAX)) {
        let _host = wire::read_to_host(&bytes[span.clone()]);
        let _client = wire::read_to_client(&bytes[span]);
    }
}

#[test]
fn malformed_wire_never_panics() {
    let mut state = SEED;
    let mut bytes = Vec::with_capacity(LONGEST);
    for _ in 0..DRAWS {
        bytes.clear();
        let length = usize::try_from(next(&mut state) % (LONGEST as u64)).unwrap_or(0);
        bytes.extend((0..length).map(|_| next(&mut state).to_le_bytes()[0]));
        read_all(&bytes);
    }
    // Real messages, cut at every length and with each byte flipped.
    let mut real = Vec::new();
    let greeting = Hello {
        wire: WIRE.to_owned(),
        token: "00".repeat(32),
        client: "fuzz".to_owned(),
        terminal: true,
        resume: Some(3),
    };
    assert!(wire::write_hello(&mut real, &greeting, u64::MAX));
    let call = CallHeader {
        id: 9,
        name: "command.status".to_owned(),
        track: Some(1),
        dry_run: true,
        wait_ms: 5,
        request_key: Some("k".to_owned()),
    };
    assert!(wire::write_call(
        &mut real,
        &call,
        r#"{"a":[1,{"b":null}]}"#,
        u64::MAX
    ));
    wire::write_welcome(&mut real, 4, true, 2);
    wire::write_refused(&mut real, Some(9), "command.busy", "full");
    let mut answer = wire::start_answer(&mut real, 9);
    answer.body().extend_from_slice(br#"{"status":"done"}"#);
    assert!(answer.end(u64::MAX));
    for cut in 0..=real.len() {
        read_all(&real[..cut]);
        read_all(&real[cut..]);
    }
    for at in 0..real.len() {
        let mut flipped = real.clone();
        flipped[at] = !flipped[at];
        read_all(&flipped);
    }
}
