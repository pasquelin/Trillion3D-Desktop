//! The commands that make and remove a track while a host with a conductor runs
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 59, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 46): `world.track.open`
//! asks a track to be born with its world, `world.track.close` asks a track to be removed with
//! its world. Each deposits its request on the board of the modules, which the facade reads at
//! the next lot of the main track, and answers at once; the events `world.track.opened` and
//! `world.track.closed` say what came of it.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{NameKey, Rate};
use t3dd_collections::BoundedQueue;
use t3dd_module::{ModuleBoard, ModuleDemand};

pub(crate) use set::{CLOSED, OPENED, SET as TRACK_SET};

/// The codes of the commands of the tracks.
pub(crate) mod codes {
    t3dd_base::error_codes! {
        /// The steps per second asked for a track lie outside the bounds of
        /// `frame.sim.rate_hz`.
        pub TRACK_RATE_OUT_OF_BOUNDS = "world.track_rate_out_of_bounds";
        /// A track that lives already has the name asked for a new one: carried by the event
        /// `world.track.opened` (the head of the hash of the code), never by the answer of
        /// `world.track.open`, which answers before the name is judged at the lot of service.
        pub TRACK_NAME_TAKEN = "world.track_name_taken";
        /// The births gave as many new names as `engine.track_names` since the start, and the name
        /// asked is one more: carried by `world.track.opened`, as `TRACK_NAME_TAKEN`.
        pub TRACK_NAMES_FULL = "world.track_names_full";
        /// The births asked and not taken yet fill their queue, as many as `frame.tracks.limit`.
        pub TRACK_ASKS_FULL = "world.track_asks_full";
    }
}

/// A birth asked by `world.track.open`: its number, the steps per second and the name asked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenAsk {
    /// The number of the birth among those asked since the start.
    pub(crate) ticket: u64,
    /// The steps per second of the track, within the bounds of `frame.sim.rate_hz`; none: the
    /// rate of the main track.
    pub(crate) rate: Option<Rate>,
    /// The name its settings are resolved under; none: no name.
    pub(crate) name: Option<NameKey>,
}

/// The births `world.track.open` asks, published with the registry of a host with a conductor:
/// a queue of as many places as `frame.tracks.limit` at the start, which the facade empties at
/// the lot of the main track, without a lock.
pub(crate) struct TrackAsks {
    opens: BoundedQueue<OpenAsk>,
    tickets: AtomicU64,
    board: Arc<ModuleBoard>,
}

impl TrackAsks {
    /// The asks of a host whose board is `board`, `places` births waiting at most.
    pub(crate) fn new(board: Arc<ModuleBoard>, places: NonZeroUsize) -> Self {
        Self {
            opens: BoundedQueue::new(places),
            tickets: AtomicU64::new(0),
            board,
        }
    }

    /// Asks a birth of `rate` and `name`: its number; the conductor woken. Refused when the
    /// queue is full. A number is drawn before the queue is tried, so a refusal leaves a number
    /// no birth carries: the numbers of the births grow, without being consecutive.
    pub(crate) fn ask(&self, rate: Option<Rate>, name: Option<NameKey>) -> Option<u64> {
        let ticket = self.tickets.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        self.opens.push(OpenAsk { ticket, rate, name }).ok()?;
        self.board.raise(ModuleDemand::TRACKS);
        Some(ticket)
    }

    /// The next birth asked, in the order they were deposited.
    pub(crate) fn next(&self) -> Option<OpenAsk> {
        self.opens.pop()
    }

    /// The places of the table of the tracks, `frame.tracks.limit` at the start, which the queue
    /// has as many of: no track lives past them.
    pub(crate) fn places(&self) -> usize {
        self.opens.capacity()
    }

    /// The board the asks wake the conductor through.
    pub(crate) fn board(&self) -> &ModuleBoard {
        &self.board
    }
}

#[t3dd_command::command_set]
mod set {
    use std::sync::Arc;

    use super::super::forms::{TrackCloseArgs, TrackCloseResult, TrackOpenArgs, TrackOpenResult};
    use super::TrackAsks;
    use super::codes::{
        TRACK_ASKS_FULL, TRACK_NAME_TAKEN, TRACK_NAMES_FULL, TRACK_RATE_OUT_OF_BOUNDS,
    };
    use t3dd_base::{NameKey, Rate, TrackId};
    use t3dd_command::{
        CommandError, ControlCtx, ObserveCtx, Plan, codes as command_codes, published,
    };

    /// The asks of the births a host with a conductor publishes, or the refusal that says the
    /// host has none.
    fn asks_of(registry: &t3dd_command::Registry) -> Result<&TrackAsks, CommandError> {
        published::<Arc<TrackAsks>>(registry)
            .map(|asks| &**asks)
            .ok_or_else(unavailable)
    }

    /// The refusal of a host without a frame loop.
    fn unavailable() -> CommandError {
        CommandError::new(
            command_codes::UNAVAILABLE,
            t3dd_base::message!("this host runs no track: it makes none";
                hint = "start the engine with its frame loop"),
        )
    }

    /// The rate and the name `args` ask, checked: a rate within the bounds the declaration of
    /// `frame.sim.rate_hz` gives, a name of the grammar of a name of the engine.
    fn asked(args: &TrackOpenArgs) -> Result<(Option<Rate>, Option<NameKey>), CommandError> {
        if let Some(rate) = args.rate_hz
            && !t3dd_frame::settings::rate_within_bounds(rate)
        {
            return Err(CommandError::new(
                TRACK_RATE_OUT_OF_BOUNDS,
                t3dd_base::message!(
                    t3dd_base::joined_text!(
                        "{rate} steps per second lie outside the bounds of ",
                        t3dd_frame::settings::FrameSimSettings::RATE_HZ_NAME
                    ),
                    rate = rate;
                    hint = "read the bounds";
                    hint_command = t3dd_settings::commands::commands::DescribeCommand::NAME
                ),
            ));
        }
        let name = match args.name.as_deref() {
            Some(text) => Some(NameKey::new(text).map_err(|refused| {
                CommandError::new(
                    command_codes::INVALID_ARGUMENTS,
                    t3dd_base::message!("the name of a track is refused ({code}): a name is lower case letters, digits and `_`, from 1 to {most} bytes",
                        code = t3dd_base::HasErrorCode::code(&refused),
                        most = t3dd_base::NAME_KEY_MAX_BYTES),
                )
            })?),
            None => None,
        };
        Ok((args.rate_hz, name))
    }

    /// The track `args` names, checked: one the table may hold, under `frame.tracks.limit`.
    fn closed_track(args: &TrackCloseArgs, asks: &TrackAsks) -> Result<TrackId, CommandError> {
        if usize::from(args.track) >= asks.places() {
            return Err(CommandError::new(
                t3dd_frame::track::codes::UNKNOWN_TRACK,
                t3dd_base::message!("no track {track}: the table holds fewer places", track = args.track;
                    hint = "list the tracks"; hint_command = t3dd_frame::commands::FrameTrackListCommand::NAME),
            ));
        }
        Ok(TrackId::from_raw(args.track))
    }

    /// Open a new track, with a new world, beside the main track.
    ///
    /// The request is deposited, and the lot of service of the main track takes it: the world
    /// is prepared in the background — its identity reserved, the types and the rules of the
    /// main world, its graphs compiled —, then born on a track of its own, paused, in the step
    /// mode of the main track. `rate_hz` gives its steps per second, within the bounds of
    /// `frame.sim.rate_hz` (refused at once otherwise); without it, the rate of the main track.
    /// `name` gives the name its settings are resolved under; a name a living track holds is
    /// refused (`world.track_name_taken`, said by the event), and so is a name new to the process
    /// once the births gave as many as `engine.track_names` (`world.track_names_full`, said by the
    /// event): no track is ever born without the name asked; without it, no name. Answers at
    /// once with the number of the birth; `world.track.opened` says the track born, or the
    /// refusal and its code. A world born runs no system of a module.
    #[command(
        name = "world.track.open",
        effect = control,
        scope = global,
        errors(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_command::codes::INVALID_ARGUMENTS,
            TRACK_RATE_OUT_OF_BOUNDS,
            // Carried by the event `world.track.opened`, never by the answer.
            TRACK_NAME_TAKEN,
            TRACK_NAMES_FULL,
            TRACK_ASKS_FULL,
        ),
        example(args = "{\"rate_hz\":60,\"name\":\"preview\"}"),
    )]
    fn world_track_open(
        args: &TrackOpenArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TrackOpenResult, CommandError> {
        let (rate, name) = asked(args)?;
        let ticket = asks_of(ctx.registry())?.ask(rate, name).ok_or_else(|| {
            CommandError::new(
                TRACK_ASKS_FULL,
                t3dd_base::message!("the births asked and not taken yet fill their queue";
                    hint = "ask again once world.track.opened said the births before"),
            )
        })?;
        Ok(TrackOpenResult { ticket })
    }

    /// What `world.track.open` would do: the rate and the name checked as the call checks them.
    #[plan]
    fn world_track_open_plan(
        args: &TrackOpenArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let (rate, name) = asked(args)?;
        asks_of(ctx.registry())?;
        let rate = rate.map_or_else(
            || String::from("the rate of the main track"),
            |rate| format!("{rate} steps per second"),
        );
        let name = name.map_or_else(
            || String::from("no name"),
            |name| format!("the name {}", name.as_str()),
        );
        Ok(Plan {
            summary: format!(
                "a track is born, paused, with a world of its own, at {rate}, with {name}"
            ),
            starts_job: false,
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
        errors(t3dd_command::codes::UNAVAILABLE, t3dd_frame::track::codes::UNKNOWN_TRACK),
        example(args = "{\"track\":1}"),
    )]
    fn world_track_close(
        args: &TrackCloseArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TrackCloseResult, CommandError> {
        let asks = asks_of(ctx.registry())?;
        let track = closed_track(args, asks)?;
        Ok(TrackCloseResult {
            asked: asks.board().ask_track_close(track),
        })
    }

    /// What `world.track.close` would do.
    #[plan]
    fn world_track_close_plan(
        args: &TrackCloseArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let asks = asks_of(ctx.registry())?;
        closed_track(args, asks)?;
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
    pub type Opened;

    /// A removal asked by `world.track.close` ended.
    ///
    /// The track; 1 when it is removed, 0 when the removal was refused; the head of the hash of
    /// the code of the refusal, 0 when removed; then 0.
    #[event_topic(name = "world.track.closed")]
    pub type Closed;
}
