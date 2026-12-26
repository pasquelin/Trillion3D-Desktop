//! The accord of a person for the session of a client
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2,
//! « Choix du mainteneur » of 2026-12-23): given and taken back by a person alone, for one client,
//! and never for what destroys, leaves the project, or asks `admin`.

use t3dd_base::test_support::Outcome;

use super::*;
use crate::codes;
use crate::decl::Effect;
use crate::endpoint::Grants;
use crate::gate::{CallRequest, CallTicket};
use crate::ids::{AuthorKind, CallOrigin};
use crate::{
    CONFIRMATION_APPROVE, CONFIRMATION_REJECT, CONFIRMATION_SESSION_REMOVE, ClientSession,
};

/// A connection of the client `key`, read only, each change under confirmation, `number` its
/// source: the default of a client of MCP.
fn client(number: u32, key: &str) -> CallSource {
    let grants = [
        Effect::Control,
        Effect::Edit,
        Effect::Persist,
        Effect::Destroy,
        Effect::External,
    ]
    .into_iter()
    .fold(
        Grants::NONE.grant(Effect::Observe),
        Grants::under_confirmation,
    );
    let mut source = CallSource::new(
        number,
        CallOrigin::Link,
        grants,
        (AuthorKind::Agent, number),
        false,
    );
    source.set_session(Some(ClientSession { key: key.into() }));
    source.set_client("claude");
    source
}

/// Calls `name`: the code of its refusal, `None` once admitted.
fn refusal(
    registry: &Registry,
    source: &mut CallSource,
    name: &str,
    args: &str,
) -> Option<t3dd_base::ErrorCode> {
    match registry.call(source, CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => envelope.error_code(),
        CallTicket::Queued(_) => None,
    }
}

/// The token of the one call that waits.
fn token(registry: &Registry) -> Outcome<String> {
    let waiting = registry.confirmations.waiting(0);
    let [only] = waiting.as_slice() else {
        return Err(format!("{} calls wait", waiting.len()).into());
    };
    Ok(format!("{:x}", only.token))
}

/// Has the person accept the session of the client whose call waits.
fn accepted(registry: &Registry) -> Outcome<Option<t3dd_base::ErrorCode>> {
    let args = format!(r#"{{"token":"{}","session":true}}"#, token(registry)?);
    Ok(refusal(
        registry,
        &mut interface(),
        CONFIRMATION_APPROVE,
        &args,
    ))
}

/// Fixed (structure): a call an accord covers, in the project.
const CHANGE: (&str, &str) = ("gesture.open", r#"{"label":"drag"}"#);

/// Once a person accepts the session, the changes of that client ask nobody; another client still
/// asks, and the accord taken back, the first asks again. Fault seen: the accord kept by the
/// name of the client, which any other can give itself.
#[test]
fn an_accord_covers_one_client_until_it_is_taken_back() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let (mut first, mut other) = (client(2, "one"), client(3, "two"));
    let (name, args) = CHANGE;
    let waits = Some(codes::NEEDS_CONFIRMATION);
    assert_eq!(refusal(&registry, &mut first, name, args), waits);
    assert_eq!(accepted(&registry)?, None);
    assert_eq!(refusal(&registry, &mut first, name, args), None);
    // Another connection of the same client has it too.
    assert_eq!(refusal(&registry, &mut client(4, "one"), name, args), None);
    assert_eq!(refusal(&registry, &mut other, name, args), waits);
    let mut person = interface();
    let revoked = refusal(&registry, &mut person, CONFIRMATION_SESSION_REMOVE, "{}");
    assert_eq!(revoked, None);
    assert_eq!(refusal(&registry, &mut first, name, args), waits);
    Ok(())
}

/// What destroys, and what leaves the project, asks a person each time under an accord, and the
/// accord cannot be given on such a call. Fault seen: the path of the arguments never read.
#[test]
fn an_accord_never_covers_the_dangerous() -> Outcome {
    let registry = registry()?;
    held_jobs(&registry);
    let mut agent = client(2, "one");
    let waits = Some(codes::NEEDS_CONFIRMATION);
    assert_eq!(refusal(&registry, &mut agent, "demo.remove", "{}"), waits);
    assert_eq!(accepted(&registry)?, Some(codes::INVALID_ARGUMENTS));
    let token = token(&registry)?;
    let args = format!(r#"{{"token":"{token}"}}"#);
    let refused = refusal(&registry, &mut interface(), CONFIRMATION_REJECT, &args);
    assert_eq!(refused, None);
    assert_eq!(refusal(&registry, &mut agent, CHANGE.0, CHANGE.1), waits);
    assert_eq!(accepted(&registry)?, None);
    let export = |path: &str| format!(r#"{{"path":"{path}"}}"#);
    let name = "session.export_script";
    let inside = refusal(&registry, &mut agent, name, &export("project:a.jsonl"));
    assert_eq!(inside, None);
    for (name, args) in [
        ("demo.remove", "{}".to_owned()),
        (name, export("user:a.jsonl")),
        (
            crate::batch::CALL_BY_NAME,
            r#"{"name":"demo.remove","args":{}}"#.to_owned(),
        ),
    ] {
        assert_eq!(refusal(&registry, &mut agent, name, &args), waits, "{name}");
    }
    Ok(())
}

/// A command nobody wrote among those an accord covers asks a person each time, though its class is
/// covered, alone, by its name or in a batch, and the accord cannot be given on it.
/// Fault this test is made to see: a command added since covered by its class alone.
#[test]
fn a_command_not_known_to_the_accord_asks_each_time() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let mut agent = client(2, "one");
    let waits = Some(codes::NEEDS_CONFIRMATION);
    let new = ("demo.set", r#"{"value":1}"#);
    let batch = |held: &[(&str, &str)]| {
        let steps: Vec<String> = held
            .iter()
            .map(|(name, args)| format!(r#"{{"name":"{name}","args":{args}}}"#))
            .collect();
        format!(r#"{{"steps":[{}]}}"#, steps.join(","))
    };
    assert_eq!(refusal(&registry, &mut agent, CHANGE.0, CHANGE.1), waits);
    assert_eq!(accepted(&registry)?, None);
    let run = crate::batch::RUN_BATCH;
    let covered = refusal(&registry, &mut agent, run, &batch(&[CHANGE, CHANGE]));
    assert_eq!(covered, None);
    let by_name = format!(r#"{{"name":"{}","args":{}}}"#, new.0, new.1);
    for (name, args) in [
        (new.0, new.1.to_owned()),
        (run, batch(&[CHANGE, new])),
        (crate::batch::CALL_BY_NAME, by_name),
        ("history.clear", r#"{"document":"0v1"}"#.to_owned()),
    ] {
        assert_eq!(refusal(&registry, &mut agent, name, &args), waits, "{name}");
    }
    let waiting = registry.confirmations.waiting(0);
    assert_eq!(waiting.len(), 4);
    assert!(waiting.iter().all(|parked| !parked.coverable));
    Ok(())
}

/// A client cannot give itself the accord of the session.
#[test]
fn a_client_cannot_give_itself_the_accord() -> Outcome {
    let registry = registry()?;
    let mut agent = client(2, "one");
    let (name, args) = CHANGE;
    let waits = Some(codes::NEEDS_CONFIRMATION);
    assert_eq!(refusal(&registry, &mut agent, name, args), waits);
    let asked = format!(r#"{{"token":"{}","session":true}}"#, token(&registry)?);
    let denied = Some(codes::PERMISSION_DENIED);
    let given = refusal(&registry, &mut agent, CONFIRMATION_APPROVE, &asked);
    assert_eq!(given, denied);
    // Through a call by name neither; and nobody is asked to approve an approval.
    let nested = format!(r#"{{"name":"{CONFIRMATION_APPROVE}","args":{asked}}}"#);
    let by_name = crate::batch::CALL_BY_NAME;
    assert_eq!(refusal(&registry, &mut agent, by_name, &nested), denied);
    assert_eq!(registry.confirmations.waiting(0).len(), 1);
    assert_eq!(refusal(&registry, &mut agent, name, args), waits);
    Ok(())
}

/// A client that has the accord cannot extend it: neither to another command nor to its own
/// scopes, and it cannot answer for the person with it.
#[test]
fn a_client_cannot_extend_its_accord() -> Outcome {
    let registry = registry()?;
    let mut agent = client(2, "one");
    let waits = Some(codes::NEEDS_CONFIRMATION);
    assert_eq!(refusal(&registry, &mut agent, CHANGE.0, CHANGE.1), waits);
    assert_eq!(accepted(&registry)?, None);
    assert_eq!(refusal(&registry, &mut agent, "demo.remove", "{}"), waits);
    let args = format!(r#"{{"token":"{}","session":true}}"#, {
        let waiting = registry.confirmations.waiting(0);
        let destroying = waiting.last().ok_or("a call waits")?;
        format!("{:x}", destroying.token)
    });
    let denied = Some(codes::PERMISSION_DENIED);
    let extended = refusal(&registry, &mut agent, CONFIRMATION_APPROVE, &args);
    assert_eq!(extended, denied);
    // A class refused to the client stays refused under the accord.
    let mut reader = CallSource::new(
        5,
        CallOrigin::Link,
        Grants::NONE.grant(Effect::Observe),
        (AuthorKind::Agent, 5),
        false,
    );
    reader.set_session(Some(ClientSession { key: "one".into() }));
    assert_eq!(refusal(&registry, &mut reader, CHANGE.0, CHANGE.1), denied);
    Ok(())
}

/// A client answers a request by no command: neither accepts nor refuses it, nor takes an accord
/// back.
#[test]
fn a_client_cannot_answer_a_request() -> Outcome {
    let registry = registry()?;
    let mut agent = client(2, "one");
    let waits = Some(codes::NEEDS_CONFIRMATION);
    assert_eq!(refusal(&registry, &mut agent, CHANGE.0, CHANGE.1), waits);
    let args = format!(r#"{{"token":"{}"}}"#, token(&registry)?);
    for (name, args) in [
        (CONFIRMATION_APPROVE, args.as_str()),
        (CONFIRMATION_REJECT, args.as_str()),
        (CONFIRMATION_SESSION_REMOVE, "{}"),
    ] {
        let answered = refusal(&registry, &mut agent, name, args);
        assert_eq!(answered, Some(codes::PERMISSION_DENIED), "{name}");
    }
    assert_eq!(registry.confirmations.waiting(0).len(), 1);
    Ok(())
}

/// An answer given once the request ended gives no accord, for the call nor for the session: the
/// client asks again. The alert of the system stays open past the end of the request.
/// Fault this test is made to see: the accord of the session given before the time is read.
#[test]
fn a_late_answer_gives_no_accord() -> Outcome {
    let mut short = settings();
    short.confirmation_ttl_ms = 20;
    let registry = registry_past_bounds(&short, host(true), |_| Ok(()))?;
    let mut agent = client(2, "one");
    let waits = Some(codes::NEEDS_CONFIRMATION);
    assert_eq!(refusal(&registry, &mut agent, CHANGE.0, CHANGE.1), waits);
    let token = token(&registry)?;
    std::thread::sleep(std::time::Duration::from_millis(40));
    for session in [true, false] {
        let args = format!(r#"{{"token":"{token}","session":{session}}}"#);
        let late = refusal(&registry, &mut interface(), CONFIRMATION_APPROVE, &args);
        assert!(late.is_some(), "session: {session}");
    }
    assert!(!registry.has_accord(&agent));
    assert_eq!(refusal(&registry, &mut agent, CHANGE.0, CHANGE.1), waits);
    Ok(())
}

/// The person reads the arguments of the steps of a batch as the client wrote them.
/// Fault this test is made to see: those of a step given as one text, which the alert cuts.
#[test]
fn a_request_says_the_arguments_of_the_steps_as_objects() -> Outcome {
    let registry = registry()?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let steps = format!(
        r#"{{"steps":[{{"name":"{}","args":{}}}]}}"#,
        CHANGE.0, CHANGE.1
    );
    let mut agent = client(2, "one");
    let asked = refusal(&registry, &mut agent, crate::batch::RUN_BATCH, &steps);
    assert_eq!(asked, Some(codes::NEEDS_CONFIRMATION));
    let request = CallRequest::json(crate::CONFIRMATION_LIST, "{}");
    let CallTicket::Ready(listed) = registry.call(&mut interface(), request) else {
        return Err("the list answers at once".into());
    };
    let list = listed
        .result_as::<crate::ConfirmationList>()
        .ok_or("a list")?;
    let [only] = list.confirmations.as_slice() else {
        return Err("one request waits".into());
    };
    let args: serde_json::Value = serde_json::from_str(&only.args)?;
    assert_eq!(
        args["steps"][0]["args"],
        serde_json::json!({"label": "drag"})
    );
    Ok(())
}

/// A connection of an agent out of MCP (the link, HTTP, UTCP): its classes granted but `destroy`
/// and `external`, which wait for a person.
fn granted(number: u32) -> CallSource {
    let grants = [Effect::Control, Effect::Edit, Effect::Persist]
        .into_iter()
        .fold(Grants::NONE.grant(Effect::Observe), Grants::grant)
        .under_confirmation(Effect::Destroy)
        .under_confirmation(Effect::External);
    CallSource::new(
        number,
        CallOrigin::Link,
        grants,
        (AuthorKind::Agent, number),
        false,
    )
}

/// A call that forgets work not saved asks a person when there is some to lose, though its class is
/// granted, that of what destroys too: alone, by its name or in a batch. Nothing to lose, or nothing
/// forgotten, it passes as before; the window of the host, whose person answered her own question, is
/// asked nothing more; a caller refused the class `destroy` is refused. Faults posed: `admit_loss`
/// that asks nothing → the call runs, the work lost; the class `destroy` granted taken for an accord
/// → the same for a connection launched with it.
#[test]
fn work_not_saved_is_never_lost_without_a_person() -> Outcome {
    use crate::test_support::unsaved_work::scenes;
    let registry = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&scenes::SET)?;
        Ok(())
    })?;
    let _track = Track::open(&registry, TrackId::MAIN)?;
    let (open, keeps, forgets) = (
        "session.scene.open",
        r#"{"discard":false}"#,
        r#"{"discard":true}"#,
    );
    let named = format!(r#"{{"name":"{open}","args":{forgets}}}"#);
    let batch = format!(r#"{{"steps":[{{"name":"{open}","args":{forgets}}}]}}"#);
    let ways = [
        (open, forgets),
        (crate::batch::CALL_BY_NAME, named.as_str()),
        (crate::batch::RUN_BATCH, batch.as_str()),
    ];
    let mut agent = granted(2);
    for (name, args) in ways {
        let passed = refusal(&registry, &mut agent, name, args);
        assert_eq!(passed, None, "nothing to lose: {name}");
    }
    registry.say_unsaved_work(true);
    for (name, args) in ways {
        let asked = refusal(&registry, &mut agent, name, args);
        assert_eq!(asked, Some(codes::NEEDS_CONFIRMATION), "{name}");
    }
    assert_eq!(refusal(&registry, &mut agent, open, keeps), None);
    let dry = CallRequest {
        dry_run: true,
        ..CallRequest::json(open, forgets)
    };
    let planned = registry.call(&mut agent, dry);
    let asked = matches!(planned, CallTicket::Ready(answer) if answer.error_code().is_some());
    assert!(!asked, "a dry run loses nothing");
    let mut trusted = granted(3);
    trusted.set_grants(trusted.grants().grant(Effect::Destroy));
    let asked = refusal(&registry, &mut trusted, open, forgets);
    assert_eq!(asked, Some(codes::NEEDS_CONFIRMATION), "never in advance");
    let mut window = crate::test_support::local_person(true);
    assert_eq!(refusal(&registry, &mut window, open, forgets), None);
    let mut kept = granted(4);
    kept.set_grants(Grants::NONE.grant(Effect::Control));
    let refused = refusal(&registry, &mut kept, open, forgets);
    assert_eq!(refused, Some(codes::PERMISSION_DENIED));
    Ok(())
}

/// A line of a script that forgets work not saved waits for a person when its turn comes, though its
/// class is granted to the caller of the script: it runs once she accepts, with her accord, and never
/// when she refuses. Fault posed: `admit_loss` that asks nothing → nobody asked, the line played.
#[test]
fn a_line_of_a_script_waits_for_a_person_before_it_loses_work() -> Outcome {
    use crate::test_support::unsaved_work::scenes;
    const LINE: &str = r#"{"call":"session.scene.open","args":{"discard":true},"track":0}"#;
    const TURNS: usize = 8;
    for (answer, played) in [(CONFIRMATION_APPROVE, true), (CONFIRMATION_REJECT, false)] {
        let registry = registry_with(&settings(), host(true), |builder| {
            builder.add_set(&scenes::SET)?;
            Ok(())
        })?;
        let runner = held_jobs(&registry);
        let mut track = Track::open(&registry, TrackId::MAIN)?;
        registry.say_unsaved_work(true);
        let script = script_text(&[LINE]);
        let args = serde_json::json!({"script": script, "timing": "asap"}).to_string();
        let run = called_at_once(&registry, &mut granted(2), "script.run", &args)?;
        assert_eq!(run.status, crate::envelope::Status::Pending, "{run:?}");
        let early = run_until_answered(&registry, &runner, &mut track, run.invocation, TURNS);
        assert!(early.is_none(), "ended before her answer: {early:?}");
        let args = format!(r#"{{"token":"{}"}}"#, token(&registry)?);
        assert_eq!(refusal(&registry, &mut interface(), answer, &args), None);
        let report = run_until_answered(&registry, &runner, &mut track, run.invocation, TURNS);
        let report = report.ok_or("a report")?;
        let report = report.result_as::<crate::scripts::ScriptReport>();
        let lines = &report.ok_or("the lines")?.lines;
        let agreed = lines.iter().any(|line| line.contains(r#""may_lose":true"#));
        assert_eq!(agreed, played, "{lines:?}");
    }
    Ok(())
}
