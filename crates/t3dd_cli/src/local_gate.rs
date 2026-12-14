//! The gate of the tool's registry for one surface (docs/design/commandes.md §3.9.2; amendment 82
//! point 9): a local source of the registry (`Registry::open_local_source`) with the scopes of
//! that surface, so that the gate of the registry judges every call of the surface — a call by
//! name, each step of a batch, each line of a script — by its own scopes, and answers
//! `needs_confirmation` for a class under confirmation. The registry has one way out for the
//! answers of the link and of MCP (`GateHost`); a local source has a queue of its own, as many
//! surfaces as places beside it.
//!
//! A call answered at once goes back at once. A call queued for a boundary waits, asleep, until
//! the wake of its source; then whoever looks first reads the queue of the source and hands each
//! answer to the call that waits for it, by its invocation. An answer nobody waits for (the end
//! of a job answered `pending` already) is kept by the registry for `job.status` and let go
//! here. A local source never holds a wait (`wait_ms` is read 0): `job.wait` and `event.read`
//! answer at once. Closed, every call that waits and every call that comes after is answered
//! `link.interrupted`: never a silence.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallTicket, CommandError, Envelope, Grants, InvocationId,
    LocalSource, Registry, ServiceWaker,
};
use t3dd_mcp::{HostCall, McpHost};

use crate::commands::locked;

/// What the calls that wait share with the wake of the source.
#[derive(Default)]
struct Shared {
    state: Mutex<WaitState>,
    told: Condvar,
}

/// The calls that wait, and what wakes them.
#[derive(Default)]
struct WaitState {
    /// Raised at each wake of the source: a call that read it before looking at the queue sleeps
    /// only while it has not moved.
    wakes: u64,
    /// Closed: every call answered `link.interrupted`.
    closed: bool,
    /// The answer of each call that waits, once it came.
    awaited: HashMap<InvocationId, Option<Box<Envelope>>>,
}

/// What the registry calls when an answer comes to the source.
struct WakeTheCalls(Arc<Shared>);

impl ServiceWaker for WakeTheCalls {
    fn wake(&self) {
        let mut state = locked(&self.0.state);
        state.wakes = state.wakes.wrapping_add(1);
        drop(state);
        self.0.told.notify_all();
    }
}

/// The gate of the tool's registry for one surface, with the scopes of that surface.
pub(crate) struct LocalGate {
    registry: Arc<Registry>,
    /// The source; `None` once closed.
    source: Mutex<Option<LocalSource>>,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for LocalGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalGate").finish_non_exhaustive()
    }
}

impl LocalGate {
    /// Opens a local source of `registry` of `origin`, with the scopes `grants`, made by `author`.
    ///
    /// # Errors
    ///
    /// Every place of a local source is taken (`command.local.sources_max`).
    pub(crate) fn open(
        registry: Arc<Registry>,
        origin: CallOrigin,
        grants: Grants,
        author: (AuthorKind, u32),
    ) -> Result<Self, CommandError> {
        let shared = Arc::new(Shared::default());
        let source = registry.open_local_source(
            origin,
            grants,
            author,
            Box::new(WakeTheCalls(Arc::clone(&shared))),
        )?;
        Ok(Self {
            registry,
            source: Mutex::new(Some(source)),
            shared,
        })
    }

    /// Answers every call that waits, and every call that comes after, `link.interrupted`; the
    /// source is closed and its place given back. Called again, it does nothing.
    pub(crate) fn close(&self) {
        let mut state = locked(&self.shared.state);
        state.closed = true;
        drop(state);
        self.shared.told.notify_all();
        if let Some(source) = locked(&self.source).take() {
            // A source of another registry cannot be: its place goes back at its drop all the
            // same.
            let _closed = source.close(&self.registry);
        }
    }

    /// Reads the queue of the source, each answer handed to the call that waits for it.
    fn read_the_queue(&self) {
        let mut held = locked(&self.source);
        let Some(source) = held.as_mut() else {
            return;
        };
        let mut handed = false;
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
        drop(held);
        if handed {
            self.shared.told.notify_all();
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
        let invocation = {
            let mut held = locked(&self.source);
            let Some(source) = held.as_mut() else {
                return Some(Box::new(Envelope::link_interrupted(InvocationId::NONE)));
            };
            match source.call(&self.registry, CallRequest::json(call.name, call.args)) {
                CallTicket::Ready(envelope) => return Some(envelope),
                // Awaited before the source is given back: no reader of the queue misses it.
                CallTicket::Queued(invocation) => {
                    locked(&self.shared.state).awaited.insert(invocation, None);
                    invocation
                }
            }
        };
        loop {
            let seen = locked(&self.shared.state).wakes;
            self.read_the_queue();
            let mut state = locked(&self.shared.state);
            loop {
                if let Some(Some(_)) = state.awaited.get(&invocation) {
                    return state.awaited.remove(&invocation).flatten();
                }
                if state.closed {
                    state.awaited.remove(&invocation);
                    return Some(Box::new(Envelope::link_interrupted(invocation)));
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
}
