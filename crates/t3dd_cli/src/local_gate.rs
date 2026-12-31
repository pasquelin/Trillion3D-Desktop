//! The gate of the tool's registry for one surface (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): a local source of the registry (`Registry::open_local_source`) with the scopes of
//! that surface, so that the gate of the registry judges every call of the surface — a call by
//! name, each step of a batch, each line of a script — by its own scopes, and answers
//! `needs_confirmation` for a class under confirmation. The registry has one way out for the
//! answers of the link and of MCP (`GateHost`); a local source has a queue of its own, as many
//! surfaces as places beside it.
//!
//! A surface holds up to `http.local_sources` sources, opened as calls come: a call takes a
//! source no other call holds, its lock held while the gate runs the call (a command answered at
//! once runs on the caller's thread, in `LocalSource::call`), never while it waits for an answer
//! queued for a boundary; so a slow call holds its own source only, and another call takes
//! another. Past the bound, a call waits for a source given back.
//!
//! A call answered at once goes back at once. A call queued for a boundary waits, asleep, until a
//! wake (of its source, or a source given back); then whoever looks first reads the queue of
//! every source no call holds and hands each answer to the call that waits for it, by its
//! invocation. An answer nobody waits for (the end of a job answered `pending` already) is kept by
//! the registry for `job.status` and let go here. A local source never holds a wait (`wait_ms` is
//! read 0): `job.wait` and `event.read` answer at once. Closed, a call that waits takes its answer
//! when it came already; every other, and every call that comes after, is answered
//! `link.interrupted`: never a silence.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_command::{
    AuthorKind, CONFIRMATION_APPROVE, CONFIRMATION_REJECT, CallOrigin, CallRequest, CallTicket,
    ClientSession, CommandError, Envelope, Grants, InvocationId, LocalSource, Registry,
    ServiceWaker, Status, codes,
};
use t3dd_mcp::{HostCall, McpHost};

/// What the calls that wait share with the wakes of the sources.
#[derive(Default)]
struct Shared {
    state: Mutex<WaitState>,
    told: Condvar,
}

impl Shared {
    /// Counts a wake and tells every call that waits; `by_the_registry` — an answer came to a
    /// source, or an event of a topic a source follows — tells the pause of the terminal too.
    fn wake(&self, by_the_registry: bool) {
        let mut state = self.state.locked();
        state.wakes = state.wakes.wrapping_add(1);
        if by_the_registry {
            state.registry_wakes = state.registry_wakes.wrapping_add(1);
        }
        drop(state);
        self.told.notify_all();
    }
}

/// The calls that wait, and what wakes them.
#[derive(Default)]
struct WaitState {
    /// Raised at each wake: a call that read it before looking sleeps only while it has not
    /// moved.
    wakes: u64,
    /// Raised at each wake of the registry alone (`WakeTheCalls`), never when a call gives its
    /// source back: what the pause of the terminal waits for ([`LocalGate::pause`]).
    registry_wakes: u64,
    /// The gate closes: no call is taken any more, the answers that came are still handed.
    closing: bool,
    /// The sources still to be closed once the gate closes: those a call holds, each closed by
    /// that call as it ends.
    sources_left: usize,
    /// The answer of each call that waits, once it came.
    awaited: HashMap<InvocationId, Option<Box<Envelope>>>,
}

impl WaitState {
    /// Closed, every source of it: every call that waits still is answered `link.interrupted`.
    fn closed(&self) -> bool {
        self.closing && self.sources_left == 0
    }
}

/// What the registry calls when an answer comes to a source.
struct WakeTheCalls(Arc<Shared>);

impl ServiceWaker for WakeTheCalls {
    fn wake(&self) {
        self.0.wake(true);
    }
}

/// The scopes of a surface as they are now: read at each call, so that a change of the settings
/// of the surface (`http.grants`, `http.confirm_classes`) takes effect at the next call.
pub(crate) type LiveGrants = Arc<dyn Fn() -> Grants + Send + Sync>;

/// One source of the gate; `None` once closed.
type Place = Arc<Mutex<Option<LocalSource>>>;

/// How the sources of a gate are opened.
struct Opening {
    origin: CallOrigin,
    grants: LiveGrants,
    author: (AuthorKind, u32),
}

/// The gate of the tool's registry for one surface, with the scopes of that surface.
pub(crate) struct LocalGate {
    registry: Arc<Registry>,
    opening: Opening,
    /// The most sources the gate opens.
    most: usize,
    /// Whether a call that starts a job is answered by the end of its job: a terminal, which
    /// waits for it; never a surface whose client asks `job.wait` itself.
    keeps_job_ends: bool,
    /// The sources opened.
    places: Mutex<Vec<Place>>,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for LocalGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalGate")
            .field("most", &self.most)
            .finish_non_exhaustive()
    }
}

impl LocalGate {
    /// Opens a gate of `registry` of `origin`, with the scopes `grants` gives at each call, made by
    /// `author`, of at most `most` sources (at least one), its first source opened now.
    ///
    /// # Errors
    ///
    /// Every place of a local source is taken (`command.local.sources_max`).
    pub(crate) fn open(
        registry: Arc<Registry>,
        origin: CallOrigin,
        grants: LiveGrants,
        author: (AuthorKind, u32),
        most: usize,
    ) -> Result<Self, CommandError> {
        let gate = Self {
            registry,
            opening: Opening {
                origin,
                grants,
                author,
            },
            most: most.max(1),
            keeps_job_ends: false,
            places: Mutex::new(Vec::new()),
            shared: Arc::new(Shared::default()),
        };
        let first = gate.open_source()?;
        gate.places.locked().push(first);
        Ok(gate)
    }

    /// The same gate, each call that starts a job answered by the end of its job, not by
    /// `pending`: a terminal, whose person waits for the end.
    #[must_use]
    pub(crate) fn keeping_job_ends(mut self) -> Self {
        self.keeps_job_ends = true;
        self
    }

    /// Whether `envelope` is the `pending` of a job whose end the caller of this gate waits for.
    fn waits_for_its_end(&self, envelope: &Envelope) -> bool {
        self.keeps_job_ends && envelope.status == Status::Pending && envelope.job.is_some()
    }

    /// A new source of the registry, of the opening of the gate.
    fn open_source(&self) -> Result<Place, CommandError> {
        let Opening {
            origin,
            ref grants,
            author,
        } = self.opening;
        let source = self.registry.open_local_source(
            origin,
            grants(),
            author,
            Box::new(WakeTheCalls(Arc::clone(&self.shared))),
        )?;
        Ok(Arc::new(Mutex::new(Some(source))))
    }

    /// `command.stop_wait_max_ms` of its registry: the longest a stop waits for who does not move.
    pub(crate) fn stop_wait_max(&self) -> Duration {
        self.registry.stop_wait_max()
    }

    /// Takes no call any more and closes each source, its place given back: here those no call
    /// holds, each other by the call that holds it, as it ends (`deposit`): never waits for a call.
    /// An answer that came to a source already goes to the call that waits for it, and every other
    /// call of that source is answered `link.interrupted` as it closes: none waits for a slow call
    /// of another source. Called again, it does nothing.
    pub(crate) fn close(&self) {
        // The mark raised under the lock of the list: no reader of the queues holds a source, and
        // no source is added to the list after it (`deposit`).
        let mut open = self.places.locked();
        let mut state = self.shared.state.locked();
        if std::mem::replace(&mut state.closing, true) {
            return;
        }
        state.sources_left = open.len();
        drop(state);
        let places = std::mem::take(&mut *open);
        drop(open);
        // Who waits for a source, or pauses, looks again.
        self.shared.told.notify_all();
        for place in places {
            self.close_place(&place);
        }
    }

    /// Closes the source of `place` when no call holds it, the gate closing. Why none is left
    /// open: a call gives its source back, then reads the mark of the closing, and closes it; the
    /// closing raises that mark, then tries the source. A try that failed came before the source
    /// was given back, so the call reads the mark raised.
    fn close_place(&self, place: &Place) {
        // Closed once its lock is given back.
        let source = place.try_locked().and_then(|mut held| held.take());
        if let Some(source) = source {
            self.close_source(source);
        }
    }

    /// Closes `source`, held by nobody else: its answers handed, each call of it that waits still
    /// answered `link.interrupted`, its place given back. The last one closes the gate.
    fn close_source(&self, mut source: LocalSource) {
        let _handed = self.hand_answers(&mut source);
        let mut state = self.shared.state.locked();
        for (invocation, answer) in &mut state.awaited {
            if invocation.source == source.id() && answer.is_none() {
                *answer = Some(Box::new(Envelope::link_interrupted(*invocation)));
            }
        }
        state.sources_left = state.sources_left.saturating_sub(1);
        drop(state);
        self.shared.told.notify_all();
        // A source of another registry cannot be: its place goes back at its drop all the same.
        let _closed = source.close(&self.registry);
    }

    /// Hands each answer in the queue of `source` to the call that waits for it. Whether one was
    /// handed.
    fn hand_answers(&self, source: &mut LocalSource) -> bool {
        let mut handed = false;
        while let Some(envelope) = source.next_answer(&self.registry) {
            let mut state = self.shared.state.locked();
            match state.awaited.get_mut(&envelope.invocation) {
                // The `pending` of a job whose end its caller waits for: the end comes after.
                Some(None) if self.waits_for_its_end(&envelope) => {
                    drop(state);
                    source.give_back(envelope);
                }
                Some(slot @ None) => {
                    *slot = Some(envelope);
                    handed = true;
                }
                // Nobody waits for it: the registry kept the end of a job already.
                _ => {
                    drop(state);
                    source.give_back(envelope);
                }
            }
        }
        handed
    }

    /// Reads the queue of each source no call holds, each answer handed to the call that waits for
    /// it. A source a call holds is read once it is given back, which wakes the calls that wait.
    fn read_the_queues(&self) {
        let mut handed = false;
        // The list held meanwhile: a gate that closes takes it once no reader holds a source.
        let places = self.places.locked();
        for place in places.iter() {
            let Some(mut held) = place.try_locked() else {
                continue;
            };
            let Some(source) = held.as_mut() else {
                continue;
            };
            handed |= self.hand_answers(source);
        }
        drop(places);
        if handed {
            self.shared.told.notify_all();
        }
    }

    /// `request` of the client `session` tells, given to the gate by a source no other call holds — one opened when every source
    /// is held and the bound allows —, its lock held for the call alone: its ticket, or `None`
    /// once the gate closes.
    ///
    /// # Errors
    ///
    /// No source could be opened and none is open (`command.local.sources_max`).
    fn deposit(
        &self,
        request: CallRequest<'_>,
        session: Option<&ClientSession>,
    ) -> Result<Option<CallTicket>, CommandError> {
        let mut request = Some(request);
        loop {
            let seen = {
                let state = self.shared.state.locked();
                if state.closing {
                    return Ok(None);
                }
                state.wakes
            };
            let places = self.places.locked().clone();
            for place in &places {
                let Some(mut held) = place.try_locked() else {
                    continue;
                };
                // The request taken once a source is there: a place closed meanwhile holds none.
                let Some(source) = held.as_mut() else {
                    continue;
                };
                let Some(asked) = request.take() else {
                    continue;
                };
                // The scopes of the surface as they are now (one call of a function that reads a
                // copy of the settings).
                source.set_grants((self.opening.grants)());
                // Its client: the source serves another at the next call.
                source.set_session(session.cloned());
                let ticket = source.call(&self.registry, asked);
                match &ticket {
                    // Awaited before the source is given back: no reader of its queue misses it.
                    CallTicket::Queued(invocation) => {
                        self.shared.state.locked().awaited.insert(*invocation, None);
                    }
                    // The end of a job its caller waits for (`keeps_job_ends`): the same.
                    CallTicket::Ready(envelope) if self.waits_for_its_end(envelope) => {
                        self.shared
                            .state
                            .locked()
                            .awaited
                            .insert(envelope.invocation, None);
                    }
                    CallTicket::Ready(_) => {}
                }
                drop(held);
                // The gate closed meanwhile and left this source to this call.
                if self.shared.state.locked().closing {
                    self.close_place(place);
                }
                // A source given back: a call that waits for it, or for an answer in its queue,
                // looks again.
                self.shared.wake(false);
                return Ok(Some(ticket));
            }
            if places.len() < self.most {
                match self.open_source() {
                    Ok(place) => {
                        let mut open = self.places.locked();
                        // Closing since: the source goes, its place given back.
                        if self.shared.state.locked().closing {
                            return Ok(None);
                        }
                        open.push(place);
                        continue;
                    }
                    Err(refused) if places.is_empty() => return Err(refused),
                    // No place left in the registry: a source given back serves the call.
                    Err(_) => {}
                }
            }
            let mut state = self.shared.state.locked();
            while state.wakes == seen && !state.closing {
                state = self.shared.told.wait_locked(state);
            }
        }
    }

    /// One call through the gate, to its end: its envelope, or nothing for a call its client
    /// cancelled.
    fn answer(&self, call: &HostCall<'_>) -> Option<Box<Envelope>> {
        let cancelled = |call: &HostCall<'_>| {
            call.cancelled
                .is_some_and(|cancelled| cancelled.load(Ordering::Acquire))
        };
        if cancelled(call) {
            return None;
        }
        let interrupted = |invocation| Some(Box::new(Envelope::link_interrupted(invocation)));
        let invocation = match self.deposit(CallRequest::json(call.name, call.args), call.session) {
            // A job started, whose end the caller waits for: awaited at the deposit.
            Ok(Some(CallTicket::Ready(envelope))) if self.waits_for_its_end(&envelope) => {
                envelope.invocation
            }
            Ok(Some(CallTicket::Ready(envelope))) => return Some(envelope),
            Ok(Some(CallTicket::Queued(invocation))) => invocation,
            Ok(None) => return interrupted(InvocationId::NONE),
            Err(refused) => {
                let mut envelope = Envelope::link_interrupted(InvocationId::NONE);
                envelope.error = Some(refused);
                return Some(Box::new(envelope));
            }
        };
        self.wait_for(invocation, &|| cancelled(call))
    }

    /// The answer of `invocation`, awaited already (`WaitState::awaited`): read from the queues
    /// at each wake; `link.interrupted` once the gate is closed, nothing once `cancelled` says so.
    fn wait_for(
        &self,
        invocation: InvocationId,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<Box<Envelope>> {
        loop {
            let seen = self.shared.state.locked().wakes;
            self.read_the_queues();
            let mut state = self.shared.state.locked();
            loop {
                if let Some(Some(_)) = state.awaited.get(&invocation) {
                    return state.awaited.remove(&invocation).flatten();
                }
                if state.closed() {
                    state.awaited.remove(&invocation);
                    return Some(Box::new(Envelope::link_interrupted(invocation)));
                }
                if cancelled() {
                    state.awaited.remove(&invocation);
                    return None;
                }
                if state.wakes != seen {
                    break;
                }
                state = self.shared.told.wait_locked(state);
            }
        }
    }

    /// What the terminal reads before a call of `job.wait` or `event.read` to the tool's registry,
    /// which a local source answers at once, and gives to [`Self::pause`] after it: the count of
    /// the wakes of the registry, read first; then the queue of each source no call holds, so
    /// that the wake of each source is asked again (the registry wakes a local source once
    /// between two reads of its queue). A wake that comes after this read — the end of a job, an
    /// event of a topic a source follows — ends the pause that follows, however early it came.
    pub(crate) fn wakes_seen(&self) -> u64 {
        let seen = self.shared.state.locked().registry_wakes;
        self.read_the_queues();
        seen
    }

    /// Waits until the registry wakes a source of the gate after `seen` ([`Self::wakes_seen`],
    /// read before the call), `most` at most, or the gate closes: what the terminal waits for
    /// between two calls of `job.wait` or `event.read` to the tool's registry, so that it never
    /// calls again in a loop without a pause, and no wake is lost between the call and the
    /// pause. A source given back is no wake here: every call gives its own back.
    pub(crate) fn pause(&self, seen: u64, most: Duration) {
        let state = self.shared.state.locked();
        let _waited = self
            .shared
            .told
            .wait_timeout_while_locked(state, most, |state| {
                state.registry_wakes == seen && !state.closing
            });
    }

    /// One call whose confirmation, when the registry asks one (`needs_confirmation`), is decided
    /// by `decide` (a person at a terminal): `Some(true)` approves it, and the answer is the call's
    /// own, once it ran; `Some(false)` refuses it, and the answer is its cancellation; `None`
    /// leaves it, and the answer is `needs_confirmation` itself.
    pub(crate) fn call_confirmed(
        &self,
        call: &HostCall<'_>,
        decide: &dyn Fn(&serde_json::Value) -> Option<bool>,
    ) -> Vec<u8> {
        let Some(first) = self.answer(call) else {
            return Vec::new();
        };
        if first.error_code() != Some(codes::NEEDS_CONFIRMATION) {
            return self.written(&first);
        }
        let read = first.json_value(&self.registry);
        let token = token_of(&read).unwrap_or_default();
        let Some(approved) = decide(&read) else {
            return self.written(&first);
        };
        // Awaited before the decision is told: its answer comes to the source that asked.
        self.shared
            .state
            .locked()
            .awaited
            .insert(first.invocation, None);
        let (decision, args) = decision(approved, token);
        let told = self.answer(&HostCall::new(decision, &args));
        if told.as_ref().is_none_or(|told| told.error_code().is_some()) {
            self.shared.state.locked().awaited.remove(&first.invocation);
            return told.map_or_else(|| self.written(&first), |told| self.written(&told));
        }
        let answer = self.wait_for(first.invocation, &|| false);
        answer.map_or_else(Vec::new, |answer| self.written(&answer))
    }

    /// `envelope`, as JSON `t3dd.result.v1`.
    fn written(&self, envelope: &Envelope) -> Vec<u8> {
        let mut out = Vec::new();
        if envelope.write_json(&self.registry, &mut out).is_err() {
            out.clear();
        }
        out
    }
}

/// Fixed (format): the field of the token of a confirmation, in the details of the error of
/// `needs_confirmation` and in the arguments of the commands that settle it.
pub(crate) const TOKEN_FIELD: &str = "token";
/// Fixed (format): the fields of an envelope written that hold the details of its error.
pub(crate) const ERROR_FIELD: &str = "error";
/// See [`ERROR_FIELD`].
pub(crate) const DETAILS_FIELD: &str = "details";

/// The token of the confirmation the answer `asked` (`needs_confirmation`) waits for.
pub(crate) fn token_of(asked: &serde_json::Value) -> Option<&str> {
    asked[ERROR_FIELD][DETAILS_FIELD][TOKEN_FIELD].as_str()
}

/// The command that gives the decision of a person on the confirmation `token`, and its arguments.
pub(crate) fn decision(approved: bool, token: &str) -> (&'static str, String) {
    let command = if approved {
        CONFIRMATION_APPROVE
    } else {
        CONFIRMATION_REJECT
    };
    let args = serde_json::json!({ TOKEN_FIELD: token }).to_string();
    (command, args)
}

/// A gate shared by the tool (its gate of the registry, or the gate of a surface), as what serves a
/// surface holds it.
pub(crate) struct SharedGate<T>(pub(crate) Arc<T>);

impl<T: McpHost> McpHost for SharedGate<T> {
    fn generation(&self) -> u64 {
        self.0.generation()
    }
    fn catalog(&self) -> Vec<u8> {
        self.0.catalog()
    }
    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.0.call(call)
    }
    fn call_value(&self, call: &HostCall<'_>) -> serde_json::Value {
        self.0.call_value(call)
    }
    fn call_cancelled(&self, cancelled: &AtomicBool) {
        self.0.call_cancelled(cancelled);
    }
}

impl Drop for LocalGate {
    fn drop(&mut self) {
        self.close();
    }
}

impl McpHost for LocalGate {
    fn generation(&self) -> u64 {
        self.registry.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.registry.catalog().full.clone()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.answer(call)
            .map_or_else(Vec::new, |envelope| self.written(&envelope))
    }

    fn call_value(&self, call: &HostCall<'_>) -> serde_json::Value {
        self.answer(call)
            .map_or(serde_json::Value::Null, |envelope| {
                envelope.json_value(&self.registry)
            })
    }

    /// A call that waits reads its flag at its next look: every call that waits looks again.
    fn call_cancelled(&self, _cancelled: &AtomicBool) {
        self.shared.told.notify_all();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_command::test_support::surface_modules::registry;

    use super::*;
    use t3dd_command::{CALL_BY_NAME, COMMAND_LIST, EventSorter, TopicId};

    /// A registry of the core set alone, its sorter of events, and its topic `job.finished`:
    /// the trials of the local gate and of the entry that wait on a wake of the registry.
    pub(crate) fn core_registry_and_finished() -> Outcome<(Arc<Registry>, EventSorter, TopicId)> {
        let registry = Arc::new(t3dd_command::test_support::test_registry(
            &[&t3dd_command::CORE_SET],
            Vec::new(),
        )?);
        let sorter = registry.event_sorter().ok_or("the sorter")?;
        let topic = registry.topic("job.finished").ok_or("the topic")?;
        Ok((registry, sorter, topic))
    }

    /// The status and the code of the error of an envelope written.
    fn read(written: &[u8]) -> (String, String) {
        let value: serde_json::Value = serde_json::from_slice(written).unwrap_or_default();
        (
            value["status"].as_str().unwrap_or_default().to_owned(),
            value["error"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        )
    }

    /// A surface of a narrow scope is judged by the gate of the registry, a call by name too: a
    /// command of a class not granted is refused, one under confirmation asks for a person
    /// (C2, C3).
    #[test]
    fn the_scopes_of_a_surface_are_judged_by_the_gate() -> Outcome {
        let registry = Arc::new(registry(&[], None)?);
        let read_only = Grants::NONE
            .grant(t3dd_command::Effect::Observe)
            .under_confirmation(t3dd_command::Effect::Control);
        let gate = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Link,
            Arc::new(move || read_only),
            (AuthorKind::Agent, 1),
            1,
        )?;
        let listed = gate.call(&HostCall::new(COMMAND_LIST, "{}"));
        assert_eq!(
            read(&listed).0,
            "done",
            "{}",
            String::from_utf8_lossy(&listed)
        );
        // `gesture.open` is of the class `control`, under confirmation here: reached by a call by
        // name, it asks for a person all the same.
        let nested = gate.call(&HostCall::new(
            CALL_BY_NAME,
            r#"{"name":"gesture.open","args":{"label":"drag"}}"#,
        ));
        assert_eq!(
            read(&nested).1,
            "command.needs_confirmation",
            "{}",
            String::from_utf8_lossy(&nested)
        );
        let edit_only = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Link,
            Arc::new(|| Grants::NONE.grant(t3dd_command::Effect::Observe)),
            (AuthorKind::Agent, 2),
            1,
        )?;
        let refused = edit_only.call(&HostCall::new("gesture.open", r#"{"label":"drag"}"#));
        assert_eq!(
            read(&refused).1,
            "command.permission_denied",
            "{}",
            String::from_utf8_lossy(&refused)
        );
        gate.close();
        let after = gate.call(&HostCall::new(COMMAND_LIST, "{}"));
        assert_eq!(read(&after).1, "link.interrupted");
        Ok(())
    }

    /// A command of the tests that holds its caller's thread until the test lets it go.
    #[t3dd_command::command_set]
    mod slow_commands {
        use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

        /// Hold the caller until the test lets it go.
        #[command(name = "session.slow.get", effect = observe, phase = immediate, scope = global,
                  example(args = "{}"))]
        fn slow_get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            t3dd_base::test_support::held_until(&super::HELD);
            Ok(NoResult::default())
        }

        /// Hold the caller until the test of the closing lets it go.
        #[command(name = "session.slower.get", effect = observe, phase = immediate, scope = global,
                  example(args = "{}"))]
        fn slower_get(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
            t3dd_base::test_support::held_until(&super::HELD_AT_THE_CLOSE);
            Ok(NoResult::default())
        }
    }

    /// Whether `session.slow.get` lets its caller go.
    static HELD: AtomicBool = AtomicBool::new(false);
    /// Whether `session.slower.get` lets its caller go.
    static HELD_AT_THE_CLOSE: AtomicBool = AtomicBool::new(false);

    /// A slow call holds its own source only: another call of the same surface takes another and
    /// is answered meanwhile (the calls of HTTP pass at once, not one by one).
    #[test]
    fn a_slow_call_does_not_hold_another() -> Outcome {
        let registry = Arc::new(t3dd_command::test_support::test_registry(
            &[&t3dd_command::CORE_SET, &slow_commands::SET],
            Vec::new(),
        )?);
        let gate = Arc::new(LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Link,
            Arc::new(|| Grants::NONE.grant(t3dd_command::Effect::Observe)),
            (AuthorKind::Agent, 1),
            2,
        )?);
        let slow = Arc::clone(&gate);
        let free = t3dd_base::test_support::Lift::releasing(&HELD);
        let holding =
            std::thread::spawn(move || slow.call(&HostCall::new("session.slow.get", "{}")));
        let (told, answered) = std::sync::mpsc::channel();
        let other = Arc::clone(&gate);
        let _listing = std::thread::spawn(move || {
            let _sent = told.send(other.call(&HostCall::new(COMMAND_LIST, "{}")));
        });
        let listed = answered.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        drop(free);
        let held = holding.join().map_err(|_| "the slow call fell")?;
        assert_eq!(read(&listed?).0, "done");
        assert_eq!(read(&held).0, "done", "{}", String::from_utf8_lossy(&held));
        Ok(())
    }

    /// A person at the terminal answers the confirmation of a call of the class `destroy`: no one
    /// to ask, the answer is `needs_confirmation` itself (status 3); approved, the call runs and
    /// its own answer comes; refused, its cancellation (§3.9.2).
    #[test]
    fn a_confirmation_is_answered_by_the_person_at_the_terminal() -> Outcome {
        let registry = Arc::new(registry(&["archive"], None)?);
        let person = Grants::interface();
        let gate = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Local,
            Arc::new(move || person),
            (AuthorKind::Person, 0),
            1,
        )?;
        let call = HostCall::new("archive.destroy", "{}");
        let left = gate.call_confirmed(&call, &|_| None);
        assert_eq!(read(&left).1, "command.needs_confirmation");
        assert_eq!(
            crate::terminal::envelope_status(&left),
            t3dd_base::exit_status::REFUSED
        );
        let approved = gate.call_confirmed(&call, &|_| Some(true));
        assert_ne!(
            read(&approved).1,
            "command.needs_confirmation",
            "{}",
            String::from_utf8_lossy(&approved)
        );
        // The call's own answer: dispatched to its track, which this registry of the tests never
        // opens.
        assert_eq!(
            read(&approved).1,
            "command.not_found",
            "{}",
            String::from_utf8_lossy(&approved)
        );
        let refused = gate.call_confirmed(&call, &|_| Some(false));
        assert_eq!(
            read(&refused).0,
            "failed",
            "{}",
            String::from_utf8_lossy(&refused)
        );
        assert_ne!(read(&refused).1, "command.needs_confirmation");
        Ok(())
    }

    /// An answer that came to a source and that nobody read yet is handed to the call that waits
    /// for it when the gate closes: never `link.interrupted` in its place. Fault posed: the
    /// sources closed without reading their queues → `link.interrupted`.
    #[test]
    fn an_answer_that_came_is_handed_when_the_gate_closes() -> Outcome {
        let registry = Arc::new(registry(&["archive"], None)?);
        let gate = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Local,
            Arc::new(Grants::interface),
            (AuthorKind::Person, 0),
            1,
        )?;
        let first = gate
            .answer(&HostCall::new("archive.destroy", "{}"))
            .ok_or("an answer")?;
        let asked = first.json_value(&registry);
        let token = asked[ERROR_FIELD][DETAILS_FIELD][TOKEN_FIELD]
            .as_str()
            .ok_or("a token")?;
        gate.shared
            .state
            .locked()
            .awaited
            .insert(first.invocation, None);
        // Refused: the cancellation of the call comes to the queue of its source, not read yet.
        let args = serde_json::json!({ TOKEN_FIELD: token }).to_string();
        let _told = gate.answer(&HostCall::new(CONFIRMATION_REJECT, &args));
        gate.close();
        let answer = gate
            .wait_for(first.invocation, &|| false)
            .ok_or("an answer")?;
        assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
        Ok(())
    }

    /// A slow call that holds its source never holds the end of a call of another source when the
    /// gate closes. Fault posed: the calls told once every source is closed → the call waits for
    /// the slow one.
    #[test]
    fn a_slow_call_does_not_hold_the_end_of_another() -> Outcome {
        let registry = Arc::new(registry(&["archive"], None)?);
        let gate = Arc::new(LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Local,
            Arc::new(Grants::interface),
            (AuthorKind::Person, 0),
            2,
        )?);
        // The first source held, as by a slow call: the next call takes another.
        let slow = Arc::clone(&gate.places.locked()[0]);
        let held = slow.locked();
        let asked = gate
            .answer(&HostCall::new("archive.destroy", "{}"))
            .ok_or("an answer")?
            .invocation;
        gate.shared.state.locked().awaited.insert(asked, None);
        let (told, answered) = std::sync::mpsc::channel();
        let waiting = Arc::clone(&gate);
        let waits = std::thread::spawn(move || {
            let answer = waiting.wait_for(asked, &|| false);
            let _told = told.send(answer.and_then(|answer| answer.error_code()));
        });
        let closing = Arc::clone(&gate);
        let closes = std::thread::spawn(move || closing.close());
        let answer = answered.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        drop(held);
        assert!(closes.join().is_ok() && waits.join().is_ok());
        assert_eq!(answer?, Some(codes::LINK_INTERRUPTED));
        Ok(())
    }

    /// The closing never waits for the call that holds a source: that call closes it as it ends,
    /// and is answered its own answer. Faults posed: the closing takes the source once it is free
    /// → it does not end before the call; the call leaves its source → the gate never closes.
    #[test]
    fn the_closing_never_waits_for_a_slow_call() -> Outcome {
        use t3dd_base::test_support::{Lift, TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
        let registry = Arc::new(t3dd_command::test_support::test_registry(
            &[&t3dd_command::CORE_SET, &slow_commands::SET],
            Vec::new(),
        )?);
        let gate = Arc::new(LocalGate::open(
            registry,
            CallOrigin::Link,
            Arc::new(|| Grants::NONE.grant(t3dd_command::Effect::Observe)),
            (AuthorKind::Agent, 1),
            1,
        )?);
        let place = Arc::clone(&gate.places.locked()[0]);
        let slow = Arc::clone(&gate);
        let free = Lift::releasing(&HELD_AT_THE_CLOSE);
        let holding =
            std::thread::spawn(move || slow.call(&HostCall::new("session.slower.get", "{}")));
        let held = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            place.try_locked().is_none()
        });
        let (told, ended) = std::sync::mpsc::channel();
        let closing = Arc::clone(&gate);
        let closes = std::thread::spawn(move || {
            closing.close();
            let _told = told.send(());
        });
        let closed = ended.recv_timeout(TEST_WAIT_LIMIT);
        let left = place.try_locked().is_none();
        drop(free);
        let answer = holding.join().map_err(|_| "the slow call fell")?;
        assert!(closes.join().is_ok(), "the closing ends");
        assert!(held && left, "the call never held its source");
        assert!(closed.is_ok(), "the closing waited for the call");
        assert_eq!(read(&answer).0, "done");
        assert!(place.locked().is_none(), "the source is left open");
        assert!(gate.shared.state.locked().closed(), "the gate never closed");
        Ok(())
    }

    /// The pause of the terminal ends at a wake of the registry that came after the count was read
    /// before the call, even before the pause begins: none is lost; a source given back, which
    /// every call gives, ends no pause.
    #[test]
    fn a_wake_between_the_call_and_the_pause_is_not_lost() -> Outcome {
        use t3dd_base::test_support::TEST_WAIT_LIMIT;
        use t3dd_base::{TickIndex, TrackId};
        let (registry, mut sorter, topic) = core_registry_and_finished()?;
        let gate = LocalGate::open(
            Arc::clone(&registry),
            CallOrigin::Local,
            Arc::new(Grants::interface),
            (AuthorKind::Person, 0),
            1,
        )?;
        let followed = gate.call(&HostCall::new(
            t3dd_command::EVENT_SUBSCRIBE,
            r#"{"topics":["job.finished"]}"#,
        ));
        assert_eq!(
            read(&followed).0,
            "done",
            "{}",
            String::from_utf8_lossy(&followed)
        );
        // An event of the topic followed, sorted on a thread of its own: the registry wakes a
        // source from another thread than its reader's.
        let emit_and_sort = |sorter: &mut _| {
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    registry.emit(
                        topic,
                        TrackId::MAIN,
                        TickIndex(0),
                        InvocationId::NONE,
                        [0; 6],
                    );
                    registry.sort_events(sorter);
                });
            });
        };
        // A call that gives its source back, and nothing of the registry: the pause runs out.
        let seen = gate.wakes_seen();
        let _listed = gate.call(&HostCall::new(COMMAND_LIST, "{}"));
        let short = Duration::from_millis(20);
        let started = std::time::Instant::now();
        gate.pause(seen, short);
        assert!(
            started.elapsed() >= short,
            "a source given back ended the pause"
        );
        // An event sorted after the count was read, before the pause: the pause ends at once.
        let seen = gate.wakes_seen();
        emit_and_sort(&mut sorter);
        let started = std::time::Instant::now();
        gate.pause(seen, TEST_WAIT_LIMIT * 10);
        assert!(started.elapsed() < TEST_WAIT_LIMIT, "the wake was lost");
        // Its wake asked again by the next count: a second event ends the next pause too.
        let seen = gate.wakes_seen();
        emit_and_sort(&mut sorter);
        let started = std::time::Instant::now();
        gate.pause(seen, TEST_WAIT_LIMIT * 10);
        assert!(
            started.elapsed() < TEST_WAIT_LIMIT,
            "the second wake was lost"
        );
        Ok(())
    }
}
