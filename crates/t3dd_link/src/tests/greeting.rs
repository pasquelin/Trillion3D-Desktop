//! A place is not kept without a greeting: its deadline, its bound, the oldest silent
//! connection that gives its place, and the greeting taken when the connection is accepted.
//! The deadlines are reached by the clock of the test, never waited for.

use super::*;

/// A greeting of the tests, as a raw socket sends it.
fn greet_raw(stepped: &Stepped) -> Result<UnixStream, Box<dyn Error>> {
    let mut stream = stepped.raw()?;
    send_raw(&mut stream, &hello(&stepped.token))?;
    Ok(stream)
}

#[test]
fn a_silent_connection_is_cut_when_its_greeting_is_late() -> Outcome {
    let settings = LinkSettings {
        greeting_timeout_ms: 10,
        ..LinkSettings::default()
    };
    let due = Duration::from_millis(u64::from(settings.greeting_timeout_ms));
    let mut stepped = Stepped::open(settings)?;
    let mut silent = stepped.raw()?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.handle().status().accepted == 1)?;
    // Its deadline is the one of the loop; before it, nothing is cut.
    assert_eq!(stepped.endpoint.next_timeout(start), Some(due));
    stepped.turn_now(start + due / 2)?;
    assert_eq!(stepped.endpoint.handle().status().greetings_late, 0);
    // The deadline reached by the clock of the test: closed without an answer.
    stepped.turn_now(start + due)?;
    assert!(ended(&mut silent)?);
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.greetings_late, status.open), (1, 0));
    Ok(())
}

#[test]
fn a_greeting_longer_than_its_bound_is_refused() -> Outcome {
    let settings = LinkSettings {
        greeting_max_bytes: 256,
        ..LinkSettings::default()
    };
    let past = u32::try_from(settings.greeting_max_bytes + 1)?;
    let served = serve(settings)?;
    // Far under the bound of a call, over the bound of a greeting: refused before it is read.
    let mut raw = served.raw()?;
    let mut long = Vec::new();
    wire::prefix(&mut long, past);
    send_raw(&mut raw, &long)?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Refused { code, message, .. }
            if code == "command.limit_exceeded" && message.contains("link.greeting_max_bytes")
    ));
    assert!(ended(&mut raw)?);
    // A greeting under the bound is taken.
    served
        .client()?
        .call(&ClientCall::new("command.status", "{}"))?;
    Ok(())
}

#[test]
fn a_silent_connection_gives_its_place_to_a_new_one() -> Outcome {
    let settings = LinkSettings {
        max_connections: 2,
        ..LinkSettings::default()
    };
    let mut stepped = Stepped::open(settings)?;
    // Every place taken by a silent connection, then a new one that greets.
    let mut oldest = stepped.raw()?;
    let _younger = stepped.raw()?;
    let mut greeting = greet_raw(&stepped)?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut greeting)?)?,
        ToClient::Welcome { .. }
    ));
    // The oldest silent connection gave its place: it reads the end.
    assert!(ended(&mut oldest)?);
    let status = stepped.endpoint.handle().status();
    assert_eq!(
        (status.greetings_displaced, status.busy_refused, status.open),
        (1, 0, 2)
    );
    Ok(())
}

#[test]
fn a_greeted_connection_is_never_displaced() -> Outcome {
    let settings = LinkSettings {
        max_connections: 2,
        ..LinkSettings::default()
    };
    let mut stepped = Stepped::open(settings)?;
    let start = Instant::now();
    // The oldest connection greets; a silent one takes the other place.
    let _greeted = greet_raw(&stepped)?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    let mut silent = stepped.raw()?;
    stepped.turn_until(start, |endpoint| endpoint.handle().status().open == 2)?;
    // A new connection: the silent one gives its place, never the oldest, which greeted.
    let _new = stepped.raw()?;
    stepped.turn_until(start, |endpoint| {
        endpoint.handle().status().greetings_displaced == 1
    })?;
    assert!(ended(&mut silent)?);
    assert_eq!(stepped.endpoint.greeted(), 1);
    assert_eq!(stepped.endpoint.handle().status().open, 2);
    Ok(())
}

#[test]
fn the_loop_has_no_deadline_when_every_connection_greeted() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let start = Instant::now();
    // No connection: the loop sleeps without a deadline.
    assert_eq!(stepped.endpoint.next_timeout(start), None);
    let mut first = greet_raw(&stepped)?;
    let mut second = greet_raw(&stepped)?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 2)?;
    for stream in [&mut first, &mut second] {
        assert!(matches!(
            wire::read_to_client(&read_raw(stream)?)?,
            ToClient::Welcome { .. }
        ));
    }
    // Greeted and at rest: still none.
    assert_eq!(stepped.endpoint.next_timeout(start), None);
    Ok(())
}

#[test]
fn a_greeting_already_sent_is_taken_at_accept() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let _greeting = greet_raw(&stepped)?;
    // No turn of the loop: the acceptance alone takes the greeting.
    stepped.endpoint.accept_all(Instant::now());
    assert_eq!(stepped.endpoint.greeted(), 1);
    Ok(())
}

/// Fixed (structure): the refusals of one kind a test makes: four lines said, at 1, 2, 4, 8.
const REFUSALS: u64 = 8;

/// What a read of the journal keeps: the counts said in the lines that end with its text.
struct Counts<'s>(&'s str, Vec<u64>);

impl t3dd_journal::JournalSink for Counts<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok()
            && let Some(count) = message.strip_suffix(self.0)
            && let Ok(count) = count.trim().parse()
        {
            self.1.push(count);
        }
    }

    fn gap(&mut self, _gap: &t3dd_journal::JournalGap) {}
}

/// The counts the journal said, after the record `after`, in the lines of the channel of the
/// link that end with `said`; read once the journal took every record written, an error when
/// it has not within the guard of a read (other tests of the process write to it too).
fn journaled_counts(after: u64, said: &str) -> Result<Vec<u64>, Box<dyn Error>> {
    let give_up = Instant::now() + READ_GUARD;
    while t3dd_journal::drain().busy || t3dd_journal::any_ring_pending() {
        if Instant::now() >= give_up {
            return Err("the journal never took every record".into());
        }
        std::thread::yield_now();
    }
    let mut counts = Counts(said, Vec::new());
    let filter = t3dd_journal::JournalFilter {
        channel: Some(crate::CHANNEL),
        ..t3dd_journal::JournalFilter::ALL
    };
    t3dd_journal::read_after(after, &filter, &mut counts);
    Ok(counts.1)
}

/// Whether `counts` holds the powers of two up to `REFUSALS`, and no other count: the other
/// tests of the process say their own first refusals, never three or more.
fn said_at_powers_of_two(counts: &[u64]) -> bool {
    counts.contains(&4)
        && counts.contains(&REFUSALS)
        && counts.iter().all(|count| count.is_power_of_two())
}

#[test]
fn refused_greetings_are_journaled_at_powers_of_two() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let after = t3dd_journal::newest_sequence();
    let wrong = SessionToken::draw()?;
    let mut refused = Vec::new();
    let other = other_wire();
    for count in 0..REFUSALS {
        // Half with a wrong token, half with another wire.
        let (wire_said, token) = if count % 2 == 0 {
            (WIRE, &wrong)
        } else {
            (other.as_str(), &stepped.token)
        };
        let mut stream = stepped.raw()?;
        send_raw(&mut stream, &hello_of(wire_said, token, None))?;
        refused.push(stream);
    }
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| {
        endpoint.handle().status().tokens_refused == REFUSALS
    })?;
    let counts = journaled_counts(
        after,
        " greetings were refused: a wrong token, or another wire",
    )?;
    assert!(said_at_powers_of_two(&counts), "{counts:?}");
    drop(refused);
    Ok(())
}

#[test]
fn refused_peers_are_journaled_at_powers_of_two() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    stepped
        .endpoint
        .expect_peer(Some(crate::system::our_user().wrapping_add(1)));
    let after = t3dd_journal::newest_sequence();
    let refused = (0..REFUSALS)
        .map(|_| stepped.raw())
        .collect::<Result<Vec<_>, _>>()?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| {
        endpoint.handle().status().peers_refused == REFUSALS
    })?;
    let counts = journaled_counts(
        after,
        " connections of another user were refused before any exchange",
    )?;
    assert!(said_at_powers_of_two(&counts), "{counts:?}");
    drop(refused);
    Ok(())
}

#[test]
fn a_refused_acceptance_is_taken_again_at_the_next_wake() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    stepped.endpoint.refuse_accepts(1);
    let start = Instant::now();
    let mut raw = greet_raw(&stepped)?;
    // The system refuses to accept it: the connection waits in its queue, and no timer is set.
    stepped.turn_until(start, |endpoint| endpoint.accepts_to_refuse() == 0)?;
    assert_eq!(stepped.endpoint.greeted(), 0);
    assert_eq!(stepped.endpoint.next_timeout(start), None);
    // Whatever wakes the loop next accepts it, no new connection needed.
    stepped.endpoint.handle().outbound_waker().wake();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    assert!(welcomed(&mut raw).is_ok());
    Ok(())
}
