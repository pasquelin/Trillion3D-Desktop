//! The commands and the topic of the going back of a track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9), a set of its
//! own that `commands::inscribed_sets` adds under the option. Each plays at the boundary of its
//! track, at the head of its next step, and answers there.

pub use set::markers::*;
pub use set::{
    RESIMULATED, REWOUND, ResimDisableResult, ResimEnableArgs, ResimEnableResult, ResimRunArgs,
    ResimRunResult, ResimScope, ResimStatusResult, RollbackRestoreArgs, RollbackRestoreResult, SET,
};

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{EVENT_PAYLOAD_WORDS, InvocationId, Registry};
use t3dd_reflect::{Reflect, value_as_mut};

use super::PlayedAgain;
use crate::conductor::TrackLot;
use crate::settings::{FrameRewindSettings, read_copy};

/// The first boundary of the track of `lot`: the main track keeps its steps from now on when
/// `frame.rewind.from_start` says so, in the scope of every entity. Whether it does; a refusal is
/// said in the journal, and the game goes on.
#[cold]
pub(crate) fn keep_from_start(lot: &mut TrackLot) -> bool {
    let track = lot.track();
    let asked = track == TrackId::MAIN
        && lot.plan.first == TickIndex(0)
        && lot.control.rewind.is_none()
        && !lot.control.ordered()
        && !lot.control.view().grouped
        && read_copy(&lot.world, FrameRewindSettings::DECL, |copy| {
            copy.read(FrameRewindSettings::FROM_START.field).as_bool()
        })
        .unwrap_or(FrameRewindSettings::FROM_START_DEFAULT);
    if !asked {
        return false;
    }
    match set::open_window(&mut lot.world, &mut lot.control, track) {
        Ok(_) => true,
        Err(error) => {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the game cannot be rewound from its start ({}): call frame.resim.enable once this is mended",
                error.0.code.as_str()
            );
            false
        }
    }
}

/// Writes `played` in the result the handler left, at the boundary that answers.
pub(crate) fn write_played_again(played: &PlayedAgain, out: &mut dyn Reflect) {
    if let Some(result) = value_as_mut::<ResimRunResult>(out) {
        *result = ResimRunResult {
            from: played.from.0,
            to: played.to.0,
            steps: played.steps(),
            duration_us: played.duration_us,
        };
    }
}

/// Says `frame.resimulated` at the boundary of `tick`, when the topic has a reader.
pub(crate) fn tell_played_again(
    played: &PlayedAgain,
    registry: &Registry,
    tick: TickIndex,
    by: InvocationId,
) {
    let Some(topic) = registry.topic(RESIMULATED.name) else {
        return;
    };
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    let said = [
        u64::from(played.track.to_raw()),
        played.from.0,
        played.to.0,
        played.steps(),
    ];
    words[..said.len()].copy_from_slice(&said);
    let _said = registry.emit(topic, played.track, tick, by, words);
}

#[t3dd_command::command_set(markers)]
mod set {
    use t3dd_base::{TickIndex, TrackId};
    use t3dd_command::settings::bounds::{PLAY_MAX_LEAD_MS_LEAST, PLAY_MAX_LEAD_MS_MOST};
    use t3dd_command::{
        Applied, CallSite, CommandError, ControlCtx, DestroyCtx, EVENT_PAYLOAD_WORDS,
        HandlerResult, InvocationId, NoArgs, ObserveCtx, Plan, Registry, WorldAccess,
    };
    use t3dd_ecs::World;
    use t3dd_ecs::codes::{ROLLBACK_BEFORE_LOAD, ROLLBACK_TOO_OLD};
    use t3dd_ecs::rollback::{RollbackScope, WINDOW_TICKS_MOST};
    use t3dd_reflect::Reflect;

    use super::super::codes::{
        NO_ROLLBACK_WINDOW, RESIM_IN_GROUP, RESIM_NOTHING_TO_TRACK, RESIM_UNPREDICTED_WRITER,
        ROLLBACK_BRANCH_EXPIRED, ROLLBACK_NO_BRANCH,
    };
    use super::super::{Again, Lead, ReplayGraphs, Rewind, Turn, errors};
    use crate::commands::control_codes::CONTROL_IN_PROGRESS;
    use crate::commands::{
        ControlState, HoldWord, ORDER_AT_BOUNDARY, TrackControl, cell_in, control_errors,
    };
    use crate::family::FamilySteps;
    use crate::settings::{FrameRollbackSettings, read_copy};

    /// The entities a track that predicts follows.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
    #[reflect(name = "frame.resim_scope")]
    pub enum ResimScope {
        /// Every entity that holds a component `predicted`, those born later too.
        #[default]
        All,
        /// The entities marked `Predicted` alone.
        Marked,
    }

    impl ResimScope {
        /// The scope of the world.
        const fn scope(self) -> RollbackScope {
            match self {
                Self::All => RollbackScope::All,
                Self::Marked => RollbackScope::Marked,
            }
        }
    }

    /// The arguments of `frame.resim.enable`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.resim_enable_args", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ResimEnableArgs {
        /// The entities that come back; `all` when absent.
        pub scope: Option<ResimScope>,
        /// How far back, in milliseconds; absent: `ecs.rollback.window_ticks`, or its rule, as far
        /// as an action may be dated ahead (`command.play.max_lead_ms`).
        #[reflect(range(PLAY_MAX_LEAD_MS_LEAST..=PLAY_MAX_LEAD_MS_MOST), unit = "ms")]
        pub window_ms: Option<u32>,
    }

    /// What `frame.resim.enable` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.resim_enable_result", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ResimEnableResult {
        /// The steps the track keeps.
        pub window: u32,
        /// The last step played before: the oldest it goes back to.
        pub floor: u64,
    }

    /// What `frame.resim.disable` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.resim_disable_result", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ResimDisableResult {
        /// The steps the track kept.
        pub window: u32,
    }

    /// The arguments of `frame.rollback.restore`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.rollback_restore_args", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct RollbackRestoreArgs {
        /// The step whose end the track goes back to.
        #[reflect(range(0..=u64::MAX))]
        pub tick: u64,
    }

    /// What `frame.rollback.restore` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.rollback_restore_result", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct RollbackRestoreResult {
        /// The step the track plays next.
        pub next_tick: u64,
        /// The changes undone, in all; 0 when the world was already as it is now.
        pub restored: u64,
        /// The rows given their old value.
        pub rows: u32,
        /// The births undone.
        pub births_undone: u32,
        /// The entities brought back.
        pub deaths_undone: u32,
        /// The resources given back.
        pub resources: u32,
    }

    /// The cell of `track` for a call of the going back, refused when the track is of a group or
    /// under a control.
    fn judged(
        cell: Result<&mut TrackControl, CommandError>,
        (track, retry_after_ms): (TrackId, u64),
    ) -> Result<&mut TrackControl, CommandError> {
        let cell = cell?;
        let view = cell.view();
        if view.grouped {
            return Err(errors::in_group(track));
        }
        let hold = if cell.ordered() {
            ORDER_AT_BOUNDARY
        } else if matches!(view.state, ControlState::Stepping { .. }) {
            HoldWord::Stepping.as_str()
        } else {
            return Ok(cell);
        };
        Err(control_errors::in_progress(track, retry_after_ms, hold))
    }

    /// The world of the track, by its type.
    fn world_of(world: &mut dyn WorldAccess) -> Result<&mut World, CommandError> {
        world
            .as_any_mut()
            .downcast_mut::<World>()
            .ok_or_else(control_errors::no_loop)
    }

    /// The families of `world` keep the laps of `window` steps; nothing for a world without one.
    fn keep_laps(world: &mut World, window: u32) {
        if let Ok(mut families) = world.resource_mut::<FamilySteps>() {
            families.keep_laps(usize::try_from(window).unwrap_or(0));
        }
    }

    /// `frame.rollback.keep_abandoned` in the copies of `world`, its default where it holds none.
    fn keeps_abandoned(world: &World) -> bool {
        read_copy(world, FrameRollbackSettings::DECL, |copy| {
            copy.read(FrameRollbackSettings::KEEP_ABANDONED.field)
                .as_bool()
        })
        .unwrap_or(FrameRollbackSettings::KEEP_ABANDONED_DEFAULT)
    }

    /// Names what plays again the steps a call took back, kept as the branch (`kept`) or lost.
    fn say_way_back(site: &mut CallSite<'_>, kept: bool) {
        if kept {
            site.undone_by(FrameRollbackReplayCommand::NAME, &NoArgs {});
        } else {
            let lost = "the steps taken back, which the track does not keep \
                        (`frame.rollback.keep_abandoned`)";
            site.not_undone(lost.to_owned(), false);
        }
    }

    /// The world of the track goes back to the end of the step `again.from`, and the track plays its
    /// steps again from its next lots. Refused, nothing changed.
    fn play_again(
        ctx: &mut dyn PlaysAgain,
        track: TrackId,
        again: Again,
        scope: RollbackScope,
    ) -> Result<(), CommandError> {
        let world = world_of(ctx.world()?)?;
        let graph = ReplayGraphs::bind(world, scope).map_err(CommandError)?;
        if graph.is_none() && !ReplayGraphs::is_bound(world, scope) {
            return Err(errors::no_graph(track));
        }
        let gone_back = world
            .rollback_to(again.from)
            .and_then(|_| world.mark_rollback_jumps())
            .map_err(|error| errors::of_world(&error));
        if gone_back.is_ok()
            && let Ok(mut families) = world.resource_mut::<FamilySteps>()
        {
            families.go_back(TickIndex(again.from.0 + 1));
        }
        let cell = cell_in(ctx.owner_state())?;
        // Bound, the graph takes its place whatever the world said.
        cell.replay_graph.place(graph);
        gone_back?;
        cell.place_turn(Turn::Again(again));
        Ok(())
    }

    /// What `play_again` reads of the two kinds of calls that ask it.
    trait PlaysAgain {
        fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError>;
        fn owner_state(&mut self) -> Option<&mut (dyn core::any::Any + Send)>;
    }

    impl PlaysAgain for ControlCtx<'_> {
        fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
            ControlCtx::world(self)
        }

        fn owner_state(&mut self) -> Option<&mut (dyn core::any::Any + Send)> {
            ControlCtx::owner_state(self)
        }
    }

    impl PlaysAgain for DestroyCtx<'_> {
        fn world(&mut self) -> Result<&mut dyn WorldAccess, CommandError> {
            DestroyCtx::world(self)
        }

        fn owner_state(&mut self) -> Option<&mut (dyn core::any::Any + Send)> {
            DestroyCtx::owner_state(self)
        }
    }

    /// Let a track go back in time: from now on it keeps its last steps.
    ///
    /// The track becomes `predicting`. It keeps, for each of its last steps, what its components
    /// `predicted` held and the game actions it applied: memory, bounded by
    /// `ecs.rollback.max_bytes`, and a little time at the end of each step. Its game does not
    /// change. Asked again with another window or scope, it starts to keep its steps anew. Refused on
    /// a track of a group, on a world that declares nothing `predicted`, and, in the scope `all`,
    /// while a system writes across the two kinds.
    #[command(
        name = "frame.resim.enable",
        effect = control,
        errors(
            CONTROL_IN_PROGRESS,
            NO_ROLLBACK_WINDOW,
            RESIM_IN_GROUP,
            RESIM_NOTHING_TO_TRACK,
            RESIM_UNPREDICTED_WRITER,
        ),
        example(args = "{}"),
    )]
    fn frame_resim_enable(
        args: &ResimEnableArgs,
        result: &mut ResimEnableResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (track, next) = (ctx.site().track(), ctx.site().tick());
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let cell = judged(cell_in(ctx.owner_state()), (track, retry_after_ms))?;
        let lead = cell.lead;
        let kept = cell.rewind.as_deref().map(Rewind::rules);
        let scope = args.scope.unwrap_or_default().scope();
        let asked = args.window_ms.map(|ms| lead.steps_of(ms));
        let world = world_of(ctx.world()?)?;
        if let Some((before, window)) = kept
            && before == scope
            && asked.is_none_or(|asked| asked == window)
        {
            result.window = window;
            result.floor = world.rollback_status().floor.0;
            return Ok(Applied::Unchanged);
        }
        let opened = window_opened(world, track, (scope, asked), lead)?;
        result.window = opened.window;
        result.floor = next.0.saturating_sub(1);
        opened.into_cell(cell_in(ctx.owner_state())?, scope);
        Ok(Applied::Done)
    }

    /// A window opened in a world, on its way to the cell of its track.
    struct Opening {
        window: u32,
        graph: Option<t3dd_tasks::BoundGraph>,
        keeps_branch: bool,
    }

    impl Opening {
        /// The track of `cell` predicts once its lot is home.
        fn into_cell(self, cell: &mut TrackControl, scope: RollbackScope) {
            cell.replay_graph.place(self.graph);
            cell.rewind = Some(Box::new(Rewind::new(scope, self.window, self.keeps_branch)));
            cell.place_turn(Turn::Predict(true));
        }
    }

    /// Opens, at its first boundary, the window of `track` in the scope of every entity, as long as
    /// the settings of its world say.
    pub(super) fn open_window(
        world: &mut World,
        cell: &mut TrackControl,
        track: TrackId,
    ) -> Result<(), CommandError> {
        let scope = RollbackScope::All;
        window_opened(world, track, (scope, None), cell.lead)?.into_cell(cell, scope);
        Ok(())
    }

    /// Opens in `world` the window of `track` in `scope`, of `asked` steps, or of those its settings
    /// say; its graph that plays steps again bound. Refused, nothing changed.
    fn window_opened(
        world: &mut World,
        track: TrackId,
        (scope, asked): (RollbackScope, Option<u32>),
        lead: Lead,
    ) -> Result<Opening, CommandError> {
        if !ReplayGraphs::any(world) {
            return Err(errors::nothing_to_track(track));
        }
        let ruled = world
            .rollback_rules()
            .map_err(|error| errors::of_world(&error))?
            .window_ticks;
        let window = asked
            .or(ruled)
            .unwrap_or_else(|| lead.steps())
            .min(WINDOW_TICKS_MOST);
        if window == 0 {
            return Err(errors::no_window(track));
        }
        world
            .set_rollback_window(scope, window)
            .map_err(|error| errors::of_world(&error))?;
        // Bound now, off any correction: the first steps played again leave without a wait.
        let graph = match ReplayGraphs::bind(world, scope) {
            Ok(graph) => graph,
            Err(error) => {
                world
                    .set_rollback_window(scope, 0)
                    .map_err(|error| errors::of_world(&error))?;
                return Err(CommandError(error));
            }
        };
        let keeps_branch = keeps_abandoned(world);
        keep_laps(world, window);
        Ok(Opening {
            window,
            graph,
            keeps_branch,
        })
    }

    /// What `frame.resim.enable` would do.
    #[plan]
    fn frame_resim_enable_plan(
        _args: &ResimEnableArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: String::from(
                "the track would keep its last steps from its next boundary on, in place of those it keeps now",
            ),
            ..Plan::default()
        })
    }

    /// Keep no step of a track any more: it is again what it was, and its memory is given back.
    ///
    /// Its game does not change. The steps kept are lost: it can go back to none of them.
    #[command(
        name = "frame.resim.disable",
        effect = control,
        no_way_back(reason = "the steps the track kept, and the game actions of them"),
        errors(CONTROL_IN_PROGRESS, RESIM_IN_GROUP),
        example(args = "{}"),
    )]
    fn frame_resim_disable(
        _args: &NoArgs,
        result: &mut ResimDisableResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let track = ctx.site().track();
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let cell = judged(cell_in(ctx.owner_state()), (track, retry_after_ms))?;
        let Some((scope, window)) = cell.rewind.as_deref().map(Rewind::rules) else {
            return Ok(Applied::Unchanged);
        };
        let world = world_of(ctx.world()?)?;
        world
            .set_rollback_window(scope, 0)
            .map_err(|error| errors::of_world(&error))?;
        keep_laps(world, 0);
        result.window = window;
        let cell = cell_in(ctx.owner_state())?;
        cell.rewind = None;
        cell.place_turn(Turn::Predict(false));
        Ok(Applied::Done)
    }

    /// What `frame.resim.disable` would do.
    #[plan]
    fn frame_resim_disable_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: String::from(
                "the track would keep its steps no more: those it keeps now are lost",
            ),
            ..Plan::default()
        })
    }

    /// Take a track back to the end of a step it keeps.
    ///
    /// Everything `predicted` of its world comes back as it was at the end of that step: values,
    /// entities born or destroyed since, resources. Its clock comes back too: the next step it
    /// plays is the one after, with new game actions. What is not `predicted` stays as it is. A
    /// paused track stays paused there. Refused for a track that keeps no step
    /// (`frame.resim.enable`), and for a step older than those it keeps.
    #[command(
        name = "frame.rollback.restore",
        effect = destroy,
        undone_by(
            command = "frame.rollback.replay",
            while = "the step gone back to is still in the window and frame.rollback.keep_abandoned is on"
        ),
        errors(
            CONTROL_IN_PROGRESS,
            NO_ROLLBACK_WINDOW,
            RESIM_IN_GROUP,
            ROLLBACK_BEFORE_LOAD,
            ROLLBACK_TOO_OLD,
            t3dd_command::codes::INVALID_ARGUMENTS,
        ),
        example(args = "{\"tick\":\"120\"}"),
    )]
    fn frame_rollback_restore(
        args: &RollbackRestoreArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<RollbackRestoreResult, CommandError> {
        let (track, next) = (ctx.site().track(), ctx.site().tick());
        let (registry, by) = (ctx.site().registry(), ctx.site().invocation());
        let retry_after_ms = registry.retry_after_ms(track);
        let cell = judged(cell_in(ctx.owner_state()), (track, retry_after_ms))?;
        let Some(rewind) = cell.rewind.as_deref() else {
            return Err(errors::no_window(track));
        };
        if args.tick >= next.0 {
            return Err(errors::not_behind(next));
        }
        let (to, next) = (TickIndex(args.tick), TickIndex(args.tick + 1));
        let (start, kept) = (rewind.start_of(next), rewind.keeps_branch());
        let world = world_of(ctx.world()?)?;
        let refused = |error| errors::of_world(&error);
        let report = world.rollback_to(to).map_err(refused)?;
        // Each entity moved back appears there at once, never sliding.
        world.mark_rollback_jumps().map_err(refused)?;
        if let Ok(mut families) = world.resource_mut::<FamilySteps>() {
            families.go_back(next);
        }
        let _told = world.tell_rolled_back(registry, track, next);
        cell_in(ctx.owner_state())?.place_turn(Turn::Back { next, start });
        tell_rewound(registry, (track, to, next), by);
        say_way_back(ctx.site(), kept);
        Ok(RollbackRestoreResult {
            next_tick: next.0,
            restored: report.changes(),
            rows: report.rows,
            births_undone: report.births_undone,
            deaths_undone: report.deaths_undone,
            resources: report.resources,
        })
    }

    /// What `frame.rollback.restore` would do.
    #[plan]
    fn frame_rollback_restore_plan(
        args: &RollbackRestoreArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "the track would go back to the end of its step {}, as judged at its boundary: the steps played since are undone",
                args.tick
            ),
            ..Plan::default()
        })
    }

    /// The arguments of `frame.resim.run`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.resim_run_args", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ResimRunArgs {
        /// The step whose end the track goes back to; the steps after it are played again.
        #[reflect(range(0..=u64::MAX))]
        pub from_tick: u64,
    }

    /// What `frame.resim.run` and `frame.rollback.replay` answer.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.resim_run_result", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ResimRunResult {
        /// The step the track went back to the end of.
        pub from: u64,
        /// The last step played again.
        pub to: u64,
        /// The steps played again; 0 when there was none.
        pub steps: u64,
        /// From the going back to the last of them, in microseconds.
        #[reflect(unit = "us")]
        pub duration_us: u64,
    }

    /// Take a track back to a step it keeps, then play again at once every step since.
    ///
    /// The track ends where it was. Its steps read the same game actions, and only its systems
    /// `predicted` play them: with nothing changed meanwhile, the world is the same. Neither the
    /// calls nor the topics of those steps are said again. The steps leave before every other work
    /// of the track, in several parts past `frame.resim.budget_permille`. Answers once they are
    /// played. Refused for a track that keeps no step, and for a step older than those it keeps.
    #[command(
        name = "frame.resim.run",
        effect = control,
        no_way_back(reason = "the state of the track, in place of which the one its steps give again comes"),
        errors(
            CONTROL_IN_PROGRESS,
            NO_ROLLBACK_WINDOW,
            RESIM_IN_GROUP,
            ROLLBACK_BEFORE_LOAD,
            ROLLBACK_TOO_OLD,
            t3dd_command::codes::INVALID_ARGUMENTS,
        ),
        example(args = "{\"from_tick\":\"120\"}"),
    )]
    fn frame_resim_run(
        args: &ResimRunArgs,
        result: &mut ResimRunResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (track, next) = (ctx.site().track(), ctx.site().tick());
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let cell = judged(cell_in(ctx.owner_state()), (track, retry_after_ms))?;
        let Some(rewind) = cell.rewind.as_deref() else {
            return Err(errors::no_window(track));
        };
        if args.from_tick >= next.0 {
            return Err(errors::not_behind(next));
        }
        let (from, last) = (
            TickIndex(args.from_tick),
            TickIndex(next.0.saturating_sub(1)),
        );
        if from == last {
            (result.from, result.to) = (from.0, last.0);
            return Ok(Applied::Unchanged);
        }
        if !rewind.journal.whole_after(from) {
            return Err(errors::actions_gone(track, rewind.journal.whole_from()));
        }
        let scope = rewind.scope();
        let again = Again {
            from,
            last,
            before: next,
            branch: false,
            held: ctx.site().hold_answer()?,
        };
        play_again(ctx, track, again, scope)?;
        Ok(Applied::Pending)
    }

    /// What `frame.resim.run` would do.
    #[plan]
    fn frame_resim_run_plan(
        args: &ResimRunArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "the track would go back to the end of its step {}, as judged at its boundary, then play again every step since",
                args.from_tick
            ),
            ..Plan::default()
        })
    }

    /// Play again what the last going back of a track left.
    ///
    /// The track goes back to the step `frame.rollback.restore` took it to, then plays the game
    /// actions it had left there, up to where it was: its world is again the one it had. What it
    /// played since is left in turn: asked again, the two change places. Answers once the steps are
    /// played. Refused when nothing was left, or once that step is older than those the track keeps.
    #[command(
        name = "frame.rollback.replay",
        effect = destroy,
        undone_by(
            command = "frame.rollback.replay",
            while = "the step gone back to is still in the window and frame.rollback.keep_abandoned is on"
        ),
        errors(
            CONTROL_IN_PROGRESS,
            NO_ROLLBACK_WINDOW,
            RESIM_IN_GROUP,
            ROLLBACK_BEFORE_LOAD,
            ROLLBACK_BRANCH_EXPIRED,
            ROLLBACK_NO_BRANCH,
            ROLLBACK_TOO_OLD,
        ),
        example(args = "{}"),
    )]
    fn frame_rollback_replay(
        _args: &NoArgs,
        _result: &mut ResimRunResult,
        ctx: &mut DestroyCtx<'_>,
    ) -> HandlerResult {
        let (track, next) = (ctx.site().track(), ctx.site().tick());
        let (registry, by) = (ctx.site().registry(), ctx.site().invocation());
        let retry_after_ms = registry.retry_after_ms(track);
        let cell = judged(cell_in(ctx.owner_state()), (track, retry_after_ms))?;
        let Some(rewind) = cell.rewind.as_deref() else {
            return Err(errors::no_window(track));
        };
        let (scope, expired) = (rewind.scope(), rewind.branch_expired());
        let branch = rewind.journal.branch.filter(|(from, last)| last > from);
        let Some((from, last)) = branch else {
            let floor = world_of(ctx.world()?)?.rollback_status().floor;
            return Err(errors::no_branch(track, expired.then_some(floor)));
        };
        let again = Again {
            from,
            last,
            before: next,
            branch: true,
            held: ctx.site().hold_answer()?,
        };
        play_again(ctx, track, again, scope)?;
        let _told = world_of(ctx.world()?)?.tell_rolled_back(registry, track, next);
        tell_rewound(registry, (track, from, next), by);
        say_way_back(ctx.site(), true);
        Ok(Applied::Pending)
    }

    /// What `frame.rollback.replay` would do.
    #[plan]
    fn frame_rollback_replay_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: String::from(
                "the track would play again what its last going back left, as judged at its boundary, and leave what it played since",
            ),
            ..Plan::default()
        })
    }

    /// What `frame.resim.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.resim_status_result", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ResimStatusResult {
        /// Whether the track keeps its steps.
        pub predicting: bool,
        /// The steps it keeps.
        pub window: u32,
        /// The oldest step it goes back to.
        pub floor: u64,
        /// The last step it keeps.
        pub newest: u64,
        /// The times it played steps again.
        pub bursts: u64,
        /// The times they left in several parts, past `frame.resim.budget_permille`.
        pub spread: u64,
        /// The steps played again the last time.
        pub last_steps: u64,
        /// What they took, from the going back to the last of them, in microseconds.
        #[reflect(unit = "us")]
        pub last_duration_us: u64,
        /// The effects dropped since it keeps its steps: too many in a step
        /// (`frame.effects.max_per_step`), or made to appear too late (`frame.effects.late_max_ms`).
        pub effects_dropped: u64,
    }

    /// Read what a track keeps to go back, and what the steps it played again took.
    ///
    /// Everything is 0 for a track that never kept its steps.
    #[command(
        name = "frame.resim.status",
        effect = observe,
        example(args = "{}"),
    )]
    fn frame_resim_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ResimStatusResult, CommandError> {
        let world = ctx
            .world()
            .and_then(|world| world.as_any().downcast_ref::<World>())
            .ok_or_else(control_errors::no_loop)?;
        let (kept, tally) = (world.rollback_status(), ReplayGraphs::tally(world));
        Ok(ResimStatusResult {
            predicting: kept.window > 0,
            window: kept.window,
            floor: kept.floor.0,
            newest: kept.newest.0,
            bursts: tally.bursts,
            spread: tally.spread,
            last_steps: tally.last.map_or(0, |last| last.steps()),
            last_duration_us: tally.last.map_or(0, |last| last.duration_us),
            effects_dropped: world
                .resource::<crate::effects::EffectBook>()
                .map_or(0, |book| book.counts().dropped),
        })
    }

    /// Says `frame.rewound`: `track` is at the end of `to`, at the boundary of `next`.
    fn tell_rewound(
        registry: &Registry,
        (track, to, next): (TrackId, TickIndex, TickIndex),
        by: InvocationId,
    ) {
        if let Some(topic) = registry.topic(REWOUND.name) {
            let mut words = [0; EVENT_PAYLOAD_WORDS];
            let said = [u64::from(track.to_raw()), to.0];
            words[..said.len()].copy_from_slice(&said);
            let _said = registry.emit(topic, track, next, by, words);
        }
    }

    /// A track played its last steps again.
    ///
    /// Its words: `{track, from, to, steps}`: the step it went back to the end of, the last step
    /// played again, and how many they were.
    #[event_topic(name = "frame.resimulated")]
    pub type Resimulated;

    /// A track went back to an earlier step.
    ///
    /// Its words: `{track, tick}`: the step whose end it is at now; it plays the one after next.
    #[event_topic(name = "frame.rewound")]
    pub type Rewound;
}
