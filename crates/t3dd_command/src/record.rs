//! The record of the calls and the scripts (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.8.3, §3.8.4,
//! §3.18.5). The boundary writes one fixed record per applied call in the ring of its
//! track, without allocation; the arguments, canonical JSON, were written off the frame by
//! the thread that read them, in the journal of their source. A script (`t3dd.script.v1`,
//! JSON Lines) is a header (level of API, fingerprint of the catalogue, modules, seed of
//! identities) then one line per call, dated by its step, and checkpoints of fingerprints;
//! replayed, it gives the same results and the same identities.

use serde_json::{Map, Value, json};
use t3dd_base::{
    BuiltDetail, ErrorMessage, IdSource, PlayerId, SessionSeed, TickIndex, TrackId, high_half,
    low_half, word_of_halves,
};
use t3dd_collections::{FixedRecord, ReadAfter, RingReader, SequencedRing};

use crate::codes;
use crate::endpoint::{CallSource, Grants};
use crate::envelope::{ArgsRef, CallKind, Envelope, Status};
use crate::error::{CommandError, built};
use crate::gate::{CallRequest, CallTicket, RecordedStamp};
use crate::ids::{CallOrigin, InvocationId, JobId, SourceId};
use crate::play::DateTarget;
use crate::registry::{Registry, TrackInbound};

/// The identifier of the format of a script.
pub const SCRIPT_FORMAT: &str = "t3dd.script.v1";

/// The largest number of a pass of node S2 a record keeps: its last word holds it beside its
/// three bits and the steps its call waited.
const PASS_MAX: u64 = u64::MAX >> PASS_SHIFT;

/// Fixed (format): the bit of the last word of a record that says it carried a stamp.
const STAMPED_BIT: u64 = 1;

/// Fixed (format): the bit of the last word of a record that says it is the end of a job.
const JOB_END_BIT: u64 = 1 << 1;

/// Fixed (format): the bit of the last word of a record that says it is an action sampled, whose
/// value the record holds.
const SAMPLED_BIT: u64 = 1 << 2;

/// Fixed (format): the shift of the number of the pass in the last word of a record.
const PASS_SHIFT: u32 = LATE_SHIFT + u16::BITS;

/// Fixed (format): the shift of the steps the call waited in the last word of a record, above its
/// bits.
const LATE_SHIFT: u32 = 3;

/// Fixed (format): the words of the fixed record of one job started at the gate.
const JOB_START_WORDS: usize = 9;

/// Fixed (format): the shift of the track in the second word of a start, above its origin.
const START_TRACK_SHIFT: u32 = 48;

/// Fixed (format): the shift of the origin in the second word of a start, above the length of
/// its arguments.
const START_ORIGIN_SHIFT: u32 = 40;

/// Fixed (format): the mask of the origin, one byte, once shifted.
const START_ORIGIN_MASK: u64 = 0xff;

/// Fixed (format): the line of the first call of a script, after its header.
const FIRST_CALL_LINE: usize = 2;

/// Fixed (format): the words of the fixed record of one applied call.
const CALL_RECORD_WORDS: usize = 9;

/// Fixed (format): the rank of the error code of a record whose call has none, past every
/// rank of a code in the registry.
pub(crate) const NO_CODE: u32 = u32::MAX;

/// The fixed record of one applied call: no size that varies, no reference.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CallRecordEntry {
    /// The source of the call.
    pub source: u64,
    /// Its number in the source.
    pub seq: u32,
    /// The command, by rank.
    pub command: u32,
    /// The track.
    pub track: u16,
    /// The step it was applied before.
    pub tick: u64,
    /// Its rank at that step.
    pub rank: u32,
    /// Its status.
    pub status: u8,
    /// Its origin.
    pub origin: u8,
    /// The rank of its error code in the registry; `NO_CODE` for none.
    pub code: u32,
    /// Where its arguments are in the journal of its source; for an action sampled, its value
    /// itself, one word (`sampled`).
    pub args_at: u64,
    /// Their length; 0 for an action sampled.
    pub args_len: u32,
    /// The player of a game action.
    pub player: u32,
    /// The source of the stamp.
    pub stamp_source: u64,
    /// The number of the stamp.
    pub stamp_seq: u32,
    /// Whether it carried a stamp.
    pub stamped: bool,
    /// Whether it is the end of a background job, applied at a boundary or at node S2: a
    /// continuation of the call that started the job, never a call to replay.
    pub job_end: bool,
    /// Whether it is an action sampled from the inputs: no journal holds its arguments, its value
    /// is in the record.
    pub sampled: bool,
    /// In the record of the global commands, the number of the pass of node S2 that applied
    /// it: two passes may share a step (an engine at rest runs some without one), so the step
    /// and the rank alone do not order that record. At the boundary of a track, the number of
    /// the last pass begun before that boundary: a boundary ranks after the passes of that
    /// number. Below 2^45.
    pub pass: u64,
    /// How many steps after the one it aimed at a game action played, `u16::MAX` at most.
    pub late: u16,
}

impl CallRecordEntry {
    /// The record of `envelope`, applied at `tick` with `rank`, after the pass `pass` of node
    /// S2 began (at node S2, by that pass).
    pub(crate) fn of(
        registry: &Registry,
        envelope: &Envelope,
        (tick, rank, pass): (TickIndex, u32, u64),
    ) -> Self {
        let value = (envelope.kind == CallKind::Sampled)
            .then(|| crate::play_sink::word_of(envelope.args.as_deref()?))
            .flatten();
        Self {
            source: envelope.invocation.source.to_word(),
            seq: envelope.invocation.seq,
            command: envelope.command.map_or(u32::MAX, |command| command.0),
            track: envelope.track.to_raw(),
            tick: tick.0,
            rank,
            status: envelope.status as u8,
            origin: envelope.origin.byte(),
            code: envelope
                .error_code()
                .map_or(NO_CODE, |code| registry.code_rank(code)),
            args_at: value.unwrap_or(envelope.args_ref.at),
            args_len: envelope.args_ref.len,
            player: envelope.stamp.map_or(0, |stamp| stamp.player.to_raw()),
            stamp_source: envelope.stamp.map_or(0, |stamp| stamp.source.to_word()),
            stamp_seq: envelope.stamp.map_or(0, |stamp| stamp.seq),
            stamped: envelope.stamp.is_some(),
            job_end: envelope.kind == CallKind::JobEnd,
            sampled: value.is_some(),
            pass,
            late: if envelope.stamp.is_some() {
                u16::try_from(envelope.late_by).unwrap_or(u16::MAX)
            } else {
                0
            },
        }
    }

    /// The record of a command a system sent, applied at `tick` with `rank` by a boundary that
    /// began after the pass `pass` of node S2: the source of the systems, no arguments, no
    /// code; a game action carries the stamp of the systems, its number its rank.
    pub(crate) fn sent(
        (track, tick, pass): (TrackId, TickIndex, u64),
        command: crate::decl::CommandId,
        status: Status,
        rank: u32,
        stamped: bool,
    ) -> Self {
        let systems = SourceId::SYSTEM.to_word();
        Self {
            source: systems,
            seq: rank,
            command: command.0,
            track: track.to_raw(),
            tick: tick.0,
            rank,
            status: status as u8,
            origin: CallOrigin::System.byte(),
            code: NO_CODE,
            args_at: 0,
            args_len: 0,
            player: if stamped { PlayerId::WORLD.to_raw() } else { 0 },
            stamp_source: if stamped { systems } else { 0 },
            stamp_seq: if stamped { rank } else { 0 },
            stamped,
            job_end: false,
            sampled: false,
            pass,
            late: 0,
        }
    }

    /// The invocation of the call.
    pub fn invocation(&self) -> InvocationId {
        InvocationId {
            source: SourceId::from_word(self.source),
            seq: self.seq,
        }
    }
}

impl FixedRecord for CallRecordEntry {
    const WORDS: usize = CALL_RECORD_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out[0] = self.source;
        out[1] = word_of_halves(self.command, self.seq);
        out[2] = (u64::from(self.track) << 48)
            | (u64::from(self.status) << 40)
            | (u64::from(self.origin) << 32)
            | u64::from(self.rank);
        out[3] = self.tick;
        out[4] = word_of_halves(self.args_len, self.code);
        out[5] = self.args_at;
        out[6] = word_of_halves(self.stamp_seq, self.player);
        out[7] = self.stamp_source;
        out[8] = ((self.pass & PASS_MAX) << PASS_SHIFT)
            | (u64::from(self.late) << LATE_SHIFT)
            | if self.sampled { SAMPLED_BIT } else { 0 }
            | if self.job_end { JOB_END_BIT } else { 0 }
            | if self.stamped { STAMPED_BIT } else { 0 };
    }

    fn from_words(words: &[u64]) -> Self {
        Self {
            source: words[0],
            seq: high_half(words[1]),
            command: low_half(words[1]),
            track: u16::try_from(words[2] >> 48).unwrap_or(0),
            status: u8::try_from((words[2] >> 40) & 0xff).unwrap_or(0),
            origin: u8::try_from((words[2] >> 32) & 0xff).unwrap_or(0),
            rank: low_half(words[2]),
            tick: words[3],
            code: high_half(words[4]),
            args_len: low_half(words[4]),
            args_at: words[5],
            player: high_half(words[6]),
            stamp_seq: low_half(words[6]),
            stamp_source: words[7],
            stamped: words[8] & STAMPED_BIT != 0,
            job_end: words[8] & JOB_END_BIT != 0,
            sampled: words[8] & SAMPLED_BIT != 0,
            pass: words[8] >> PASS_SHIFT,
            late: u16::try_from((words[8] >> LATE_SHIFT) & u64::from(u16::MAX)).unwrap_or(0),
        }
    }
}

/// The fixed record of one job started at the gate, in the ring of the starts of its source:
/// no size that varies, no reference, nine words. Its date is the cut it saw of the record of
/// its track and of the global record, each in the ring that gave it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md
/// , §3.8.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct JobStart {
    /// Its number in the source.
    pub(crate) seq: u32,
    /// The command, by rank: of the host, or federated.
    pub(crate) command: u32,
    /// The track; the main one for a global command.
    pub(crate) track: u16,
    /// Its origin.
    pub(crate) origin: u8,
    /// The length of its arguments in the journal of its source.
    pub(crate) args_len: u32,
    /// The step a call deposited at its start would have applied before, at the earliest.
    pub(crate) tick: u64,
    /// The generation of the place of its track at its start.
    pub(crate) life: u64,
    /// The number of the ring of the record of its track it saw; 0 for none.
    pub(crate) track_ring: u32,
    /// The number of the global record it saw; 0 for none, or off the main track.
    pub(crate) global_ring: u32,
    /// The newest record of the ring of its track at its start: every record up to it was
    /// written before it.
    pub(crate) after_track: u64,
    /// The newest record of the global ring at its start, on the main track.
    pub(crate) after_global: u64,
    /// Where its arguments are in the journal of its source.
    pub(crate) args_at: u64,
    /// The job it started, as a word (`RawHandle::to_word`); 0 for none.
    pub(crate) job: u64,
}

impl JobStart {
    /// The invocation of the start, in `source`.
    pub(crate) fn invocation(&self, source: SourceId) -> InvocationId {
        InvocationId {
            source,
            seq: self.seq,
        }
    }
}

impl FixedRecord for JobStart {
    const WORDS: usize = JOB_START_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out[0] = word_of_halves(self.command, self.seq);
        out[1] = (u64::from(self.track) << START_TRACK_SHIFT)
            | (u64::from(self.origin) << START_ORIGIN_SHIFT)
            | u64::from(self.args_len);
        out[2] = self.tick;
        out[3] = self.life;
        out[4] = word_of_halves(self.global_ring, self.track_ring);
        out[5] = self.after_track;
        out[6] = self.after_global;
        out[7] = self.args_at;
        out[8] = self.job;
    }

    fn from_words(words: &[u64]) -> Self {
        Self {
            seq: high_half(words[0]),
            command: low_half(words[0]),
            track: u16::try_from(words[1] >> START_TRACK_SHIFT).unwrap_or(0),
            origin: u8::try_from((words[1] >> START_ORIGIN_SHIFT) & START_ORIGIN_MASK).unwrap_or(0),
            args_len: low_half(words[1]),
            tick: words[2],
            life: words[3],
            track_ring: high_half(words[4]),
            global_ring: low_half(words[4]),
            after_track: words[5],
            after_global: words[6],
            args_at: words[7],
            job: words[8],
        }
    }
}

/// The ring of the starts of one source, its one writer the source itself: the gate writes it
/// through the `&mut CallSource` it holds, and the commands of the session read it there, in
/// place (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3). None until the first start of the
/// source, or its reservation; none at `session.starts_capacity` 0.
#[derive(Debug, Default)]
pub(crate) struct StartLog {
    ring: Option<SequencedRing<JobStart>>,
    /// The number the starts of `ring` count from: every start of the rings before it, so that
    /// the numbers a page gives keep growing from one ring to the next.
    base: u64,
}

impl StartLog {
    /// Follows `session.starts_capacity` (`capacity`): a new ring, every place reserved now,
    /// when the setting changed or no ring is made yet; what it held lost, and counted. At 0,
    /// none. What the reservation of a source that keeps envelopes calls, out of the path of a
    /// call, and the first start of any other source.
    pub(crate) fn follow(&mut self, capacity: u64) {
        let capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
        if self.ring.as_ref().map_or(0, SequencedRing::capacity) == capacity {
            return;
        }
        if let Some(ring) = self.ring.take() {
            self.base = self.base.saturating_add(ring.newest());
        }
        self.ring = core::num::NonZeroUsize::new(capacity).map(SequencedRing::new);
    }

    /// Whether a start is kept: a ring is made.
    pub(crate) fn keeps(&self) -> bool {
        self.ring.is_some()
    }

    /// Writes `start`: a copy of its words, never an allocation. Nothing without a ring.
    pub(crate) fn note(&mut self, start: JobStart) {
        if let Some(ring) = self.ring.as_mut() {
            ring.push(start);
        }
    }

    /// Visits, oldest first, the starts numbered after `after`, with their numbers, until
    /// `visit` breaks; counts those the ring overwrote before they were read and, read from a
    /// number of a ring before it, those lost when the ring was made again. The numbers grow
    /// from one ring to the next. Read in place, no copy. Nothing for a source that kept none.
    pub(crate) fn read_after_while(
        &self,
        after: u64,
        mut visit: impl FnMut(u64, JobStart) -> core::ops::ControlFlow<()>,
    ) -> ReadAfter {
        // Every number of a ring before this one, after `after`, is lost.
        let remade = self.base.saturating_sub(after);
        let Some(ring) = self.ring.as_ref() else {
            return ReadAfter {
                last: after.max(self.base),
                missed: remade,
            };
        };
        let base = self.base;
        let read = ring
            .reader()
            .read_after_while(after.saturating_sub(base), |number, start| {
                visit(base + number, start)
            });
        ReadAfter {
            last: base + read.last,
            missed: read.missed.saturating_add(remade),
        }
    }
}

/// The header of a script.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScriptHeader {
    /// The level of API of the catalogue.
    pub api_level: u32,
    /// The fingerprint of the catalogue.
    pub catalog: String,
    /// The modules present.
    pub modules: Vec<String>,
    /// The seed of the identities created by commands.
    pub seed: SessionSeed,
    /// The counter they start at.
    pub next: u64,
}

/// One call of a script.
#[derive(Clone, PartialEq, Debug)]
pub struct ScriptCall {
    /// The command.
    pub name: String,
    /// Its arguments, JSON.
    pub args: String,
    /// Its track.
    pub track: u16,
    /// Its step, relative to the start of the script.
    pub tick: Option<u64>,
    /// How many steps before `tick` a game action was aimed at: it waited for a place in a step. A
    /// replay dates it there, so that it plays before the actions aimed at `tick`, as it did.
    pub late: u64,
    /// The result expected.
    pub expect: Option<Value>,
    /// The stamp of a game action, reimposed.
    pub stamp: Option<RecordedStamp>,
    /// For a global command that made a version of the settings, each track other than the main
    /// one that took it, with the step it applied it at, counted from the birth of that track.
    pub applied: Vec<crate::version_steps::TrackStep>,
    /// The provider of a command it did not declare itself, the host's own when absent: a
    /// line that names one is played by that provider alone, or refused before anything runs.
    pub provider: Option<String>,
    /// The line, from 1.
    pub line: usize,
}

/// The end of a background job of a script: where the end of the job its call line started
/// applied, at a boundary or at node S2. A continuation, never a call: a replay waits there
/// for that job to answer before it gives anything after.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScriptJobEnd {
    /// The line of the call whose job ends here, from 1: a line above it.
    pub of: usize,
    /// Its step, relative to the start of the script.
    pub at: u64,
    /// The line, from 1.
    pub line: usize,
}

/// A checkpoint of a script: the fingerprint of the world at a step.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScriptCheckpoint {
    /// The step, relative to the start of the script.
    pub at: u64,
    /// The components fingerprinted.
    pub components: Vec<String>,
    /// The fingerprint expected.
    pub value: String,
    /// The line, from 1.
    pub line: usize,
}

/// A line of a script.
#[derive(Clone, PartialEq, Debug)]
pub enum ScriptLine {
    /// A call.
    Call(ScriptCall),
    /// A checkpoint.
    Checkpoint(ScriptCheckpoint),
    /// The end of a job a call above started.
    JobEnd(ScriptJobEnd),
}

impl ScriptLine {
    /// Its line, from 1: the lines of a script are in this order.
    fn line(&self) -> usize {
        match self {
            Self::Call(call) => call.line,
            Self::Checkpoint(checkpoint) => checkpoint.line,
            Self::JobEnd(end) => end.line,
        }
    }

    /// The rank among `lines`, in the order of their lines, of the call of line `line`.
    fn call_rank(lines: &[Self], line: usize) -> Option<usize> {
        let rank = lines.binary_search_by_key(&line, Self::line).ok()?;
        matches!(lines[rank], Self::Call(_)).then_some(rank)
    }
}

/// A script: the one format of the tests of a game.
#[derive(Clone, PartialEq, Debug)]
pub struct Script {
    /// Its header.
    pub header: ScriptHeader,
    /// Its lines.
    pub lines: Vec<ScriptLine>,
}

fn line_error(line: usize, what: &str) -> CommandError {
    built(codes::SCRIPT_LINE_INVALID, format!("line {line}: {what}"))
}

impl Script {
    /// Reads a script.
    pub fn parse(text: &str) -> Result<Self, CommandError> {
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty());
        let (_, first) = lines
            .next()
            .ok_or_else(|| line_error(1, "a script begins with its header"))?;
        let header: Value =
            serde_json::from_str(first).map_err(|error| line_error(1, &error.to_string()))?;
        if header["format"] != SCRIPT_FORMAT {
            return Err(line_error(1, "the header names the format t3dd.script.v1"));
        }
        let seed = header["seed"]
            .as_str()
            .and_then(|seed| SessionSeed::parse(seed).ok())
            .ok_or_else(|| line_error(1, "the header gives the seed in 16 hexadecimal digits"))?;
        let header = ScriptHeader {
            // Optional (a script written by hand); given, a level of the interface.
            api_level: match header.get("api_level") {
                None => 0,
                Some(level) => level
                    .as_u64()
                    .and_then(|level| u32::try_from(level).ok())
                    .ok_or_else(|| line_error(1, "`api_level` is not a level of the interface"))?,
            },
            catalog: header["catalog"].as_str().unwrap_or_default().to_owned(),
            modules: header["modules"]
                .as_array()
                .map(|modules| {
                    modules
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            seed,
            next: header["next"].as_u64().unwrap_or(0),
        };
        let mut script = Script {
            header,
            lines: Vec::new(),
        };
        for (number, text) in lines {
            let line = number + 1;
            let value: Value =
                serde_json::from_str(text).map_err(|error| line_error(line, &error.to_string()))?;
            if let Some(end) = value.get("job_end") {
                let of = end["of"]
                    .as_u64()
                    .and_then(|of| usize::try_from(of).ok())
                    .filter(|of| ScriptLine::call_rank(&script.lines, *of).is_some())
                    .ok_or_else(|| {
                        line_error(line, "the end of a job names a call above it in `of`")
                    })?;
                let at = end["at"]
                    .as_u64()
                    .ok_or_else(|| line_error(line, "the end of a job gives its step in `at`"))?;
                script
                    .lines
                    .push(ScriptLine::JobEnd(ScriptJobEnd { of, at, line }));
                continue;
            }
            if let Some(checkpoint) = value.get("checkpoint") {
                let fingerprint = &checkpoint["fingerprint"];
                script.lines.push(ScriptLine::Checkpoint(ScriptCheckpoint {
                    at: checkpoint["at"]
                        .as_u64()
                        .ok_or_else(|| line_error(line, "a checkpoint gives its step"))?,
                    components: fingerprint["components"]
                        .as_array()
                        .map(|list| {
                            list.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                    value: fingerprint["value"].as_str().unwrap_or_default().to_owned(),
                    line,
                }));
                continue;
            }
            let name = value["call"]
                .as_str()
                .ok_or_else(|| line_error(line, "a line names its command in `call`"))?;
            // A stamp is read whole or refused: never a number saturated, never a source
            // read as another, never the world as a player.
            let stamp = match (value.get("player"), value.get("source"), value.get("seq")) {
                (None, None, None) => None,
                (Some(player), Some(source), Some(seq)) => {
                    let player = player
                        .as_u64()
                        .and_then(|player| u32::try_from(player).ok())
                        .map(PlayerId::from_raw)
                        .filter(|player| *player != PlayerId::WORLD)
                        .ok_or_else(|| line_error(line, "`player` is not a player's number"))?;
                    let source = source
                        .as_str()
                        .and_then(SourceId::parse)
                        .ok_or_else(|| line_error(line, "`source` is not a source's number"))?;
                    let seq = seq
                        .as_u64()
                        .and_then(|seq| u32::try_from(seq).ok())
                        .ok_or_else(|| line_error(line, "`seq` is not a sequence number"))?;
                    Some(RecordedStamp {
                        player,
                        source,
                        seq,
                        sampled: match value.get("sampled") {
                            None => false,
                            Some(sampled) => sampled.as_bool().ok_or_else(|| {
                                line_error(line, "`sampled` is neither true nor false")
                            })?,
                        },
                        late: 0,
                    })
                }
                _ => {
                    return Err(line_error(
                        line,
                        "a stamp gives `player`, `source` and `seq` together",
                    ));
                }
            };
            let track = match value.get("track") {
                None => 0,
                Some(track) => track
                    .as_u64()
                    .and_then(|track| u16::try_from(track).ok())
                    .ok_or_else(|| line_error(line, "`track` is not a track's number"))?,
            };
            let tick = match value.get("tick") {
                None => None,
                Some(tick) => Some(
                    tick.as_u64()
                        .ok_or_else(|| line_error(line, "`tick` is not a step"))?,
                ),
            };
            let late = match value.get("late") {
                None => 0,
                Some(late) => late
                    .as_u64()
                    .ok_or_else(|| line_error(line, "`late` is not a number of steps"))?,
            };
            let provider = match value.get("provider") {
                None => None,
                Some(provider) => Some(
                    provider
                        .as_str()
                        .ok_or_else(|| line_error(line, "`provider` is not a provider's name"))?
                        .to_owned(),
                ),
            };
            let applied = match value.get("applied") {
                None => Vec::new(),
                Some(applied) => tracks_applied(applied).ok_or_else(|| {
                    line_error(line, "`applied` gives a step for each number of a track")
                })?,
            };
            script.lines.push(ScriptLine::Call(ScriptCall {
                applied,
                name: name.to_owned(),
                args: value
                    .get("args")
                    .map_or_else(|| "{}".to_owned(), Value::to_string),
                track,
                tick,
                late,
                expect: value.get("expect").cloned(),
                stamp,
                provider,
                line,
            }));
        }
        Ok(script)
    }

    /// The text of the script, JSON Lines.
    pub fn to_text(&self) -> String {
        let mut text = json!({
            "format": SCRIPT_FORMAT,
            "api_level": self.header.api_level,
            "catalog": self.header.catalog,
            "modules": self.header.modules,
            "seed": self.header.seed.to_string(),
            "next": self.header.next,
        })
        .to_string();
        text.push('\n');
        for line in &self.lines {
            let value = match line {
                ScriptLine::Call(call) => {
                    let mut map = Map::new();
                    map.insert("call".to_owned(), Value::from(call.name.clone()));
                    map.insert(
                        "args".to_owned(),
                        serde_json::from_str(&call.args).unwrap_or(Value::Null),
                    );
                    map.insert("track".to_owned(), Value::from(call.track));
                    if let Some(tick) = call.tick {
                        map.insert("tick".to_owned(), Value::from(tick));
                    }
                    if call.late > 0 {
                        map.insert("late".to_owned(), Value::from(call.late));
                    }
                    if let Some(stamp) = call.stamp {
                        map.insert("player".to_owned(), Value::from(stamp.player.to_raw()));
                        map.insert(
                            "source".to_owned(),
                            Value::from(stamp.source.number.to_string()),
                        );
                        map.insert("seq".to_owned(), Value::from(stamp.seq));
                        if stamp.sampled {
                            map.insert("sampled".to_owned(), Value::from(true));
                        }
                    }
                    if let Some(expect) = &call.expect {
                        map.insert("expect".to_owned(), expect.clone());
                    }
                    if !call.applied.is_empty() {
                        let steps: Map<String, Value> = call
                            .applied
                            .iter()
                            .map(|(track, at)| (track.to_raw().to_string(), Value::from(*at)))
                            .collect();
                        map.insert("applied".to_owned(), Value::Object(steps));
                    }
                    if let Some(provider) = &call.provider {
                        map.insert("provider".to_owned(), Value::from(provider.clone()));
                    }
                    Value::Object(map)
                }
                ScriptLine::JobEnd(end) => json!({"job_end": {"of": end.of, "at": end.at}}),
                ScriptLine::Checkpoint(checkpoint) => json!({"checkpoint": {
                    "at": checkpoint.at,
                    "fingerprint": {"form": "content", "components": checkpoint.components, "value": checkpoint.value}
                }}),
            };
            text.push_str(&value.to_string());
            text.push('\n');
        }
        text
    }
}

/// The steps the member `applied` of a line gives, by track, in the order of the tracks: an object
/// whose names are numbers of tracks other than the main one. `None` when it is anything else.
fn tracks_applied(applied: &Value) -> Option<Vec<crate::version_steps::TrackStep>> {
    let mut steps = applied
        .as_object()?
        .iter()
        .map(|(track, at)| {
            let track = TrackId::from_raw(track.parse().ok()?);
            (track != TrackId::MAIN).then_some((track, at.as_u64()?))
        })
        .collect::<Option<Vec<_>>>()?;
    steps.sort_unstable();
    Some(steps)
}

/// What an export of a script takes (`Registry::export_script`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ExportScope {
    /// The first step, included; from the oldest kept when absent.
    pub from: Option<u64>,
    /// The last step, included; to the newest when absent.
    pub to: Option<u64>,
    /// Whether the actions sampled for the other players than the one its source plays for are
    /// taken too; left aside and counted otherwise.
    pub other_players: bool,
}

/// A script exported, and what it misses.
#[derive(Clone, PartialEq, Debug)]
pub struct ExportedScript {
    /// The script.
    pub script: Script,
    /// The calls the rings of the record lost in the range.
    pub lost_calls: u64,
    /// The global calls of the source the export of another track than the main one leaves aside.
    pub global_calls_left: u64,
    /// The actions sampled for other players left aside ([`ExportScope::other_players`]).
    pub other_actions_left: u64,
}

/// A page of the record of a track.
pub struct CallsPage {
    /// The calls, in their order.
    pub calls: Vec<CallRecordEntry>,
    /// The number to read after next time.
    pub next: u64,
    /// The calls the ring lost before they were read.
    pub missed: u64,
}

/// The reader of a ring of the record, published with the number of that ring: a cut read
/// in one ring is worth nothing in another (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
pub(crate) struct RecordReader {
    /// The number of the ring, drawn from `Registry::record_epochs`: never 0, never drawn
    /// again.
    pub(crate) epoch: u32,
    /// Its reader.
    pub(crate) reader: RingReader<CallRecordEntry>,
}

/// Where the reader of a ring of the record is published: taken by one load, without a lock,
/// by the gate and the commands of the session; set again by an exchange at each opening of
/// the ring. Never read by a frame.
pub(crate) type PublishedRecord = arc_swap::ArcSwapOption<RecordReader>;

/// What a read of a ring of the record gave, each record with its number in the ring; by
/// default, no ring read.
#[derive(Default)]
pub(crate) struct NumberedPage {
    /// The number of the ring; 0 for none.
    pub(crate) epoch: u32,
    /// The records, in the order of their numbers.
    pub(crate) calls: Vec<(u64, CallRecordEntry)>,
    /// The number to read after next time.
    pub(crate) next: u64,
    /// The records the ring lost before they were read.
    pub(crate) missed: u64,
}

impl Registry {
    /// The calls applied on `track`, in their order, from the ring of the track.
    pub fn calls(&self, track: TrackId) -> Vec<CallRecordEntry> {
        self.calls_page(track, 0, usize::MAX).calls
    }

    /// The calls applied on `track` after the number `after` in its record, at most
    /// `limit`, read in place; the number to read after next time, and the calls the ring
    /// lost before they were read.
    pub fn calls_page(&self, track: TrackId, after: u64, limit: usize) -> CallsPage {
        let Some(inbound) = self.tracks.get(usize::from(track.to_raw())) else {
            return CallsPage::empty(after);
        };
        page_of(&inbound.record, after, limit)
    }

    /// The global commands applied at node S2, in their order, after the number `after` in
    /// the global record, at most `limit`, read in place, as `calls_page` reads a track.
    /// Empty until the frame opened the ring (`open_global_record`).
    pub fn global_calls_page(&self, after: u64, limit: usize) -> CallsPage {
        page_of(&self.global_record, after, limit)
    }

    /// How many global commands of `source` the global record keeps, counted in place:
    /// nothing copied.
    fn global_calls_of(&self, source: SourceId) -> u64 {
        let mut count = 0_u64;
        if let Some(global) = self.global_record.load().as_deref() {
            global.reader.read_after(0, |_, call| {
                // The calls of the source, not the ends of their jobs.
                count += u64::from(!call.job_end && SourceId::from_word(call.source) == source);
            });
        }
        count
    }

    /// Publishes the reader of `ring` in `slot`, under a number of ring never drawn before;
    /// none without a ring. Off a frame: at the opening of a ring.
    pub(crate) fn publish_record(
        &self,
        slot: &PublishedRecord,
        ring: Option<&SequencedRing<CallRecordEntry>>,
    ) {
        slot.store(ring.map(|ring| {
            std::sync::Arc::new(RecordReader {
                epoch: self
                    .record_epochs
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed)
                    .wrapping_add(1),
                reader: ring.reader(),
            })
        }));
    }

    /// The date of a job started now on `track` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3), written into `start`: on the main track, the number of the global record and
    /// its newest record; the number of the ring of the track and its newest record; the life
    /// of the track; the step a call deposited now would apply before. Read in that order,
    /// each by one load without a lock: a record numbered up to a cut was written before it.
    pub(crate) fn date_start(&self, track: TrackId, start: &mut JobStart) {
        use core::sync::atomic::Ordering;
        if track == TrackId::MAIN
            && let Some(global) = self.global_record.load().as_deref()
        {
            start.global_ring = global.epoch;
            start.after_global = global.reader.newest();
        }
        let Some(inbound) = self.track(track) else {
            return;
        };
        if let Some(record) = inbound.record.load().as_deref() {
            start.track_ring = record.epoch;
            start.after_track = record.reader.newest();
        }
        start.life = inbound.generation();
        start.tick = inbound.next_tick.load(Ordering::Acquire);
    }
}

impl CallsPage {
    /// Nothing read: the next read starts after `after`.
    fn empty(after: u64) -> Self {
        Self {
            calls: Vec::new(),
            next: after,
            missed: 0,
        }
    }
}

/// How far a page of a ring of records went: what it read, and what the ring lost before it,
/// each number counted by one page only.
pub(crate) struct PageEnd {
    /// The last number read, or lost before it was: the number to read after next time.
    next: u64,
    missed: u64,
    /// The page was full before the last record visited, left to the next page with what the
    /// ring lost just before it.
    full: bool,
}

impl PageEnd {
    /// A page that starts after the number `after`.
    pub(crate) fn after(after: u64) -> Self {
        Self {
            next: after,
            missed: 0,
            full: false,
        }
    }

    /// The record numbered `number` is of this page.
    pub(crate) fn read(&mut self, number: u64) {
        self.missed = self
            .missed
            .saturating_add(number.saturating_sub(self.next.saturating_add(1)));
        self.next = number;
    }

    /// The page is full: the record visited now is the first of the next.
    pub(crate) fn stop(&mut self) -> core::ops::ControlFlow<()> {
        self.full = true;
        core::ops::ControlFlow::Break(())
    }

    /// The number to read after next time and the records lost, once the ring was read.
    pub(crate) fn end(self, read: &ReadAfter) -> (u64, u64) {
        if self.full {
            (self.next, self.missed)
        } else {
            (read.last, read.missed)
        }
    }
}

/// Reads a ring of the record through its reader, after `after`, at most `limit` calls, each
/// given to `keep` with its number; the number of the ring, the number to read after next
/// time and the calls lost.
fn read_page(
    reader: &PublishedRecord,
    after: u64,
    limit: usize,
    mut keep: impl FnMut(u64, CallRecordEntry),
) -> (u32, u64, u64) {
    let Some(reader) = reader.load_full() else {
        return (0, after, 0);
    };
    let (mut end, mut kept) = (PageEnd::after(after), 0_usize);
    let read = reader.reader.read_after_while(after, |sequence, record| {
        if kept >= limit {
            return end.stop();
        }
        keep(sequence, record);
        kept += 1;
        end.read(sequence);
        core::ops::ControlFlow::Continue(())
    });
    let (next, missed) = end.end(&read);
    (reader.epoch, next, missed)
}

/// Reads a ring of the record, as `read_page`, into a page of calls.
fn page_of(reader: &PublishedRecord, after: u64, limit: usize) -> CallsPage {
    let mut page = CallsPage::empty(after);
    let (_, next, missed) = read_page(reader, after, limit, |_, call| page.calls.push(call));
    page.next = next;
    page.missed = missed;
    page
}

/// Reads a ring of the record, as `read_page`, each call with its number.
fn numbered_page(reader: &PublishedRecord, after: u64, limit: usize) -> NumberedPage {
    let mut calls = Vec::new();
    let (epoch, next, missed) = read_page(reader, after, limit, |number, call| {
        calls.push((number, call));
    });
    NumberedPage {
        epoch,
        calls,
        next,
        missed,
    }
}

impl Registry {
    /// Exports the calls of `source` on `track` as a script, with their arguments from the
    /// journal of the source, and the actions sampled that played on `track` for the player `source`
    /// plays for, which no caller sent, with the value their record holds; those of the other players
    /// only when `scope` asks them, counted otherwise; arguments lost to the turning of the journal are said,
    /// and so are the calls the rings of the record lost (the number given with the script). On the
    /// main track, the global commands of the source (applied at node S2, read from the
    /// global record) are merged with the calls of the track in the order they applied, each
    /// ring in the order of its numbers, from one ring to the other by step, then pass, a
    /// boundary after the passes begun before it, then rank. The jobs the source started at
    /// the gate are placed each just after the last record it saw (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    /// §3.8.3); the end of a job applied at a boundary or at node S2 is a line
    /// of end of the line of its call. Another track does not take the global commands nor
    /// the starts of the global jobs, as they count the steps of the main track: what it gives
    /// back with the script, after the calls lost, is how many of them the source has, left
    /// aside.
    pub fn export_script(
        &self,
        source: &CallSource,
        track: TrackId,
        seed: (SessionSeed, u64),
        scope: ExportScope,
    ) -> Result<ExportedScript, CommandError> {
        let mut script = Script {
            header: ScriptHeader {
                api_level: crate::catalog::API_LEVEL,
                catalog: self.fingerprint().to_string(),
                modules: self.modules().map(str::to_owned).collect(),
                seed: seed.0,
                next: seed.1,
            },
            lines: Vec::new(),
        };
        let main = track == TrackId::MAIN;
        let page = self
            .tracks
            .get(usize::from(track.to_raw()))
            .map_or_else(NumberedPage::default, |inbound| {
                numbered_page(&inbound.record, 0, usize::MAX)
            });
        let global = if main {
            numbered_page(&self.global_record, 0, usize::MAX)
        } else {
            NumberedPage::default()
        };
        let merged = Merged::of(&page.calls, &global.calls);
        let placed = self.place_starts(source, track, (&page, &global), &merged, scope.from);
        let global_calls_left = if main {
            0
        } else {
            self.global_calls_of(source.id())
                .saturating_add(placed.global_left)
        };
        let (items, other_actions_left) = export_items(
            (source.id(), source.player(track)),
            &merged,
            &placed.starts,
            (scope, self.code_rank(codes::TOO_LATE)),
        );
        // The steps count from the first line written, or from the step an action that waited was
        // aimed at when it comes before, all on the steps of one track: those of
        // `track`, its global commands on the main track counted there too, so that a replay
        // counts them from the start of that track (docs/specs/P1-coeur-du-moteur/
        // 007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md). An end
        // whose call is not exported, or a call of a command no longer named, writes nothing.
        let mut first = u64::MAX;
        let versions = if main {
            self.versions.by_pass()
        } else {
            t3dd_collections::FastMap::default()
        };
        // The line of the call of each invocation exported, for the end of its job.
        let mut lines_of: t3dd_collections::FastMap<InvocationId, usize> =
            t3dd_collections::FastMap::default();
        for item in &items {
            let line = script.lines.len() + FIRST_CALL_LINE;
            let (invocation, command, track, args) = match item.what {
                What::End(end) => {
                    // A line of end only for a call exported above.
                    if let Some(&of) = lines_of.get(&end.invocation()) {
                        first = first.min(item.tick);
                        script.lines.push(ScriptLine::JobEnd(ScriptJobEnd {
                            of,
                            at: item.tick,
                            line,
                        }));
                    }
                    continue;
                }
                What::Call(call) => (call.invocation(), call.command, call.track, Args::of(call)),
                What::Start(start) => (
                    start.invocation(source.id()),
                    start.command,
                    start.track,
                    Args::Written(ArgsRef {
                        at: start.args_at,
                        len: start.args_len,
                    }),
                ),
            };
            let id = crate::decl::CommandId(command);
            let Some(name) = self.command_name(id) else {
                continue;
            };
            let args = args.to_json(source, self.decl(id)).ok_or_else(|| {
                built(
                    codes::LIMIT_EXCEEDED,
                    format!("arguments lost before the invocation {invocation}"),
                )
            })?;
            let stamp = match item.what {
                What::Call(call) if call.stamped => Some(RecordedStamp {
                    player: PlayerId::from_raw(call.player),
                    source: SourceId::from_word(call.stamp_source),
                    seq: call.stamp_seq,
                    sampled: call.sampled,
                    late: 0,
                }),
                _ => None,
            };
            let late = match item.what {
                What::Call(call) => u64::from(call.late),
                _ => 0,
            };
            // The other tracks took the version of the pass that applied the call: said on every
            // global line of that pass, whose version is one.
            let mut applied = match item.what {
                What::Call(call)
                    if self
                        .decl(id)
                        .is_some_and(|decl| decl.scope == crate::decl::Scope::Global) =>
                {
                    versions.get(&call.pass).cloned().unwrap_or_default()
                }
                _ => Vec::new(),
            };
            applied.sort_unstable();
            lines_of.insert(invocation, line);
            first = first.min(item.tick.saturating_sub(late));
            script.lines.push(ScriptLine::Call(ScriptCall {
                applied,
                name: name.to_owned(),
                args,
                track,
                tick: Some(item.tick),
                late,
                expect: None,
                stamp,
                provider: self.line_provider(id).map(str::to_owned),
                line,
            }));
        }
        for line in &mut script.lines {
            match line {
                ScriptLine::Call(call) => {
                    call.tick = call.tick.map(|tick| tick.saturating_sub(first));
                }
                ScriptLine::JobEnd(end) => end.at = end.at.saturating_sub(first),
                ScriptLine::Checkpoint(checkpoint) => {
                    checkpoint.at = checkpoint.at.saturating_sub(first);
                }
            }
        }
        let lost = |page: &NumberedPage| {
            lost_in_range(
                scope.from,
                page.calls.first().map(|(_, call)| call.tick),
                page.missed,
            )
        };
        Ok(ExportedScript {
            script,
            lost_calls: lost(&page)
                .saturating_add(lost(&global))
                .saturating_add(placed.lost),
            global_calls_left,
            other_actions_left,
        })
    }

    /// The provider of the command `id`, when a provider inscribed it: what a line of an export
    /// names in `provider`. None for a command of the host, and without the option.
    fn line_provider(&self, id: crate::decl::CommandId) -> Option<&'static str> {
        #[cfg(feature = "federation")]
        {
            self.provider_of(id)
        }
        #[cfg(not(feature = "federation"))]
        {
            let _ = id;
            None
        }
    }

    /// The starts of `source` an export of `track` takes, each with the place it takes among
    /// `merged`: just after the last record of the track (`rings.0`) and, on the main track,
    /// of the global record (`rings.1`) it saw, its cut read only in the ring that gave it
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3). What is lost is counted:
    /// the starts the ring of the source overwrote or lost when it was made again, those of
    /// another life of the track and those whose cut names a record not written yet.
    fn place_starts(
        &self,
        source: &CallSource,
        track: TrackId,
        (page, global): (&NumberedPage, &NumberedPage),
        merged: &Merged,
        from: Option<u64>,
    ) -> PlacedStarts {
        let mut placed = PlacedStarts::default();
        // The life of the place of the track, read as its page is, closed or not: a track closed
        // since keeps its starts.
        let life = self
            .tracks
            .get(usize::from(track.to_raw()))
            .map(TrackInbound::generation);
        let mut oldest = None;
        let read = source.starts.read_after_while(0, |number, start| {
            // The oldest start kept of this track in this life: the steps of another track or
            // of another life say nothing of the range asked.
            if start.track == track.to_raw() && Some(start.life) == life {
                oldest.get_or_insert(start.tick);
            }
            match self.start_place(source, track, (page, global), merged, (life, start)) {
                Placed::At(place) => placed.starts.push((place, number, start)),
                Placed::Lost => placed.lost += 1,
                Placed::GlobalLeft => placed.global_left += 1,
                Placed::Elsewhere => {}
            }
            core::ops::ControlFlow::Continue(())
        });
        // The starts the ring lost, overwritten or lost when it was made again (both in
        // `missed`), are no newer than the oldest it keeps; none of this track kept, all are
        // counted.
        placed.lost = placed
            .lost
            .saturating_add(lost_in_range(from, oldest, read.missed));
        // In their place; two starts at one place in the order of their one writer.
        placed
            .starts
            .sort_unstable_by_key(|(place, number, _)| (*place, *number));
        placed
    }

    /// Where the export of `track` places `start` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3), the track in its life `life`: its cut read only in the ring that gave it,
    /// in the same life of the track; with no cut left, by its step.
    fn start_place(
        &self,
        source: &CallSource,
        track: TrackId,
        (page, global): (&NumberedPage, &NumberedPage),
        merged: &Merged,
        (life, start): (Option<u64>, JobStart),
    ) -> Placed {
        if start.track != track.to_raw() {
            // A global job, on the main track, which another track leaves aside.
            let global_job = track != TrackId::MAIN
                && start.track == TrackId::MAIN.to_raw()
                && self
                    .decl(crate::decl::CommandId(start.command))
                    .is_some_and(|decl| decl.scope == crate::decl::Scope::Global);
            return if global_job {
                Placed::GlobalLeft
            } else {
                Placed::Elsewhere
            };
        }
        // A start of another life of the track: its steps and its record are gone.
        if life != Some(start.life) {
            return Placed::Lost;
        }
        let track_cut = (start.track_ring == page.epoch)
            .then(|| merged.after_cut(Ring::Track, page, start.after_track));
        let global_cut = (track == TrackId::MAIN && start.global_ring == global.epoch)
            .then(|| merged.after_cut(Ring::Global, global, start.after_global));
        match (track_cut, global_cut) {
            (Some(None), _) | (_, Some(None)) => {
                // A cut past the newest record of its own ring: a defect, said.
                t3dd_journal::journal!(
                    error,
                    crate::codes::CHANNEL,
                    "the start of the invocation {} names a record its ring never wrote: a defect of the engine; the export leaves it aside",
                    start.invocation(source.id()).to_string()
                );
                Placed::Lost
            }
            (Some(Some(at)), Some(Some(global_at))) => Placed::At(at.max(global_at)),
            (Some(Some(at)), None) | (None, Some(Some(at))) => Placed::At(at),
            // No cut left in a ring it saw: by its step.
            (None, None) => Placed::At(merged.before_step_after(start.tick)),
        }
    }
}

/// Where an export places a start.
enum Placed {
    /// At this place among the merged records.
    At(usize),
    /// Left aside and counted among the calls lost.
    Lost,
    /// A global job another track leaves aside.
    GlobalLeft,
    /// A start of another track.
    Elsewhere,
}

/// The starts an export places: each with its place among the merged records and its number in
/// the ring of the starts; what is lost, and the starts of global jobs another track leaves.
#[derive(Default)]
struct PlacedStarts {
    starts: Vec<(usize, u64, JobStart)>,
    lost: u64,
    global_left: u64,
}

/// The ring a record of an export comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ring {
    Track,
    Global,
}

/// The records of a track and of the global record merged in one order, each ring in the order
/// of its numbers (that of its one writer), never changed: from one ring to the other, by pass,
/// then step, a boundary after the passes of the number it saw begun, then rank. The pass comes
/// first: node S2 dates a command by the last step played, one before the step a track paused
/// stands at, where the boundary before it recorded the pause. Each with its step in that order,
/// never before that of the record before it. With, for each record of each ring, its place.
pub(crate) struct Merged<'r> {
    pub(crate) order: Vec<(&'r CallRecordEntry, u64)>,
    track_at: Vec<usize>,
    global_at: Vec<usize>,
}

impl<'r> Merged<'r> {
    /// Merges `track` and `global`, each read in the order of its numbers.
    pub(crate) fn of(
        track: &'r [(u64, CallRecordEntry)],
        global: &'r [(u64, CallRecordEntry)],
    ) -> Self {
        let mut merged = Self {
            order: Vec::with_capacity(track.len() + global.len()),
            track_at: Vec::with_capacity(track.len()),
            global_at: Vec::with_capacity(global.len()),
        };
        let key =
            |call: &CallRecordEntry, boundary: bool| (call.pass, call.tick, boundary, call.rank);
        let (mut t, mut g) = (0, 0);
        let mut step = 0;
        while t < track.len() || g < global.len() {
            let from_track = match (track.get(t), global.get(g)) {
                (Some((_, call)), Some((_, other))) => key(call, true) < key(other, false),
                (Some(_), None) => true,
                _ => false,
            };
            if from_track {
                merged.track_at.push(merged.order.len());
                step = track[t].1.tick.max(step);
                merged.order.push((&track[t].1, step));
                t += 1;
            } else {
                merged.global_at.push(merged.order.len());
                step = global[g].1.tick.max(step);
                merged.order.push((&global[g].1, step));
                g += 1;
            }
        }
        merged
    }

    /// The place just after the record numbered `cut` of `ring`, read as `page`: 0 before any
    /// record of the ring was written (a cut 0), or when the record it names left the ring,
    /// older than all it keeps; after the record kept just before it, when it left between two
    /// records read. `None` for a cut past the newest record of the ring, which it never wrote.
    fn after_cut(&self, ring: Ring, page: &NumberedPage, cut: u64) -> Option<usize> {
        if cut == 0 {
            return Some(0);
        }
        if cut > page.next {
            return None;
        }
        let at = match ring {
            Ring::Track => &self.track_at,
            Ring::Global => &self.global_at,
        };
        Some(
            match page.calls.binary_search_by_key(&cut, |(number, _)| *number) {
                Ok(rank) => at[rank] + 1,
                Err(0) => 0,
                Err(rank) => at[rank - 1] + 1,
            },
        )
    }

    /// The place just before the first record of a step after `tick`; the end when none is.
    /// It is read only for a start whose track kept its life (a start of another life is left
    /// aside before, `Placed::Lost`), and in one life the ring of a track grows by step, the
    /// merge taking the smaller step first. The global ring outlives a reopening of the main
    /// track, whose steps start again from 0: reaching this place then needs the global ring
    /// remade too, which happens only at start-up; were it reached, the place found would lie
    /// between a record of an earlier step and one of a later step.
    pub(crate) fn before_step_after(&self, tick: u64) -> usize {
        self.order.partition_point(|(_, step)| *step <= tick)
    }
}

/// What a line of an export is, before it is written.
#[derive(Clone, Copy)]
enum What<'r> {
    /// A call recorded at a boundary or at node S2.
    Call(&'r CallRecordEntry),
    /// A job started at the gate.
    Start(JobStart),
    /// The end of a job, applied at a boundary or at node S2.
    End(&'r CallRecordEntry),
}

/// The arguments of a line of an export.
enum Args {
    /// Written in the journal of the source, there.
    Written(ArgsRef),
    /// Those of an action sampled: its value, as its record holds it.
    Sampled(u64),
}

impl Args {
    /// The arguments of `call`.
    fn of(call: &CallRecordEntry) -> Self {
        if call.sampled {
            Self::Sampled(call.args_at)
        } else {
            Self::Written(ArgsRef {
                at: call.args_at,
                len: call.args_len,
            })
        }
    }

    /// Their canonical JSON; none once the journal of `source` lost them. `decl`: the command.
    fn to_json(
        &self,
        source: &CallSource,
        decl: Option<&crate::decl::CommandDecl>,
    ) -> Option<String> {
        match *self {
            Self::Written(at) => source
                .args_log
                .read(at)
                .map(|args| String::from_utf8_lossy(args).into_owned()),
            Self::Sampled(value) => crate::play_sink::json_of(decl?, value),
        }
    }
}

/// A line of an export and its step, final.
struct Item<'r> {
    what: What<'r>,
    tick: u64,
}

/// The lines of `source` an export takes, in their order, within `scope`, with the actions sampled
/// that played on the track, which belong to no caller, and how many of them are left aside, those of
/// the other players than `player` unless `scope` asks them; `too_late` is the rank of the code of an
/// action refused for its late step: each start before the record of its place,
/// the records in their merged order. The step of a start is brought between those of the lines
/// around it, so that the steps of a script never go back
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
fn export_items<'r>(
    (source, player): (SourceId, PlayerId),
    merged: &Merged<'r>,
    starts: &[(usize, u64, JobStart)],
    (scope, too_late): (ExportScope, u32),
) -> (Vec<Item<'r>>, u64) {
    let within = |tick: u64| {
        scope.from.is_none_or(|from| tick >= from) && scope.to.is_none_or(|to| tick <= to)
    };
    let mut others_left = 0_u64;
    let mut items: Vec<Item<'r>> = Vec::new();
    let mut starts = starts.iter().peekable();
    for place in 0..=merged.order.len() {
        while let Some((_, _, start)) = starts.next_if(|(at, _, _)| *at == place) {
            if within(start.tick) {
                items.push(Item {
                    what: What::Start(*start),
                    tick: start.tick,
                });
            }
        }
        let Some(&(call, step)) = merged.order.get(place) else {
            break;
        };
        // An action sampled then refused played nothing, and no caller sent it: left out, or it
        // would stop a replay of the calls around it.
        let taken = if call.sampled {
            call.status != Status::Failed as u8
        } else {
            // Nor did an action refused for its late step: a replay, which holds one late for one that
            // waited for a place, would play it.
            SourceId::from_word(call.source) == source && !(call.stamped && call.code == too_late)
        };
        if taken && within(step) {
            if call.sampled && !scope.other_players && call.player != player.to_raw() {
                others_left += 1;
                continue;
            }
            items.push(Item {
                what: if call.job_end {
                    What::End(call)
                } else {
                    What::Call(call)
                },
                tick: step,
            });
        }
    }
    // Each start between the step of the line before it and that of the next record.
    let mut next_record = u64::MAX;
    for item in items.iter_mut().rev() {
        match item.what {
            What::Start(_) => item.tick = item.tick.min(next_record),
            What::Call(_) | What::End(_) => next_record = item.tick,
        }
    }
    let mut before = 0;
    for item in &mut items {
        if let What::Start(_) = item.what {
            item.tick = item.tick.max(before);
        }
        before = item.tick;
    }
    (items, others_left)
}

impl Registry {
    /// Validates a script before any execution: a command of an absent module, an unknown
    /// name, a provider absent or not the one that would play the line, arguments refused, each
    /// by its line. The arguments of a command a provider inscribed are read by the gate of the
    /// provider: here, only an object of JSON.
    pub fn validate_script(&self, script: &Script) -> Vec<(usize, CommandError)> {
        let mut errors = Vec::new();
        for line in &script.lines {
            let ScriptLine::Call(call) = line else {
                continue;
            };
            let checked =
                crate::scripts::line_command(self, &call.name, call.provider.as_deref(), call.line)
                    .and_then(|command| {
                        if !command.federated {
                            return self
                                .read_registered_args(command.decl, &call.args)
                                .map(drop);
                        }
                        let object = call.args.trim_start().starts_with('{')
                            && serde_json::from_str::<serde::de::IgnoredAny>(&call.args).is_ok();
                        if object {
                            Ok(())
                        } else {
                            Err(built(
                                codes::INVALID_ARGUMENTS,
                                format!("the arguments of {} are an object of JSON", command.name),
                            ))
                        }
                    });
            if let Err(error) = checked {
                errors.push((call.line, error));
            }
        }
        errors
    }
}

/// The result of one line of a replayed script.
#[derive(Clone, PartialEq, Debug)]
pub struct LineResult {
    /// The line.
    pub line: usize,
    /// The status.
    pub status: Status,
    /// The envelope, JSON.
    pub envelope: String,
    /// Whether it differs from the result expected.
    pub differs: bool,
}

/// The recorded source the source of a replay derives from: a script keeps no source, every
/// call of a replay comes from the one source of its run.
pub(crate) const REPLAYED_SOURCE: SourceId = SourceId::live(0);

/// The line of a replay that waits for a person: the replay pauses on it.
struct PersonWait {
    /// The token of the request.
    token: u64,
    /// The call, among those awaited.
    invocation: InvocationId,
    /// The line, from 1.
    line: usize,
    /// The step the pause began at.
    since: u64,
}

/// The line of the end of a job a replay waits at: nothing after it is given until the call
/// line of that job answered its end (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
struct EndWait {
    /// The rank in `script.lines` of the call line whose job it waits for.
    of: usize,
    /// The step the pause began at.
    since: u64,
}

/// A pause of a replay that ended.
#[derive(Clone, Copy)]
struct PauseEnded {
    /// The step it began at.
    since: u64,
    /// The step the answer that ended it came at; `None` for a call approved, given at the
    /// step of the next `submit_due`.
    at: Option<u64>,
}

impl PauseEnded {
    /// How long it held the lines back, at the step `tick` that gives them again, the next due
    /// at the step `due` without it: up to the step its answer came at, so that the lines after
    /// it keep their recorded spacing to that answer; more only for a line of a step already
    /// begun then, which goes to `tick` and takes those that follow it along.
    fn length(self, tick: u64, due: Option<u64>) -> u64 {
        let whole = tick.saturating_sub(self.since);
        let held = self
            .at
            .map_or(whole, |at| at.saturating_sub(self.since).min(whole));
        let late = due.map_or(0, |due| tick.saturating_sub(due));
        held.max(late.min(whole))
    }
}

/// A call a replay gave and waits for the answer of.
struct Awaited {
    /// The call.
    invocation: InvocationId,
    /// The rank of its line in `script.lines`.
    rank: usize,
    /// For a game action, its track.
    plays: Option<TrackId>,
    /// The job it started, once its first answer said it: the line waits for the end of that
    /// job, its final answer.
    job: Option<JobId>,
    /// For a global line given at its recorded step, until its first answer: that step, on the
    /// main track, which opens no step after it meanwhile (`main_hold`).
    global_at: Option<u64>,
    /// Whether it was given late, counted then (`lines_late`).
    late: bool,
}

/// The steps of a track other than the main one, for a replay at its recorded steps: the lines
/// it paces count their steps from its own start, never from that of the main track
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
/// 005-commandes-la-porte-unique-et-l-enveloppe.md, « Le pas d'une ligne rejouée »).
#[derive(Clone, Copy, Debug)]
struct TrackPace {
    /// The track.
    track: TrackId,
    /// The step it played next at the first line of the replay, moved by the pauses of the
    /// replay; 0 for a track not open then, whose steps start at 0 once it opens.
    start: u64,
    /// The step it played next when the last pause of the replay began.
    since: u64,
    /// The step it played next when the answer that ended that pause was collected; `None` for
    /// a call approved, given at the next `submit_due`.
    at: Option<u64>,
    /// The generation of its table its start was read in; `None` while it was not open. A
    /// table born at its number since starts again at 0.
    generation: Option<u64>,
}

/// A script being replayed, driven by its host at each step: calls given back to the queue
/// of their track at their step, results collected, checkpoints checked. A line that waits
/// for a person pauses it: nothing after it is given until the call approved is taken again
/// (`take_approved`), or the line fails. The line of a job is answered by the end of that job;
/// a line of end pauses the replay until that end came.
pub struct ScriptRun {
    source: CallSource,
    script: Script,
    next: usize,
    start: Option<u64>,
    /// The tracks other than the main one that pace a line, each once with its own start, read
    /// at the first `submit_due` at its recorded steps. Empty, and never allocated, for a
    /// replay whose lines are all paced by the main track.
    paces: Vec<TrackPace>,
    /// The calls given and not answered; the line that waits for a person among them.
    waiting: Vec<Awaited>,
    /// The tracks it gave a game action to, each once with the generation of its table then:
    /// those its end marks (§3.16). Empty, and never allocated, for a replay without one.
    played_on: Vec<(TrackId, u64)>,
    /// The line that waits for a person, if one does.
    person: Option<PersonWait>,
    /// The line of the end of a job it waits at, if it does.
    end_wait: Option<EndWait>,
    /// A pause that ended: the start moves by its length at the next `submit_due`, which knows
    /// the step.
    pause_ended: Option<PauseEnded>,
    /// The step an answer collected now came at: that of the last `submit_due`, or the one
    /// its host says first (`at_step`).
    now: u64,
    /// The call lines a line of end names, by rank in `script.lines`, in that order, read once
    /// from the script; each with the step the end of its job came at, once it came and before
    /// its line of end read it: what that line reads to know an end came earlier than
    /// recorded. Empty, and never allocated, for a script without a line of end.
    ended: Vec<(usize, Option<u64>)>,
    /// The ends of jobs that came earlier than their line of end: not held back, counted.
    ends_early: u32,
    /// The call lines that applied late, counted (`ScriptRun::lines_late`).
    lines_late: u32,
    /// The rank in `script.lines` the look for the next dated line the main track paces starts
    /// from (`main_hold`): never before `next`, so that each line is looked at once in a replay.
    hold_from: usize,
    /// The rank in `script.lines` of the first line whose version other tracks apply at a step of
    /// theirs (`ScriptCall::applied`) and that is not answered, as `track_holds` last saw it; `None`
    /// before its first look.
    version_line: Option<usize>,
    /// Whether that line is given and not answered, as the registry counts it
    /// (`Registry::version_hold`).
    version_given: bool,
    /// The steps the other tracks are held at for that line and those after it, each track once.
    held_tracks: Vec<crate::version_steps::TrackStep>,
    results: Vec<LineResult>,
    /// The results kept at most: those past it are counted, not kept.
    results_kept: usize,
    /// The results not kept.
    results_dropped: u64,
    /// The calls whose result differs from the one expected, kept or not.
    differs: u32,
    stopped: Option<CommandError>,
    stop_on_error: bool,
    asap: bool,
    /// Whether its host holds the main track for it (`main_hold`): its first line then counts
    /// from the first step no lot planned (`Registry::planned_next`).
    holds_main: bool,
}

impl ScriptRun {
    /// A replay of `script`, its derived source numbered by `run`. `run` is never 0, nor the
    /// number of another replay still running on the same registry: two replays of one number
    /// share their source, and the end of one (`end`) would take the requests of the other out.
    /// Nor is it the number of a replay ended whose mark of end is still owed: that mark frees
    /// every place of its number, and an answer of the new replay would take one off the old
    /// wait. The registry gives it (`Registry::take_source_number`), once in its life.
    ///
    /// The host that drives it calls `take_approved` at each step and `end` when it lets it go,
    /// whatever the end: without them, a call a person approved keeps its place in the table of
    /// confirmations. One nobody approved leaves it by itself at its time.
    pub fn new(script: Script, run: u32, grants: Grants, stop_on_error: bool) -> Self {
        Self {
            source: CallSource::replay(run, grants),
            script,
            next: 0,
            start: None,
            paces: Vec::new(),
            waiting: Vec::new(),
            played_on: Vec::new(),
            person: None,
            end_wait: None,
            pause_ended: None,
            now: 0,
            ended: Vec::new(),
            ends_early: 0,
            lines_late: 0,
            hold_from: 0,
            version_line: None,
            version_given: false,
            held_tracks: Vec::new(),
            results: Vec::new(),
            results_kept: usize::MAX,
            results_dropped: 0,
            differs: 0,
            stopped: None,
            stop_on_error,
            asap: false,
            holds_main: false,
        }
    }

    /// Keeps at most `count` results: those past it are counted (`results_dropped`).
    pub fn keep_results(mut self, count: usize) -> Self {
        self.results_kept = count;
        self
    }

    /// Its host holds the main track at the step of its next line (`main_hold`), and holds it at
    /// once before its first turn: the start of the main track is then the first step no lot
    /// planned, past the steps a lot out may open before the first line comes. A host that does
    /// not hold the track keeps the start at the step the track plays next.
    pub fn holding_main(mut self) -> Self {
        self.holds_main = true;
        self
    }

    /// The number of the replay.
    pub(crate) fn run_number(&self) -> u32 {
        self.source.id().run
    }

    /// Whether the line `track_holds` last gave the holds of was given and answered: its next look
    /// gives those of the line after it, which is not given before.
    pub(crate) fn track_holds_moved(&self) -> bool {
        self.version_line.is_some_and(|rank| {
            rank < self.next && self.waiting.iter().all(|awaited| awaited.rank != rank)
        })
    }

    /// The steps the tracks other than the main one are held at, each track once: where each applied,
    /// in the session, the next version of the settings it takes from a line not answered. `None`
    /// when they did not change since the last look. A track past that step already does not wait
    /// (`Registry::plan_steps`): it applies the version at once. Nothing for a replay as fast as its
    /// answers, or whose host holds no track.
    pub(crate) fn track_holds(&mut self) -> Option<&[crate::version_steps::TrackStep]> {
        if self.asap || !self.holds_main {
            return None;
        }
        let from = match self.version_line {
            None => 0,
            Some(rank) if self.track_holds_moved() => rank + 1,
            Some(_) => return None,
        };
        self.version_line = Some(self.script.lines.len());
        self.held_tracks.clear();
        for (rank, line) in self.script.lines.iter().enumerate().skip(from).rev() {
            let ScriptLine::Call(call) = line else {
                continue;
            };
            if call.applied.is_empty() {
                continue;
            }
            self.version_line = Some(rank);
            for (track, at) in &call.applied {
                self.held_tracks.retain(|(held, _)| held != track);
                self.held_tracks.push((*track, *at));
            }
        }
        Some(&self.held_tracks)
    }

    /// Whether the global line of rank `rank`, given at the step `step` of the main track and
    /// answered now, changed a track past the step it did in the session: the main one played the step
    /// after `step` already, or another one the step it applied the version at. `false` once a pause of
    /// the replay moved the steps since.
    fn came_past(&self, registry: &Registry, rank: usize, step: u64) -> bool {
        let past = |track, at| played_next(registry, track).is_some_and(|next| next > at);
        let Some(ScriptLine::Call(call)) = self.script.lines.get(rank) else {
            return false;
        };
        self.pause_ended.is_none()
            && self.global_step(registry, rank) == Some(step)
            && (past(TrackId::MAIN, step.saturating_add(1))
                || call.applied.iter().any(|(track, at)| past(*track, *at)))
    }

    /// Each call given as soon as the one before answered, not at its recorded step.
    pub fn asap(mut self) -> Self {
        self.asap = true;
        self
    }

    /// The track whose steps pace the next line and the step it is due at on that track,
    /// counted as `submit_due` counts it; `None` as soon as possible, while a line waits for a
    /// person or for the end of a job, or when there is no line left.
    pub fn next_due(&self, registry: &Registry) -> Option<(TrackId, TickIndex)> {
        if self.asap || self.paused() {
            return None;
        }
        // Before the first line, no track has a start: `None`.
        self.next_line_due(registry)
            .map(|(track, due)| (track, TickIndex(due)))
    }

    /// Whether the next `submit_due` reads the start of the main track afresh: the first turn at
    /// its recorded steps, or the turn a pause ended at, once no line waits again. The host that holds the main track for
    /// the replay holds it at once (`Registry::hold_for_replay`), before `submit_due` reads that
    /// start: nothing held during the pause, a lot out may have planned past the step the track
    /// plays next.
    pub fn starts_now(&self) -> bool {
        (self.start.is_none() || self.pause_ended.is_some())
            && !self.asap
            && self.holds_main
            && !self.paused()
    }

    /// The step the host that drives the replay holds the main track at: the step of the next
    /// dated line that track paces, whatever the track of the lines before it, so that no lot of
    /// the main track opens that step before the line is given
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
    /// 005-commandes-la-porte-unique-et-l-enveloppe.md, « La piste principale attend la ligne de
    /// son pas »). Counted from the start of the main track as the last `submit_due` left it:
    /// a pause that ended since moves it later, never earlier, so the hold comes early at worst,
    /// and the turn that wakes for it holds again further. `None` as soon as possible, before the
    /// first line, while a line waits for a person or for the end of a job (the steps of the
    /// lines after it are known once the answer comes), or when no dated line of the main track
    /// is left. Each line is looked at once in a replay; nothing allocated.
    pub fn main_hold(&mut self, registry: &Registry) -> Option<TickIndex> {
        if self.asap || self.paused() {
            return None;
        }
        let start = self.start?;
        // The step after that of a global line not answered: its change, dated by node S2 at the
        // first step not planned, falls there, as it was recorded.
        let answered_by = self
            .waiting
            .iter()
            .filter_map(|awaited| awaited.global_at)
            .min()
            .map(|step| step.saturating_add(1));
        self.hold_from = self.hold_from.max(self.next);
        while self.hold_from < self.script.lines.len() {
            if let Some((track, at)) = self.line_step(registry, self.hold_from)
                && track == TrackId::MAIN
            {
                let due = start.saturating_add(at);
                return Some(TickIndex(answered_by.map_or(due, |step| step.min(due))));
            }
            self.hold_from += 1;
        }
        answered_by.map(TickIndex)
    }

    /// The step of the main track the line of rank `rank` was recorded at, when it is a global
    /// call at its recorded step for a host that holds the main track; `None` otherwise.
    fn global_step(&self, registry: &Registry, rank: usize) -> Option<u64> {
        if self.asap || !self.holds_main {
            return None;
        }
        let ScriptLine::Call(call) = self.script.lines.get(rank)? else {
            return None;
        };
        is_global(registry, call)
            .then(|| Some(self.start?.saturating_add(call.tick?)))
            .flatten()
    }

    /// The track whose steps pace the line of rank `rank` and its step, relative to the start of
    /// that track; `None` for a call without a step, or no such line. A checkpoint is paced by
    /// the main track; a line of end by the track of the call it names.
    fn line_step(&self, registry: &Registry, rank: usize) -> Option<(TrackId, u64)> {
        match self.script.lines.get(rank)? {
            ScriptLine::Call(call) => Some((pace_of(registry, call), call.tick?)),
            ScriptLine::Checkpoint(checkpoint) => Some((TrackId::MAIN, checkpoint.at)),
            ScriptLine::JobEnd(end) => {
                let track = ScriptLine::call_rank(&self.script.lines, end.of)
                    .and_then(|of| match &self.script.lines[of] {
                        ScriptLine::Call(call) => Some(pace_of(registry, call)),
                        _ => None,
                    })
                    .unwrap_or(TrackId::MAIN);
                Some((track, end.at))
            }
        }
    }

    /// The start of `track`, not moved by a pause that ended; `None` before the first line, or
    /// for a track that paces no line.
    fn start_of(&self, track: TrackId) -> Option<u64> {
        if track == TrackId::MAIN {
            return self.start;
        }
        self.paces
            .iter()
            .find(|pace| pace.track == track)
            .map(|pace| pace.start)
    }

    /// The track whose steps pace the next line and the step it is due at on that track, from
    /// the start of that track not moved by a pause that ended; `None` for a line without a
    /// step, or when there is no line left.
    fn next_line_due(&self, registry: &Registry) -> Option<(TrackId, u64)> {
        let (track, at) = self.line_step(registry, self.next)?;
        Some((track, self.start_of(track)?.saturating_add(at)))
    }

    /// The step the next dated line the main track paces is due at, from the start of that track
    /// not moved by a pause that ended; `None` before the first line, or when none is left. Read
    /// once a pause ended alone, from where `main_hold` looks: nothing allocated.
    fn next_main_due(&self, registry: &Registry) -> Option<u64> {
        // Past `hold_from`: the lines `main_hold` passed are no dated lines of the main track.
        let at = (self.hold_from.max(self.next)..self.script.lines.len()).find_map(|rank| {
            self.line_step(registry, rank)
                .filter(|(track, _)| *track == TrackId::MAIN)
                .map(|(_, at)| at)
        })?;
        Some(self.start?.saturating_add(at))
    }

    /// Whether nothing is given now: stopped, or paused on a person or on the end of a job.
    fn paused(&self) -> bool {
        self.stopped.is_some() || self.person.is_some() || self.end_wait.is_some()
    }

    /// The step to give the lines of the main track at now (`submit_due`, `at_step`), as
    /// `step_now_on` reads it; 0 while the main track is not open.
    pub fn step_now(&self, registry: &Registry) -> TickIndex {
        self.step_now_on(registry, TrackId::MAIN)
            .unwrap_or(TickIndex(0))
    }

    /// The step to give the lines `track` paces at now: the one that track plays next. On a
    /// track that stands paused, a line recorded one step later is given too: the pass that
    /// paused the track may have opened that step or not, as may the last step of a
    /// `frame.step`, and the line would otherwise wait for ever for a step the pause holds back.
    /// Only once no line before it is due nor awaits its answer, a job aside: a line before it may
    /// resume the track, and the step then comes by itself. Read again once answers are collected.
    /// `None` while the track is not open.
    pub fn step_now_on(&self, registry: &Registry, track: TrackId) -> Option<TickIndex> {
        use core::sync::atomic::Ordering;
        let inbound = registry.track(track)?;
        let next = inbound.next_tick.load(Ordering::Acquire);
        let after = next.saturating_add(1);
        let held_back = inbound.paused_past.load(Ordering::Acquire) == after
            && self
                .line_step(registry, self.next)
                .filter(|(on, _)| *on == track)
                .and_then(|(_, at)| {
                    self.start_on(registry, track, next)
                        .map(|start| start.saturating_add(at))
                })
                == Some(after)
            && self.waiting.iter().all(|awaited| awaited.job.is_some());
        Some(TickIndex(if held_back { after } else { next }))
    }

    /// The step to give the next line at now, on the track that paces it, as `step_now_on`
    /// reads it: the step of the main track when that track paces it, or no line is left. A host
    /// that reads answers after its `submit_due` gives the lines again when this or `step_now`
    /// changed: an answer may make a line due on a paused track, where no step comes.
    pub fn step_now_of_next_line(&self, registry: &Registry) -> TickIndex {
        let track = self
            .line_step(registry, self.next)
            .map_or(TrackId::MAIN, |(track, _)| track);
        self.step_now_on(registry, track).unwrap_or(TickIndex(0))
    }

    /// The start of `track` as the lines given at its step `step` count it: moved by the length
    /// of a pause of the replay that ended, counted on the steps of that track. `None` before
    /// the first line, or for a track that paces no line.
    fn start_on(&self, registry: &Registry, track: TrackId, step: u64) -> Option<u64> {
        let start = self.start_of(track)?;
        let Some(main_pause) = self.pause_ended else {
            return Some(start);
        };
        let pause = if track == TrackId::MAIN {
            main_pause
        } else {
            let pace = self.paces.iter().find(|pace| pace.track == track)?;
            PauseEnded {
                since: pace.since,
                at: pace.at,
            }
        };
        // For a host that holds the main track, the next line that track paces, whatever the
        // track of the lines before it: none of its lines left falls before `step`, past the
        // steps a lot out planned (`past_lots_out`), even when the answer came at once.
        let due = if track == TrackId::MAIN && self.holds_main {
            self.next_main_due(registry)
        } else {
            self.next_line_due(registry)
                .filter(|(on, _)| *on == track)
                .map(|(_, due)| due)
        };
        Some(start.saturating_add(pause.length(step, due)))
    }

    /// How many steps of `track` passed since its start, the main track at the step `tick` with
    /// the start `start`; `None` for another track not open, whose lines are given at once,
    /// undated: the gate answers them.
    fn elapsed_on(
        &self,
        registry: &Registry,
        track: TrackId,
        (tick, start): (u64, u64),
    ) -> Option<u64> {
        if track == TrackId::MAIN {
            return Some(tick.saturating_sub(start));
        }
        let step = self.step_now_on(registry, track)?;
        Some(step.0.saturating_sub(self.start_of(track)?))
    }

    /// The step of `track` an answer collected now came at: for the main track, that of the
    /// last `submit_due`, or the one its host said first (`at_step`); for another, the step it
    /// plays next, read now. 0 for a track not open.
    fn came_on(&self, registry: &Registry, track: TrackId) -> u64 {
        if track == TrackId::MAIN {
            return self.now;
        }
        self.step_now_on(registry, track).map_or(0, |step| step.0)
    }

    /// The tracks other than the main one that pace a call line of the script, each once, with
    /// the step each plays next now: the start its lines count from. A track not open starts at
    /// 0, the first step it plays once open.
    fn paces_started(&self, registry: &Registry) -> Vec<TrackPace> {
        let mut paces: Vec<TrackPace> = Vec::new();
        for line in &self.script.lines {
            let ScriptLine::Call(call) = line else {
                continue;
            };
            let track = pace_of(registry, call);
            if track == TrackId::MAIN || paces.iter().any(|pace| pace.track == track) {
                continue;
            }
            // The generation first: a table born meanwhile set its step to 0 before its
            // generation, so the step read after is of that generation or a later one, which
            // `renew_paces` starts again at 0.
            let generation = registry.track_generation(track);
            let start = played_next(registry, track).unwrap_or(0);
            paces.push(TrackPace {
                track,
                start,
                since: start,
                at: None,
                generation,
            });
        }
        paces
    }

    /// A table born at the number of another track since its start was read plays its steps
    /// from 0: its lines count from 0, and a pause counts from 0 on it; an answer that ended a
    /// pause on the table before held back none of its steps.
    fn renew_paces(&mut self, registry: &Registry) {
        for pace in &mut self.paces {
            let generation = registry.track_generation(pace.track);
            if generation.is_some() && generation != pace.generation {
                pace.generation = generation;
                pace.start = 0;
                pace.since = 0;
                pace.at = pace.at.map(|_| 0);
            }
        }
    }

    /// Whether `track` is open in the generation of its table the replay counts its steps in:
    /// always for the main track; false for another track closed, or born again since.
    pub fn paces_current_table(&self, registry: &Registry, track: TrackId) -> bool {
        if track == TrackId::MAIN {
            return true;
        }
        registry.track_generation(track).is_some_and(|generation| {
            self.paces
                .iter()
                .any(|pace| pace.track == track && pace.generation == Some(generation))
        })
    }

    /// A pause of the replay begins: each other track keeps the step it plays next, which the
    /// pause counts from on its steps.
    fn pause_begins(&mut self, registry: &Registry) {
        for pace in &mut self.paces {
            pace.since = played_next(registry, pace.track).unwrap_or(pace.start);
        }
    }

    /// The pause of the replay ends, by an answer (`answered`) or by a call approved: each other
    /// track keeps the step the answer came at on its steps. A table born during the pause is
    /// taken first (`renew_paces`), so that the step of the answer, read on it, is never taken
    /// for a step of the table before.
    fn pause_ends(&mut self, registry: &Registry, answered: bool) {
        self.renew_paces(registry);
        for rank in 0..self.paces.len() {
            let track = self.paces[rank].track;
            self.paces[rank].at = answered.then(|| self.came_on(registry, track));
        }
    }

    /// The start of `track` moved by the length of the pause that ended, counted on its own
    /// steps up to the step it plays next: never the step held back for a line on a track
    /// paused (`step_now_on`), which no step of the track reaches. The one rule of every track,
    /// the main one included. A track not open counts up to `not_open`; `None` there, before
    /// the first line, or for a track that paces no line. For a host that holds the main track,
    /// the pause of that track counts past the steps a lot out planned (`past_lots_out`).
    fn start_after_pause(
        &self,
        registry: &Registry,
        track: TrackId,
        not_open: Option<u64>,
    ) -> Option<u64> {
        let step = played_next(registry, track).or(not_open)?;
        self.start_on(registry, track, self.past_lots_out(registry, track, step))
    }

    /// `step`, or, for a host that holds the main track, the first step no lot planned when a lot
    /// out planned further (`Registry::planned_next`): that lot may open its steps before the
    /// line comes. Any other track, or a host that holds nothing: `step`.
    fn past_lots_out(&self, registry: &Registry, track: TrackId, step: u64) -> u64 {
        if track == TrackId::MAIN && self.holds_main {
            step.max(registry.planned_next(track))
        } else {
            step
        }
    }

    /// Moves the start of each other track by the length of the pause that ended
    /// (`start_after_pause`), before the main track's start moves; a track not open keeps it.
    fn move_paces(&mut self, registry: &Registry) {
        if self.pause_ended.is_none() {
            return;
        }
        for rank in 0..self.paces.len() {
            let track = self.paces[rank].track;
            if let Some(start) = self.start_after_pause(registry, track, None) {
                self.paces[rank].start = start;
            }
        }
    }

    /// Whether calls given are waiting for their answer.
    pub fn answers_awaited(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The source of identities the replay installs for its duration.
    pub fn ids(&self) -> Result<IdSource, CommandError> {
        IdSource::new(self.script.header.seed, self.script.header.next)
            .map_err(|error| built(codes::INVALID_ARGUMENTS, error.to_string()))
    }

    /// Gives the calls due to the queues of their tracks: a line of the main track is due at
    /// `tick`, the step the main track plays next; a line another track paces is due at the
    /// step that track plays next, read here (`step_now_on`). Each line is dated at its step on
    /// the track that paces it, so a step already played gives a game action late. Stops at a
    /// checkpoint due, which the host checks with `check`. Nothing while a line waits for a
    /// person, or a line of end for the end of its job; the steps that pause lasted on each
    /// track do not count, the lines after it keep their recorded spacing.
    pub fn submit_due(
        &mut self,
        registry: &Registry,
        tick: TickIndex,
    ) -> Option<&ScriptCheckpoint> {
        if self.paused() {
            return None;
        }
        self.now = tick.0;
        if self.start.is_none() {
            name_program_track(registry, &mut self.script);
        }
        if self.start.is_none() && !self.asap {
            // Its first step, at its recorded steps: the lines of end it will read. As soon as
            // possible, it reads none.
            self.ended = ended_named(&self.script);
            self.paces = self.paces_started(registry);
        }
        self.renew_paces(registry);
        self.move_paces(registry);
        // The main track not open (or not driven through the registry) counts the pause up to
        // `tick`. Its first line starts at `tick`; for a host that holds the track, past the
        // steps a lot out planned already (`Registry::planned_next`): that lot may open them
        // before the line comes, and the host holds the track from the first step no lot planned.
        let start = self
            .start_after_pause(registry, TrackId::MAIN, Some(tick.0))
            .unwrap_or_else(|| self.past_lots_out(registry, TrackId::MAIN, tick.0));
        self.start = Some(start);
        self.pause_ended = None;
        let elapsed = tick.0.saturating_sub(start);
        while let Some(line) = self.script.lines.get(self.next) {
            let rank = self.next;
            match line {
                ScriptLine::Checkpoint(checkpoint) => {
                    // As soon as possible, the fingerprint is read once every call before
                    // it answered: never on a world still changing.
                    if self.asap && !self.waiting.is_empty() {
                        return None;
                    }
                    if self.asap || checkpoint.at <= elapsed {
                        self.next += 1;
                        // Borrowed again: the borrow given back must not be the loop's.
                        let ScriptLine::Checkpoint(checkpoint) = &self.script.lines[rank] else {
                            return None;
                        };
                        return Some(checkpoint);
                    }
                    return None;
                }
                ScriptLine::JobEnd(end) => {
                    let at = end.at;
                    let track = self
                        .line_step(registry, rank)
                        .map_or(TrackId::MAIN, |(track, _)| track);
                    // As soon as possible, the line after a job waited for its end already.
                    if !self.asap
                        && self
                            .elapsed_on(registry, track, (tick.0, start))
                            .is_some_and(|elapsed| at > elapsed)
                    {
                        return None;
                    }
                    let from = self.start_of(track).unwrap_or(start);
                    let (of, due) = (self.call_rank(end.of), from.saturating_add(at));
                    self.next += 1;
                    if self.asap {
                        continue;
                    }
                    if self.waiting.iter().any(|awaited| Some(awaited.rank) == of) {
                        self.end_wait = of.map(|of| EndWait { of, since: tick.0 });
                        self.pause_begins(registry);
                        return None;
                    }
                    // Its end came before the step it was recorded at: not held back, said.
                    if let Some(at) = of.and_then(|of| self.ended_of(of))
                        && self.ended[at].1.take().is_some_and(|came| came < due)
                    {
                        self.ends_early = self.ends_early.saturating_add(1);
                    }
                }
                ScriptLine::Call(call) => {
                    let pace = pace_of(registry, call);
                    // The steps of the track that paces it; `None` as soon as possible, or for
                    // another track not open.
                    let elapsed_on = if self.asap {
                        None
                    } else {
                        self.elapsed_on(registry, pace, (tick.0, start))
                    };
                    let early = if self.asap {
                        !self.waiting.is_empty()
                    } else {
                        call.tick
                            .zip(elapsed_on)
                            .is_some_and(|(at, elapsed)| at > elapsed)
                    };
                    // A call of a track recorded after a global one was accepted once node S2 had
                    // applied it: given before its answer, it could let the track play first.
                    let behind_a_global = self
                        .waiting
                        .iter()
                        .any(|awaited| awaited.global_at.is_some())
                        && !is_global(registry, call);
                    // The other tracks are held for one version at a time.
                    let behind_a_version = !call.applied.is_empty()
                        && self.version_line.is_some_and(|line| line < rank);
                    if early || behind_a_global || behind_a_version {
                        return None;
                    }
                    // Its step begun already on the track that paces it: given late, counted.
                    let late = call
                        .tick
                        .zip(elapsed_on)
                        .is_some_and(|(at, elapsed)| at < elapsed);
                    self.lines_late = self.lines_late.saturating_add(u32::from(late));
                    self.next += 1;
                    let track = TrackId::from_raw(call.track);
                    // A line recorded from a provider whose name another now holds: never played
                    // by that other (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
                    if let Some(provider) = call.provider.as_deref()
                        && let Some(error) = crate::scripts::held_elsewhere(
                            registry, &call.name, provider, call.line,
                        )
                    {
                        let mut refused = Envelope::new(
                            self.source.next_invocation(),
                            track,
                            self.source.origin,
                            self.source.author,
                        );
                        refused.fail(error);
                        self.collect_line(registry, &refused, rank);
                        if self.stopped.is_some() {
                            return None;
                        }
                        continue;
                    }
                    let mut request = CallRequest::json(&call.name, &call.args).on(track);
                    // At its recorded steps, a line is dated at its step on the track that
                    // paces it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
                    // 005-commandes-la-porte-unique-et-l-enveloppe.md, and
                    // 008-commandes-les-commandes-de-jeu-une-estamp.md of the same folder): a
                    // game action aims there whatever the step the track plays when it is
                    // given. Each track counts its steps from its own start. A line of another
                    // track not open carries no date. As soon as possible, a line has no step.
                    // An action that had waited for a place aims at the step it did.
                    if elapsed_on.is_some()
                        && let Some(at) = call.tick
                        && let Some(from) = self.start_of(pace)
                    {
                        let aimed = from.saturating_add(at).saturating_sub(call.late);
                        request = request.at(DateTarget::Tick(TickIndex(aimed)));
                    }
                    request.recorded = call.stamp.map(|stamp| RecordedStamp {
                        source: SourceId::replay(self.source.id().run, stamp.source),
                        late: call.late,
                        ..stamp
                    });
                    // A game action, the gate says as it stamps it: never a call joined to
                    // another of the same key, which it does not stamp.
                    self.source.stamped_play = false;
                    let makes_version = self.version_line == Some(rank);
                    if makes_version {
                        say_version_given(registry, &mut self.version_given, true);
                    }
                    let mut ticket = registry.call(&mut self.source, request);
                    if let CallTicket::Ready(envelope) = &mut ticket {
                        let_go_own_wait(&mut self.source, envelope);
                    }
                    let plays = core::mem::take(&mut self.source.stamped_play).then_some(track);
                    match ticket {
                        CallTicket::Queued(invocation) => {
                            self.await_call(registry, invocation, (rank, plays, late), None);
                        }
                        CallTicket::Ready(envelope) if answer_to_come(&envelope) => {
                            // A job started, or a call its handler holds: its final answer is
                            // the result of the line.
                            let job = envelope.job;
                            self.await_call(
                                registry,
                                envelope.invocation,
                                (rank, plays, late),
                                job,
                            );
                        }
                        CallTicket::Ready(envelope) => {
                            // Waiting for a person is not the result of the line: the replay
                            // pauses on it, nothing after it is given.
                            if let Some(token) = token_asked(&envelope) {
                                let line = call.line;
                                self.await_call(
                                    registry,
                                    envelope.invocation,
                                    (rank, plays, late),
                                    None,
                                );
                                self.person = Some(PersonWait {
                                    token,
                                    invocation: envelope.invocation,
                                    line,
                                    since: tick.0,
                                });
                                // Asked, not given: no version comes before the person answers.
                                if makes_version {
                                    say_version_given(registry, &mut self.version_given, false);
                                }
                                self.pause_begins(registry);
                                return None;
                            }
                            if makes_version {
                                say_version_given(registry, &mut self.version_given, false);
                            }
                            self.collect_line(registry, &envelope, rank);
                            // A call refused at once stops the replay there.
                            if self.stopped.is_some() {
                                return None;
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Checks a checkpoint against the fingerprint the world gives: a mismatch stops the
    /// script and says the step, the components and both fingerprints.
    pub fn check(
        &mut self,
        checkpoint: &ScriptCheckpoint,
        actual: &str,
    ) -> Result<(), CommandError> {
        if checkpoint.value == actual {
            return Ok(());
        }
        let error = CommandError::built(
            codes::CHECKPOINT_MISMATCH,
            &crate::error::BUILT,
            format!(
                "the fingerprint at step {} of {} differs: expected {}, found {actual}",
                checkpoint.at,
                checkpoint.components.join(", "),
                checkpoint.value
            ),
            vec![
                ("at", t3dd_base::BuiltDetail::Unsigned(checkpoint.at)),
                (
                    "components",
                    t3dd_base::BuiltDetail::Texts(checkpoint.components.clone()),
                ),
                (
                    "expected",
                    t3dd_base::BuiltDetail::Text(checkpoint.value.clone()),
                ),
                ("actual", t3dd_base::BuiltDetail::Text(actual.to_owned())),
            ],
        );
        self.stopped = Some(error.clone());
        Err(error)
    }

    /// Takes an envelope of the outbound queue, when it is one of this script's calls. A
    /// `pending` that announces a final answer is not the result of its line: the first answer
    /// of a job, whose line waits for the end of that job, and that of a call its handler holds
    /// (`answer_follows`), whose line waits for its end. An answer is dated by the step of the last
    /// `submit_due`: a host that collects before its `submit_due` of a step calls `at_step`
    /// first.
    pub fn collect(&mut self, registry: &Registry, envelope: &Envelope) -> bool {
        let Some(at) = self
            .waiting
            .iter()
            .position(|awaited| awaited.invocation == envelope.invocation)
        else {
            return false;
        };
        // The line that waited for a person answered (refused, past its time, or played):
        // the pause ends.
        if self
            .person
            .as_ref()
            .is_some_and(|wait| wait.invocation == envelope.invocation)
        {
            self.end_pause(registry, true);
        }
        // The first answer of a global line: node S2 applied it, its version dated.
        let Awaited { rank, late, .. } = self.waiting[at];
        if self.version_line == Some(rank) {
            say_version_given(registry, &mut self.version_given, false);
        }
        if let Some(step) = self.waiting[at].global_at.take()
            && !late
            && envelope.status != Status::Failed
            && self.came_past(registry, rank, step)
        {
            self.lines_late = self.lines_late.saturating_add(1);
        }
        if answer_to_come(envelope) {
            if let Some(job) = envelope.job {
                self.waiting[at].job = Some(job);
            }
            return true;
        }
        let awaited = self.waiting.swap_remove(at);
        // The line of end that waited for this job: the pause ends; its end came at its line.
        if let Some(wait) = self.end_wait.take_if(|wait| wait.of == awaited.rank) {
            self.pause_ended = Some(PauseEnded {
                since: wait.since,
                at: Some(self.now),
            });
            self.pause_ends(registry, true);
        } else if awaited.job.is_some()
            && !self.asap
            && let Some(named) = self.ended_of(awaited.rank)
        {
            // A line of end to come names it: when its end came, on the track that paces it.
            let track = self
                .line_step(registry, awaited.rank)
                .map_or(TrackId::MAIN, |(track, _)| track);
            self.ended[named].1 = Some(self.came_on(registry, track));
        }
        self.collect_line(registry, envelope, awaited.rank);
        true
    }

    /// Takes again the call a person approved, when a line waits for one: dispatched with the
    /// source of the replay, as an endpoint takes the calls of its sources; its answer, at once
    /// or later, is the result of its line. The pause ends once it is taken. Called by the host
    /// at each step, before `submit_due`; nothing, and no lock, when no line waits.
    pub fn take_approved(&mut self, registry: &Registry) {
        let Some(wait) = &self.person else {
            return;
        };
        let makes_version = self.waiting.iter().any(|awaited| {
            awaited.invocation == wait.invocation && self.version_line == Some(awaited.rank)
        });
        let mut answered = Vec::new();
        let given = &mut self.version_given;
        let before = || {
            if makes_version {
                say_version_given(registry, given, true);
            }
        };
        if registry.take_confirmed(&mut self.source, &mut answered, before) {
            self.end_pause(registry, false);
        }
        for mut envelope in answered {
            let_go_own_wait(&mut self.source, &mut envelope);
            self.collect(registry, &envelope);
        }
    }

    /// The end of the replay, whatever the end. Its calls are taken out of the table of
    /// confirmations: no one takes them again, and a request a person still had before them is
    /// said withdrawn (`confirmation.resolved`). Each track it gave a game action to owes a mark
    /// of its end (§3.16), deposited once node 1 is done with every game action of the replay
    /// on that track: a mark read before one of them would free a place that action takes
    /// again, for ever. The host collects the answers it took out before it calls this: it takes
    /// them (`Registry::take_outbound`) and calls this on one thread, or, on two, gives each
    /// answer taken to `collect` before this is called. An answer taken out before the end and
    /// never collected finds no mark owed yet; the mark then waits for it for ever.
    pub fn end(&mut self, registry: &Registry) {
        // For a replay driven by its host; the end of a job of `script.run` handed them over
        // already, under the lock of its inbox, and this finds nothing left, unless that end
        // found no inbox (none open, or its lock poisoned): then they go here, out of that lock.
        self.hand_over_marks(registry);
        say_version_given(registry, &mut self.version_given, false);
        // Nothing runs for a replay ended: the jobs it still waits for are stopped. A job ended
        // meanwhile has nothing to stop.
        for awaited in &self.waiting {
            if let Some(job) = awaited.job {
                let _stopped = registry.cancel_job(job);
            }
        }
        self.person = None;
        self.end_wait = None;
        registry.withdraw_replay(self.source.id());
        registry.deposit_owed_marks();
    }

    /// Hands the marks of its end to the registry, each track once, with the game actions
    /// still to answer there: the call that waits for a person is not among them, as nothing
    /// takes it again after the end. Nothing for a replay without a game action; nothing the
    /// second time.
    pub(crate) fn hand_over_marks(&mut self, registry: &Registry) {
        if self.played_on.is_empty() {
            return;
        }
        let parked = self.person.as_ref().map(|wait| wait.invocation);
        let left = crate::play::SourceLeft {
            source: self.source.id(),
            before: None,
        };
        for (track, generation) in core::mem::take(&mut self.played_on) {
            let awaited = self
                .waiting
                .iter()
                .filter(|awaited| {
                    awaited.plays == Some(track) && Some(awaited.invocation) != parked
                })
                .map(|awaited| awaited.invocation)
                .collect();
            registry.owe_mark(left, (track, generation), awaited);
        }
    }

    /// The answer to `invocation` came where the replay will not read it: the call is no
    /// longer awaited.
    pub(crate) fn forget_answer(&mut self, invocation: InvocationId) {
        self.waiting
            .retain(|awaited| awaited.invocation != invocation);
    }

    /// The line that waits for a person, if one does: the token of its request and the line,
    /// from 1.
    pub fn waits_for_person(&self) -> Option<(u64, usize)> {
        self.person.as_ref().map(|wait| (wait.token, wait.line))
    }

    /// The places `ended` holds, for the tests that look at its memory.
    #[cfg(test)]
    pub(crate) fn ended_capacity(&self) -> usize {
        self.ended.capacity()
    }

    /// The place in `ended` of the call line of rank `rank`, when a line of end names it.
    fn ended_of(&self, rank: usize) -> Option<usize> {
        self.ended
            .binary_search_by_key(&rank, |(named, _)| *named)
            .ok()
    }

    /// The step the answers collected from now on came at, when the host collects them before
    /// its `submit_due` of that step: what dates the end of a job for `ends_early`.
    pub fn at_step(&mut self, tick: TickIndex) {
        self.now = tick.0;
    }

    /// The rank in `script.lines` of the call of line `line`, among those given.
    fn call_rank(&self, line: usize) -> Option<usize> {
        ScriptLine::call_rank(&self.script.lines[..self.next], line)
    }

    /// Waits for the answer of the call of the line of rank `rank`; a game action takes a place
    /// on its track.
    fn await_call(
        &mut self,
        registry: &Registry,
        invocation: InvocationId,
        (rank, plays, late): (usize, Option<TrackId>, bool),
        job: Option<JobId>,
    ) {
        let global_at = self.global_step(registry, rank).filter(|_| job.is_none());
        self.waiting.push(Awaited {
            invocation,
            rank,
            plays,
            job,
            global_at,
            late,
        });
        // Closed since the gate gave it the action, the track needs no mark.
        if let Some(track) = plays
            && let Some(generation) = registry.track_generation(track)
            && !self.played_on.contains(&(track, generation))
        {
            self.played_on.push((track, generation));
        }
    }

    /// The pause on a person ends, by an answer (`answered`), which came at the step of the
    /// last `submit_due` or `at_step`, or by the call approved taken again: the next
    /// `submit_due` moves the start of each track by its length on that track.
    fn end_pause(&mut self, registry: &Registry, answered: bool) {
        if let Some(wait) = self.person.take() {
            self.pause_ended = Some(PauseEnded {
                since: wait.since,
                at: answered.then_some(self.now),
            });
            self.pause_ends(registry, answered);
        }
    }

    /// Keeps the result of the call of the line of rank `rank` in `script.lines`.
    fn collect_line(&mut self, registry: &Registry, envelope: &Envelope, rank: usize) {
        let json = envelope.to_json(registry);
        let (line, expected) = match self.script.lines.get(rank) {
            Some(ScriptLine::Call(call)) => (call.line, call.expect.as_ref()),
            _ => (0, None),
        };
        let differs = expected.is_some_and(|expected| {
            serde_json::from_str::<Value>(&json)
                .map(|value| value["result"] != *expected)
                .unwrap_or(true)
        });
        if envelope.status == Status::Failed && self.stop_on_error {
            self.stopped = envelope.error.clone();
        }
        self.differs += u32::from(differs);
        if self.results.len() >= self.results_kept {
            self.results_dropped += 1;
            return;
        }
        self.results.push(LineResult {
            line,
            status: envelope.status,
            envelope: json,
            differs,
        });
    }

    /// Whether every line was given and answered, or the script stopped.
    pub fn is_done(&self) -> bool {
        self.stopped.is_some() || (self.next >= self.script.lines.len() && self.waiting.is_empty())
    }

    /// The results kept, in the order they came.
    pub fn results(&self) -> &[LineResult] {
        &self.results
    }

    /// The results not kept, past `keep_results`.
    pub fn results_dropped(&self) -> u64 {
        self.results_dropped
    }

    /// The calls whose result differs from the one expected, kept or not.
    pub fn differs(&self) -> u32 {
        self.differs
    }

    /// The call lines that applied late: given once their step had begun on the track that paces
    /// them, or global and answered once a track had played past the step it took their change at. At
    /// least that many: a step a lot planned and did not open yet counts as not begun.
    pub fn lines_late(&self) -> u32 {
        self.lines_late
    }

    /// The ends of jobs that came at an earlier step than their line of end: not held back,
    /// counted (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3).
    pub fn ends_early(&self) -> u32 {
        self.ends_early
    }

    /// Why the script stopped, if it did.
    pub fn stopped(&self) -> Option<&CommandError> {
        self.stopped.as_ref()
    }

    /// The origin of its calls.
    pub fn origin(&self) -> CallOrigin {
        CallOrigin::Script
    }
}

/// The line of the version a replay holds tracks for is given (`given`), or answered: the registry
/// dates the version at the steps held meanwhile (`Registry::version_hold`). Nothing when `said`
/// tells it was said already.
pub(crate) fn say_version_given(registry: &Registry, said: &mut bool, given: bool) {
    use core::sync::atomic::Ordering;
    if core::mem::replace(said, given) == given {
        return;
    }
    let counted = &registry.scripts.versions_given;
    if given {
        counted.fetch_add(1, Ordering::AcqRel);
    } else {
        counted.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The step `track` plays next, as its boundary counts it; `None` while it is not open.
fn played_next(registry: &Registry, track: TrackId) -> Option<u64> {
    registry.track(track).map(|inbound| {
        inbound
            .next_tick
            .load(core::sync::atomic::Ordering::Acquire)
    })
}

/// The track whose steps pace the call line `call`: the main one for a global command of the
/// host, applied at node S2 on the steps of the main track whatever the track the line names;
/// the track of the line otherwise. A line of the main track looks nothing up: the main track
/// paces it either way.
fn pace_of(registry: &Registry, call: &ScriptCall) -> TrackId {
    let track = TrackId::from_raw(call.track);
    if track == TrackId::MAIN {
        return track;
    }
    if is_global(registry, call) {
        TrackId::MAIN
    } else {
        track
    }
}

/// Whether the call line `call` is a global command of the host, which node S2 applies.
fn is_global(registry: &Registry, call: &ScriptCall) -> bool {
    registry
        .find(&call.name)
        .and_then(|id| registry.decl(id))
        .is_some_and(|decl| decl.scope == crate::decl::Scope::Global)
}

/// Names the track of the program on the lines of the main track the gate gives to it
/// (`Registry::track_of_call`), the batches that hold one of its commands comprised: they are paced
/// by the steps of the track that plays them. Once, before the first line; nothing in a host whose
/// program holds no track beside the main one.
fn name_program_track(registry: &Registry, script: &mut Script) {
    let Some(program) = registry.program_track() else {
        return;
    };
    for line in &mut script.lines {
        if let ScriptLine::Call(call) = line
            && call.track == TrackId::MAIN.to_raw()
            && (registry.is_of_program(registry.find(&call.name))
                || call.name == crate::batch::RUN_BATCH && batch_of_program(registry, &call.args))
        {
            call.track = program.to_raw();
        }
    }
}

/// Whether the batch of arguments `args` holds a command of the program: the gate gives it whole to
/// the track of the program (`crate::batch::holds_a_program_step`).
fn batch_of_program(registry: &Registry, args: &str) -> bool {
    let Ok(args) = serde_json::from_str::<Value>(args) else {
        return false;
    };
    args.get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|step| step.get("name")?.as_str())
        .any(|name| registry.is_of_program(registry.find(name)))
}

/// The call lines of `script` a line of end names, by rank, in that order, none of their ends
/// come yet: what a replay at its recorded steps keeps.
fn ended_named(script: &Script) -> Vec<(usize, Option<u64>)> {
    let mut ended: Vec<(usize, Option<u64>)> = script
        .lines
        .iter()
        .filter_map(|line| match line {
            ScriptLine::JobEnd(end) => {
                ScriptLine::call_rank(&script.lines, end.of).map(|rank| (rank, None))
            }
            _ => None,
        })
        .collect();
    ended.sort_unstable();
    ended.dedup();
    ended
}

/// Of the `missed` records a ring lost, those in the range from the step `from`: the records
/// lost are no newer than the oldest it keeps (`oldest`), and several share a step, so only
/// from a step after that one is none of them in the range asked.
fn lost_in_range(from: Option<u64>, oldest: Option<u64>, missed: u64) -> u64 {
    match (from, oldest) {
        (Some(from), Some(oldest)) if from > oldest => 0,
        _ => missed,
    }
}

/// The job `envelope` says its call started, when it is the first answer of that job,
/// `pending`: its end comes later.
pub(crate) fn started_job(envelope: &Envelope) -> Option<JobId> {
    envelope.job.filter(|_| envelope.status == Status::Pending)
}

/// Whether `envelope` is a `pending` whose call answers again, finally: the first answer of a
/// job, or that of a call its handler holds until its end (`answer_follows`). Neither is the
/// result of a line of a replay.
fn answer_to_come(envelope: &Envelope) -> bool {
    envelope.status == Status::Pending && (envelope.job.is_some() || envelope.answer_follows)
}

/// A wait the gate left on `source`, the source of a replay (`CallSource::answers_later`),
/// answers only through `Registry::service_waits`, which the replay never runs: the wait is let
/// go, and its `pending`, which announces no other answer, is the result of its line.
fn let_go_own_wait(source: &mut CallSource, envelope: &mut Envelope) {
    if envelope.status == Status::Pending
        && envelope.answer_follows
        && envelope.job.is_none()
        && source.answers_later(envelope.invocation)
    {
        source.drop_wait(envelope.invocation);
        envelope.answer_follows = false;
    }
}

/// The token of the request of `envelope`, when it answers that its call waits for a person:
/// the detail `token` of `command.needs_confirmation`, hexadecimal.
fn token_asked(envelope: &Envelope) -> Option<u64> {
    if envelope.error_code() != Some(codes::NEEDS_CONFIRMATION) {
        return None;
    }
    let ErrorMessage::Built(message) = &envelope.error.as_ref()?.0.message else {
        return None;
    };
    message
        .details
        .iter()
        .find_map(|(name, detail)| match detail {
            BuiltDetail::Text(text) if *name == "token" => u64::from_str_radix(text, 16).ok(),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::test_support::Outcome;

    #[test]
    fn call_records_round_trip() {
        let record = CallRecordEntry {
            source: SourceId::replay(2, SourceId::live(5)).to_word(),
            seq: 7,
            command: 3,
            track: 1,
            tick: 99,
            rank: 4,
            status: 2,
            origin: 1,
            code: 12,
            args_at: 1024,
            args_len: 18,
            player: 3,
            stamp_source: 77,
            stamp_seq: 8,
            stamped: true,
            job_end: false,
            sampled: true,
            pass: 41,
            late: 5,
        };
        let mut words = [0; CallRecordEntry::WORDS];
        record.to_words(&mut words);
        assert_eq!(CallRecordEntry::from_words(&words), record);
    }

    /// The writer laps the ring while a page is read: each record is read or said lost by one
    /// page, never by two.
    #[test]
    fn a_record_lost_during_a_page_is_counted_once() -> Outcome {
        let call = |tick| CallRecordEntry {
            tick,
            ..CallRecordEntry::default()
        };
        for limit in 1..8 {
            for lapped_at in 1..=limit {
                let mut ring = SequencedRing::new(core::num::NonZeroUsize::MIN.saturating_add(7));
                let slot = PublishedRecord::default();
                slot.store(Some(std::sync::Arc::new(RecordReader {
                    epoch: 1,
                    reader: ring.reader(),
                })));
                for tick in 0..8 {
                    ring.push(call(tick));
                }
                let (mut after, mut read, mut lost) = (0, 0, 0);
                let mut laps = 1;
                loop {
                    let mut kept = 0;
                    let (_, next, missed) = read_page(&slot, after, limit, |_, _| {
                        kept += 1;
                        if laps > 0 && kept == lapped_at {
                            laps -= 1;
                            for tick in 0..5 {
                                ring.push(call(tick));
                            }
                        }
                    });
                    (read, lost) = (read + u64::try_from(kept).unwrap_or(0), lost + missed);
                    if next == after {
                        break;
                    }
                    after = next;
                }
                assert_eq!(read + lost, 13, "limit {limit}, lapped at {lapped_at}");
            }
        }
        Ok(())
    }

    #[test]
    fn the_bits_and_pass_max_read_back() {
        for bits in 0..8 {
            let record = CallRecordEntry {
                stamped: bits & 1 != 0,
                job_end: bits & 2 != 0,
                sampled: bits & 4 != 0,
                pass: PASS_MAX,
                late: if bits & 1 != 0 { u16::MAX } else { 0 },
                ..CallRecordEntry::default()
            };
            let mut words = [0; CallRecordEntry::WORDS];
            record.to_words(&mut words);
            assert_eq!(CallRecordEntry::from_words(&words), record);
        }
    }

    #[test]
    fn job_starts_round_trip() {
        let start = JobStart {
            seq: 7,
            command: 3,
            track: 2,
            origin: 1,
            args_len: 18,
            tick: 99,
            life: 4,
            track_ring: 5,
            global_ring: 6,
            after_track: 41,
            after_global: 42,
            args_at: 1024,
            job: 77,
        };
        let mut words = [0; JobStart::WORDS];
        start.to_words(&mut words);
        assert_eq!(JobStart::from_words(&words), start);
    }

    /// The header of the scripts of the tests of the format.
    const HEADER: &str = "{\"format\":\"t3dd.script.v1\",\"api_level\":1,\"catalog\":\"x\",\"modules\":[],\"seed\":\"00000000000000a1\",\"next\":4}\n";

    #[test]
    fn scripts_with_job_end_and_provider_read_back() -> Result<(), CommandError> {
        let text = format!(
            "{HEADER}{{\"call\":\"dev.check\",\"args\":{{}},\"track\":0,\"tick\":0,\"provider\":\"xtask\"}}\n\
             {{\"job_end\":{{\"of\":2,\"at\":5}}}}\n"
        );
        let script = Script::parse(&text)?;
        let [ScriptLine::Call(call), ScriptLine::JobEnd(end)] = script.lines.as_slice() else {
            return Err(line_error(0, "a call and the end of its job"));
        };
        assert_eq!(call.provider.as_deref(), Some("xtask"));
        assert_eq!((end.of, end.at, end.line), (2, 5, 3));
        assert_eq!(script.to_text(), text);
        assert_eq!(Script::parse(&script.to_text())?, script);
        Ok(())
    }

    #[test]
    fn a_script_without_job_reads_and_writes_byte_for_byte() -> Result<(), CommandError> {
        let text = format!(
            "{HEADER}{{\"call\":\"frame.step\",\"args\":{{\"steps\":1}},\"track\":0,\"tick\":2}}\n\
             {{\"call\":\"demo.move\",\"args\":{{\"dx\":1}},\"track\":0,\"tick\":3,\"player\":1,\"source\":\"5\",\"seq\":2,\"expect\":{{}}}}\n\
             {{\"checkpoint\":{{\"at\":30,\"fingerprint\":{{\"form\":\"content\",\"components\":[\"pose\"],\"value\":\"ab\"}}}}}}\n"
        );
        assert_eq!(Script::parse(&text)?.to_text(), text);
        Ok(())
    }

    #[test]
    fn a_job_end_naming_no_call_above_is_refused() {
        for end in [
            // A line below it.
            "{\"job_end\":{\"of\":4,\"at\":0}}\n{\"call\":\"demo.set\",\"args\":{}}\n",
            // A line that is not a call.
            "{\"checkpoint\":{\"at\":0,\"fingerprint\":{}}}\n{\"job_end\":{\"of\":2,\"at\":0}}\n",
            // No line at all, and no step.
            "{\"call\":\"demo.set\",\"args\":{}}\n{\"job_end\":{\"of\":2}}\n",
        ] {
            let refused = Script::parse(&format!("{HEADER}{end}"));
            assert_eq!(
                refused.err().map(|error| error.code()),
                Some(codes::SCRIPT_LINE_INVALID),
                "{end}"
            );
        }
    }

    #[test]
    fn a_replay_without_a_game_action_owes_no_mark() -> Outcome {
        let registry = crate::tests::registry()?;
        let mut track = crate::tests::Track::open(&registry, TrackId::MAIN)?;
        let text = "{\"format\":\"t3dd.script.v1\",\"seed\":\"00000000000000a1\"}\n\
                    {\"call\":\"demo.set\",\"args\":{\"value\":3},\"track\":0}\n";
        let mut run = ScriptRun::new(Script::parse(text)?, 7, Grants::interface(), true);
        run.submit_due(&registry, TickIndex(0));
        track.step(&registry);
        for envelope in crate::tests::drain(&registry) {
            run.collect(&registry, &envelope);
        }
        assert!(run.is_done());
        assert_eq!(track.world.value, 3);
        // Nothing kept while it ran, no pace of another track; at its end, nothing owed,
        // nothing in the queue of the track.
        assert_eq!(run.played_on.capacity(), 0);
        assert_eq!(run.paces.capacity(), 0);
        run.end(&registry);
        assert_eq!(registry.scripts.owed_count(), 0);
        let inbound = registry.track(TrackId::MAIN).ok_or("the track")?;
        assert!(inbound.inbound.is_empty());
        Ok(())
    }

    #[test]
    fn scripts_read_back() -> Result<(), CommandError> {
        let text = "{\"format\":\"t3dd.script.v1\",\"api_level\":1,\"catalog\":\"x\",\"modules\":[],\"seed\":\"00000000000000a1\",\"next\":4}\n\
                    {\"call\":\"frame.step\",\"args\":{\"steps\":1},\"track\":0,\"tick\":2}\n\
                    {\"checkpoint\":{\"at\":30,\"fingerprint\":{\"form\":\"content\",\"components\":[\"pose\"],\"value\":\"ab\"}}}\n";
        let script = Script::parse(text)?;
        assert_eq!(script.lines.len(), 2);
        assert_eq!(Script::parse(&script.to_text())?, script);
        Ok(())
    }

    #[test]
    fn script_checkpoint_mismatch_reported() -> Result<(), CommandError> {
        let text = "{\"format\":\"t3dd.script.v1\",\"seed\":\"00000000000000a1\"}\n\
                    {\"checkpoint\":{\"at\":30,\"fingerprint\":{\"form\":\"content\",\"components\":[\"pose\"],\"value\":\"ab\"}}}\n";
        let script = Script::parse(text)?;
        let mut run = ScriptRun::new(script, 1, Grants::interface(), true);
        let ScriptLine::Checkpoint(checkpoint) = run.script.lines[0].clone() else {
            return Err(line_error(0, "a checkpoint"));
        };
        assert!(run.check(&checkpoint, "ab").is_ok());
        let refused = run.check(&checkpoint, "cd");
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(codes::CHECKPOINT_MISMATCH)
        );
        assert!(run.is_done());
        let details = format!("{:?}", run.stopped());
        assert!(details.contains("pose") && details.contains("cd") && details.contains("30"));
        Ok(())
    }
}
