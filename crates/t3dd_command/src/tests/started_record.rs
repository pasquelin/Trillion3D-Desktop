//! The record keeps the jobs started at the gate, and replays them in their place
//! (docs/design/commandes.md, amendment 94): one ring of starts per source, each start dated by
//! the cut it saw of the record of its track and of the global record; the export ranks each
//! start after what it saw, the end of a job as a line of end; the replay waits for that end.

use super::*;
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::record::{Script, ScriptLine};
use t3dd_base::test_support::Outcome;

/// A module `gi` of one global command, beside the module `demo`.
static GI_ONLY: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_SET],
    topics: &[],
};

/// A session on the main track, its global commands applied by node S2 on `lent`, the record of
/// the global commands kept across the lots.
struct Session {
    registry: Registry,
    main: Track,
    lent: TestWorld,
    waiting: VecDeque<Box<Envelope>>,
    record: Option<t3dd_collections::SequencedRing<crate::record::CallRecordEntry>>,
}

impl Session {
    fn new() -> Outcome<Self> {
        let registry = registry_with(&settings(), host(true), |builder| builder.add_set(&GI_ONLY))?;
        let main = Track::open(&registry, TrackId::MAIN)?;
        let lent = TestWorld::lent(&main.limits);
        let record = registry.open_global_record();
        Ok(Self {
            registry,
            main,
            lent,
            waiting: VecDeque::new(),
            record,
        })
    }

    /// Node S2 for the step the boundary played last.
    fn service(&mut self) {
        crate::boundary::apply_global_writes(
            &self.registry,
            crate::boundary::GlobalInput {
                lent: &mut self.lent,
                steps: &mut self.main.history,
                tick: TickIndex(self.main.tick),
                waiting: &mut self.waiting,
                ids: &mut self.main.commands.ids,
                record: self.record.as_mut(),
                budget: None,
            },
        );
    }

    /// A lot at rest: the boundary of the main track without a step, then node S2 at the same
    /// step; the answers given back.
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied"
    )]
    fn rest_lot(&mut self) -> Vec<Box<Envelope>> {
        self.main.lot_without_step(&self.registry);
        self.service();
        drain(&self.registry)
    }

    /// Calls `name` with `args`, queued for a boundary.
    fn queue(&self, source: &mut CallSource, name: &str, args: &str) -> Outcome {
        match self.registry.call(source, CallRequest::json(name, args)) {
            CallTicket::Queued(_) => Ok(()),
            CallTicket::Ready(envelope) => Err(format!("answered at once: {envelope:?}").into()),
        }
    }

    /// The script `source` exports of the main track.
    fn export(&self, source: &mut CallSource) -> Outcome<Script> {
        let text = self
            .registry
            .call(source, CallRequest::json("session.export_script", "{}"))
            .ready()
            .and_then(|envelope| {
                envelope
                    .result_as::<crate::scripts::ExportResult>()
                    .map(|result| result.script.clone())
            })
            .ok_or("a script")?;
        Ok(Script::parse(&text)?)
    }
}

/// The calls of `script`, by name and value.
fn calls_of(script: &Script) -> Vec<(String, String)> {
    script
        .lines
        .iter()
        .filter_map(|line| match line {
            ScriptLine::Call(call) => Some((call.name.clone(), call.args.clone())),
            _ => None,
        })
        .collect()
}

/// A call of `name` with the value `value`, as an export writes it.
fn call(name: &str, value: i64) -> (String, String) {
    (name.to_owned(), format!("{{\"value\":{value}}}"))
}

#[test]
fn a_rest_session_exports_global_and_track_calls_in_their_order() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    // At rest, one step for every lot: a write of the track, then a global command its pass
    // applies, then, at the next lot, another write of the track.
    session.queue(&mut source, "demo.set", "{\"value\":1}")?;
    session.queue(&mut source, "gi.set", "{\"value\":2}")?;
    let answers = session.rest_lot();
    assert!(answers.iter().all(|answer| answer.status == Status::Done));
    session.queue(&mut source, "demo.set", "{\"value\":3}")?;
    let answers = session.rest_lot();
    assert!(answers.iter().all(|answer| answer.status == Status::Done));
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [call("demo.set", 1), call("gi.set", 2), call("demo.set", 3)]
    );
    Ok(())
}
