//! The commands and the topic of the going back of a track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9), a set of its
//! own that `commands::inscribed_sets` adds under the option. Each plays at the boundary of its
//! track, at the head of its next step, and answers there.

pub use set::markers::*;
pub use set::{
    REWOUND, ResimDisableResult, ResimEnableArgs, ResimEnableResult, ResimScope,
    RollbackRestoreArgs, RollbackRestoreResult, SET,
};

#[t3dd_command::command_set(markers)]
mod set {
    use t3dd_base::{TickIndex, TrackId};
    use t3dd_command::settings::bounds::{PLAY_MAX_LEAD_MS_LEAST, PLAY_MAX_LEAD_MS_MOST};
    use t3dd_command::{
        Applied, CommandError, ControlCtx, DestroyCtx, EVENT_PAYLOAD_WORDS, HandlerResult, NoArgs,
        ObserveCtx, Plan, WorldAccess,
    };
    use t3dd_ecs::World;
    use t3dd_ecs::codes::{ROLLBACK_BEFORE_LOAD, ROLLBACK_TOO_OLD};
    use t3dd_ecs::rollback::{RollbackScope, WINDOW_TICKS_MOST};
    use t3dd_reflect::Reflect;

    use super::super::codes::{
        NO_ROLLBACK_WINDOW, RESIM_IN_GROUP, RESIM_NOTHING_TO_TRACK, RESIM_UNPREDICTED_WRITER,
    };
    use super::super::{Rewind, Turn, errors};
    use crate::commands::control_codes::CONTROL_IN_PROGRESS;
    use crate::commands::{
        ControlState, HoldWord, ORDER_AT_BOUNDARY, TrackControl, cell_in, control_errors,
    };
    use crate::family::FamilySteps;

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
    fn judged<'c>(
        cell: Result<&'c mut TrackControl, CommandError>,
        (track, retry_after_ms): (TrackId, u64),
    ) -> Result<&'c mut TrackControl, CommandError> {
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
        let types = world.types();
        if !types
            .keys()
            .any(|key| types.decl(key).is_ok_and(|decl| decl.predicted))
        {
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
        keep_laps(world, window);
        result.window = window;
        result.floor = next.0.saturating_sub(1);
        let cell = cell_in(ctx.owner_state())?;
        cell.rewind = Some(Box::new(Rewind::new(scope, window)));
        cell.place_turn(Turn::Predict(true));
        Ok(Applied::Done)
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
        errors(
            CONTROL_IN_PROGRESS,
            NO_ROLLBACK_WINDOW,
            RESIM_IN_GROUP,
            ROLLBACK_BEFORE_LOAD,
            ROLLBACK_TOO_OLD,
            t3dd_command::codes::INVALID_ARGUMENTS,
        ),
        example(args = "{\"tick\":120}"),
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
        let start = rewind.start_of(next);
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
        if let Some(topic) = registry.topic(REWOUND.name) {
            let mut words = [0; EVENT_PAYLOAD_WORDS];
            let said = [u64::from(track.to_raw()), to.0];
            words[..said.len()].copy_from_slice(&said);
            let _said = registry.emit(topic, track, next, by, words);
        }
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

    /// A track went back to an earlier step.
    ///
    /// Its words: `{track, tick}`: the step whose end it is at now; it plays the one after next.
    #[event_topic(name = "frame.rewound")]
    pub type Rewound;
}
