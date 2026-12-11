//! The record of the calls and the scripts (docs/design/commandes.md §3.8.3, §3.8.4,
//! §3.18.5). The boundary writes one fixed record per applied call in the ring of its
//! track, without allocation; the arguments, canonical JSON, were written off the frame by
//! the thread that read them, in the journal of their source. A script (`t3dd.script.v1`,
//! JSON Lines) is a header (level of API, fingerprint of the catalogue, modules, seed of
//! identities) then one line per call, dated by its step, and checkpoints of fingerprints;
//! replayed, it gives the same results and the same identities.

use serde_json::{Map, Value, json};
use t3dd_base::{BuiltDetail, ErrorMessage, IdSource, PlayerId, SessionSeed, TickIndex, TrackId};
use t3dd_collections::FixedRecord;

use crate::codes;
use crate::endpoint::{CallSource, Grants};
use crate::envelope::{Envelope, Status};
use crate::error::{CommandError, built};
use crate::gate::{CallRequest, CallTicket, RecordedStamp};
use crate::ids::{CallOrigin, InvocationId, SourceId};
use crate::registry::Registry;

/// The identifier of the format of a script.
pub const SCRIPT_FORMAT: &str = "t3dd.script.v1";

/// The largest number of a pass of node S2 a record keeps: its last word holds it beside the
/// stamp bit.
const PASS_MAX: u64 = u64::MAX >> 1;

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
    /// Where its arguments are in the journal of its source.
    pub args_at: u64,
    /// Their length.
    pub args_len: u32,
    /// The player of a game action.
    pub player: u32,
    /// The source of the stamp.
    pub stamp_source: u64,
    /// The number of the stamp.
    pub stamp_seq: u32,
    /// Whether it carried a stamp.
    pub stamped: bool,
    /// The number of the pass of node S2 that applied it, in the record of the global
    /// commands: two passes may share a step (an engine at rest runs some without one), so
    /// the step and the rank alone do not order that record. 0 at the boundary of a track.
    /// Below 2^63.
    pub pass: u64,
}

impl CallRecordEntry {
    /// The record of `envelope`, applied at `tick` with `rank`.
    pub(crate) fn of(registry: &Registry, envelope: &Envelope, tick: TickIndex, rank: u32) -> Self {
        Self {
            source: envelope.invocation.source.to_word(),
            seq: envelope.invocation.seq,
            command: envelope.command.map_or(u32::MAX, |command| command.0),
            track: envelope.track.to_raw(),
            tick: tick.0,
            rank,
            status: envelope.status as u8,
            origin: envelope.origin as u8,
            code: envelope
                .error_code()
                .map_or(NO_CODE, |code| registry.code_rank(code)),
            args_at: envelope.args_ref.at,
            args_len: envelope.args_ref.len,
            player: envelope.stamp.map_or(0, |stamp| stamp.player.to_raw()),
            stamp_source: envelope.stamp.map_or(0, |stamp| stamp.source.to_word()),
            stamp_seq: envelope.stamp.map_or(0, |stamp| stamp.seq),
            stamped: envelope.stamp.is_some(),
            pass: 0,
        }
    }

    /// The record of a command a system sent, applied at `tick` with `rank`: the source of
    /// the systems, no arguments, no code; a game action carries the stamp of the systems,
    /// its number its rank.
    pub(crate) fn sent(
        track: TrackId,
        tick: TickIndex,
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
            origin: CallOrigin::System as u8,
            code: NO_CODE,
            args_at: 0,
            args_len: 0,
            player: if stamped { PlayerId::WORLD.to_raw() } else { 0 },
            stamp_source: if stamped { systems } else { 0 },
            stamp_seq: if stamped { rank } else { 0 },
            stamped,
            pass: 0,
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
        out[1] = (u64::from(self.seq) << 32) | u64::from(self.command);
        out[2] = (u64::from(self.track) << 48)
            | (u64::from(self.status) << 40)
            | (u64::from(self.origin) << 32)
            | u64::from(self.rank);
        out[3] = self.tick;
        out[4] = (u64::from(self.code) << 32) | u64::from(self.args_len);
        out[5] = self.args_at;
        out[6] = (u64::from(self.player) << 32) | u64::from(self.stamp_seq);
        out[7] = self.stamp_source;
        out[8] = ((self.pass & PASS_MAX) << 1) | u64::from(self.stamped);
    }

    fn from_words(words: &[u64]) -> Self {
        let low = |word: u64| u32::try_from(word & u64::from(u32::MAX)).unwrap_or(0);
        let high = |word: u64| u32::try_from(word >> 32).unwrap_or(0);
        Self {
            source: words[0],
            seq: high(words[1]),
            command: low(words[1]),
            track: u16::try_from(words[2] >> 48).unwrap_or(0),
            status: u8::try_from((words[2] >> 40) & 0xff).unwrap_or(0),
            origin: u8::try_from((words[2] >> 32) & 0xff).unwrap_or(0),
            rank: low(words[2]),
            tick: words[3],
            code: high(words[4]),
            args_len: low(words[4]),
            args_at: words[5],
            player: high(words[6]),
            stamp_seq: low(words[6]),
            stamp_source: words[7],
            stamped: words[8] & 1 != 0,
            pass: words[8] >> 1,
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
    /// The result expected.
    pub expect: Option<Value>,
    /// The stamp of a game action, reimposed.
    pub stamp: Option<RecordedStamp>,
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
            script.lines.push(ScriptLine::Call(ScriptCall {
                name: name.to_owned(),
                args: value
                    .get("args")
                    .map_or_else(|| "{}".to_owned(), Value::to_string),
                track,
                tick,
                expect: value.get("expect").cloned(),
                stamp,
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
                    if let Some(stamp) = call.stamp {
                        map.insert("player".to_owned(), Value::from(stamp.player.to_raw()));
                        map.insert(
                            "source".to_owned(),
                            Value::from(stamp.source.number.to_string()),
                        );
                        map.insert("seq".to_owned(), Value::from(stamp.seq));
                    }
                    if let Some(expect) = &call.expect {
                        map.insert("expect".to_owned(), expect.clone());
                    }
                    Value::Object(map)
                }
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

/// A page of the record of a track.
pub struct CallsPage {
    /// The calls, in their order.
    pub calls: Vec<CallRecordEntry>,
    /// The number to read after next time.
    pub next: u64,
    /// The calls the ring lost before they were read.
    pub missed: u64,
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
        let Ok(reader) = self.global_record.lock() else {
            return count;
        };
        if let Some(reader) = reader.as_ref() {
            reader.read_after(0, |_, call| {
                count += u64::from(SourceId::from_word(call.source) == source);
            });
        }
        count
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

/// Reads a ring of the record through its reader, after `after`, at most `limit` calls.
fn page_of(
    reader: &std::sync::Mutex<Option<t3dd_collections::RingReader<CallRecordEntry>>>,
    after: u64,
    limit: usize,
) -> CallsPage {
    let mut page = CallsPage::empty(after);
    let Ok(reader) = reader.lock() else {
        return page;
    };
    let Some(reader) = reader.as_ref() else {
        return page;
    };
    // `next` is the number of the last call given: the call the read stopped on is the first
    // of the next page, never skipped.
    let mut next = after;
    let read = reader.read_after_while(after, |sequence, record| {
        if page.calls.len() >= limit {
            return core::ops::ControlFlow::Break(());
        }
        page.calls.push(record);
        next = sequence;
        core::ops::ControlFlow::Continue(())
    });
    page.next = next;
    page.missed = read.missed;
    page
}

impl Registry {
    /// Exports the calls of `source` on `track` as a script, with their arguments from the
    /// journal of the source; arguments lost to the turning of the journal are said, and so
    /// are the calls the rings of the record lost (the number given with the script). On the
    /// main track, the global commands of the source (applied at node S2, read from the
    /// global record) are merged with the calls of the track in the order they applied: a
    /// boundary, then the passes of node S2 for the step it began, by their number, each in
    /// its ranks. Another track does not take them, as they count the steps of the main
    /// track: what it gives back with the script, after the calls lost, is how many global
    /// calls of the source the global record keeps, left aside.
    pub fn export_script(
        &self,
        source: &CallSource,
        track: TrackId,
        seed: (SessionSeed, u64),
        steps: (Option<u64>, Option<u64>),
    ) -> Result<(Script, u64, u64), CommandError> {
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
        let page = self.calls_page(track, 0, usize::MAX);
        let (global, left_aside) = if track == crate::gate::MAIN_TRACK {
            (self.global_calls_page(0, usize::MAX), 0)
        } else {
            (CallsPage::empty(0), self.global_calls_of(source.id()))
        };
        let mut calls: Vec<&CallRecordEntry> = page.calls.iter().chain(&global.calls).collect();
        // The boundary of a track writes its calls with the pass 0, before the passes of node
        // S2 for its step, numbered from 1.
        calls.sort_by_key(|call| (call.tick, call.pass, call.rank));
        let mut first = None;
        for call in calls {
            if SourceId::from_word(call.source) != source.id()
                || steps.0.is_some_and(|from| call.tick < from)
                || steps.1.is_some_and(|to| call.tick > to)
            {
                continue;
            }
            // The steps count from the first call exported.
            let first = *first.get_or_insert(call.tick);
            let Some(decl) = self.decl(crate::decl::CommandId(call.command)) else {
                continue;
            };
            let args = source
                .args_log
                .read(crate::envelope::ArgsRef {
                    at: call.args_at,
                    len: call.args_len,
                })
                .ok_or_else(|| {
                    built(
                        codes::LIMIT_EXCEEDED,
                        format!("arguments lost before the invocation {}", call.invocation()),
                    )
                })?;
            script.lines.push(ScriptLine::Call(ScriptCall {
                name: decl.name.to_owned(),
                args: String::from_utf8_lossy(args).into_owned(),
                track: call.track,
                tick: Some(call.tick - first),
                expect: None,
                stamp: call.stamped.then(|| RecordedStamp {
                    player: PlayerId::from_raw(call.player),
                    source: SourceId::from_word(call.stamp_source),
                    seq: call.stamp_seq,
                }),
                line: script.lines.len() + FIRST_CALL_LINE,
            }));
        }
        // The calls a ring lost are no newer than the oldest call it keeps, and several calls
        // share a step: only from a step after that one is none of them in the range asked.
        let lost = |page: &CallsPage| {
            let oldest = page.calls.first().map(|call| call.tick);
            match (steps.0, oldest) {
                (Some(from), Some(oldest)) if from > oldest => 0,
                _ => page.missed,
            }
        };
        Ok((
            script,
            lost(&page).saturating_add(lost(&global)),
            left_aside,
        ))
    }

    /// Validates a script before any execution: a command of an absent module, an unknown
    /// name, arguments refused, each by its line.
    pub fn validate_script(&self, script: &Script) -> Vec<(usize, CommandError)> {
        let mut errors = Vec::new();
        for line in &script.lines {
            let ScriptLine::Call(call) = line else {
                continue;
            };
            match self.find(&call.name).and_then(|id| self.decl(id)) {
                None => errors.push((call.line, self.unknown(&call.name))),
                Some(decl) => {
                    if let Err(error) = crate::gate::read_args(decl, &call.args) {
                        errors.push((call.line, error));
                    }
                }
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

/// A script being replayed, driven by its host at each step: calls given back to the queue
/// of their track at their step, results collected, checkpoints checked. A line that waits
/// for a person pauses it: nothing after it is given until the call approved is taken again
/// (`take_approved`), or the line fails.
pub struct ScriptRun {
    source: CallSource,
    script: Script,
    next: usize,
    start: Option<u64>,
    /// The calls given and not answered, with the rank of their line in `script.lines` and,
    /// for a game action, its track; the line that waits for a person among them.
    waiting: Vec<(InvocationId, usize, Option<TrackId>)>,
    /// The tracks it gave a game action to, each once: those its end marks (§3.16). Empty,
    /// and never allocated, for a replay without one.
    played_on: Vec<TrackId>,
    /// The line that waits for a person, if one does.
    person: Option<PersonWait>,
    /// The step a pause that ended began at: the start moves by its length at the next
    /// `submit_due`, which knows the step.
    pause_ended: Option<u64>,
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
}

impl ScriptRun {
    /// A replay of `script`, its derived source numbered by `run`. `run` is never 0, nor the
    /// number of another replay still running on the same registry: two replays of one number
    /// share their source, and the end of one (`end`) would take the requests of the other out.
    /// Nor is it the number of a replay ended whose mark of end is still owed: that mark frees
    /// every place of its number, and an answer of the new replay would take one off the old
    /// wait. At the simplest, a number is never taken again while the registry lives.
    pub fn new(script: Script, run: u32, grants: Grants, stop_on_error: bool) -> Self {
        Self {
            source: CallSource::replay(run, REPLAYED_SOURCE, grants),
            script,
            next: 0,
            start: None,
            waiting: Vec::new(),
            played_on: Vec::new(),
            person: None,
            pause_ended: None,
            results: Vec::new(),
            results_kept: usize::MAX,
            results_dropped: 0,
            differs: 0,
            stopped: None,
            stop_on_error,
            asap: false,
        }
    }

    /// Keeps at most `count` results: those past it are counted (`results_dropped`).
    pub fn keep_results(mut self, count: usize) -> Self {
        self.results_kept = count;
        self
    }

    /// Each call given as soon as the one before answered, not at its recorded step.
    pub fn asap(mut self) -> Self {
        self.asap = true;
        self
    }

    /// The step at which the next line is due, counted as `submit_due` counts it; `None`
    /// as soon as possible, while a line waits for a person, or when there is no line left.
    pub fn next_due(&self) -> Option<u64> {
        if self.asap || self.stopped.is_some() || self.person.is_some() {
            return None;
        }
        let start = self.start?;
        match self.script.lines.get(self.next)? {
            ScriptLine::Call(call) => call.tick.map(|at| start + at),
            ScriptLine::Checkpoint(checkpoint) => Some(start + checkpoint.at),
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

    /// Gives the calls due at `tick` to the queues of their tracks; stops at a checkpoint
    /// due, which the host checks with `check`. Nothing while a line waits for a person; the
    /// steps that pause lasted do not count, the lines after it keep their recorded spacing.
    pub fn submit_due(
        &mut self,
        registry: &Registry,
        tick: TickIndex,
    ) -> Option<&ScriptCheckpoint> {
        if self.stopped.is_some() || self.person.is_some() {
            return None;
        }
        let mut start = *self.start.get_or_insert(tick.0);
        if let Some(since) = self.pause_ended.take() {
            start = start.saturating_add(tick.0.saturating_sub(since));
            self.start = Some(start);
        }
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
                ScriptLine::Call(call) => {
                    let early = if self.asap {
                        !self.waiting.is_empty()
                    } else {
                        call.tick.is_some_and(|at| at > elapsed)
                    };
                    if early {
                        return None;
                    }
                    self.next += 1;
                    let track = TrackId::from_raw(call.track);
                    let mut request = CallRequest::json(&call.name, &call.args).on(track);
                    request.recorded = call.stamp.map(|stamp| RecordedStamp {
                        source: SourceId::replay(self.source.id().run, stamp.source),
                        ..stamp
                    });
                    // A game action, the gate says as it stamps it: never a call joined to
                    // another of the same key, which it does not stamp.
                    self.source.stamped_play = false;
                    let ticket = registry.call(&mut self.source, request);
                    let plays = core::mem::take(&mut self.source.stamped_play).then_some(track);
                    match ticket {
                        CallTicket::Queued(invocation) => {
                            self.waiting.push((invocation, rank, plays));
                            note_played(&mut self.played_on, plays);
                        }
                        CallTicket::Ready(envelope) => {
                            // Waiting for a person is not the result of the line: the replay
                            // pauses on it, nothing after it is given.
                            if let Some(token) = token_asked(&envelope) {
                                self.waiting.push((envelope.invocation, rank, plays));
                                // Approved, it goes to its track: a place it may take.
                                note_played(&mut self.played_on, plays);
                                self.person = Some(PersonWait {
                                    token,
                                    invocation: envelope.invocation,
                                    line: call.line,
                                    since: tick.0,
                                });
                                return None;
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

    /// Takes an envelope of the outbound queue, when it is one of this script's calls.
    pub fn collect(&mut self, registry: &Registry, envelope: &Envelope) -> bool {
        let Some(rank) = self
            .waiting
            .iter()
            .position(|(invocation, _, _)| *invocation == envelope.invocation)
        else {
            return false;
        };
        let (_, line, _) = self.waiting.swap_remove(rank);
        // The line that waited for a person answered (refused, past its time, or played):
        // the pause ends.
        if self
            .person
            .as_ref()
            .is_some_and(|wait| wait.invocation == envelope.invocation)
        {
            self.end_pause();
        }
        self.collect_line(registry, envelope, line);
        true
    }

    /// Takes again the call a person approved, when a line waits for one: dispatched with the
    /// source of the replay, as an endpoint takes the calls of its sources; its answer, at once
    /// or later, is the result of its line. The pause ends once it is taken. Called by the host
    /// at each step, before `submit_due`; nothing, and no lock, when no line waits.
    pub fn take_approved(&mut self, registry: &Registry) {
        if self.person.is_none() {
            return;
        }
        let mut answered = Vec::new();
        if registry.service_confirmations(&mut self.source, &mut answered) {
            self.end_pause();
        }
        for envelope in answered {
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
        self.person = None;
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
        let run = self.source.id().run;
        for track in core::mem::take(&mut self.played_on) {
            let awaited = self
                .waiting
                .iter()
                .filter(|(invocation, _, on)| *on == Some(track) && Some(*invocation) != parked)
                .map(|(invocation, _, _)| *invocation)
                .collect();
            registry.owe_mark(run, track, awaited);
        }
    }

    /// The answer to `invocation` came where the replay will not read it: the call is no
    /// longer awaited.
    pub(crate) fn forget_answer(&mut self, invocation: InvocationId) {
        self.waiting.retain(|(waited, _, _)| *waited != invocation);
    }

    /// The line that waits for a person, if one does: the token of its request and the line,
    /// from 1.
    pub fn waits_for_person(&self) -> Option<(u64, usize)> {
        self.person.as_ref().map(|wait| (wait.token, wait.line))
    }

    /// The pause ends: the next `submit_due` moves the start by its length.
    fn end_pause(&mut self) {
        if let Some(wait) = self.person.take() {
            self.pause_ended = Some(wait.since);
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

    /// Why the script stopped, if it did.
    pub fn stopped(&self) -> Option<&CommandError> {
        self.stopped.as_ref()
    }

    /// The origin of its calls.
    pub fn origin(&self) -> CallOrigin {
        CallOrigin::Script
    }
}

/// Notes `track` among those a replay gave a game action to, once; nothing for another call.
fn note_played(played_on: &mut Vec<TrackId>, track: Option<TrackId>) {
    if let Some(track) = track
        && !played_on.contains(&track)
    {
        played_on.push(track);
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
            pass: 41,
        };
        let mut words = [0; CallRecordEntry::WORDS];
        record.to_words(&mut words);
        assert_eq!(CallRecordEntry::from_words(&words), record);
    }

    #[test]
    fn a_replay_without_a_game_action_owes_no_mark() -> Outcome {
        let registry = crate::tests::registry()?;
        let mut track = crate::tests::Track::open(&registry, crate::tests::MAIN)?;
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
        // Nothing kept while it ran; at its end, nothing owed, nothing in the queue of the track.
        assert_eq!(run.played_on.capacity(), 0);
        run.end(&registry);
        assert_eq!(registry.scripts.owed_count(), 0);
        let inbound = registry.track(crate::tests::MAIN).ok_or("the track")?;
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
