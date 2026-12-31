//! `malformed_wire_never_panics`: bytes drawn from a seed written here, and the bytes of real
//! messages cut and flipped, through every reader of the wire.
//! `malformed_wire_is_refused_by_its_fault`: messages of a wrong structure — a value of the
//! wrong type, a number past its bounds, a header nested past what the reader of JSON descends,
//! a length past the bound — each refused by its fault.

use crate::ClientCall;
use crate::wire::{self, Hello, WIRE, WireFault};

/// Fixed (structure): a depth of nesting past the one the reader of JSON descends.
const DEEPER_THAN_READ: usize = 200;

/// Fixed (structure): the seed of the draws, written so that a failure replays.
const SEED: u64 = 0x005e_ed0f_114b;
/// Fixed (structure): the draws of random bytes.
const DRAWS: usize = 20_000;
/// Fixed (structure): the longest message drawn.
const LONGEST: usize = 96;

use t3dd_base::test_support::Draws;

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
    let mut draws = Draws::new(SEED);
    let mut bytes = Vec::with_capacity(LONGEST);
    for _ in 0..DRAWS {
        bytes.clear();
        let length = draws.below(LONGEST);
        bytes.extend((0..length).map(|_| draws.number().to_le_bytes()[0]));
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
        session: Some("s".to_owned()),
        scopes: Some(t3dd_command::Grants::interface().without_approve()),
        hears_on_screen: true,
    };
    assert!(wire::write_hello(&mut real, &greeting, u64::MAX));
    let session = t3dd_command::ClientSession { key: "s".into() };
    let call = ClientCall {
        track: Some(1),
        dry_run: true,
        wait_ms: 5,
        request_key: Some("k"),
        client: Some("c"),
        session: Some(&session),
        ..ClientCall::new("command.status", r#"{"a":[1,{"b":null}]}"#)
    };
    assert!(wire::write_call(&mut real, 9, &call, u64::MAX).is_ok());
    wire::write_welcome(&mut real, 4, true, 2, Some(3));
    wire::write_refused(&mut real, Some(9), "command.busy", "full");
    let mut answer = wire::start_answer(&mut real, 9);
    answer.body().extend_from_slice(br#"{"status":"done"}"#);
    assert!(answer.end(u64::MAX));
    for cut in 0..=real.len() {
        read_all(&real[..cut]);
        read_all(&real[cut..]);
    }
    for at in 0..real.len() {
        real[at] = !real[at];
        read_all(&real);
        real[at] = !real[at];
    }
}

#[test]
fn malformed_wire_is_refused_by_its_fault() {
    let refused = |header: &str| wire::read_to_host(header.as_bytes()).err();
    // A value of the wrong type, or a number past its bounds: refused by the field, with the
    // number of the call when it reads.
    assert_eq!(
        refused(r#"{"kind":"call","id":"x","name":"a"}"#),
        Some((WireFault::BadField("id"), None))
    );
    assert_eq!(
        refused(r#"{"kind":"call","id":18446744073709551616,"name":"a"}"#),
        Some((WireFault::BadField("id"), None))
    );
    assert_eq!(
        refused(r#"{"kind":"call","id":1,"name":"a","wait_ms":1e300}"#),
        Some((WireFault::BadField("wait_ms"), Some(1)))
    );
    assert_eq!(
        refused(r#"{"kind":"call","id":1,"name":"a","track":-1}"#),
        Some((WireFault::BadField("track"), Some(1)))
    );
    assert_eq!(
        refused(r#"{"kind":"call","id":1,"name":"a","track":65536}"#),
        Some((WireFault::BadField("track"), Some(1)))
    );
    assert_eq!(
        refused(r#"{"kind":"call","id":1,"name":7}"#),
        Some((WireFault::BadField("name"), Some(1)))
    );
    assert_eq!(
        refused(&format!(r#"{{"kind":"hello","wire":"{WIRE}"}}"#)),
        Some((WireFault::BadField("token"), None))
    );
    assert_eq!(
        refused(&format!(
            r#"{{"kind":"hello","wire":"{WIRE}","token":"t","resume":-1}}"#
        )),
        Some((WireFault::BadField("resume"), None))
    );
    // A header well formed, one field of it nested past what the reader descends: refused,
    // the stack never past its depth; the same header nested less is read.
    let nested = |depth: usize| {
        format!(
            r#"{{"kind":"call","id":1,"name":"a","x":{}{}}}"#,
            "[".repeat(depth),
            "]".repeat(depth)
        )
    };
    let deep = nested(DEEPER_THAN_READ);
    assert_eq!(refused(&deep), Some((WireFault::NotAnObject, None)));
    assert_eq!(
        wire::read_to_client(deep.as_bytes()),
        Err(WireFault::NotAnObject)
    );
    assert_eq!(refused(&nested(1)), None);
    // A length past the bound: refused from its prefix alone, before any byte of it.
    let mut prefix = Vec::new();
    wire::prefix(&mut prefix, u32::MAX);
    assert_eq!(
        wire::whole_message(&prefix, crate::MESSAGE_BYTES_LEAST),
        Some(Err(WireFault::TooLarge {
            bytes: u64::from(u32::MAX)
        }))
    );
}
