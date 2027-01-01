//! The worlds a call needs besides the world of its track (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
//! §3.15): a global control command that declares `lends_tracks`, its tracks checked at its
//! acceptance, served at node S2 once the lot lends their worlds, waiting apart from the global
//! queue until then, never ahead of the stop of the host, and nothing read for any other call.

use super::*;
use crate::codes;
use crate::context::{LendRefusal, LentReads, LentWorlds};
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::registry::LENT_READS;

/// The arguments of `lt.move`: the track a value leaves, the track it joins.
#[crate::command_args]
#[reflect(name = "lt.move_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct MoveArgs {
    /// The track the value leaves.
    #[reflect(range(0..=crate::commands::TRACK_ARG_MAX))]
    from_track: u32,
    /// The track it joins.
    #[reflect(range(0..=crate::commands::TRACK_ARG_MAX))]
    to_track: u32,
}

/// The number of the track of a number of the arguments.
fn track_at(number: u32) -> Result<TrackId, CommandError> {
    u16::try_from(number)
        .map(TrackId::from_raw)
        .map_err(|_| crate::gate::internal())
}

/// The world of test a lent world is.
fn test_world(world: &mut dyn WorldAccess) -> Result<&mut TestWorld, CommandError> {
    world
        .as_any_mut()
        .downcast_mut::<TestWorld>()
        .ok_or_else(crate::gate::internal)
}

/// The refusal of a world not lent, as the command says it.
fn not_lent(refusal: LendRefusal) -> CommandError {
    match refusal {
        LendRefusal::NotLent => CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!("this move plays at the service of the main track"),
        ),
        LendRefusal::PairRunning => CommandError::new(
            codes::UNAVAILABLE,
            t3dd_base::message!("no world leaves or enters a pair in motion"),
        ),
    }
}

/// Adds the value of the world of `from_track` to that of `to_track`, and empties the first;
/// notes the move in the world of the main track.
fn lt_move(raw: &dyn Reflect, _out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    let args = value_as::<MoveArgs>(raw).ok_or_else(crate::gate::internal)?;
    let (from, to) = (track_at(args.from_track)?, track_at(args.to_track)?);
    let [from_world, to_world] = ctx.lent_worlds(from, to).map_err(not_lent)?;
    let moved = core::mem::take(&mut test_world(from_world)?.value);
    test_world(to_world)?.value += moved;
    lent_set(ctx.world()?)?.order.push("move");
    Ok(Applied::Done)
}

/// The plan of `lt.move`: both values, read on the worlds the lot lends.
fn lt_move_plan(raw: &dyn Reflect, ctx: &mut ObserveCtx<'_>) -> Result<Plan, CommandError> {
    let args = value_as::<MoveArgs>(raw).ok_or_else(crate::gate::internal)?;
    let mut values = [0_i64; 2];
    for (value, number) in values.iter_mut().zip([args.from_track, args.to_track]) {
        let world = ctx.lent_world(track_at(number)?).map_err(not_lent)?;
        *value = lent_value(Some(world))?;
    }
    Ok(Plan {
        summary: format!("{} to {}", values[0], values[1]),
        ..Plan::default()
    })
}

/// Notes itself in the world of the main track: a global call that needs no other world.
fn lt_note(_raw: &dyn Reflect, _out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    lent_set(ctx.world()?)?.order.push("note");
    Ok(Applied::Done)
}

/// The set of worlds of test a lot lends.
fn lent_set(world: &mut dyn WorldAccess) -> Result<&mut LentSet, CommandError> {
    world
        .as_any_mut()
        .downcast_mut::<LentSet>()
        .ok_or_else(crate::gate::internal)
}

/// `lt.move`, needing the worlds of the tracks `tracks` name.
const fn lt_move_decl(tracks: &'static [&'static str]) -> CommandDecl {
    CommandDecl::new(
        "lt.move",
        "Move the value of one world to another.",
        desc!(MoveArgs),
        desc!(crate::commands::NoResult),
        crate::decl::Entry::Control(lt_move),
    )
    .examples(ONE_MOVE)
    .plan(lt_move_plan)
    .lends_tracks(tracks)
    .global()
}

static LT_MOVE: CommandDecl = lt_move_decl(&["from_track", "to_track"]);

static LT_NOTE: CommandDecl = CommandDecl::new(
    "lt.add",
    "Note a call in the world of the main track.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    crate::decl::Entry::Control(lt_note),
)
.examples(ONE)
.plan(plan)
.global();

/// Notes the stop of the host in the world of the main track.
fn lt_stop(_raw: &dyn Reflect, _out: &mut dyn Reflect, ctx: &mut ControlCtx<'_>) -> HandlerResult {
    lent_set(ctx.world()?)?.order.push("stop");
    Ok(Applied::Done)
}

/// What stands for the stop of the host.
static LT_STOP: CommandDecl = CommandDecl::new(
    "lt.stop",
    "Stop the host of the tests.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    crate::decl::Entry::Control(lt_stop),
)
.examples(ONE)
.plan(plan)
.global();

const ONE_MOVE: &[Example] = &[Example {
    args: r#"{"from_track": 0, "to_track": 1}"#,
    result: None,
}];

static LT_SET: CommandSet = CommandSet {
    module: Some(ModuleName("lt")),
    commands: &[&LT_MOVE, &LT_NOTE, &LT_STOP],
    topics: &[],
};

/// What the lot lends node S2 in these tests: the world of the main track, the worlds of the
/// other tracks it lends, what a call asked for, and how often a call looked for them.
struct LentSet {
    main: TestWorld,
    others: Vec<(TrackId, TestWorld)>,
    wanted: Vec<TrackId>,
    /// A track it says it will never lend.
    never: Option<TrackId>,
    looks: u32,
    order: Vec<&'static str>,
}

impl LentSet {
    fn new(limits: &PlayLimits) -> Self {
        Self {
            main: TestWorld::lent(limits),
            others: Vec::new(),
            wanted: Vec::new(),
            never: None,
            looks: 0,
            order: Vec::new(),
        }
    }

    /// Lends the world of `track`, holding `value`.
    fn lend(&mut self, limits: &PlayLimits, track: TrackId, value: i64) {
        let mut world = TestWorld::lent(limits);
        world.value = value;
        self.others.push((track, world));
    }

    fn other(&self, track: TrackId) -> Option<&TestWorld> {
        self.others
            .iter()
            .find(|(lent, _)| *lent == track)
            .map(|(_, world)| world)
    }
}

impl WorldRead for LentSet {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        self.main.with_resource(id, f)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn lent_reads(&self) -> Option<&dyn LentReads> {
        Some(self)
    }
}

impl WorldAccess for LentSet {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        self.main.with_resource_mut(id, f)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn lent_worlds(&mut self) -> Option<&mut dyn LentWorlds> {
        self.looks += 1;
        Some(self)
    }
}

impl LentWorlds for LentSet {
    fn has(&self, track: TrackId) -> bool {
        track == TrackId::MAIN || self.other(track).is_some()
    }

    fn may_lend(&self, track: TrackId) -> Result<(), LendRefusal> {
        if self.never == Some(track) {
            return Err(LendRefusal::NotLent);
        }
        Ok(())
    }

    fn want(&mut self, track: TrackId) {
        if !self.wanted.contains(&track) {
            self.wanted.push(track);
        }
    }

    fn world(&mut self, track: TrackId) -> Result<&mut dyn WorldAccess, LendRefusal> {
        if track == TrackId::MAIN {
            return Ok(&mut self.main);
        }
        self.others
            .iter_mut()
            .find(|(lent, _)| *lent == track)
            .map(|(_, world)| world as &mut dyn WorldAccess)
            .ok_or(LendRefusal::NotLent)
    }

    fn two(&mut self, a: TrackId, b: TrackId) -> Result<[&mut dyn WorldAccess; 2], LendRefusal> {
        if a == b {
            return Err(LendRefusal::NotLent);
        }
        let rank = |others: &[(TrackId, TestWorld)], track: TrackId| {
            others
                .iter()
                .position(|(lent, _)| *lent == track)
                .ok_or(LendRefusal::NotLent)
        };
        match (a == TrackId::MAIN, b == TrackId::MAIN) {
            (true, _) => {
                let at = rank(&self.others, b)?;
                let other = &mut self.others[at].1;
                Ok([&mut self.main, other])
            }
            (_, true) => {
                let at = rank(&self.others, a)?;
                let other = &mut self.others[at].1;
                Ok([other, &mut self.main])
            }
            _ => {
                let (at_a, at_b) = (rank(&self.others, a)?, rank(&self.others, b)?);
                let [first, second] = self
                    .others
                    .get_disjoint_mut([at_a, at_b])
                    .map_err(|_| LendRefusal::NotLent)?;
                Ok([&mut first.1, &mut second.1])
            }
        }
    }
}

impl LentReads for LentSet {
    fn read(&self, track: TrackId) -> Result<&dyn WorldRead, LendRefusal> {
        if track == TrackId::MAIN {
            return Ok(&self.main);
        }
        self.other(track)
            .map(|world| world as &dyn WorldRead)
            .ok_or(LendRefusal::NotLent)
    }
}

/// A registry of the foundation, `demo` and `lt`.
fn lt_registry() -> Outcome<Registry> {
    Ok(registry_with(&settings(), host(true), |builder| {
        builder.add_set(&LT_SET)?;
        builder.stop_command(&LT_STOP);
        Ok(())
    })?)
}

/// The second track, open.
const SECOND: TrackId = TrackId::from_raw(1);

/// One lot of service: the boundary of the main track, then node S2 on `lent`.
fn service(
    registry: &Registry,
    main: &mut Track,
    lent: &mut LentSet,
    global: &mut crate::boundary::GlobalCommands,
) -> BoundaryReport {
    let played = TickIndex(main.tick);
    main.step(registry);
    crate::boundary::apply_global_writes(
        registry,
        global.input(lent, &mut main.history, played, None, None),
    )
}

/// The invocation of a call queued for a boundary.
fn queued(ticket: CallTicket) -> Outcome<crate::ids::InvocationId> {
    match ticket {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(envelope) => Err(format!("answered at once: {envelope:?}").into()),
    }
}

/// The answer of `invocation` among `out`.
fn answer_of(out: &[Box<Envelope>], invocation: crate::ids::InvocationId) -> Outcome<&Envelope> {
    out.iter()
        .find(|envelope| envelope.invocation == invocation)
        .map(Box::as_ref)
        .ok_or_else(|| format!("no answer for {invocation:?}").into())
}

/// The registry, its main track and its second track open, what the lot lends, and the state
/// of node S2.
fn lt_service() -> Outcome<(
    Registry,
    Track,
    Track,
    LentSet,
    crate::boundary::GlobalCommands,
)> {
    let registry = lt_registry()?;
    let main = Track::open(&registry, TrackId::MAIN)?;
    let second = Track::open(&registry, SECOND)?;
    let lent = LentSet::new(&main.limits);
    let global = registry
        .open_global()
        .ok_or("no range of identities left")?;
    Ok((registry, main, second, lent, global))
}

#[test]
fn a_move_dry_run_reads_both_lent_worlds() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    lent.main.value = 5;
    lent.lend(&main.limits, SECOND, 7);
    let mut source = interface();
    let dry = queued(registry.call(
        &mut source,
        CallRequest::json("lt.move", r#"{"from_track": 0, "to_track": 1}"#).dry_run(),
    ))?;
    service(&registry, &mut main, &mut lent, &mut global);
    let out = drain(&registry);
    let plan = answer_of(&out, dry)?;
    assert_eq!(plan.status, Status::Done, "{plan:?}");
    assert_eq!(
        plan.result_as::<Plan>().map(|plan| plan.summary.as_str()),
        Some("5 to 7")
    );
    // Nothing moved.
    assert_eq!(
        (lent.main.value, lent.other(SECOND).map(|world| world.value)),
        (5, Some(7))
    );
    Ok(())
}

/// A command of `effect`, `scope` and `lends_tracks` out of the rules.
static OUT_OF_SCOPE: CommandDecl = CommandDecl::new(
    "lt.scope.move",
    "Move on a track.",
    desc!(MoveArgs),
    desc!(crate::commands::NoResult),
    crate::decl::Entry::Control(lt_move),
)
.examples(ONE_MOVE)
.plan(lt_move_plan)
.lends_tracks(&["from_track", "to_track"]);

static OUT_OF_CLASS: CommandDecl = CommandDecl::new(
    "lt.class.read",
    "Read two worlds.",
    desc!(MoveArgs),
    desc!(Plan),
    crate::decl::Entry::Observe(read_nothing),
)
.examples(ONE_MOVE)
.lends_tracks(&["from_track", "to_track"])
.global();

static THREE_TRACKS: CommandDecl = lt_move_decl(&["from_track", "to_track", "from_track"]);
static TWICE: CommandDecl = lt_move_decl(&["from_track", "from_track"]);
static NOT_A_FIELD: CommandDecl = lt_move_decl(&["to_world"]);
static NOT_A_TRACK: CommandDecl = CommandDecl::new(
    "lt.name.move",
    "Move by a name.",
    desc!(crate::batch::CallByNameArgs),
    desc!(crate::commands::NoResult),
    crate::decl::Entry::Control(lt_note),
)
.examples(ONE)
.plan(plan)
.lends_tracks(&["name"])
.global();

static PREPARED: CommandDecl =
    lt_move_decl(&["from_track", "to_track"]).prepared_at_boundary(prepare_nothing);

fn prepare_nothing(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ControlCtx<'_>,
) -> Result<crate::decl::Prepared, CommandError> {
    Err(crate::gate::internal())
}

fn read_nothing(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    Ok(Applied::Done)
}

#[test]
fn lends_tracks_out_of_its_rules_is_refused_at_the_registration() -> Outcome {
    for decl in [
        &OUT_OF_SCOPE,
        &OUT_OF_CLASS,
        &THREE_TRACKS,
        &TWICE,
        &NOT_A_FIELD,
        &NOT_A_TRACK,
        &PREPARED,
    ] {
        let commands: &'static [&'static CommandDecl] = Box::leak(Box::new([decl]));
        let set: &'static CommandSet = Box::leak(Box::new(CommandSet {
            module: Some(ModuleName("lt")),
            commands,
            topics: &[],
        }));
        let refused = registry_with(&settings(), host(true), |builder| builder.add_set(set));
        let Err(error) = refused else {
            return Err(format!("{} registered", decl.name).into());
        };
        assert_eq!(error.code(), codes::DECLARATION_INVALID, "{}", decl.name);
        // Refused for its `lends_tracks`, nothing else.
        assert!(format!("{error:?}").contains("lends_tracks"), "{error:?}");
    }
    // Within its rules: registered.
    lt_registry()?;
    Ok(())
}

#[test]
fn a_global_call_checks_its_tracks_at_acceptance() -> Outcome {
    let (registry, _main, _second, _lent, _global) = lt_service()?;
    let mut source = interface();
    for (args, code) in [
        // A track that is not open.
        (r#"{"from_track": 0, "to_track": 9}"#, codes::NOT_FOUND),
        // Twice the same track.
        (
            r#"{"from_track": 1, "to_track": 1}"#,
            codes::INVALID_ARGUMENTS,
        ),
    ] {
        match registry.call(&mut source, CallRequest::json("lt.move", args)) {
            CallTicket::Ready(envelope) => {
                assert_eq!(envelope.error_code(), Some(code), "{args}: {envelope:?}");
            }
            CallTicket::Queued(_) => return Err(format!("{args} accepted").into()),
        }
    }
    // Two open tracks: accepted.
    queued(registry.call(
        &mut source,
        CallRequest::json("lt.move", r#"{"from_track": 0, "to_track": 1}"#),
    ))?;
    Ok(())
}

#[test]
fn a_call_whose_worlds_are_not_lent_waits_and_says_its_tracks() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    lent.main.value = 5;
    let mut source = interface();
    let moved = queued(registry.call(
        &mut source,
        CallRequest::json("lt.move", r#"{"from_track": 0, "to_track": 1}"#),
    ))?;
    // The world of the second track is not lent: the call asks for it and waits, neither
    // applied nor refused.
    let report = service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(report.applied, 0);
    assert!(answer_of(&drain(&registry), moved).is_err());
    assert_eq!(lent.wanted, vec![SECOND]);
    assert_eq!(lent.main.value, 5);
    // Lent at the next pass: served first.
    lent.lend(&main.limits, SECOND, 1);
    let report = service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(report.applied, 1);
    let out = drain(&registry);
    assert_eq!(answer_of(&out, moved)?.status, Status::Done);
    assert_eq!(
        (lent.main.value, lent.other(SECOND).map(|world| world.value)),
        (0, Some(6))
    );
    Ok(())
}

/// Queues a move of the value of the track `from` to the track `to`.
fn queue_move(
    registry: &Registry,
    source: &mut CallSource,
    from: TrackId,
    to: TrackId,
) -> Outcome<crate::ids::InvocationId> {
    let args = format!(
        r#"{{"from_track": {}, "to_track": {}}}"#,
        from.to_raw(),
        to.to_raw()
    );
    queued(registry.call(source, CallRequest::json("lt.move", &args)))
}

/// The third and the fourth track.
const THIRD: TrackId = TrackId::from_raw(2);
const FOURTH: TrackId = TrackId::from_raw(3);

#[test]
fn a_waiting_move_does_not_hold_back_the_calls_that_need_none_of_its_worlds() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    let moved = queue_move(&registry, &mut source, TrackId::MAIN, SECOND)?;
    let after = queued(registry.call(&mut source, CallRequest::json("lt.add", "{}")))?;
    let report = service(&registry, &mut main, &mut lent, &mut global);
    // The note after it applied, the move still waiting: nothing deferred, no lot asked.
    assert_eq!(lent.order, ["note"]);
    assert_eq!(report.deferred_by_budget, 0);
    assert!(registry.lends_waiting());
    assert!(registry.world_awaited(SECOND) && !registry.world_awaited(THIRD));
    assert!(!registry.global_work(), "a wait is no work of a lot");
    let out = drain(&registry);
    assert_eq!(answer_of(&out, after)?.status, Status::Done);
    assert!(answer_of(&out, moved).is_err());
    lent.lend(&main.limits, SECOND, 0);
    service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(lent.order, ["note", "move"]);
    assert_eq!(answer_of(&drain(&registry), moved)?.status, Status::Done);
    assert!(!registry.lends_waiting() && !registry.world_awaited(SECOND));
    Ok(())
}

#[test]
fn moves_that_share_a_world_keep_their_order_and_the_others_go_on() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let _third = Track::open(&registry, THIRD)?;
    let _fourth = Track::open(&registry, FOURTH)?;
    let mut source = interface();
    lent.main.value = 1;
    lent.lend(&main.limits, THIRD, 10);
    lent.lend(&main.limits, FOURTH, 100);
    // The first waits for the second track. The second call needs the third track, which the
    // first needs too: it waits behind it, its worlds lent. The third shares no world.
    let first = queue_move(&registry, &mut source, SECOND, THIRD)?;
    let behind = queue_move(&registry, &mut source, THIRD, FOURTH)?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert!(lent.order.is_empty());
    let out = drain(&registry);
    assert!(answer_of(&out, first).is_err() && answer_of(&out, behind).is_err());
    // A move that shares a world with one that waits behind waits too, at a later pass.
    let last = queue_move(&registry, &mut source, FOURTH, TrackId::MAIN)?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert!(lent.order.is_empty());
    lent.lend(&main.limits, SECOND, 1000);
    service(&registry, &mut main, &mut lent, &mut global);
    let out = drain(&registry);
    for invocation in [first, behind, last] {
        assert_eq!(answer_of(&out, invocation)?.status, Status::Done);
    }
    // In their order: the value of the second track went through the third and the fourth.
    assert_eq!(lent.main.value, 1111);
    Ok(())
}

#[test]
fn a_move_that_shares_no_world_passes_one_that_waits() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let _third = Track::open(&registry, THIRD)?;
    let _fourth = Track::open(&registry, FOURTH)?;
    lent.lend(&main.limits, THIRD, 10);
    lent.lend(&main.limits, FOURTH, 100);
    let mut source = interface();
    let waits = queue_move(&registry, &mut source, TrackId::MAIN, SECOND)?;
    let passes = queue_move(&registry, &mut source, THIRD, FOURTH)?;
    service(&registry, &mut main, &mut lent, &mut global);
    let out = drain(&registry);
    assert_eq!(answer_of(&out, passes)?.status, Status::Done);
    assert!(answer_of(&out, waits).is_err());
    Ok(())
}

/// A world lent to the pass goes home with it: a call that lacks the other asks for both, or it
/// would never find them together.
#[test]
fn a_move_half_lent_asks_for_both_its_worlds() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let _third = Track::open(&registry, THIRD)?;
    lent.lend(&main.limits, THIRD, 10);
    queue_move(&registry, &mut interface(), SECOND, THIRD)?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(lent.wanted, [SECOND, THIRD]);
    Ok(())
}

#[test]
fn a_stop_during_a_wait_ends_the_move_with_its_error() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    let moved = queue_move(&registry, &mut source, TrackId::MAIN, SECOND)?;
    service(&registry, &mut main, &mut lent, &mut global);
    let stop = queued(registry.call(&mut source, CallRequest::json("lt.stop", "{}")))?;
    // A pass of the boundary that releases the stop, then node S2: no lot more.
    service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(lent.order, ["stop"]);
    let out = drain(&registry);
    assert_eq!(answer_of(&out, stop)?.status, Status::Done);
    assert_eq!(answer_of(&out, moved)?.error_code(), Some(codes::CANCELLED));
    // The move is told ended before the stop.
    let rank = |invocation| out.iter().position(|end| end.invocation == invocation);
    assert!(rank(moved) < rank(stop));
    assert!(!registry.lends_waiting());
    Ok(())
}

#[test]
fn a_dry_run_of_the_stop_leaves_the_move_waiting() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    let moved = queue_move(&registry, &mut source, TrackId::MAIN, SECOND)?;
    let dry = queued(registry.call(&mut source, CallRequest::json("lt.stop", "{}").dry_run()))?;
    service(&registry, &mut main, &mut lent, &mut global);
    let out = drain(&registry);
    assert_eq!(answer_of(&out, dry)?.status, Status::Done);
    assert!(answer_of(&out, moved).is_err());
    assert!(registry.lends_waiting());
    Ok(())
}

#[test]
fn a_track_that_will_never_be_lent_ends_the_move_with_its_error() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    let waited = queue_move(&registry, &mut source, TrackId::MAIN, SECOND)?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert!(answer_of(&drain(&registry), waited).is_err());
    lent.never = Some(SECOND);
    // The one that waited, and one that comes after: both end, neither waits.
    let fresh = queue_move(&registry, &mut source, SECOND, TrackId::MAIN)?;
    service(&registry, &mut main, &mut lent, &mut global);
    let out = drain(&registry);
    for invocation in [waited, fresh] {
        assert_eq!(
            answer_of(&out, invocation)?.error_code(),
            Some(codes::UNAVAILABLE)
        );
    }
    assert!(!registry.lends_waiting() && lent.order.is_empty());
    Ok(())
}

/// A move one of whose worlds will never be lent ends, and asks for neither: the other track would
/// be held for a call that is over.
#[test]
fn a_move_never_lent_one_world_asks_for_neither() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let _third = Track::open(&registry, THIRD)?;
    lent.never = Some(THIRD);
    let moved = queue_move(&registry, &mut interface(), SECOND, THIRD)?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(
        answer_of(&drain(&registry), moved)?.error_code(),
        Some(codes::UNAVAILABLE)
    );
    assert!(lent.wanted.is_empty(), "{:?}", lent.wanted);
    Ok(())
}

#[test]
fn a_move_ready_that_the_budget_cuts_is_served_at_the_next_pass() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    let first = queue_move(&registry, &mut source, TrackId::MAIN, SECOND)?;
    let next = queue_move(&registry, &mut source, SECOND, TrackId::MAIN)?;
    service(&registry, &mut main, &mut lent, &mut global);
    lent.lend(&main.limits, SECOND, 0);
    let mut pass = |main: &mut Track, lent: &mut LentSet| {
        crate::boundary::apply_global_writes(
            &registry,
            global.input(lent, &mut main.history, TickIndex(1), None, Some(Nanos(0))),
        )
    };
    // The budget spent: one element begins, the other is told cut and asked for again.
    assert_eq!(pass(&mut main, &mut lent).deferred_by_budget, 1);
    assert_eq!(lent.order, ["move"]);
    assert!(registry.global_work());
    assert_eq!(pass(&mut main, &mut lent).deferred_by_budget, 0);
    assert_eq!(lent.order, ["move", "move"]);
    assert!(!registry.global_work());
    let out = drain(&registry);
    for invocation in [first, next] {
        assert_eq!(answer_of(&out, invocation)?.status, Status::Done);
    }
    Ok(())
}

#[test]
fn a_wait_allocates_nothing_from_a_pass_to_the_next() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    queue_move(&registry, &mut interface(), TrackId::MAIN, SECOND)?;
    service(&registry, &mut main, &mut lent, &mut global);
    let counted = t3dd_base::test_support::allocations_of!(|| {
        crate::boundary::apply_global_writes(
            &registry,
            global.input(&mut lent, &mut main.history, TickIndex(1), None, None),
        );
    });
    assert_eq!(counted, 0);
    assert!(registry.lends_waiting());
    Ok(())
}

#[test]
fn a_track_closed_while_a_move_waits_ends_it_not_found() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    let moved = queued(registry.call(
        &mut source,
        CallRequest::json("lt.move", r#"{"from_track": 0, "to_track": 1}"#),
    ))?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert!(answer_of(&drain(&registry), moved).is_err());
    assert!(registry.close_track(SECOND));
    service(&registry, &mut main, &mut lent, &mut global);
    let out = drain(&registry);
    let ended = answer_of(&out, moved)?;
    assert_eq!(ended.error_code(), Some(codes::NOT_FOUND), "{ended:?}");
    assert!(lent.order.is_empty());
    Ok(())
}

#[test]
fn nothing_is_read_when_no_call_lends() -> Outcome {
    let (registry, mut main, _second, mut lent, mut global) = lt_service()?;
    let mut source = interface();
    LENT_READS.with(|reads| reads.set(0));
    let noted = queued(registry.call(&mut source, CallRequest::json("lt.add", "{}")))?;
    service(&registry, &mut main, &mut lent, &mut global);
    assert_eq!(answer_of(&drain(&registry), noted)?.status, Status::Done);
    // No argument read at the acceptance nor at node S2, and the lent worlds never asked.
    assert_eq!(LENT_READS.with(core::cell::Cell::get), 0);
    assert_eq!(lent.looks, 0);
    // A move reads its two tracks at each place.
    queued(registry.call(
        &mut source,
        CallRequest::json("lt.move", r#"{"from_track": 0, "to_track": 1}"#),
    ))?;
    assert_eq!(LENT_READS.with(core::cell::Cell::get), 2);
    Ok(())
}

/// `lends_tracks` written through the macros, as a module writes it.
#[crate::command_set(module = "lm")]
mod lm {
    use super::MoveArgs;
    use crate::commands::NoResult;
    use crate::context::{ControlCtx, ObserveCtx};
    use crate::decl::Plan;
    use crate::error::CommandError;

    /// Move the value of one world to another.
    #[command(name = "lm.move", effect = control, scope = global,
              lends_tracks("from_track", "to_track"),
              example(args = "{\"from_track\": 0, \"to_track\": 1}"))]
    pub(super) fn shift(
        _args: &MoveArgs,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `lm.move` would change.
    #[plan]
    fn shift_plan(_args: &MoveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

#[test]
fn the_macros_write_lends_tracks() -> Outcome {
    let decl = <lm::ShiftCommand as crate::decl::TypedCommand>::DECL;
    assert_eq!(decl.lends_tracks, ["from_track", "to_track"]);
    // Within its rules: registered, and its tracks read at the acceptance.
    let registry = registry_with(&settings(), host(true), |builder| builder.add_set(&lm::SET))?;
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    match registry.call(
        &mut source,
        CallRequest::json("lm.move", r#"{"from_track": 0, "to_track": 3}"#),
    ) {
        CallTicket::Ready(envelope) => {
            assert_eq!(
                envelope.error_code(),
                Some(codes::NOT_FOUND),
                "{envelope:?}"
            );
        }
        CallTicket::Queued(_) => return Err("a track not open accepted".into()),
    }
    Ok(())
}
