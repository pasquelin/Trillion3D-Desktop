//! The command of the state of the host: what its loop did, and the counters of its server.

pub use set::SET as HOST_SET;

/// The state of the host without a track.
#[t3dd_command::command_result]
#[reflect(name = "engine.host_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostStatus {
    /// The service lots run.
    pub lots: u64,
    /// The lots that applied a change of a set of settings.
    pub changed_lots: u64,
    /// The times the loop slept, nothing to do, each counted once it woke to work.
    pub sleeps: u64,
    /// The wakes given by the journal: none of them runs a lot.
    pub journal_wakes: u64,
    /// The wakes given by the boundary of a program that holds the main track, for a due of the
    /// stop the loop asleep could not know: none of them runs a lot.
    pub due_wakes: u64,
    /// The drains of the journal the loop posted.
    pub drains_posted: u64,
    /// The wakes given by emitters of events on other threads: none of them runs a lot.
    pub event_wakes: u64,
    /// The passes of the sorter of events the loop made at rest, without a lot.
    pub event_sorts: u64,
    /// The times the registry called its wake, those that found it awake already included.
    pub wakes: u64,
    /// Whether the server of the host serves.
    pub serving: bool,
    /// The envelopes no call waited for (the end of a job already answered `pending`), left
    /// with the registry; 0 while no server is counted.
    pub unclaimed_envelopes: u64,
    /// The rounds of the router of the server.
    pub router_rounds: u64,
    /// The times the router fell asleep.
    pub router_sleeps: u64,
    /// The calls asleep until a place of the table of the answers is given back.
    pub calls_waiting_for_a_place: u64,
}

#[t3dd_command::command_set]
mod set {
    use std::sync::Weak;
    use std::sync::atomic::Ordering;

    use t3dd_command::{CommandError, NoArgs, ObserveCtx, published};

    use super::HostStatus;
    use crate::host::HostStateHandle;

    /// State of the host without a track: its loop and the counters of its server.
    ///
    /// Answers the service lots run, those that applied a change of settings, the times the
    /// loop slept and was woken, the times the journal woke it and the drains it posted, the
    /// times an emitter of events woke it and the passes of the sorter it made at rest,
    /// whether the server serves, and its counters: the envelopes
    /// no call waited for, the rounds and the sleeps of its router, the calls that wait for a
    /// place.
    #[command(
        name = "engine.host.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn host_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<HostStatus, CommandError> {
        let state = published::<HostStateHandle>(ctx.registry())
            .ok_or_else(|| {
                CommandError::new(
                    t3dd_command::codes::UNAVAILABLE,
                    t3dd_base::message!(
                        "this host has no loop without a track: its state is that of its conductor"
                    ),
                )
            })?
            .0
            .as_ref();
        let counted = state.server.get().and_then(Weak::upgrade);
        let (unclaimed_envelopes, router_rounds, router_sleeps, calls_waiting_for_a_place) =
            match counted.as_deref() {
                Some(server) => (
                    server.unclaimed_envelopes(),
                    server.router_rounds(),
                    server.router_sleeps(),
                    server.calls_waiting_for_a_place(),
                ),
                None => Default::default(),
            };
        Ok(HostStatus {
            lots: state.lots.load(Ordering::Acquire),
            changed_lots: state.changed_lots.load(Ordering::Acquire),
            sleeps: state.sleeps.load(Ordering::Acquire),
            journal_wakes: state.journal_wakes(),
            due_wakes: state.due_wakes(),
            drains_posted: state.drains_posted(),
            event_wakes: state.event_wakes(),
            event_sorts: state.event_sorts(),
            wakes: state.wakes.load(Ordering::Acquire),
            serving: state.serving.load(Ordering::Acquire),
            unclaimed_envelopes,
            router_rounds,
            router_sleeps,
            calls_waiting_for_a_place,
        })
    }
}
