//! A place is not kept without a greeting: its deadline, its bound, the oldest silent
//! connection that gives its place, and the greeting taken when the connection is accepted.
//! The deadlines are reached by the clock of the test, never waited for.

use super::*;
use t3dd_base::test_support::Outcome;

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
    let (_, message) = refused_then_ended(&mut raw, "command.limit_exceeded")?;
    assert!(
        message.contains(LinkSettings::GREETING_MAX_BYTES_NAME),
        "{message}"
    );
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
    let mut greeting = stepped.raw_greeted()?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    welcomed(&mut greeting)?;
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
    let _greeted = stepped.raw_greeted()?;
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

/// The number a client gives the call of [`waiting`].
const WAITS: u64 = 1;

/// A client that greeted and waits for an answer that does not come before the end of the test.
fn waiting(stepped: &mut Stepped, start: Instant) -> Outcome<UnixStream> {
    let mut raw = stepped.raw_greeted_then(|messages| {
        push_call(
            messages,
            WAITS,
            "event.read",
            &format!(r#"{{"topics":["job.finished"],"wait_ms":{WAITS_FOR_ITS_JOB_MS}}}"#),
        );
    })?;
    stepped.turn_until(start, |endpoint| endpoint.most_calls_waiting() == 1)?;
    welcomed(&mut raw)?;
    Ok(raw)
}

/// A client that goes while its call waits gives its place to the next one at once: the host may be
/// slow to answer, and every place would else stay taken by clients gone. Fault: « busy » until the
/// answer comes.
#[test]
fn a_call_left_by_its_client_gives_its_place_to_a_new_one() -> Outcome {
    let settings = LinkSettings {
        max_connections: 1,
        ..LinkSettings::default()
    };
    let mut stepped = Stepped::open(settings)?;
    let start = Instant::now();
    let left = waiting(&mut stepped, start)?;
    drop(left);
    let mut next = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.handle().status().accepted == 2)?;
    welcomed(&mut next)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.busy_refused, status.open), (0, 1));
    Ok(())
}

/// The program is kept awake from the arrival of a client to its answer, then left to rest; the choice
/// is the person's, and takes effect at once. Without a client, nothing is asked of the system.
#[test]
fn a_client_that_waits_keeps_the_program_awake() -> Outcome {
    use crate::KeepAwake;

    let mut stepped = Stepped::open(LinkSettings::default())?;
    let mut told = Told::over(&stepped.endpoint)?;
    let mut choose = |stepped: &mut Stepped, keep_awake, start| {
        told.tell(&LinkSettings {
            keep_awake,
            ..LinkSettings::default()
        });
        stepped.turn_now(start)
    };
    let start = Instant::now();
    assert!(!stepped.endpoint.wants_awake(), "no client");
    let silent = stepped.raw()?;
    stepped.turn_until(start, |endpoint| endpoint.handle().status().open == 1)?;
    assert!(stepped.endpoint.wants_awake(), "a client is about to greet");
    drop(silent);
    stepped.turn_until(start, |endpoint| endpoint.handle().status().open == 0)?;
    let greeted = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    assert!(!stepped.endpoint.wants_awake(), "greeted, it asks nothing");
    choose(&mut stepped, KeepAwake::WhileConnected, start)?;
    assert!(stepped.endpoint.wants_awake(), "it is connected");
    choose(&mut stepped, KeepAwake::DuringCalls, start)?;
    assert!(!stepped.endpoint.wants_awake());
    let call = waiting(&mut stepped, start)?;
    assert!(stepped.endpoint.wants_awake(), "a call waits");
    choose(&mut stepped, KeepAwake::Never, start)?;
    assert!(
        !stepped.endpoint.wants_awake(),
        "never, though a call waits"
    );
    drop((greeted, call));
    Ok(())
}

#[test]
fn the_loop_has_no_deadline_when_every_connection_greeted() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let start = Instant::now();
    // No connection: the loop sleeps without a deadline.
    assert_eq!(stepped.endpoint.next_timeout(start), None);
    let mut first = stepped.raw_greeted()?;
    let mut second = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 2)?;
    for stream in [&mut first, &mut second] {
        welcomed(stream)?;
    }
    // Greeted and at rest: still none.
    assert_eq!(stepped.endpoint.next_timeout(start), None);
    Ok(())
}

#[test]
fn a_greeting_already_sent_is_taken_at_accept() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let _greeting = stepped.raw_greeted()?;
    // No turn of the loop: the acceptance alone takes the greeting.
    stepped.endpoint.accept_all(Instant::now());
    assert_eq!(stepped.endpoint.greeted(), 1);
    Ok(())
}

/// Fixed (structure): the refusals of one kind a test makes: four lines said, at 1, 2, 4, 8.
const REFUSALS: u64 = 8;

/// The counts the journal said, after the record `after`, in the lines of the channel of the
/// link that end with `said`.
fn journaled_counts(after: u64, said: &str) -> Outcome<Vec<u64>> {
    Ok(link_messages_after(after)?
        .iter()
        .filter_map(|message| message.strip_suffix(said)?.trim().parse().ok())
        .collect())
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
    let mut raw = stepped.raw_greeted()?;
    // The system refuses to accept it: the connection waits in its queue, and no timer is set.
    stepped.turn_until(start, |endpoint| endpoint.accepts_to_refuse() == 0)?;
    assert_eq!(stepped.endpoint.greeted(), 0);
    assert_eq!(stepped.endpoint.next_timeout(start), None);
    // Whatever wakes the loop next accepts it, no new connection needed.
    stepped.doorbell.waker().wake();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    assert!(welcomed(&mut raw).is_ok());
    Ok(())
}

/// A connection takes the number of its source from the registry when it greets, the one
/// authority over the numbers of the sources living: never a number another source of the
/// process took, and a source taken back keeps its own.
#[test]
fn a_connection_takes_its_number_from_the_registry() -> Outcome {
    let registry = registry()?;
    let before = registry
        .take_source_number()
        .ok_or("the registry gives a number")?;
    let served = serve_with(Arc::clone(&registry), LinkSettings::default(), |_| {})?;
    let mut first = served.raw_greeted()?;
    let (number, resumed) = welcomed(&mut first)?;
    assert!(!resumed);
    assert_eq!(number, before + 1, "the next number of the registry");
    let mut second = served.raw_greeted()?;
    assert_eq!(welcomed(&mut second)?.0, number + 1);
    let after = registry
        .take_source_number()
        .ok_or("the registry gives a number")?;
    assert_eq!(after, number + 2, "no number given twice");
    // The first comes back on its source: it keeps its number, and takes none.
    drop(first);
    let mut back = served.raw()?;
    send_raw(&mut back, &hello_with(&served.token, Some(number)))?;
    assert_eq!(welcomed(&mut back)?, (number, true));
    let last = registry
        .take_source_number()
        .ok_or("the registry gives a number")?;
    assert_eq!(last, after + 1, "a source taken back takes no number");
    Ok(())
}

/// A client that comes back at once takes its source back even when the loop accepts it in the
/// burst of another connection, before any wait gave the end of the connection it left.
#[test]
fn a_client_back_in_a_burst_takes_its_source_back() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let start = Instant::now();
    let mut first = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    let (number, _) = welcomed(&mut first)?;
    drop(first);
    let mut back = stepped.raw()?;
    send_raw(&mut back, &hello_with(&stepped.token, Some(number)))?;
    // No wait of the loop: the acceptance alone takes the greeting, the end of the connection
    // left still unread.
    stepped.endpoint.accept_all(start);
    assert_eq!(welcomed(&mut back)?, (number, true));
    Ok(())
}

/// A client that asks back the source of a connection still living — its client not gone —
/// does not take it: it is welcomed on a new source, and the living connection keeps its own
/// and still answers.
#[test]
fn a_source_held_by_a_living_connection_is_not_taken() -> Outcome {
    let mut stepped = Stepped::open(LinkSettings::default())?;
    let start = Instant::now();
    let mut first = stepped.raw_greeted()?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    let (number, _) = welcomed(&mut first)?;
    let mut back = stepped.raw()?;
    send_raw(&mut back, &hello_with(&stepped.token, Some(number)))?;
    // Both accepted, and every connection open greeted: the second greeting was read, whether
    // the first connection stayed or not.
    stepped.turn_until(start, |endpoint| {
        let status = endpoint.handle().status();
        status.accepted == 2 && u64::try_from(endpoint.greeted()) == Ok(status.open)
    })?;
    let (given, resumed) = welcomed(&mut back)?;
    assert!(!resumed);
    assert_ne!(given, number);
    let mut call = Vec::new();
    push_call(&mut call, 1, "command.status", "{}");
    let said = while_turning(&mut stepped, &first, start, move |raw| {
        send_raw(raw, &call)?;
        read_raw(raw)
    })?;
    let (id, envelope) = answer_of(&said)?;
    assert_eq!(id, Some(1));
    assert!(envelope.contains(r#""status":"done""#), "{envelope}");
    Ok(())
}

/// The loop of a doorbell is lent to one life of the endpoint at a time and comes back as the
/// life ends, whatever ends it: an opening that fails, a life served and stopped. Its waker is
/// installed once in a registry; a registry that holds another refuses it.
#[test]
fn a_doorbell_lends_its_loop_to_one_life_at_a_time() -> Outcome {
    let registry = registry()?;
    let doorbell = LinkDoorbell::new()?;
    doorbell.install_in(&registry)?;
    assert!(doorbell.is_installed());
    // Installed again: nothing to do.
    doorbell.install_in(&registry)?;
    // Another doorbell finds the waker taken.
    let other = LinkDoorbell::new()?;
    assert_eq!(
        other
            .install_in(&registry)
            .map_err(|error| error.code())
            .err(),
        Some(crate::codes::WAKER_TAKEN)
    );
    assert!(!other.is_installed());
    let scratch = new_folder("e");
    let settings = settings_in(&scratch, LinkSettings::default())?;
    let description = description();
    let open = |doorbell: &LinkDoorbell| {
        Endpoint::open_in(
            Arc::clone(&registry),
            &settings,
            &description,
            doorbell,
            scratch.path(),
        )
    };
    let endpoint = open(&doorbell)?;
    assert!(!doorbell.is_home());
    // A second life while the first holds the loop is refused.
    assert_eq!(
        open(&doorbell)
            .map(|_| ())
            .map_err(|error| error.code())
            .err(),
        Some(t3dd_module::codes::EARLIER_THREAD_ALIVE)
    );
    let handle = endpoint.handle();
    let thread = std::thread::spawn(move || endpoint.serve());
    handle.stop();
    thread.join().map_err(|_| "the loop panicked")??;
    assert!(doorbell.is_home(), "the life served gave its loop back");
    // An opening that fails gives the loop back too.
    let unsafe_dir = LinkSettings {
        socket_dir: String::from("/"),
        ..settings.clone()
    };
    let refused = Endpoint::open_in(
        Arc::clone(&registry),
        &unsafe_dir,
        &description,
        &doorbell,
        scratch.path(),
    );
    assert_eq!(
        refused.map(|_| ()).map_err(|error| error.code()).err(),
        Some(crate::codes::UNSAFE_DIR)
    );
    assert!(
        doorbell.is_home(),
        "the opening that failed gave its loop back"
    );
    // The next life borrows it and serves.
    let again = open(&doorbell)?;
    drop(again);
    assert!(doorbell.is_home());
    Ok(())
}

/// The waker of a doorbell rings only a loop lent to a life: the module switched off, before
/// any life or after one, a wake makes no call to the system, and the loop holds no wake when a
/// life borrows it again; that life is rung.
#[test]
fn the_waker_rings_only_a_loop_lent_to_a_life() -> Outcome {
    let doorbell = LinkDoorbell::new()?;
    let waker = doorbell.waker();
    let mut events = mio::Events::with_capacity(EVENTS_OF_A_TURN);
    let rung = |events: &mio::Events| {
        events
            .iter()
            .any(|event| event.token() == crate::doorbell::WAKE)
    };
    // Before any life, then after one: the loop is home.
    waker.wake();
    let (first, _) = doorbell.lend()?;
    drop(first);
    waker.wake();
    let (mut lent, _) = doorbell.lend()?;
    lent.poll(&mut events, Some(Duration::ZERO))?;
    assert!(!rung(&events), "a wake rang the loop while no life held it");
    // The life that holds the loop now is rung.
    waker.wake();
    lent.poll(&mut events, Some(Duration::ZERO))?;
    assert!(rung(&events), "the life that holds the loop was not rung");
    Ok(())
}

/// A life of the endpoint removes its files before it gives its loop back: a life after, which
/// borrows the loop and writes files of the same names, never sees them removed by the life
/// that ends. The test holds the home of the loop, so that the life that ends waits there.
#[test]
fn a_life_removes_its_files_before_it_gives_its_loop_back() -> Outcome {
    let doorbell = LinkDoorbell::new()?;
    let scratch = new_folder("e");
    let dir = private_dir(&scratch);
    let endpoint = open_in_folder(registry()?, LinkSettings::default(), &doorbell, &scratch)?;
    let files = || std::fs::read_dir(&dir).map(Iterator::count);
    assert!(files()? > 0);
    let home = doorbell.hold_home();
    let ending = std::thread::spawn(move || drop(endpoint));
    // A folder that cannot be read ends the wait, and says why below.
    wait_while(
        || files().is_ok_and(|count| count > 0),
        "the life that ends kept its files until its loop came home",
    )?;
    assert_eq!(files()?, 0);
    assert!(
        !ending.is_finished(),
        "the life waits to give its loop back"
    );
    drop(home);
    ending.join().map_err(|_| "the life that ends panicked")?;
    assert!(doorbell.is_home());
    Ok(())
}

/// An opening that fails once its token and its socket are made — a folder where its
/// announcement goes — removes them, and gives the loop back.
#[test]
fn an_opening_that_fails_after_its_files_removes_them() -> Outcome {
    let doorbell = LinkDoorbell::new()?;
    let scratch = new_folder("e");
    let dir = private_dir(&scratch);
    crate::private::make_private(&dir)?;
    let in_the_way = announcement_file(&dir);
    std::fs::create_dir(&in_the_way)?;
    let opened = open_in_folder(registry()?, LinkSettings::default(), &doorbell, &scratch);
    assert!(opened.is_err(), "the announcement was written");
    let left = std::fs::read_dir(&dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    assert_eq!(left, [in_the_way]);
    assert!(doorbell.is_home());
    Ok(())
}
