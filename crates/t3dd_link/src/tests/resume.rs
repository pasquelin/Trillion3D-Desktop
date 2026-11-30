//! A call that writes is called again with its key after a cut, and never applies twice: the
//! answer that comes after the source was taken back is kept under its key. Each call of
//! `probe.text.run` is a job the test holds, so that the count of jobs given is the count of
//! calls applied.

use super::*;

/// Fixed (structure): the key of request of the call of these tests.
const KEY: &str = "k-resume";

/// Fixed (structure): how long a call of these tests waits for its job: past every deadline
/// the clock of a test reaches, so that its answer is the end of its job.
const WAITS_FOR_ITS_JOB_MS: u32 = 60_000;

/// Fixed (structure): the length of an answer far larger than the buffers of a connection.
const LARGER_THAN_THE_BUFFERS: u32 = 1 << 20;

/// Writes after `out` the call `id` of `probe.text.run` with the key of these tests.
fn push_keyed(out: &mut Vec<u8>, id: u64) {
    push_call_with(out, id, "probe.text.run", r#"{"bytes":1}"#, |call| {
        call.request_key = Some(KEY.to_owned());
        call.wait_ms = WAITS_FOR_ITS_JOB_MS;
    });
}

#[test]
fn a_call_again_after_a_resume_finds_the_answer_that_came_late() -> Outcome {
    let settings = LinkSettings {
        write_timeout_ms: 10,
        socket_buffer_bytes: crate::SOCKET_BUFFER_LEAST,
        ..LinkSettings::default()
    };
    let unread = Duration::from_millis(u64::from(settings.write_timeout_ms));
    let (registry, jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(Arc::clone(&registry), settings)?;
    let start = Instant::now();
    // A call held by its job, its answer to come; then an answer the client never reads, which
    // cuts it.
    let mut first = stepped.raw()?;
    let mut messages = hello(&stepped.token);
    push_keyed(&mut messages, 1);
    push_call(
        &mut messages,
        2,
        "probe.text.get",
        &format!(r#"{{"bytes":{LARGER_THAN_THE_BUFFERS}}}"#),
    );
    send_raw(&mut first, &messages)?;
    stepped.turn_until(start, |endpoint| {
        endpoint.next_timeout(start) == Some(unread)
    })?;
    assert_eq!(jobs.given(), 1);
    stepped.turn_now(start + unread)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (1, 0));
    let (source, _) = welcomed(&mut first)?;
    // A new connection takes the source back; then the answer of the job comes.
    let mut back = stepped.raw()?;
    send_raw(&mut back, &hello_resuming(&stepped.token, source))?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == 1)?;
    assert_eq!(welcomed(&mut back)?, (source, true));
    jobs.finish(&registry);
    stepped.turn_now(start)?;
    // Called again with its key: the answer kept, never a second job.
    let mut again = Vec::new();
    push_keyed(&mut again, 3);
    send_raw(&mut back, &again)?;
    stepped.turn_until(start, |_| readable(&back) || jobs.given() > 1)?;
    assert_eq!(jobs.given(), 1);
    match wire::read_to_client(&read_raw(&mut back)?)? {
        ToClient::Answer { id: 3, envelope } => {
            assert!(text(envelope)?.contains("\"status\":\"done\""));
        }
        other => return Err(format!("{other:?}").into()),
    }
    assert_eq!(stepped.endpoint.handle().status().unclaimed, 0);
    Ok(())
}
