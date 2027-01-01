//! The commands that make and remove a track while a host with a conductor runs
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A46.2): `world.track.open` asks a track to be born with its world,
//! `world.track.close` asks a track to be removed with its world. Each deposits its request on the
//! board of the modules, which the facade reads at the next lot of the main track, and answers at
//! once; the events `world.track.opened` and `world.track.closed` say what came of it.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_base::{NameKey, Rate};
use t3dd_collections::BoundedQueue;
use t3dd_module::{ModuleBoard, ModuleDemand};

pub(super) use set::asks_of;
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
        /// As many births asked and not taken yet wait as `frame.tracks.limit` allows.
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
    /// The pair it forms with the main track; none: a world of its own.
    pub(crate) pair: Option<PairAsk>,
}

/// A birth asked by `frame.pairing.create`, or by the role `local_pair` at the start.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PairAsk {
    /// Whether the pair plays once it is formed.
    pub(crate) resume: bool,
}

/// Fixed (structure): the queues of the births waiting, enough for every `frame.tracks.limit`:
/// the first holds the limit at the start, each next twice the one before, made only once the one
/// before is full while fewer births wait than the limit allows. A limit is at most `u16::MAX`,
/// so no queue is made past the one of rank `u16::BITS`.
const ASK_QUEUES: usize = u16::BITS as usize + 1;

/// The births `world.track.open` asks, published with the registry of a host with a conductor:
/// as many may wait as `frame.tracks.limit` in force, which the facade empties at the lot of the
/// main track, without a lock. The limit reloaded while the loop runs is given here
/// (`set_limit`), by atomic writes: a limit raised past the places made has its next queue made
/// by the call that needs it, off the loop, never by the facade.
pub(crate) struct TrackAsks {
    /// The queues of the births waiting, in the order they were made: an ask goes in the last
    /// made, the facade takes from the first that holds one.
    queues: [OnceLock<BoundedQueue<OpenAsk>>; ASK_QUEUES],
    /// The places of the first queue: `frame.tracks.limit` at the start.
    first: NonZeroUsize,
    /// The births waiting, counted as they are asked, until the facade takes them.
    waiting: AtomicUsize,
    /// The births that may wait: `frame.tracks.limit` in force.
    room: AtomicUsize,
    /// The places a track born may have: the highest `frame.tracks.limit` in force since the start,
    /// since a limit lowered removes no track.
    places: AtomicUsize,
    tickets: AtomicU64,
    board: Arc<ModuleBoard>,
}

impl TrackAsks {
    /// The asks of a host whose board is `board`, `places` births waiting at most:
    /// `frame.tracks.limit` at the start.
    pub(crate) fn new(board: Arc<ModuleBoard>, places: NonZeroUsize) -> Self {
        let queues = [const { OnceLock::new() }; ASK_QUEUES];
        if let Some(first) = queues.first() {
            let _ = first.set(BoundedQueue::new(places));
        }
        Self {
            queues,
            first: places,
            waiting: AtomicUsize::new(0),
            room: AtomicUsize::new(places.get()),
            places: AtomicUsize::new(places.get()),
            tickets: AtomicU64::new(0),
            board,
        }
    }

    /// Asks a birth of `rate` and `name`: its number; the conductor woken. Refused when as many
    /// births wait as the limit allows. A number is drawn before the place is tried, so a refusal
    /// leaves a number no birth carries: the numbers of the births grow, without being
    /// consecutive. The facade takes the births of calls that follow one another in their order;
    /// calls that overlap, from two threads, have no order between them, and their numbers say
    /// none either (a strict order would take a lock, and the calls of control play in the lot of
    /// service of the main track).
    pub(crate) fn ask(&self, rate: Option<Rate>, name: Option<NameKey>) -> Option<u64> {
        self.ask_birth(rate, name, None)
    }

    /// Asks the birth of the authority the main track becomes the mirror of, as `ask` does.
    pub(crate) fn ask_pair(&self, pair: PairAsk) -> Option<u64> {
        self.ask_birth(None, None, Some(pair))
    }

    fn ask_birth(
        &self,
        rate: Option<Rate>,
        name: Option<NameKey>,
        pair: Option<PairAsk>,
    ) -> Option<u64> {
        let ticket = self.tickets.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let room = self.room.load(Ordering::SeqCst);
        self.waiting
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |waiting| {
                (waiting < room).then_some(waiting + 1)
            })
            .ok()?;
        let ask = OpenAsk {
            ticket,
            rate,
            name,
            pair,
        };
        if self.deposit(ask).is_err() {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        self.board.raise(ModuleDemand::TRACKS);
        Some(ticket)
    }

    /// Deposits `ask` in the last queue made; that one full, in the next, made now, twice as
    /// large: what waits in the queues before was asked by a call that ended before, and the
    /// facade takes it first. A call that overlaps one making the next queue may still deposit in
    /// the one before, a place freed meanwhile: the two calls have no order between them. Gives
    /// `ask` back past the last queue, which a limit within its bounds never reaches.
    fn deposit(&self, mut ask: OpenAsk) -> Result<(), OpenAsk> {
        let made = self
            .queues
            .iter()
            .take_while(|queue| queue.get().is_some())
            .count();
        let mut rank = made.saturating_sub(1);
        loop {
            let Some(cell) = self.queues.get(rank) else {
                return Err(ask);
            };
            let queue = cell.get_or_init(|| BoundedQueue::new(self.places_of(rank)));
            match queue.push(ask) {
                Ok(()) => return Ok(()),
                Err(back) => ask = back,
            }
            rank += 1;
        }
    }

    /// The places of the queue of rank `rank`: the first's, doubled at each rank, saturated.
    fn places_of(&self, rank: usize) -> NonZeroUsize {
        let doubled = u32::try_from(rank)
            .ok()
            .and_then(|rank| self.first.get().checked_shl(rank))
            .filter(|doubled| doubled >> rank == self.first.get());
        doubled
            .and_then(NonZeroUsize::new)
            .unwrap_or(NonZeroUsize::MAX)
    }

    /// The next birth asked, in the order they were deposited: from the first queue that holds
    /// one.
    pub(crate) fn next(&self) -> Option<OpenAsk> {
        let ask = self
            .queues
            .iter()
            .map_while(OnceLock::get)
            .find_map(BoundedQueue::pop)?;
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        Some(ask)
    }

    /// The places a track born may have: the highest `frame.tracks.limit` in force since the start.
    /// A track added while free places are held may live past this: the limit counts the tracks,
    /// not the places.
    pub(crate) fn places(&self) -> usize {
        self.places.load(Ordering::SeqCst)
    }

    /// `frame.tracks.limit` reloaded while the loop runs: as many births may wait as `limit`
    /// from now on, those that wait already kept; the places a track born may have grow with it,
    /// and never shrink. Two atomic writes, nothing allocated.
    pub(crate) fn set_limit(&self, limit: NonZeroUsize) {
        self.room.store(limit.get(), Ordering::SeqCst);
        self.places.fetch_max(limit.get(), Ordering::SeqCst);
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
    pub(in crate::engine_commands) fn asks_of(
        registry: &t3dd_command::Registry,
    ) -> Result<&TrackAsks, CommandError> {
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

    /// The track `args` names, checked: a place under the limit, whose track the lot of service
    /// judges — one born this very cycle is not on the board yet —, or, past it, a track the board
    /// of the loop says living.
    fn closed_track(
        args: &TrackCloseArgs,
        asks: &TrackAsks,
        registry: &t3dd_command::Registry,
    ) -> Result<TrackId, CommandError> {
        let track = TrackId::from_raw(args.track);
        let may_live = usize::from(args.track) < asks.places()
            || published::<t3dd_frame::commands::StatusReader>(registry)
                .is_some_and(|reader| reader.lives(track));
        if !may_live {
            return Err(CommandError::new(
                t3dd_frame::track::codes::UNKNOWN_TRACK,
                t3dd_base::message!("no track {track} lives", track = args.track;
                    hint = "list the tracks"; hint_command = t3dd_frame::commands::FrameTrackListCommand::NAME),
            ));
        }
        Ok(track)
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
        no_way_back(reason = "the track and its world"),
        scope = global,
        errors(t3dd_command::codes::UNAVAILABLE, t3dd_frame::track::codes::UNKNOWN_TRACK),
        example(args = "{\"track\":1}"),
    )]
    fn world_track_close(
        args: &TrackCloseArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<TrackCloseResult, CommandError> {
        let asks = asks_of(ctx.registry())?;
        let track = closed_track(args, asks, ctx.registry())?;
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
        closed_track(args, asks_of(ctx.registry())?, ctx.registry())?;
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

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use std::sync::Arc;

    use t3dd_base::MonotonicClock;
    use t3dd_module::ModuleBoard;

    use super::TrackAsks;

    /// The board of a host of no module, the asks wake the conductor through.
    fn board() -> Arc<ModuleBoard> {
        let host = t3dd_module::ModuleHost::declare(
            &[],
            &[],
            t3dd_module::test_support::host_values(0),
            MonotonicClock::start(),
        )
        .unwrap_or_else(|refused| panic!("the host is made: {refused}"));
        host.board()
    }

    /// `count` as a limit of the tests.
    fn limit(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
    }

    /// The births asked, each `Some` when it waits.
    fn ask_each(asks: &TrackAsks, count: usize) -> Vec<Option<u64>> {
        (0..count).map(|_| asks.ask(None, None)).collect()
    }

    /// A limit raised while the loop runs lets as many births wait, in queues made by the asks
    /// that need them, and the facade takes them in the order they were asked; the places a
    /// track born may have grow with it. Faults caught: a birth refused under the limit raised; one
    /// taken out of its order; the places left at the limit at the start.
    #[test]
    fn a_limit_raised_lets_as_many_births_wait_in_their_order() {
        let asks = TrackAsks::new(board(), limit(2));
        assert_eq!(ask_each(&asks, 3), [Some(1), Some(2), None]);
        asks.set_limit(limit(7));
        assert_eq!(asks.places(), 7);
        let more = ask_each(&asks, 6);
        assert_eq!(more, [Some(4), Some(5), Some(6), Some(7), Some(8), None]);
        let taken: Vec<u64> = core::iter::from_fn(|| asks.next())
            .map(|ask| ask.ticket)
            .collect();
        assert_eq!(taken, [1, 2, 4, 5, 6, 7, 8], "in the order they were asked");
        // The queues made stay: the births wait in them again, nothing more made.
        assert_eq!(ask_each(&asks, 8).iter().flatten().count(), 7);
    }

    /// A limit lowered while the loop runs keeps the births that wait, refuses one more until
    /// fewer wait than the limit, and leaves the places a track born may have where they were: a
    /// track lives past a limit lowered. Faults caught: a birth waiting dropped; one more taken
    /// past the limit lowered; a track born before, past it, taken for one no track may be.
    #[test]
    fn a_limit_lowered_keeps_the_births_waiting_and_the_places() {
        let asks = TrackAsks::new(board(), limit(4));
        assert_eq!(ask_each(&asks, 3).iter().flatten().count(), 3);
        asks.set_limit(limit(2));
        assert_eq!(asks.places(), 4, "the places never shrink");
        assert_eq!(
            asks.ask(None, None),
            None,
            "three wait, past the limit of two"
        );
        assert_eq!(asks.next().map(|ask| ask.ticket), Some(1));
        assert_eq!(asks.next().map(|ask| ask.ticket), Some(2));
        assert_eq!(
            asks.ask(None, None),
            Some(5),
            "one waits: room for a second"
        );
        assert_eq!(asks.ask(None, None), None);
        assert_eq!(asks.next().map(|ask| ask.ticket), Some(3));
        assert_eq!(asks.next().map(|ask| ask.ticket), Some(5));
        assert!(asks.next().is_none());
    }
}
