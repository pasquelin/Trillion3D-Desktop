//! The gate of the tool's registry for one surface (docs/design/commandes.md §3.9.2; amendment 82
//! point 9): a local source of the registry (`Registry::open_local_source`) with the scopes of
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
//! read 0): `job.wait` and `event.read` answer at once. Closed, every call that waits and every
//! call that comes after is answered `link.interrupted`: never a silence.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};

use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallTicket, CommandError, Envelope, Grants, InvocationId,
    LocalSource, Registry, ServiceWaker,
};
use t3dd_mcp::{HostCall, McpHost};

use crate::commands::locked;

/// What the calls that wait share with the wakes of the sources.
#[derive(Default)]
struct Shared {
    state: Mutex<WaitState>,
    told: Condvar,
}

impl Shared {
    /// Counts a wake and tells every call that waits.
    fn wake(&self) {
        let mut state = locked(&self.state);
        state.wakes = state.wakes.wrapping_add(1);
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
    /// Closed: every call answered `link.interrupted`.
    closed: bool,
    /// The answer of each call that waits, once it came.
    awaited: HashMap<InvocationId, Option<Box<Envelope>>>,
}

/// What the registry calls when an answer comes to a source.
struct WakeTheCalls(Arc<Shared>);

impl ServiceWaker for WakeTheCalls {
    fn wake(&self) {
        self.0.wake();
    }
}

/// One source of the gate; `None` once closed.
type Place = Arc<Mutex<Option<LocalSource>>>;

/// How the sources of a gate are opened.
#[derive(Clone, Copy)]
struct Opening {
    origin: CallOrigin,
    grants: Grants,
    author: (AuthorKind, u32),
}

/// The gate of the tool's registry for one surface, with the scopes of that surface.
pub(crate) struct LocalGate {
    registry: Arc<Registry>,
    opening: Opening,
    /// The most sources the gate opens.
    most: usize,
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

/// The lock of `place` when no call holds it.
fn try_take(place: &Place) -> Option<MutexGuard<'_, Option<LocalSource>>> {
    match place.try_lock() {
        Ok(held) => Some(held),
        Err(TryLockError::Poisoned(fallen)) => Some(fallen.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

impl LocalGate {
    /// Opens a gate of `registry` of `origin`, with the scopes `grants`, made by `author`, of at
    /// most `most` sources (at least one), its first source opened now.
    ///
    /// # Errors
    ///
    /// Every place of a local source is taken (`command.local.sources_max`).
    pub(crate) fn open(
        registry: Arc<Registry>,
        origin: CallOrigin,
        grants: Grants,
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
            places: Mutex::new(Vec::new()),
            shared: Arc::new(Shared::default()),
        };
        let first = gate.open_source()?;
        locked(&gate.places).push(first);
        Ok(gate)
    }

    /// A new source of the registry, of the opening of the gate.
    fn open_source(&self) -> Result<Place, CommandError> {
        let Opening {
            origin,
            grants,
            author,
        } = self.opening;
        let source = self.registry.open_local_source(
            origin,
            grants,
            author,
            Box::new(WakeTheCalls(Arc::clone(&self.shared))),
        )?;
        Ok(Arc::new(Mutex::new(Some(source))))
    }

    /// Answers every call that waits, and every call that comes after, `link.interrupted`; each
    /// source is closed and its place given back, once the call that holds it ends. Called again,
    /// it does nothing.
    pub(crate) fn close(&self) {
        locked(&self.shared.state).closed = true;
        self.shared.told.notify_all();
        let places = std::mem::take(&mut *locked(&self.places));
        for place in places {
            if let Some(source) = locked(&place).take() {
                // A source of another registry cannot be: its place goes back at its drop all the
                // same.
                let _closed = source.close(&self.registry);
            }
        }
    }

    /// Reads the queue of each source no call holds, each answer handed to the call that waits for
    /// it. A source a call holds is read once it is given back, which wakes the calls that wait.
    fn read_the_queues(&self) {
        let places = locked(&self.places).clone();
        let mut handed = false;
        for place in &places {
            let Some(mut held) = try_take(place) else {
                continue;
            };
            let Some(source) = held.as_mut() else {
                continue;
            };
            while let Some(envelope) = source.next_answer(&self.registry) {
                let mut state = locked(&self.shared.state);
                match state.awaited.get_mut(&envelope.invocation) {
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
        }
        if handed {
            self.shared.told.notify_all();
        }
    }

    /// `request` given to the gate by a source no other call holds — one opened when every source
    /// is held and the bound allows —, its lock held for the call alone: its ticket, or `None`
    /// once the gate is closed.
    ///
    /// # Errors
    ///
    /// No source could be opened and none is open (`command.local.sources_max`).
    fn deposit(&self, request: CallRequest<'_>) -> Result<Option<CallTicket>, CommandError> {
        let mut request = Some(request);
        loop {
            let seen = {
                let state = locked(&self.shared.state);
                if state.closed {
                    return Ok(None);
                }
                state.wakes
            };
            let places = locked(&self.places).clone();
            for place in &places {
                let Some(mut held) = try_take(place) else {
                    continue;
                };
                let (Some(source), Some(asked)) = (held.as_mut(), request.take()) else {
                    continue;
                };
                let ticket = source.call(&self.registry, asked);
                if let CallTicket::Queued(invocation) = &ticket {
                    // Awaited before the source is given back: no reader of its queue misses it.
                    locked(&self.shared.state).awaited.insert(*invocation, None);
                }
                drop(held);
                // A source given back: a call that waits for it, or for an answer in its queue,
                // looks again.
                self.shared.wake();
                return Ok(Some(ticket));
            }
            if places.len() < self.most {
                match self.open_source() {
                    Ok(place) => {
                        locked(&self.places).push(place);
                        continue;
                    }
                    Err(refused) if places.is_empty() => return Err(refused),
                    // No place left in the registry: a source given back serves the call.
                    Err(_) => {}
                }
            }
            let mut state = locked(&self.shared.state);
            while state.wakes == seen && !state.closed {
                state = self
                    .shared
                    .told
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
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
        let invocation = match self.deposit(CallRequest::json(call.name, call.args)) {
            Ok(Some(CallTicket::Ready(envelope))) => return Some(envelope),
            Ok(Some(CallTicket::Queued(invocation))) => invocation,
            Ok(None) => return interrupted(InvocationId::NONE),
            Err(refused) => {
                let mut envelope = Envelope::link_interrupted(InvocationId::NONE);
                envelope.error = Some(refused);
                return Some(Box::new(envelope));
            }
        };
        loop {
            let seen = locked(&self.shared.state).wakes;
            self.read_the_queues();
            let mut state = locked(&self.shared.state);
            loop {
                if let Some(Some(_)) = state.awaited.get(&invocation) {
                    return state.awaited.remove(&invocation).flatten();
                }
                if state.closed {
                    state.awaited.remove(&invocation);
                    return interrupted(invocation);
                }
                if cancelled(call) {
                    state.awaited.remove(&invocation);
                    return None;
                }
                if state.wakes != seen {
                    break;
                }
                state = self
                    .shared
                    .told
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        }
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
        let Some(envelope) = self.answer(call) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if envelope.write_json(&self.registry, &mut out).is_err() {
            out.clear();
        }
        out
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
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_command::test_support::surface_modules::registry;

    use super::*;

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
            read_only,
            (AuthorKind::Agent, 1),
            1,
        )?;
        let listed = gate.call(&HostCall::new("command.list", "{}"));
        assert_eq!(
            read(&listed).0,
            "done",
            "{}",
            String::from_utf8_lossy(&listed)
        );
        // `gesture.open` is of the class `control`, under confirmation here: reached by a call by
        // name, it asks for a person all the same.
        let nested = gate.call(&HostCall::new(
            "command.call",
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
            Grants::NONE.grant(t3dd_command::Effect::Observe),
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
        let after = gate.call(&HostCall::new("command.list", "{}"));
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
            let (held, told) = &super::HELD;
            let mut free = super::locked(held);
            while !*free {
                free = told
                    .wait(free)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            Ok(NoResult::default())
        }
    }

    /// Whether the command of the tests lets its caller go.
    static HELD: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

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
            Grants::NONE.grant(t3dd_command::Effect::Observe),
            (AuthorKind::Agent, 1),
            2,
        )?);
        let slow = Arc::clone(&gate);
        let holding =
            std::thread::spawn(move || slow.call(&HostCall::new("session.slow.get", "{}")));
        let (told, answered) = std::sync::mpsc::channel();
        let other = Arc::clone(&gate);
        let _listing = std::thread::spawn(move || {
            let _sent = told.send(other.call(&HostCall::new("command.list", "{}")));
        });
        let listed = answered.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        *locked(&HELD.0) = true;
        HELD.1.notify_all();
        let held = holding.join().map_err(|_| "the slow call fell")?;
        assert_eq!(read(&listed?).0, "done");
        assert_eq!(read(&held).0, "done", "{}", String::from_utf8_lossy(&held));
        Ok(())
    }
}
