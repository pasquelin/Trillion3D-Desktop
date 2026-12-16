//! The game actions (DEC-136, docs/design/commandes.md §3.16): the stamp the gate sets
//! (player, source, number, date, origin), the dates on another base than the step, the
//! table of players of a world and its windows of duplicates, the bindings of a source to a
//! player, and the order of node 1. Everything here is reserved when a track or a world is
//! born and written without allocation afterwards.

use core::num::NonZeroU32;

use t3dd_base::{
    MS_PER_SECOND, NS_PER_MS, NameKey, PlayerId, Rate, RationalTime, StableId, TickIndex, Timecode,
    TimecodeFormat, TrackId,
};

use crate::decl::{CommandId, PlayArgs};
use crate::error::CommandError;
use crate::ids::{CallOrigin, InvocationId, SourceId};
use crate::settings::{defaults, names};

/// The name a time base registered under: an audio clock, a source of time codes, a
/// sequence.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimeBaseName(pub NameKey);

/// An audio clock is a time base: same registry, same listing.
pub type AudioClockId = TimeBaseName;

/// A date: the step aimed at, or an instant on another base.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DateTarget {
    /// The step aimed at.
    Tick(TickIndex),
    /// An instant of a sequence, in whole ticks at its rational rate.
    SequenceTime {
        /// The sequence.
        sequence: StableId,
        /// The instant.
        at: RationalTime,
    },
    /// A sample of the clock of an audio device: its rate is the device's (`48000/1`).
    AudioSample {
        /// The clock.
        clock: AudioClockId,
        /// The sample.
        at: RationalTime,
    },
    /// A time code of a named source, whose format the source gives; a format given here
    /// is only checked.
    Timecode {
        /// The source of time codes.
        source: TimeBaseName,
        /// The time code.
        at: Timecode,
        /// The format expected, checked against the source's.
        format: Option<TimecodeFormat>,
    },
}

/// A base of time a module registers: for a step that begins, the interval `[start, end)`
/// of its base that the step covers.
pub trait TimeBase: Send + Sync {
    /// The name it is registered under.
    fn name(&self) -> TimeBaseName;
    /// The format of its time codes, for a source of time codes.
    fn timecode_format(&self) -> Option<TimecodeFormat>;
    /// The rate of its instants: what a date on it is counted in.
    fn rate(&self) -> Rate;
    /// The interval of its base that `step` covers; `None` before the base starts.
    fn span_of_step(&self, step: TickIndex) -> Option<(RationalTime, RationalTime)>;
    /// The sequence whose time it is, for a time base of a sequence.
    fn sequence(&self) -> Option<StableId> {
        None
    }
}

/// The rank of a registered time base.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
pub struct TimeBaseIndex(pub u16);

/// The kind of a stored date.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum DateKind {
    /// A step.
    #[default]
    Tick,
    /// An instant of a sequence.
    SequenceTime,
    /// A sample of an audio clock.
    AudioSample,
    /// A time code, turned into an index of images by its source's format.
    Timecode,
}

/// The stored form of a date: names resolved by the gate, a time code turned into an index
/// of images; 24 bytes, `Copy`, no name inside the stamp.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StampTarget {
    /// The kind of date.
    pub kind: DateKind,
    /// The time base; unused for a step.
    pub base: TimeBaseIndex,
    /// The step, or the instant counted at `rate`.
    pub value: i64,
    /// The rate of `value`; unused for a step.
    pub rate: Rate,
}

impl StampTarget {
    /// The step `tick`.
    pub fn tick(tick: TickIndex) -> Self {
        Self {
            kind: DateKind::Tick,
            base: TimeBaseIndex(0),
            value: i64::try_from(tick.0).unwrap_or(i64::MAX),
            rate: Rate::whole(1),
        }
    }

    /// The step, for a date of kind `Tick`.
    pub fn as_tick(self) -> Option<TickIndex> {
        (self.kind == DateKind::Tick).then(|| TickIndex(u64::try_from(self.value).unwrap_or(0)))
    }

    /// The key of the total order among dates of the same base.
    fn order_key(self) -> (DateKind, u16, i128) {
        let key = if self.kind == DateKind::Tick {
            i128::from(self.value)
        } else {
            RationalTime::new(self.value, self.rate).to_ns_floor()
        };
        (self.kind, self.base.0, key)
    }
}

/// The stamp of a game action, set by the gate, never by the caller: 48 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayStamp {
    /// For whom the action is made: from the binding of the source.
    pub player: PlayerId,
    /// Where its numbers come from; a paired copy keeps it.
    pub source: SourceId,
    /// Its number in its source: with `source`, unique.
    pub seq: u32,
    /// The date aimed at.
    pub target: StampTarget,
    /// Where it comes from.
    pub origin: CallOrigin,
    /// A fraction of the step, reserved: 0 in P1.
    pub sub_step: u16,
}

impl PlayStamp {
    /// The key of the total order of node 1: `(date, player, source, seq)`, unique.
    pub fn order_key(&self) -> ((DateKind, u16, i128), u32, SourceId, u32) {
        (
            self.target.order_key(),
            self.player.to_raw(),
            self.source,
            self.seq,
        )
    }
}

/// What a late action does (`command.play.late_policy`): the type the setting holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "command.late_policy_choice")]
pub enum LatePolicy {
    /// Applied at the current step, `late_by` in the envelope (the default).
    #[default]
    ApplyNow,
    /// Dropped: reserved to P9, with redundant sending.
    Drop,
}

t3dd_base::define_choice_table!(LatePolicy { ApplyNow, Drop } read);

/// The bounds of node 1 for one track: `command.play.*`, read by node 1 in the version of
/// settings applied to its world, and handed in `BoundaryInput`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PlayLimits {
    /// `command.play.max_per_tick`: actions per step and per player.
    pub max_per_tick: u32,
    /// `command.play.max_lead_ms`.
    pub max_lead_ms: u32,
    /// `command.play.late_policy`.
    pub late_policy: LatePolicy,
    /// `command.play.max_players`.
    pub max_players: u32,
    /// `command.play.pending_capacity`.
    pub pending_capacity: u32,
    /// `command.play.seq_sources_per_player`.
    pub seq_sources_per_player: u32,
}

/// The values of the settings `command.play.*` that size the bounds of node 1, as the facade
/// reads them from its set: one field per setting, by its name, so that two counts of the same
/// type never cross unseen. `None` is a setting left `auto`, whose rule `PlayLimits::from_values`
/// plays. The default is the declared default of each setting, both rules `auto`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PlayValues {
    /// `command.play.max_per_second`: actions per second and per player. It serves only the
    /// rule `auto` of `max_per_tick`; a `max_per_tick` given takes its place, and it then
    /// applies to nothing.
    pub max_per_second: u32,
    /// `command.play.max_per_tick`, the one quota applied, per step and per player; `None` for
    /// `auto`: ⌈`max_per_second` ÷ the rate⌉, brought into the range of the setting, so that
    /// past `PLAY_MAX_PER_TICK_MOST` the quota per step is the stricter and cuts under
    /// `max_per_second`.
    pub max_per_tick: Option<u32>,
    /// `command.play.max_lead_ms`.
    pub max_lead_ms: u32,
    /// `command.play.late_policy`.
    pub late_policy: LatePolicy,
    /// `command.play.max_players`.
    pub max_players: u32,
    /// `command.play.pending_capacity`; `None` for `auto`.
    pub pending_capacity: Option<u32>,
    /// `command.play.seq_sources_per_player`.
    pub seq_sources_per_player: u32,
}

impl Default for PlayValues {
    fn default() -> Self {
        Self {
            max_per_second: defaults::PLAY_MAX_PER_SECOND,
            max_per_tick: None,
            max_lead_ms: defaults::PLAY_MAX_LEAD_MS,
            late_policy: LatePolicy::default(),
            max_players: defaults::PLAY_MAX_PLAYERS,
            pending_capacity: None,
            seq_sources_per_player: defaults::PLAY_SEQ_SOURCES_PER_PLAYER,
        }
    }
}

/// Setting bound (command.play.pending_capacity): the smallest table of dated actions of a
/// track.
pub const PLAY_PENDING_CAPACITY_LEAST: u32 = 16;

/// Setting bound (command.play.pending_capacity): the largest table of dated actions of a
/// track, where its rule stops.
pub const PLAY_PENDING_CAPACITY_MOST: u32 = 1_048_576;

/// Setting bound (command.play.max_per_second): one action per second.
pub const PLAY_MAX_PER_SECOND_LEAST: u32 = 1;

/// Setting bound (command.play.max_per_second): the most actions per second and per player.
pub const PLAY_MAX_PER_SECOND_MOST: u32 = 100_000;

/// Setting bound (command.play.max_per_tick): one action per step.
pub const PLAY_MAX_PER_TICK_LEAST: u32 = 1;

/// Setting bound (command.play.max_per_tick): the most actions per step and per player.
pub const PLAY_MAX_PER_TICK_MOST: u32 = 4096;

/// Setting bound (command.play.max_lead_ms): no lead, every action aims at the next step.
pub const PLAY_MAX_LEAD_MS_LEAST: u32 = 0;

/// Setting bound (command.play.max_lead_ms): two seconds ahead.
pub const PLAY_MAX_LEAD_MS_MOST: u32 = 2000;

/// Setting bound (command.play.max_players): a solo world.
pub const PLAY_MAX_PLAYERS_LEAST: u32 = 1;

/// Setting bound (command.play.max_players): the most players of a world.
pub const PLAY_MAX_PLAYERS_MOST: u32 = 65_536;

/// Setting bound (command.play.seq_sources_per_player): one source per player.
pub const PLAY_SEQ_SOURCES_PER_PLAYER_LEAST: u32 = 1;

/// Setting bound (command.play.seq_sources_per_player): the most sources per player.
pub const PLAY_SEQ_SOURCES_PER_PLAYER_MOST: u32 = 64;

/// Setting bound (command.play.pair_queue_capacity): the smallest lane of a pair.
pub const PLAY_PAIR_QUEUE_CAPACITY_LEAST: u32 = 16;

/// Setting bound (command.play.pair_queue_capacity): the largest lane of a pair; its rule
/// stops there.
pub const PLAY_PAIR_QUEUE_CAPACITY_MOST: u32 = 1_048_576;

/// Setting bound (command.play.log_capacity): no journal.
pub const PLAY_LOG_CAPACITY_LEAST: u32 = 0;

/// Setting bound (command.play.log_capacity): the largest journal of a track; its rule stops
/// there.
pub const PLAY_LOG_CAPACITY_MOST: u32 = 1_048_576;

impl PlayLimits {
    /// The defaults of the settings `command.play.*` at a whole rate of steps, both rules
    /// `auto` played (`from_values`). A rate of steps is at least one a second
    /// (`frame.sim.rate_hz`): its type says it.
    pub fn with_rules(steps_per_second: NonZeroU32) -> Self {
        // A rate above `Rate::WHOLE_MAX` gives the same limits as `Rate::WHOLE_MAX`: one
        // action per step, and the table of dated actions at its upper bound. Bounded so, and
        // never zero by its type, the rate is one `Rate::whole` takes.
        let rate = Rate::whole(steps_per_second.get().min(Rate::WHOLE_MAX));
        Self::from_values(PlayValues::default(), rate)
    }

    /// The bounds of node 1 that the values of the settings `command.play.*` give at the
    /// rate of simulation `rate`, rational (`30000/1001` is counted exactly, never rounded to
    /// a whole rate). The rules `auto` are written here, and nowhere else, and each gives a
    /// value of the range of its setting: `max_per_tick` absent (`auto`) is ⌈`max_per_second`
    /// ÷ the rate⌉, from `PLAY_MAX_PER_TICK_LEAST` to `PLAY_MAX_PER_TICK_MOST`;
    /// `pending_capacity` absent is that many actions per step, times `max_players`, times the
    /// steps of the lead (⌈`max_lead_ms` × the rate ÷ one second⌉, at least one), from
    /// `PLAY_PENDING_CAPACITY_LEAST` to `PLAY_PENDING_CAPACITY_MOST`. A value given is kept as
    /// it is: out of its range, `out_of_range` says so where the tables are reserved.
    pub fn from_values(values: PlayValues, rate: Rate) -> Self {
        let PlayValues {
            max_per_second,
            max_per_tick,
            max_lead_ms,
            late_policy,
            max_players,
            pending_capacity,
            seq_sources_per_player,
        } = values;
        // A rate is never zero (`Rate::new` refuses it): its numerator divides.
        let (num, den) = (u64::from(rate.num()), u64::from(rate.den()));
        let max_per_tick = max_per_tick.unwrap_or_else(|| {
            let per_tick = (u64::from(max_per_second) * den).div_ceil(num);
            // In the range of the setting: past its upper bound, the quota per step `auto` cuts
            // under `max_per_second`.
            u32::try_from(per_tick.min(u64::from(PLAY_MAX_PER_TICK_MOST)))
                .unwrap_or(PLAY_MAX_PER_TICK_MOST)
                .max(PLAY_MAX_PER_TICK_LEAST)
        });
        let pending_capacity = pending_capacity.unwrap_or_else(|| {
            let lead_steps = (u64::from(max_lead_ms) * num)
                .div_ceil(den * MS_PER_SECOND)
                .max(1);
            // A count per step given out of its range still sizes a table that holds one.
            let pending = u64::from(max_per_tick.max(PLAY_MAX_PER_TICK_LEAST))
                .saturating_mul(u64::from(max_players))
                .saturating_mul(lead_steps);
            // In the range of the setting: a solo world without lead still has the smallest
            // table, never one its opening refuses.
            u32::try_from(pending.min(u64::from(PLAY_PENDING_CAPACITY_MOST)))
                .unwrap_or(PLAY_PENDING_CAPACITY_MOST)
                .max(PLAY_PENDING_CAPACITY_LEAST)
        });
        Self {
            max_per_tick,
            max_lead_ms,
            late_policy,
            max_players,
            pending_capacity,
            seq_sources_per_player,
        }
    }

    /// The first limit out of its range, said with its setting and its range: the limits a
    /// table of players or the tables of a track are sized with (`command.play.max_per_tick`,
    /// `max_players`, `pending_capacity`, `seq_sources_per_player`). Run where those tables
    /// are reserved, when a world or a track is born, never at a boundary.
    pub fn out_of_range(&self) -> Option<String> {
        [
            (
                names::COMMAND_PLAY_MAX_PER_TICK,
                self.max_per_tick,
                PLAY_MAX_PER_TICK_LEAST,
                PLAY_MAX_PER_TICK_MOST,
            ),
            (
                names::COMMAND_PLAY_MAX_PLAYERS,
                self.max_players,
                PLAY_MAX_PLAYERS_LEAST,
                PLAY_MAX_PLAYERS_MOST,
            ),
            (
                names::COMMAND_PLAY_PENDING_CAPACITY,
                self.pending_capacity,
                PLAY_PENDING_CAPACITY_LEAST,
                PLAY_PENDING_CAPACITY_MOST,
            ),
            (
                names::COMMAND_PLAY_SEQ_SOURCES_PER_PLAYER,
                self.seq_sources_per_player,
                PLAY_SEQ_SOURCES_PER_PLAYER_LEAST,
                PLAY_SEQ_SOURCES_PER_PLAYER_MOST,
            ),
        ]
        .into_iter()
        .find(|(_, value, least, most)| !(least..=most).contains(&value))
        .map(|(key, value, least, most)| {
            crate::settings::out_of_range_text(key, value, least, most)
        })
    }

    /// The refusal of limits out of their range (`out_of_range`), with
    /// `command.invalid_arguments`: what the birth of a table of players and the opening of
    /// a track give back.
    pub(crate) fn checked(&self) -> Result<(), CommandError> {
        match self.out_of_range() {
            Some(outside) => Err(crate::error::built(
                crate::codes::INVALID_ARGUMENTS,
                outside,
            )),
            None => Ok(()),
        }
    }

    /// The most steps ahead an action may aim, for a step of `step_ns`.
    pub fn max_lead_steps(self, step_ns: u64) -> u64 {
        if step_ns == 0 {
            return 0;
        }
        u64::from(self.max_lead_ms) * NS_PER_MS / step_ns
    }
}

/// Fixed (structure): the numbers of a fixed window of duplicates, the bits of one word per
/// (player, source), read and written once at node 1.
pub const DUPLICATE_WINDOW: u32 = u64::BITS;

/// The window of duplicates of one source of one player.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct SeqWindow {
    /// The source, when the place is taken.
    source: Option<SourceId>,
    /// The highest number seen.
    high: u32,
    /// The numbers seen under `high`, one bit each (bit 0 is `high`).
    seen: u64,
}

/// What the window says of a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SeqVerdict {
    New,
    Duplicate,
    Stale,
}

impl SeqWindow {
    /// What the window says of `seq`, without marking it.
    fn verdict(&self, seq: u32) -> SeqVerdict {
        if self.seen == 0 || seq > self.high {
            return SeqVerdict::New;
        }
        let back = self.high - seq;
        if back >= DUPLICATE_WINDOW {
            SeqVerdict::Stale
        } else if self.seen & (1_u64 << back) != 0 {
            SeqVerdict::Duplicate
        } else {
            SeqVerdict::New
        }
    }

    /// Marks `seq` seen: once its action is admitted, never before (a refusal by quota may
    /// be sent again).
    fn mark(&mut self, seq: u32) {
        if self.seen == 0 {
            self.high = seq;
            self.seen = 1;
        } else if seq > self.high {
            let shift = seq - self.high;
            self.seen = if shift >= DUPLICATE_WINDOW {
                1
            } else {
                (self.seen << shift) | 1
            };
            self.high = seq;
        } else {
            let back = self.high - seq;
            if back < DUPLICATE_WINDOW {
                self.seen |= 1_u64 << back;
            }
        }
    }
}

/// One player of a world, and its counters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayerRow {
    /// Its identity, never reused in this world.
    pub id: PlayerId,
    /// Whether it plays on this machine.
    pub local: bool,
    /// Whether it was removed.
    pub removed: bool,
    /// The step its quota counts.
    pub quota_tick: TickIndex,
    /// The actions counted at that step.
    pub quota_used: u32,
    /// Actions applied.
    pub accepted: u64,
    /// Duplicates refused.
    pub duplicates: u64,
    /// Numbers older than the window.
    pub stale: u64,
    /// Refusals by quota.
    pub rate_limited: u64,
    /// Late actions applied.
    pub late: u64,
}

/// The players of one world (a resource of the world by itself): fixed capacity, windows of
/// duplicates per (player, source), counters per step. Reserved when the world is born; copied
/// without allocation.
#[derive(Clone, Debug)]
pub struct PlayerTable {
    rows: Vec<PlayerRow>,
    windows: Vec<SeqWindow>,
    sources_per_player: usize,
    capacity: usize,
    next_id: u32,
    /// One more at each player added or removed and at each copy: what the published list
    /// compares to publish only a change.
    revision: u64,
}

/// What node 1 decides for one action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Admission {
    /// Applied.
    Apply,
    /// A duplicate of an action already applied: `unchanged`, warning `play.duplicate`.
    Duplicate,
    /// The player is unknown or removed.
    UnknownPlayer,
    /// The quota of the player for this step is spent.
    RateLimited,
    /// More living sources for the player than its windows.
    TooManySources,
}

impl PlayerTable {
    /// A table of `limits.max_players` players, every place reserved now, each with
    /// `limits.seq_sources_per_player` windows. A limit out of its range
    /// (`PlayLimits::out_of_range`) is refused with `command.invalid_arguments` and the range,
    /// never brought back into it: the limits of a world come checked by the registry of
    /// settings, code without one may hand any.
    pub fn new(limits: &PlayLimits) -> Result<Self, CommandError> {
        limits.checked()?;
        let capacity = usize::try_from(limits.max_players).unwrap_or(usize::MAX);
        let per = usize::try_from(limits.seq_sources_per_player).unwrap_or(usize::MAX);
        Ok(Self {
            rows: Vec::with_capacity(capacity),
            windows: Vec::with_capacity(capacity.saturating_mul(per)),
            sources_per_player: per,
            capacity,
            next_id: PlayerId::FIRST_LOCAL.to_raw(),
            revision: 0,
        })
    }

    /// The revision of the table: one more at each change of its players.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Adds a player: the next number, never reused in this world, so the same on replay.
    pub fn add(&mut self, local: bool) -> Option<PlayerId> {
        if self.rows.len() >= self.capacity {
            return None;
        }
        let id = PlayerId::from_raw(self.next_id);
        self.next_id = self.next_id.checked_add(1)?;
        self.rows.push(PlayerRow {
            id,
            local,
            removed: false,
            quota_tick: TickIndex(u64::MAX),
            quota_used: 0,
            accepted: 0,
            duplicates: 0,
            stale: 0,
            rate_limited: 0,
            late: 0,
        });
        self.windows.extend(core::iter::repeat_n(
            SeqWindow::default(),
            self.sources_per_player,
        ));
        self.revision += 1;
        Some(id)
    }

    /// Removes a player; its later actions are refused.
    pub fn remove(&mut self, player: PlayerId) -> bool {
        match self.row_mut(player) {
            Some(row) if !row.removed => {
                row.removed = true;
                self.revision += 1;
                true
            }
            _ => false,
        }
    }

    /// The players, removed ones included.
    pub fn rows(&self) -> &[PlayerRow] {
        &self.rows
    }

    /// The number the next player takes.
    pub fn next_id(&self) -> PlayerId {
        PlayerId::from_raw(self.next_id)
    }

    /// Whether `player` plays in this world now.
    pub fn is_live(&self, player: PlayerId) -> bool {
        self.rank(player)
            .is_some_and(|rank| !self.rows[rank].removed)
    }

    /// The row of `player`: numbers are issued in order from `FIRST_LOCAL` and a row is never
    /// taken out, so the row is the number less the first.
    fn rank(&self, player: PlayerId) -> Option<usize> {
        let rank = player
            .to_raw()
            .checked_sub(PlayerId::FIRST_LOCAL.to_raw())?;
        let rank = usize::try_from(rank).ok()?;
        (rank < self.rows.len()).then_some(rank)
    }

    fn row_mut(&mut self, player: PlayerId) -> Option<&mut PlayerRow> {
        let rank = self.rank(player)?;
        self.rows.get_mut(rank)
    }

    /// The decision of node 1 for one action at step `tick`: player known, duplicate for an
    /// origin that may resend, quota of the player for this step (a quota of 0 means the
    /// limit of the track). Never allocates.
    pub fn admit(
        &mut self,
        stamp: &PlayStamp,
        tick: TickIndex,
        quota: u32,
        late: bool,
    ) -> Admission {
        if stamp.player == PlayerId::WORLD {
            return Admission::Apply;
        }
        let Some(rank) = self.rank(stamp.player) else {
            return Admission::UnknownPlayer;
        };
        if self.rows[rank].removed {
            return Admission::UnknownPlayer;
        }
        let mut window_place = None;
        if stamp.origin.may_resend() {
            let start = rank * self.sources_per_player;
            let windows = &self.windows[start..start + self.sources_per_player];
            let place = windows
                .iter()
                .position(|window| window.source == Some(stamp.source))
                .or_else(|| windows.iter().position(|window| window.source.is_none()));
            let Some(place) = place else {
                return Admission::TooManySources;
            };
            let window = &windows[place];
            let verdict = if window.source == Some(stamp.source) {
                window.verdict(stamp.seq)
            } else {
                SeqVerdict::New
            };
            match verdict {
                SeqVerdict::New => window_place = Some(start + place),
                SeqVerdict::Duplicate => {
                    self.rows[rank].duplicates += 1;
                    return Admission::Duplicate;
                }
                SeqVerdict::Stale => {
                    self.rows[rank].stale += 1;
                    return Admission::Duplicate;
                }
            }
        }
        let row = &mut self.rows[rank];
        if row.quota_tick != tick {
            row.quota_tick = tick;
            row.quota_used = 0;
        }
        if row.quota_used >= quota {
            row.rate_limited += 1;
            return Admission::RateLimited;
        }
        // Admitted: its number is seen from now on, its place taken by its source.
        if let Some(place) = window_place {
            let window = &mut self.windows[place];
            window.source = Some(stamp.source);
            window.mark(stamp.seq);
        }
        row.quota_used += 1;
        row.accepted += 1;
        if late {
            row.late += 1;
        }
        Admission::Apply
    }

    /// Frees the windows of a source that ended (a closed connection, a finished replay). A
    /// source of a replay (`run` not 0) ends with its replay: every source derived for that
    /// replay is freed with it.
    pub fn source_ended(&mut self, source: SourceId) {
        for window in &mut self.windows {
            let ended = window
                .source
                .is_some_and(|held| held == source || (source.run != 0 && held.run == source.run));
            if ended {
                *window = SeqWindow::default();
            }
        }
    }

    /// The places taken in the windows of duplicates, every player together.
    #[cfg(test)]
    pub(crate) fn places_taken(&self) -> usize {
        self.windows
            .iter()
            .filter(|window| window.source.is_some())
            .count()
    }

    /// Copies this table into `dst`, of the same capacity: no allocation.
    pub fn copy_into(&self, dst: &mut PlayerTable) {
        dst.rows.clear();
        dst.rows.extend_from_slice(&self.rows);
        dst.windows.clear();
        dst.windows.extend_from_slice(&self.windows);
        dst.sources_per_player = self.sources_per_player;
        dst.capacity = self.capacity;
        dst.next_id = self.next_id;
        // A table replaced is published again.
        dst.revision = dst.revision.max(self.revision) + 1;
    }
}

/// The bindings of one source to a player per track: written by the thread that owns the
/// source. By default, a source is bound to the local player 0 of the track it aims.
#[derive(Clone, Debug, Default)]
pub struct PlayBindings {
    bound: Vec<(TrackId, PlayerId)>,
}

impl PlayBindings {
    /// The player of `track`.
    pub fn player(&self, track: TrackId) -> PlayerId {
        self.bound
            .iter()
            .find(|(bound, _)| *bound == track)
            .map_or(PlayerId::FIRST_LOCAL, |(_, player)| *player)
    }

    /// Binds the source to `player` on `track`.
    pub fn set(&mut self, track: TrackId, player: PlayerId) {
        match self.bound.iter_mut().find(|(bound, _)| *bound == track) {
            Some(entry) => entry.1 = player,
            None => self.bound.push((track, player)),
        }
    }
}

/// What `play.player.add` and `play.player.remove` ask of a world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerChange {
    /// A player more.
    Add,
    /// That player removed.
    Remove(PlayerId),
}

/// A change of players dated for a group of worlds (`Registry::date_player_change`): the call
/// that asked for it, the change, the step it applies at in each world, and the track whose
/// world ends the call, the one that received it. Copied by value, no pointer: its 32 bytes are
/// the sum of its fields, padding included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DatedPlayerChange {
    /// The call that asked for the change.
    pub call: InvocationId,
    /// The change.
    pub change: PlayerChange,
    /// The step it applies at, in every world of the group.
    pub at: TickIndex,
    /// The track whose world ends the call, once: the one that received it.
    pub answered_by: TrackId,
}

/// The receipt of a change of players deposited for a group: the call it ends and the track that
/// answers it. Only a deposit (`Registry::date_player_change`) makes one, so that a route dated
/// for a group is never said without a change deposited.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DepositedChange {
    pub(crate) call: InvocationId,
    pub(crate) answered_by: TrackId,
}

/// What a change of players did in one world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlayerChangeOutcome {
    /// That player was added.
    Added(PlayerId),
    /// That player was removed.
    Removed(PlayerId),
    /// That player was unknown or removed already: nothing changed.
    NotPlaying(PlayerId),
}

impl PlayerChangeOutcome {
    /// The player the change was about.
    pub fn player(&self) -> PlayerId {
        match *self {
            Self::Added(player) | Self::Removed(player) | Self::NotPlaying(player) => player,
        }
    }

    /// What the call of the change answers: `done` for a change made, `unchanged` otherwise.
    pub(crate) fn applied(&self) -> crate::decl::Applied {
        match self {
            Self::Added(_) | Self::Removed(_) => crate::decl::Applied::Done,
            Self::NotPlaying(_) => crate::decl::Applied::Unchanged,
        }
    }
}

/// Applies `change` to the players of one world: the one way a player is added or removed by a
/// command, alone (`play.player.add`, `play.player.remove`) or dated for a group, so that both
/// give the same player, the same error and the same outcome. Never allocates: the table is
/// reserved when its world is born.
pub(crate) fn change_players(
    table: &mut PlayerTable,
    change: PlayerChange,
) -> Result<PlayerChangeOutcome, CommandError> {
    match change {
        PlayerChange::Add => table
            .add(true)
            .map(PlayerChangeOutcome::Added)
            .ok_or_else(|| {
                CommandError::new(
                    crate::codes::TOO_MANY_PLAYERS,
                    t3dd_base::message!("the table of players of this world is full"),
                )
            }),
        PlayerChange::Remove(player) => Ok(if table.remove(player) {
            PlayerChangeOutcome::Removed(player)
        } else {
            PlayerChangeOutcome::NotPlaying(player)
        }),
    }
}

/// Where a change of the players of a world is applied, as the hook of its boundary says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChangeRoute {
    /// At this boundary, in this world.
    Here,
    /// Not here: the hook dated the change for every world of its group, at the same step in
    /// each, under the invocation of the call that asked for it, and holds the receipt of that
    /// deposit; the call is answered `pending`, marked that its answer follows, without touching
    /// this world, and ends when the dated change applies in the world that answers it.
    DatedForGroup(DepositedChange),
}

/// Called by node 1 around each game action it applies and before each change of the
/// players of its world (`BoundaryInput::hook`): a pair of tracks copies its actions and
/// dates its changes of players there, a journal keeps the actions. Without a hook, the
/// boundary reads one `Option` per game action and per call of a surface, nothing more.
pub trait BoundaryHook: Send {
    /// Before an admitted action is applied, in the order of the stamps; a refusal fails its
    /// call with the error given, and the action is applied nowhere.
    fn before_input(&mut self, stamp: &PlayStamp, command: CommandId) -> Result<(), CommandError>;
    /// After the action is applied, its handler having succeeded: not called for an action
    /// refused or failed.
    fn after_input(&mut self, stamp: &PlayStamp, command: CommandId, args: &dyn PlayArgs);
    /// Before `play.player.add` or `play.player.remove` is applied, for the call `call`:
    /// where it applies. A refusal (a deposit refused, say) fails the call with the error given,
    /// and the change is applied nowhere.
    fn player_change(
        &mut self,
        call: InvocationId,
        change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError>;
    /// A change of players dated for a group applied in this world at `step`, with what it did
    /// here: told in each world of the group, so that a world can see that another differs.
    fn player_changed(
        &mut self,
        _dated: &DatedPlayerChange,
        _step: TickIndex,
        _outcome: &Result<PlayerChangeOutcome, CommandError>,
    ) {
    }
}

/// The players a track publishes for the first sorting of a binding, read without a lock:
/// the count of numbers issued and a bit per removed player.
pub(crate) struct PublishedPlayers {
    /// The revision of the table published last; written by node 1 only.
    revision: core::sync::atomic::AtomicU64,
    issued: core::sync::atomic::AtomicU32,
    removed: t3dd_collections::AtomicBitSet,
}

impl PublishedPlayers {
    pub(crate) fn new(max_players: u32) -> Self {
        Self {
            revision: core::sync::atomic::AtomicU64::new(u64::MAX),
            issued: core::sync::atomic::AtomicU32::new(0),
            removed: t3dd_collections::AtomicBitSet::with_capacity(crate::boundary::index_of(
                max_players,
            )),
        }
    }

    /// The players issued in the world: one is a solo world.
    pub(crate) fn issued(&self) -> u32 {
        self.issued.load(core::sync::atomic::Ordering::Acquire)
    }

    /// Publishes a table, at node 1.
    pub(crate) fn publish(&self, table: &PlayerTable) {
        use core::sync::atomic::Ordering;
        // Nothing changed since the last publication: nothing written, its line of cache
        // left clean. Node 1 alone publishes, so a read then a write lose nothing.
        let revision = table.revision();
        if self.revision.load(Ordering::Relaxed) == revision {
            return;
        }
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::RevisionWrite);
        self.revision.store(revision, Ordering::Relaxed);
        self.issued
            .store(table.next_id().to_raw(), Ordering::Release);
        for row in table.rows() {
            let number = crate::boundary::index_of(row.id.to_raw());
            if row.removed {
                self.removed.raise(number, Ordering::Relaxed);
            } else {
                self.removed.lower(number, Ordering::Relaxed);
            }
        }
    }

    /// Forgets the table published: the next one is published whole (a track opened again).
    pub(crate) fn forget(&self) {
        self.revision
            .store(u64::MAX, core::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the published list knows `player` (issued and not removed): a first sorting,
    /// not the truth.
    pub(crate) fn knows(&self, player: PlayerId) -> PlayerKnown {
        use core::sync::atomic::Ordering;
        let raw = player.to_raw();
        if raw >= self.issued.load(Ordering::Acquire) {
            return PlayerKnown::Unknown;
        }
        if self
            .removed
            .is_up(crate::boundary::index_of(raw), Ordering::Relaxed)
        {
            PlayerKnown::Removed
        } else {
            PlayerKnown::Known
        }
    }
}

/// What the published list says of a player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlayerKnown {
    Known,
    Removed,
    Unknown,
}

/// The changes of players dated for a group that a track has still to apply, in the place of the
/// track in the registry (docs/design/commandes.md, amendment 37 point 26 (a), (e)): filled by the
/// deposits of any thread (`Registry::date_player_change`), emptied by the boundary of the track
/// alone, into its own table. Made at the first opening of the place, with
/// `command.play.max_players` places, as the published list of its players: a change in flight
/// per place of a player. A place is taken by a deposit in the generation of the table it read
/// open, before its value enters the queue marked with that generation, and given back in that
/// generation only, when a deposit is refused, before it returns, or when the change applies in
/// this world. No lock, no allocation after the making.
///
/// A deposit counts itself in flight from before its read of the table until its push
/// (`depositing`), and an opening waits, before it forgets the queue and the places of the
/// generation before, until no deposit is in flight (amendment 108 point 4): a change of the
/// generation before is in the queue before it is emptied, never pushed after, so the queue,
/// of the places alone, is never full for a change the places count. A boundary still drops a
/// change of another generation than its table's, its place given back in that generation.
#[cfg(feature = "paired-tracks")]
pub(crate) struct DatedChanges {
    /// The changes deposited, not yet taken by the boundary of the track, each with the
    /// generation of the table its deposit read open.
    queue: t3dd_collections::BoundedQueue<QueuedChange>,
    /// The places taken, in one word with the generation they are taken in
    /// (`crate::registry::taken_word`): changes deposited in that generation and not yet applied
    /// in this world, in `queue` or in the table of the boundary. Never past `places`.
    taken: core::sync::atomic::AtomicU64,
    /// The changes in `queue`, counted before each enters and after each leaves: what the
    /// boundary reads, once, to know whether it has anything to take (amendment 37 point 26 (e)).
    /// A change counted not yet in the queue makes the boundary find it empty, and take it at
    /// its next pass.
    queued: core::sync::atomic::AtomicU32,
    /// The deposits in flight, from before their read of the table to their push: what an
    /// opening waits for before it forgets the queue and the places (`Registry::open_inbound`),
    /// read and written in one total order with the flag `TrackInbound::opening`.
    depositing: core::sync::atomic::AtomicU32,
    /// The places, as the queue was made.
    places: u32,
}

/// A change in the queue of a track, with the generation of the table its deposit read open.
#[cfg(feature = "paired-tracks")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct QueuedChange {
    pub(crate) dated: DatedPlayerChange,
    pub(crate) generation: u64,
}

#[cfg(feature = "paired-tracks")]
impl DatedChanges {
    /// The changes of a place of `max_players` players, one place at least.
    pub(crate) fn new(max_players: u32) -> Self {
        let places = NonZeroU32::new(max_players).unwrap_or(NonZeroU32::MIN);
        let queue_places =
            core::num::NonZeroUsize::try_from(places).unwrap_or(core::num::NonZeroUsize::MIN);
        Self {
            queue: t3dd_collections::BoundedQueue::new(queue_places),
            taken: core::sync::atomic::AtomicU64::new(crate::registry::taken_word(0, 0)),
            queued: core::sync::atomic::AtomicU32::new(0),
            depositing: core::sync::atomic::AtomicU32::new(0),
            places: places.get(),
        }
    }

    /// The places: what the table of the boundary of the track, its table of the calls held and
    /// its table of the answers that wait take more at each opening.
    pub(crate) fn places(&self) -> usize {
        usize::try_from(self.places).unwrap_or(usize::MAX)
    }

    /// Takes a place in `generation`, while one is left and the places are still those of
    /// `generation` (`crate::registry::take_places`).
    pub(crate) fn take_place(&self, generation: u64) -> bool {
        crate::registry::take_places(&self.taken, generation, self.places, 1)
    }

    /// Gives back a place taken in `generation`: a deposit refused, a change applied in this
    /// world, or one of a generation before dropped. Nothing once an opening forgot the places
    /// of `generation` (`crate::registry::give_places`): a place of a generation before never
    /// frees one of the next.
    pub(crate) fn give_place(&self, generation: u64) {
        crate::registry::give_places(&self.taken, generation, 1);
    }

    /// Whether a change waits in the queue, deposited and not yet taken by the boundary: one
    /// atomic read without order, which the boundary makes at each of its passes. A change taken
    /// already and waiting for its step in the table of the boundary is not counted: a boundary
    /// that has nothing new to take reads the queue no more.
    pub(crate) fn any(&self) -> bool {
        self.queued.load(core::sync::atomic::Ordering::Relaxed) > 0
    }

    /// A deposit enters, before it reads the table: counted in flight, then the flag of an
    /// opening read, both in one total order with the opening, which raises its flag then reads
    /// the count. Whether it may go on: an opening under way refuses it, its count let go.
    pub(crate) fn enter_deposit(&self, opening: &core::sync::atomic::AtomicBool) -> bool {
        use core::sync::atomic::Ordering;
        self.depositing.fetch_add(1, Ordering::SeqCst);
        if opening.load(Ordering::SeqCst) {
            self.leave_deposit();
            return false;
        }
        true
    }

    /// A deposit that entered leaves, its change pushed or refused.
    pub(crate) fn leave_deposit(&self) {
        self.depositing
            .fetch_sub(1, core::sync::atomic::Ordering::SeqCst);
    }

    /// Whether a deposit is in flight: what an opening reads, after it raised its flag, until
    /// none is.
    pub(crate) fn deposits_in_flight(&self) -> bool {
        self.depositing.load(core::sync::atomic::Ordering::SeqCst) > 0
    }

    /// Puts `dated` in the queue, marked with `generation`, its place taken in it: whether it
    /// entered, which a change its places count always does (the queue holds the places).
    pub(crate) fn push(&self, dated: DatedPlayerChange, generation: u64) -> bool {
        use core::sync::atomic::Ordering;
        self.queued.fetch_add(1, Ordering::Release);
        let entered = self.queue.push(QueuedChange { dated, generation }).is_ok();
        if !entered {
            self.unqueue();
        }
        entered
    }

    /// The next change deposited, taken by the boundary of the track.
    pub(crate) fn pop(&self) -> Option<QueuedChange> {
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::DatedChangePop);
        let change = self.queue.pop();
        if change.is_some() {
            self.unqueue();
        }
        change
    }

    /// One change counted in the queue left it. The count goes up before each change enters
    /// and down after each one leaves, by the boundary or by an opening: never below zero, and
    /// a change counted down twice is caught by the tests, never hidden.
    fn unqueue(&self) {
        use core::sync::atomic::Ordering;
        let before = self.queued.fetch_sub(1, Ordering::AcqRel);
        debug_assert!(before > 0, "a change counted out of the queue twice");
    }

    /// The places taken, whatever their generation, for the tests.
    #[cfg(test)]
    pub(crate) fn taken(&self) -> u32 {
        crate::registry::taken_count(self.taken.load(core::sync::atomic::Ordering::Acquire))
    }

    /// A place opened again in `generation`, before it opens and once no deposit is in flight:
    /// its queue emptied, its places those of `generation`, none taken. The changes it held are those of the table replaced,
    /// which answers what it held. Each change taken out of the queue leaves its count as the
    /// boundary takes one: a change pushed meanwhile stays counted, never in the queue with a
    /// count of zero that the boundary would never read again.
    pub(crate) fn forget(&self, generation: u64) {
        use core::sync::atomic::Ordering;
        while self.queue.pop().is_some() {
            self.unqueue();
        }
        #[cfg(test)]
        crate::boundary::test_pause(&crate::boundary::AFTER_FORGETTING);
        self.taken.store(
            crate::registry::taken_word(generation, 0),
            Ordering::Release,
        );
    }
}

#[cfg(feature = "paired-tracks")]
impl crate::registry::Registry {
    /// Deposits the change of players `dated` in every track of `group`, under the invocation of
    /// its call, to apply at its step in each world (docs/design/commandes.md, amendment 37
    /// point 26 (a)): what the hook of a group calls in `BoundaryHook::player_change`, on node 1
    /// of the track that received the call, which it then routes with the receipt
    /// (`ChangeRoute::DatedForGroup`). All or nothing: the deposit counts itself in flight in
    /// each track of the group, then takes a place in each, in the generation of the table it
    /// reads open, those taken given back before the return when one refuses, and nothing is
    /// deposited; then the change enters the queue of each track, marked with that generation,
    /// which no opening changes while the deposit is in flight (amendment 108 point 4).
    ///
    /// `received_by` is the track whose boundary asks the hook, the one that received the call:
    /// `dated.answered_by` must name it, so that the call held there is the one the change ends,
    /// checked before anything is deposited. The hook of `frame-L9` must pass its own track
    /// there; `frame-L9` writes the test `the_group_hook_passes_its_own_track` (amendment 108
    /// point 3).
    ///
    /// Refused: a track unknown or closed when the deposit reads it, or one whose opening is
    /// under way then (`command.not_found`); an opening that begins later waits for the deposit,
    /// whose change goes with the table it read;
    /// `answered_by` other than `received_by`, `answered_by` out of the group, or a track twice
    /// in it (`command.invalid_arguments`); `at` before the step a track of the group has still
    /// to open, the one the gate gives an action without a date (`command.invalid_state`); a
    /// track whose changes in flight take every place (`play.too_many_pending`, worth
    /// retrying). A change deposited is never taken back. Cost, per track of the group: four
    /// atomic reads, three exchanges, a push in a bounded queue, in loops over the group, without
    /// recursion; no allocation, no lock. A push that fails all the same, which the places make
    /// impossible, is a visible `command.internal`, never a receipt.
    pub fn date_player_change(
        &self,
        received_by: TrackId,
        group: &[TrackId],
        dated: DatedPlayerChange,
    ) -> Result<DepositedChange, CommandError> {
        use core::sync::atomic::Ordering;
        if dated.answered_by != received_by {
            return Err(CommandError::new(
                crate::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "the track that answers the change is not the one that received its call"
                ),
            ));
        }
        if !group.contains(&dated.answered_by) {
            return Err(CommandError::new(
                crate::codes::INVALID_ARGUMENTS,
                t3dd_base::message!("the track that answers the change is not of its group"),
            ));
        }
        // Every refusal before a place is taken.
        for (rank, &track) in group.iter().enumerate() {
            if group[..rank].contains(&track) {
                return Err(CommandError::new(
                    crate::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!(
                        "track {track} is twice in the group",
                        track = u32::from(track.to_raw())
                    ),
                ));
            }
            let inbound = self
                .track(track)
                .ok_or_else(|| crate::gate::unknown_track(track))?;
            let to_open = inbound.next_tick.load(Ordering::Acquire);
            if dated.at.0 < to_open {
                return Err(CommandError::new(
                    crate::codes::INVALID_STATE,
                    t3dd_base::message!(
                        "the step of the change is already open in track {track}",
                        track = u32::from(track.to_raw())
                    ),
                ));
            }
        }
        let mut in_flight = InFlight {
            registry: self,
            group,
            entered: 0,
        };
        for (rank, &track) in group.iter().enumerate() {
            let place = self.track_place(track);
            if !place.is_some_and(|inbound| inbound.dated_changes.enter_deposit(&inbound.opening)) {
                self.give_places(&group[..rank]);
                return Err(crate::gate::unknown_track(track));
            }
            in_flight.entered = rank + 1;
            let Some((inbound, state)) = self.track_open(track) else {
                self.give_places(&group[..rank]);
                return Err(crate::gate::unknown_track(track));
            };
            if !inbound
                .dated_changes
                .take_place(crate::registry::generation_of(state))
            {
                self.give_places(&group[..rank]);
                return Err(CommandError::new(
                    crate::codes::TOO_MANY_PENDING,
                    t3dd_base::message!(
                        "the changes of players in flight in track {track} take every place",
                        track = u32::from(track.to_raw())
                    ),
                )
                .worth_retrying());
            }
        }
        #[cfg(test)]
        crate::boundary::test_pause(&crate::boundary::BEFORE_DATED_PUSH);
        // The generation of each table, read again: no opening changes it while the deposit is
        // in flight there.
        for &track in group {
            if let Some(inbound) = self.track_place(track) {
                let generation = inbound.generation();
                if !inbound.dated_changes.push(dated, generation) {
                    inbound.dated_changes.give_place(generation);
                    return Err(crate::gate::internal());
                }
            }
        }
        drop(in_flight);
        Ok(DepositedChange {
            call: dated.call,
            answered_by: dated.answered_by,
        })
    }

    /// Gives back the place each track of `tracks` took for a deposit in flight, in the
    /// generation of its table, which no opening changed meanwhile.
    fn give_places(&self, tracks: &[TrackId]) {
        for &track in tracks {
            if let Some(inbound) = self.track_place(track) {
                inbound.dated_changes.give_place(inbound.generation());
            }
        }
    }
}

/// A deposit in flight in the first `entered` tracks of `group`: it leaves each when it ends,
/// whatever way it returns.
#[cfg(feature = "paired-tracks")]
struct InFlight<'r> {
    registry: &'r crate::registry::Registry,
    group: &'r [TrackId],
    entered: usize,
}

#[cfg(feature = "paired-tracks")]
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        for &track in self.group.iter().take(self.entered) {
            if let Some(inbound) = self.registry.track_place(track) {
                inbound.dated_changes.leave_deposit();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(player: u32, source: u32, seq: u32, origin: CallOrigin) -> PlayStamp {
        PlayStamp {
            player: PlayerId::from_raw(player),
            source: SourceId::live(source),
            seq,
            target: StampTarget::tick(TickIndex(1)),
            origin,
            sub_step: 0,
        }
    }

    #[test]
    fn stamp_takes_48_bytes() {
        assert_eq!(size_of::<StampTarget>(), 24);
        assert_eq!(size_of::<PlayStamp>(), 48);
    }

    /// A rate of steps of the tests.
    fn rate(hz: u32) -> NonZeroU32 {
        NonZeroU32::new(hz).unwrap_or(NonZeroU32::MIN)
    }

    /// The limits of the defaults, at `rate`, with `max_per_tick` and `pending_capacity`
    /// given or `auto`.
    fn defaults_at(
        rate: Rate,
        max_per_tick: Option<u32>,
        pending_capacity: Option<u32>,
    ) -> PlayLimits {
        PlayLimits::from_values(
            PlayValues {
                max_per_tick,
                pending_capacity,
                ..PlayValues::default()
            },
            rate,
        )
    }

    #[test]
    fn play_limits_from_values_follow_the_rules() {
        // The defaults give what `with_rules` gave: 600 actions a second, 250 ms of lead, 64
        // players, 4 sources each; the numbers written by hand.
        let limits = PlayLimits::with_rules(rate(120));
        assert_eq!(
            limits,
            PlayLimits {
                max_per_tick: 5,
                max_lead_ms: 250,
                late_policy: LatePolicy::ApplyNow,
                max_players: 64,
                pending_capacity: 5 * 64 * 30,
                seq_sources_per_player: 4,
            }
        );
        assert_eq!(limits, defaults_at(Rate::whole(120), None, None));
        assert_eq!(limits.max_lead_steps(8_333_333), 30);
        let at_60 = PlayLimits::with_rules(rate(60));
        assert_eq!(
            (at_60.max_per_tick, at_60.pending_capacity),
            (10, 10 * 64 * 15)
        );
        // One step a second: a lead under a step still counts one step.
        let at_1 = PlayLimits::with_rules(rate(1));
        assert_eq!((at_1.max_per_tick, at_1.pending_capacity), (600, 600 * 64));
        // A rate past the largest whole rate: one action per step, the table at its bound.
        let fastest = PlayLimits::with_rules(NonZeroU32::MAX);
        assert_eq!(
            (fastest.max_per_tick, fastest.pending_capacity),
            (1, PLAY_PENDING_CAPACITY_MOST)
        );
        // A rate that is not whole is counted exactly: at 30000/1001, ⌈600 × 1001 ÷ 30000⌉ is
        // 21 actions per step (20 at a rate rounded to 30), and ⌈250 × 30000 ÷ 1001000⌉ is 8
        // steps of lead.
        let ntsc = defaults_at(Rate::new_const(30_000, 1001), None, None);
        assert_eq!(
            (ntsc.max_per_tick, ntsc.pending_capacity),
            (21, 21 * 64 * 8)
        );
        let film = defaults_at(Rate::new_const(24_000, 1001), None, None);
        assert_eq!(
            (film.max_per_tick, film.pending_capacity),
            (26, 26 * 64 * 6)
        );
        // `max_per_tick` given is kept, and sizes the table `auto`.
        let given = defaults_at(Rate::whole(120), Some(7), None);
        assert_eq!(
            (given.max_per_tick, given.pending_capacity),
            (7, 7 * 64 * 30)
        );
        // `pending_capacity` given is kept.
        assert_eq!(
            defaults_at(Rate::whole(120), None, Some(100)).pending_capacity,
            100
        );
        // A count per step given out of its range is kept, said by `out_of_range`, and the
        // table `auto` still holds one action per step.
        let none_per_tick = defaults_at(Rate::whole(120), Some(0), None);
        assert_eq!(none_per_tick.pending_capacity, 64 * 30);
        assert!(
            none_per_tick
                .out_of_range()
                .is_some_and(|text| text.contains("command.play.max_per_tick"))
        );
        // `max_per_tick` `auto` is at least one, whatever the actions a second; the table at
        // least its smallest.
        let quiet = PlayLimits::from_values(
            PlayValues {
                max_per_second: 0,
                max_per_tick: None,
                max_lead_ms: 0,
                late_policy: LatePolicy::Drop,
                max_players: 1,
                pending_capacity: None,
                seq_sources_per_player: 1,
            },
            Rate::whole(120),
        );
        assert_eq!(
            quiet,
            PlayLimits {
                max_per_tick: 1,
                max_lead_ms: 0,
                late_policy: LatePolicy::Drop,
                max_players: 1,
                pending_capacity: PLAY_PENDING_CAPACITY_LEAST,
                seq_sources_per_player: 1,
            }
        );
        // The table `auto` stops at its upper bound.
        let crowded = PlayLimits::from_values(
            PlayValues {
                max_per_second: PLAY_MAX_PER_SECOND_MOST,
                max_lead_ms: PLAY_MAX_LEAD_MS_MOST,
                max_players: PLAY_MAX_PLAYERS_MOST,
                seq_sources_per_player: PLAY_SEQ_SOURCES_PER_PLAYER_MOST,
                ..PlayValues::default()
            },
            Rate::whole(Rate::WHOLE_MAX),
        );
        assert_eq!(crowded.pending_capacity, PLAY_PENDING_CAPACITY_MOST);
    }

    #[test]
    fn auto_play_limits_stay_inside_their_ranges() {
        // A solo game without lead at 120 steps a second: 5 × 1 × 1 places, below the smallest
        // table; the rule gives the smallest.
        let solo = PlayLimits::from_values(
            PlayValues {
                max_players: PLAY_MAX_PLAYERS_LEAST,
                max_lead_ms: PLAY_MAX_LEAD_MS_LEAST,
                ..PlayValues::default()
            },
            Rate::whole(120),
        );
        assert_eq!(solo.pending_capacity, PLAY_PENDING_CAPACITY_LEAST);
        assert_eq!(solo.out_of_range(), None);
        // The most actions a second at 24 steps a second: ⌈100 000 ÷ 24⌉ is 4 167 per step,
        // above the largest quota per step; the rule gives the largest.
        let fastest_hand = PlayLimits::from_values(
            PlayValues {
                max_per_second: PLAY_MAX_PER_SECOND_MOST,
                ..PlayValues::default()
            },
            Rate::whole(24),
        );
        assert_eq!(fastest_hand.max_per_tick, PLAY_MAX_PER_TICK_MOST);
        assert_eq!(fastest_hand.out_of_range(), None);
    }

    #[test]
    fn play_duplicates_apply_once() -> Result<(), CommandError> {
        let mut table = PlayerTable::new(&PlayLimits::with_rules(rate(120)))?;
        let player = table.add(true);
        assert_eq!(player, Some(PlayerId::FIRST_LOCAL));
        let tick = TickIndex(1);
        let first = stamp(0, 9, 3, CallOrigin::Script);
        assert_eq!(table.admit(&first, tick, 100, false), Admission::Apply);
        assert_eq!(table.admit(&first, tick, 100, false), Admission::Duplicate);
        let far = stamp(0, 9, 3 + DUPLICATE_WINDOW + 1, CallOrigin::Script);
        assert_eq!(table.admit(&far, tick, 100, false), Admission::Apply);
        assert_eq!(table.admit(&first, tick, 100, false), Admission::Duplicate);
        assert_eq!(table.rows()[0].stale, 1);
        // A local source never resends: no window is consulted.
        let local = stamp(0, 1, 3, CallOrigin::Local);
        assert_eq!(table.admit(&local, tick, 100, false), Admission::Apply);
        assert_eq!(table.admit(&local, tick, 100, false), Admission::Apply);
        Ok(())
    }

    #[test]
    fn play_rate_limited_per_player() -> Result<(), CommandError> {
        let mut table = PlayerTable::new(&PlayLimits::with_rules(rate(120)))?;
        table.add(true);
        table.add(true);
        let tick = TickIndex(4);
        for seq in 0..5 {
            assert_eq!(
                table.admit(&stamp(0, 1, seq, CallOrigin::Local), tick, 5, false),
                Admission::Apply
            );
        }
        assert_eq!(
            table.admit(&stamp(0, 1, 5, CallOrigin::Local), tick, 5, false),
            Admission::RateLimited
        );
        assert_eq!(
            table.admit(&stamp(1, 1, 6, CallOrigin::Local), tick, 5, false),
            Admission::Apply
        );
        assert_eq!(
            table.admit(&stamp(0, 1, 7, CallOrigin::Local), TickIndex(5), 5, false),
            Admission::Apply
        );
        assert_eq!(table.rows()[0].rate_limited, 1);
        Ok(())
    }

    #[test]
    fn play_source_places_freed_at_end() -> Result<(), CommandError> {
        let limits = PlayLimits::with_rules(rate(120));
        let mut table = PlayerTable::new(&limits)?;
        table.add(true);
        let tick = TickIndex(1);
        for source in 0..limits.seq_sources_per_player {
            assert_eq!(
                table.admit(&stamp(0, source, 1, CallOrigin::Script), tick, 100, false),
                Admission::Apply
            );
        }
        let extra = stamp(0, 99, 1, CallOrigin::Script);
        assert_eq!(
            table.admit(&extra, tick, 100, false),
            Admission::TooManySources
        );
        table.source_ended(SourceId::live(0));
        assert_eq!(table.admit(&extra, tick, 100, false), Admission::Apply);
        Ok(())
    }

    #[test]
    fn removed_player_is_unknown_and_copy_allocates_nothing() -> Result<(), CommandError> {
        let limits = PlayLimits::with_rules(rate(120));
        let mut table = PlayerTable::new(&limits)?;
        let Some(player) = table.add(true) else {
            panic!("a table of 64 takes a player");
        };
        assert!(table.remove(player));
        assert_eq!(
            table.admit(&stamp(0, 1, 1, CallOrigin::Local), TickIndex(1), 5, false),
            Admission::UnknownPlayer
        );
        let mut copy = PlayerTable::new(&limits)?;
        let allocations = allocation_counter::measure(|| table.copy_into(&mut copy)).count_total;
        assert_eq!(allocations, 0);
        assert_eq!(copy.rows(), table.rows());
        let published = PublishedPlayers::new(limits.max_players);
        published.publish(&table);
        assert_eq!(published.knows(player), PlayerKnown::Removed);
        assert_eq!(published.knows(PlayerId::from_raw(1)), PlayerKnown::Unknown);
        Ok(())
    }
}
