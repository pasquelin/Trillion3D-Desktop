//! The commands that make and remove a track while a host with a conductor runs
//! (`docs/design/core.md` amendment 59, `docs/design/frame.md` amendment 45): `world.track.open`
//! asks a track to be born with its world, `world.track.close` asks a track to be removed with
//! its world. Each deposits its request on the board of the modules, which the facade reads at
//! the next lot of the main track, and answers at once; the events `world.track.opened` and
//! `world.track.closed` say what came of it.

pub(crate) use set::{CLOSED, OPENED, SET as TRACK_SET};

#[t3dd_command::command_set]
mod set {
    use std::sync::Arc;

    use t3dd_base::TrackId;
    use t3dd_command::{
        CommandError, ControlCtx, NoArgs, ObserveCtx, Plan, codes as command_codes, published,
    };
    use t3dd_module::ModuleBoard;

    use super::super::forms::{
        EngineEventWords, TrackCloseArgs, TrackCloseResult, TrackOpenResult,
    };

    /// The board of the modules a host with a conductor publishes, or the refusal that says the
    /// host has none.
    fn board_of(registry: &t3dd_command::Registry) -> Result<&ModuleBoard, CommandError> {
        published::<Arc<ModuleBoard>>(registry)
            .map(|board| &**board)
            .ok_or_else(|| {
                CommandError::new(
                    command_codes::UNAVAILABLE,
                    t3dd_base::message!("this host runs no track: it makes none";
                        hint = "start the engine with its frame loop"),
                )
            })
    }

    /// Open a new track, with a new world, beside the main track.
    ///
    /// The request is deposited, and the lot of service of the main track takes it: the world
    /// is prepared in the background — its identity reserved, the types and the rules of the
    /// main world, its graphs compiled —, then born on a track of its own, paused, at the rate
    /// and in the step mode of the main track. Answers at once with the number of the birth;
    /// `world.track.opened` says the track born, or the refusal and its code. A world born
    /// runs no system of a module.
    #[command(
        name = "world.track.open",
        effect = control,
        scope = global,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn world_track_open(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TrackOpenResult, CommandError> {
        Ok(TrackOpenResult {
            ticket: board_of(ctx.registry())?.ask_track_open(),
        })
    }

    /// What `world.track.open` would do.
    #[plan]
    fn world_track_open_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        board_of(ctx.registry())?;
        Ok(Plan {
            summary: String::from("a track is born, paused, with a world of its own"),
            starts_job: true,
            ..Plan::default()
        })
    }

    /// Close a track, and its world, while the engine runs.
    ///
    /// The request is deposited, and the lot of service of the main track takes it: the track
    /// plays no lot more, and is removed once its lot is home; its world is let go in the
    /// background, its values leave the settings, its place is free for a birth. The main
    /// track is never removed. Answers at once; `world.track.closed` says the track removed,
    /// or the refusal and its code (`frame.main_track_removed`, `frame.unknown_track`).
    #[command(
        name = "world.track.close",
        effect = control,
        scope = global,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{\"track\":1}"),
    )]
    fn world_track_close(
        args: &TrackCloseArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TrackCloseResult, CommandError> {
        Ok(TrackCloseResult {
            asked: board_of(ctx.registry())?.ask_track_close(TrackId::from_raw(args.track)),
        })
    }

    /// What `world.track.close` would do.
    #[plan]
    fn world_track_close_plan(
        args: &TrackCloseArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        board_of(ctx.registry())?;
        Ok(Plan {
            summary: format!("the track {} and its world are removed", args.track),
            ..Plan::default()
        })
    }

    /// A birth asked by `world.track.open` ended.
    ///
    /// The number of the birth `world.track.open` answered; the track born, or `u64::MAX` when
    /// it was refused; the head of the hash of the code of the refusal, 0 when born; then 0.
    #[event_topic(name = "world.track.opened")]
    pub type Opened = EngineEventWords;

    /// A removal asked by `world.track.close` ended.
    ///
    /// The track; 1 when it is removed, 0 when the removal was refused; the head of the hash of
    /// the code of the refusal, 0 when removed; then 0.
    #[event_topic(name = "world.track.closed")]
    pub type Closed = EngineEventWords;
}
