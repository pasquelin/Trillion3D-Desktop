//! `link.max_message_bytes` bounds the messages both ways: an answer past it is not written,
//! and says that its call ran; a client reads no message past the bound it was announced.

use super::*;
use t3dd_base::test_support::Outcome;

/// The least bound of a message the setting admits: every message of these tests but the long
/// answers is under it.
const SMALL_BOUND: u64 = crate::MESSAGE_BYTES_LEAST;

/// The arguments of a call of `probe.text.get` whose answer passes the small bound: a text
/// twice as long.
fn past_the_bound_args() -> String {
    format!(r#"{{"bytes":{}}}"#, 2 * SMALL_BOUND)
}

/// The settings whose bound of a message is small.
fn small() -> LinkSettings {
    LinkSettings {
        max_message_bytes: SMALL_BOUND,
        ..LinkSettings::default()
    }
}

/// An answer done under a key, its result a text of `bytes` letters, as it comes after a cut.
fn late_answer(bytes: usize) -> t3dd_command::Envelope {
    let mut envelope = t3dd_command::Envelope::link_interrupted(t3dd_command::InvocationId::NONE);
    envelope.error = None;
    envelope.status = t3dd_command::Status::Done;
    envelope.request_key = Some("late".to_owned());
    envelope.result = Some(Box::new(probe::ProbeText {
        text: "a".repeat(bytes),
    }));
    envelope
}

/// The length of the body of `envelope`, measured whole.
fn body_of(registry: &Registry, envelope: &t3dd_command::Envelope) -> Outcome<u64> {
    match envelope.measure_json(registry, u64::MAX) {
        t3dd_command::JsonMeasure::Fits(body) => Ok(body),
        other => Err(format!("{other:?}").into()),
    }
}

#[test]
fn a_late_answer_near_the_bound_is_measured_with_the_widest_head() -> Outcome {
    let (registry, _jobs) = probe::registry()?;
    let envelope = late_answer(1000);
    let body = body_of(&registry, &envelope)?;
    // The head of the number 0, the narrowest: a measure with it would be short.
    let mut scratch = Vec::new();
    let mut narrow = wire::start_answer(&mut scratch, 0);
    narrow.body();
    let narrow = u64::try_from(narrow.length())?;
    let bounds = |keys| crate::endpoint::AnswerBounds {
        message: u64::MAX,
        keys,
    };
    let (refusal, _) = crate::endpoint::measured(&registry, &envelope, bounds(body + narrow));
    assert!(refusal.is_some(), "kept whole past its bound");
    let widest = body + wire::widest_answer_head();
    let (refusal, bytes) = crate::endpoint::measured(&registry, &envelope, bounds(widest));
    assert!(refusal.is_none());
    assert_eq!(bytes, widest);
    Ok(())
}

#[test]
fn a_written_answer_and_a_late_one_count_alike() -> Outcome {
    let (registry, _jobs) = probe::registry()?;
    let envelope = late_answer(1000);
    // Written to the call 1: its head, one digit, is shorter than the widest head, which a late
    // answer is counted with; both must count alike all the same.
    let mut out = Vec::new();
    let mut written = wire::start_answer(&mut out, 1);
    envelope.write_json(&registry, written.body())?;
    let kept = crate::endpoint::kept_measure(written.length(), written.head_bytes());
    let bounds = crate::endpoint::AnswerBounds {
        message: u64::MAX,
        keys: u64::MAX,
    };
    let (whole, late) = crate::endpoint::measured(&registry, &envelope, bounds);
    assert!(whole.is_none());
    assert_eq!(kept, late);
    Ok(())
}

#[test]
fn a_kept_answer_counts_its_measure_and_holds_its_key_once() -> Outcome {
    let (registry, _jobs) = probe::registry()?;
    let envelope = late_answer(1000);
    let bounds = crate::endpoint::AnswerBounds {
        message: u64::MAX,
        keys: body_of(&registry, &envelope)?,
    };
    let (refusal, bytes) = crate::endpoint::measured(&registry, &envelope, bounds);
    let refusal = refusal.ok_or("kept as its refusal")?;
    // The refusal counts its own measure, its key in it once; more than its text alone.
    assert_eq!(refusal.request_key, envelope.request_key);
    assert_eq!(
        bytes,
        body_of(&registry, &refusal)? + wire::widest_answer_head()
    );
    let text = refusal
        .error
        .as_ref()
        .map(|error| error.0.message.template().text.len())
        .ok_or("a refusal")?;
    assert!(bytes > u64::try_from(text)?, "{bytes}");
    Ok(())
}

#[test]
fn an_answer_past_the_bound_says_the_call_ran() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let served = serve_with(Arc::clone(&registry), small(), |_| {})?;
    let mut client = served.client()?;
    let refused = |outcome: Result<crate::ClientEnvelope, LinkError>| match outcome {
        Err(LinkError::Refused { code, message }) => {
            code == "command.answer_too_large" && message.contains("applied")
        }
        _ => false,
    };
    // A job whose answer passes the bound: each one given is a call applied.
    let args = past_the_bound_args();
    let keyed = ClientCall {
        request_key: Some("k-1"),
        wait_ms: WAITS_FOR_ITS_JOB_MS,
        ..ClientCall::new("probe.text.run", &args)
    };
    let id = client.send(&keyed)?;
    wait_while(|| jobs.given() == 0, "the job never came")?;
    jobs.finish(&registry);
    let answer = client.receive()?;
    assert_eq!(answer.id, Some(id));
    assert!(refused(answer.outcome));
    // Called again with its key: the same refusal, from the result kept, never a second job.
    assert!(refused(client.call(&keyed)));
    assert_eq!(jobs.given(), 1);
    // The connection goes on.
    client.call(&ClientCall::new("command.status", "{}"))?;
    Ok(())
}

#[test]
fn an_answer_past_the_bound_leaves_a_small_buffer() -> Outcome {
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(registry, small())?;
    let mut raw = stepped.raw()?;
    let mut messages = hello(&stepped.token);
    let id = 1;
    push_call(&mut messages, id, "probe.text.get", &past_the_bound_args());
    send_raw(&mut raw, &messages)?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    // The room of the answer taken back: no more than the bound and the head of an answer.
    let mut scratch = Vec::new();
    let mut answer = wire::start_answer(&mut scratch, id);
    answer.body();
    let room = usize::try_from(SMALL_BOUND)? + answer.head_bytes();
    let held = stepped.endpoint.largest_outbox();
    assert!(held <= room, "{held} bytes held for a bound of {room}");
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Welcome { .. }
    ));
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut raw)?)?,
        ToClient::Refused { id: Some(1), code, .. } if code == "command.answer_too_large"
    ));
    Ok(())
}

#[test]
fn the_client_refuses_a_message_past_the_announced_bound() -> Outcome {
    let played = PlayedHost::new("bound", SMALL_BOUND)?;
    // A host that welcomes, then announces a message past the bound, and reads what follows.
    let host = played.serve(|stream| {
        welcome(stream).map_err(played_at("welcoming the client"))?;
        let mut out = Vec::new();
        wire::prefix(
            &mut out,
            u32::try_from(SMALL_BOUND + 1)
                .map_err(std::io::Error::other)
                .map_err(played_at("sizing the prefix"))?,
        );
        send_raw(stream, &out).map_err(played_at("announcing a message past the bound"))?;
        ended(stream).map_err(played_at("reading the end the client sends"))
    });
    let mut client = played.attach(&ClientIdentity::default())?;
    client.set_read_timeout(Some(READ_GUARD))?;
    // Said applied, never "nothing was done": the caller does not call it again.
    let refused = client.receive();
    assert!(matches!(
        &refused,
        Err(LinkError::AnswerTooLarge { bytes, most })
            if *bytes == SMALL_BOUND + 1 && *most == SMALL_BOUND
    ));
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(t3dd_command::codes::ANSWER_TOO_LARGE)
    );
    // The client closed the connection while it still lives: the host reads the end.
    assert!(host.join().map_err(|_| "the host of the test panicked")??);
    drop(client);
    Ok(())
}

/// `link.max_message_bytes` changed while the module runs waits for it to start again: no word
/// of the loop changes and nothing rings; the announcement every client read, in the endpoint
/// and in its file, keeps the bound of the opening, and the endpoint serves by it. The next
/// life, opened as a switch-on does with the settings it reads, writes the new bound.
#[test]
fn a_reload_link_setting_waits_for_the_restart() -> Outcome {
    let opened = LinkSettings::default();
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), opened.clone())?;
    let mut told = Told::over(&stepped.endpoint)?;
    let mut raw = stepped.raw()?;
    send_raw(&mut raw, &hello(&stepped.token))?;
    let start = Instant::now();
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    let lowered = small();
    told.tell(&lowered);
    assert_eq!(stepped.endpoint.hot_changes_written(), 0);
    assert_eq!(
        stepped.endpoint.announcement().max_message_bytes,
        opened.max_message_bytes
    );
    assert_eq!(
        stepped.announced()?.max_message_bytes,
        opened.max_message_bytes
    );
    // A call, and its answer, both past the bound told and under the one announced: served,
    // its answer longer than the bound told, where a refusal is a short sentence.
    let past = usize::try_from(SMALL_BOUND)?;
    let args = format!(r#"{{"bytes":{past}{}}}"#, " ".repeat(past));
    let mut call = Vec::new();
    push_call(&mut call, 1, "probe.text.get", &args);
    assert!(read_while_turning(&mut stepped, &raw, call, 1, start)? > past);
    drop(raw);
    // Switched off, then on: the next life writes the new bound.
    drop(told);
    let restarted = stepped.restarted(registry, lowered)?;
    assert_eq!(
        restarted.endpoint.announcement().max_message_bytes,
        SMALL_BOUND
    );
    assert_eq!(restarted.announced()?.max_message_bytes, SMALL_BOUND);
    Ok(())
}

/// A refusal that carries `link.interrupted` gives that code: the codes of a refusal are read
/// among those of the commands, of the link the commands write, and of the module.
#[test]
fn a_refusal_of_a_link_broken_gives_its_code() {
    let refused = LinkError::Refused {
        code: t3dd_command::codes::LINK_INTERRUPTED.as_str().to_owned(),
        message: String::new(),
    };
    assert_eq!(refused.code(), t3dd_command::codes::LINK_INTERRUPTED);
}

/// A refusal that carries a code the gate writes for the modules — `module.blocked`,
/// `module.starting` — gives that code, never `command.unavailable`.
#[test]
fn a_refusal_of_a_module_blocked_gives_its_code() {
    for code in t3dd_command::codes::MODULE_CODES.codes {
        let refused = LinkError::Refused {
            code: code.as_str().to_owned(),
            message: String::new(),
        };
        assert_eq!(refused.code(), **code);
    }
}

/// The JSON of an envelope without its invocation, the one part two calls never share.
fn without_invocation(envelope: &str) -> Outcome<String> {
    let start = envelope
        .find("\"invocation\":")
        .ok_or("an envelope names its call")?;
    let end = start + envelope[start..].find('}').ok_or("its call is an object")? + 1;
    Ok(format!("{}{}", &envelope[..start], &envelope[end..]))
}

/// A source of the link gives no envelope back: it makes no reserve, and its answers are the
/// bytes a new envelope writes, as those of a source that keeps its envelopes
/// (docs/design/commandes.md, amendment 82 point 4).
#[test]
fn a_surface_source_is_unchanged() -> Outcome {
    let (registry, _jobs) = probe::registry()?;
    let args = r#"{"bytes":8}"#;
    // The same call by a source that gives its envelopes back: its second envelope is one it
    // kept, made new; both write what a new envelope writes.
    let mut keeping = t3dd_command::CallSource::new(
        u32::MAX / 2,
        t3dd_command::CallOrigin::Link,
        t3dd_command::Grants::NONE.grant_all(),
        (t3dd_command::AuthorKind::Agent, 1),
        false,
    );
    keeping.reserve_envelopes(&registry);
    let mut expected = Vec::new();
    for _ in 0..2 {
        let envelope = registry
            .call(
                &mut keeping,
                t3dd_command::CallRequest::json("probe.text.get", args),
            )
            .ready()
            .ok_or("answered at once")?;
        expected.push(without_invocation(&envelope.to_json(&registry))?);
        keeping.give_back(envelope);
    }
    assert_eq!(keeping.reserve_counts().hits, 1);
    assert_eq!(expected[0], expected[1]);
    // Through the link: the same bytes for each call, and its source keeps nothing.
    let mut stepped = Stepped::open_on(Arc::clone(&registry), LinkSettings::default())?;
    let raw = stepped.raw()?;
    let mut messages = hello(&stepped.token);
    for id in 1..=3 {
        push_call(&mut messages, id, "probe.text.get", args);
    }
    let answers = while_turning(&mut stepped, &raw, Instant::now(), move |raw| {
        send_raw(raw, &messages)?;
        read_raw(raw)?;
        (0..3)
            .map(|_| read_raw(raw))
            .collect::<std::io::Result<Vec<_>>>()
    })?;
    for message in &answers {
        let (_, envelope) = answer_of(message)?;
        assert_eq!(without_invocation(&envelope)?, expected[0]);
    }
    assert_eq!(stepped.endpoint.most_reserve_use(), 0);
    Ok(())
}
