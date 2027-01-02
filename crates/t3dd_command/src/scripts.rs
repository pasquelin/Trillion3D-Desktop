//! Scripts as commands (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.8.3, §9.1): `script.run` replays a
//! script in a job, its calls through the one gate under a derived source; their envelopes
//! come back to the job, not to the endpoint, and wake it. `session.export_script` gives the
//! calls of its source as a script, or writes it to a logical path through a job.

use core::any::Any;
use core::sync::atomic::Ordering;
use std::sync::Mutex;

use t3dd_base::{TickIndex, TrackId};
use t3dd_reflect::{Reflect, value_as};

use crate::codes;
use crate::context::{JobCtx, ObserveCtx, PersistCtx};
use crate::decl::{Applied, CommandDecl, Effect, Entry, HandlerResult, JobStep};
use crate::endpoint::Grants;
use crate::envelope::Envelope;
use crate::error::{CommandError, built};
use crate::ids::{InvocationId, JobId, SourceId};
use crate::persist::{self, StoragePath};
use crate::play::SourceLeft;
use crate::record::{Script, ScriptLine, ScriptRun};
use crate::registry::{NO_REPLAY_HOLD, Registry};
use crate::settings::LiveSettings;

/// The replays of `script.run` running, and the answers of their calls not yet read; the
/// marks of end the replays ended still owe their tracks.
#[derive(Default)]
pub(crate) struct ScriptInboxes {
    /// How many run: zero, and an envelope goes out without a lock.
    active: core::sync::atomic::AtomicU32,
    /// How many wait for the answer of a line whose version they force on other tracks
    /// (`Registry::version_hold`).
    pub(crate) versions_given: core::sync::atomic::AtomicU32,
    inboxes: Mutex<Vec<ScriptInbox>>,
    /// How many marks are owed: zero, and nothing more is looked at.
    owed: core::sync::atomic::AtomicU32,
    /// Taken after `inboxes` when both are held.
    marks: Mutex<Vec<OwedMark>>,
}

/// The mark of the end of a replay that a track is owed (§3.16): deposited once node 1 is
/// done with every game action of the replay on that track, as soon as its queue has room.
struct OwedMark {
    left: SourceLeft,
    track: TrackId,
    /// The generation of the table of the track the game actions were given in: closed, or
    /// replaced by the next, that table needs no mark, the windows it fed gone with it.
    generation: u64,
    /// The game actions of the replay on the track still to answer, by their invocations: the
    /// answer of another call (one a person refused, or one that expired, as it waited for a
    /// person at the end) takes none of them out.
    awaited: Vec<InvocationId>,
}

struct ScriptInbox {
    run: u32,
    job: JobId,
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves from the outbound queue to its script, never copied"
    )]
    answers: Vec<Box<Envelope>>,
    /// The line that waits for a person, as the replay last wrote it: the token of its request
    /// and the line, from 1. Read by `confirmation.list` and `job.status`.
    waits_for_person: Option<(u64, usize)>,
    /// The step the replay holds the main track at (`Registry::hold_for_replay`):
    /// `NO_REPLAY_HOLD` when it holds none.
    holds_main: u64,
    /// The steps the replay holds the other tracks at (`Registry::hold_tracks_for_replay`).
    holds: Vec<crate::version_steps::TrackStep>,
}

impl ScriptInbox {
    /// The step the replay holds `track` at, `NO_REPLAY_HOLD` when it holds it at none.
    fn hold_of(&self, track: TrackId) -> u64 {
        if track == TrackId::MAIN {
            return self.holds_main;
        }
        self.holds
            .iter()
            .find(|(held, _)| *held == track)
            .map_or(NO_REPLAY_HOLD, |(_, at)| *at)
    }
}

impl ScriptInboxes {
    fn open(&self, run: u32, job: JobId) {
        if let Ok(mut inboxes) = self.inboxes.lock() {
            inboxes.push(ScriptInbox {
                run,
                job,
                answers: Vec::new(),
                waits_for_person: None,
                holds_main: NO_REPLAY_HOLD,
                holds: Vec::new(),
            });
            self.active.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Closes the inbox of the job `job`, at its end, whatever the end, when it had one open:
    /// `closed` gets the answers it held, still under the lock, so that an answer taken out
    /// meanwhile finds either the inbox or what `closed` left.
    fn close_job(&self, job: JobId, closed: impl FnOnce(&[Box<Envelope>])) {
        if self.active.load(Ordering::Acquire) == 0 {
            return;
        }
        let Ok(mut inboxes) = self.inboxes.lock() else {
            return;
        };
        let Some(at) = inboxes.iter().position(|inbox| inbox.job == job) else {
            return;
        };
        let inbox = inboxes.swap_remove(at);
        // Before the count goes down: an answer that finds no inbox open without the lock
        // sees what `closed` did.
        closed(&inbox.answers);
        self.active.fetch_sub(1, Ordering::AcqRel);
    }

    /// What `read` gives of the open inbox of the replay `run`: `None`, without the lock,
    /// for a live source, or when none runs.
    fn of_run<R>(&self, run: u32, read: impl FnOnce(&mut ScriptInbox) -> R) -> Option<R> {
        if run == 0 || self.active.load(Ordering::Acquire) == 0 {
            return None;
        }
        let mut inboxes = self.inboxes.lock().ok()?;
        inboxes.iter_mut().find(|inbox| inbox.run == run).map(read)
    }

    /// Writes the line the replay `run` waits a person for, when it changed.
    fn publish_wait(&self, run: u32, wait: Option<(u64, usize)>) {
        self.of_run(run, |inbox| inbox.waits_for_person = wait);
    }

    /// The smallest step the open inboxes hold `track` at, `NO_REPLAY_HOLD` when none does,
    /// `inboxes` held under its lock.
    fn smallest_hold(inboxes: &[ScriptInbox], track: TrackId) -> u64 {
        inboxes
            .iter()
            .map(|inbox| inbox.hold_of(track))
            .min()
            .unwrap_or(NO_REPLAY_HOLD)
    }

    /// Whether a thread holds the lock of the inboxes now.
    #[cfg(test)]
    pub(crate) fn inboxes_locked(&self) -> bool {
        self.inboxes.try_lock().is_err()
    }

    /// The inboxes open.
    #[cfg(test)]
    pub(crate) fn open_count(&self) -> u32 {
        self.active.load(Ordering::Acquire)
    }

    /// Publishes how many marks are owed, `marks` held under its lock.
    fn set_owed(&self, marks: &[OwedMark]) {
        let owed = t3dd_base::saturated_u32(marks.len());
        self.owed.store(owed, Ordering::Release);
    }

    /// The marks of end owed.
    #[cfg(test)]
    pub(crate) fn owed_count(&self) -> u32 {
        self.owed.load(Ordering::Acquire)
    }

    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves from the outbound queue to its script, never copied"
    )]
    fn take(&self, run: u32) -> Vec<Box<Envelope>> {
        self.inboxes
            .lock()
            .ok()
            .and_then(|mut inboxes| {
                inboxes
                    .iter_mut()
                    .find(|inbox| inbox.run == run)
                    .map(|inbox| core::mem::take(&mut inbox.answers))
            })
            .unwrap_or_default()
    }
}

impl Registry {
    /// The next envelope for the endpoint: the answers to the calls of a replay of
    /// `script.run` go to its job instead, and wake it; what each take does is `taken`.
    pub fn take_outbound(&self) -> Option<Box<Envelope>> {
        loop {
            let envelope = match self.outbound.pop() {
                Some(envelope) => {
                    // A place freed: what a frame or node S2 left waiting for one can go on,
                    // unless the overflow holds answers, which a frame does not pass: the take
                    // of the last one tells the room then.
                    if self.overflowed.load(Ordering::Acquire) == 0 {
                        self.outbound_room_made();
                    }
                    envelope
                }
                // The overflow is read under its lock only when something went there.
                None if self.overflowed.load(Ordering::Acquire) > 0 => {
                    let envelope = self
                        .overflow
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .pop_front()?;
                    // The last one taken: the room comes back for the frames.
                    if self.overflowed.fetch_sub(1, Ordering::AcqRel) == 1 {
                        self.outbound_room_made();
                    }
                    envelope
                }
                None => return None,
            };
            if let Some(envelope) = self.taken(envelope) {
                return Some(envelope);
            }
        }
    }

    /// The half of a take that follows the end of a job kept (`Registry::taken`): the answer
    /// to a call of a replay of `script.run` goes to its script, which it wakes, and `None`; any
    /// other answer comes back.
    pub(crate) fn to_its_script(&self, envelope: Box<Envelope>) -> Option<Box<Envelope>> {
        let run = envelope.invocation.source.run;
        // The answer to a game action of a replay ended may be the last its track waited
        // for before the mark of that end.
        let plays = run != 0 && envelope.stamp.is_some();
        if !self.is_script_run(run) {
            if plays {
                self.answered_after_end(run, envelope.track, envelope.invocation);
            }
            return Some(envelope);
        }
        if self.scripts.active.load(Ordering::Acquire) == 0 {
            return self.replay_gone(run, plays, envelope);
        }
        let job = {
            let Ok(mut inboxes) = self.scripts.inboxes.lock() else {
                return Some(envelope);
            };
            let Some(inbox) = inboxes.iter_mut().find(|inbox| inbox.run == run) else {
                // None under the lock of the inboxes: the end of its replay handed its marks
                // over already, each with the calls it awaits, this one among them if it is one.
                // The job its call started stops out of that lock.
                drop(inboxes);
                return self.replay_gone(run, plays, envelope);
            };
            inbox.answers.push(envelope);
            inbox.job
        };
        self.wake_job(job);
        None
    }

    /// The replay `run` holds the main track at the step `hold`, or no more (`None`)
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
    /// 005-commandes-la-porte-unique-et-l-enveloppe.md, « La piste principale attend la ligne de
    /// son pas »): the track holds at the smallest step of the replays that hold it, published
    /// under the lock of the inboxes, so that two replays never publish out of order. A hold
    /// that rose or went wakes the loop, which plans the steps it let go. Called by the job of the
    /// replay, off a frame, after it gave its lines due: a lot that reads the hold reads their
    /// calls in its queue. Nothing for a replay whose inbox is closed.
    pub(crate) fn hold_for_replay(&self, run: u32, hold: Option<TickIndex>) {
        let Ok(mut inboxes) = self.scripts.inboxes.lock() else {
            return;
        };
        let Some(inbox) = inboxes.iter_mut().find(|inbox| inbox.run == run) else {
            return;
        };
        inbox.holds_main = hold.map_or(NO_REPLAY_HOLD, |hold| hold.0);
        let rose = self.publish_hold(&inboxes);
        drop(inboxes);
        if rose {
            self.wake_service_now();
        }
    }

    /// Publishes the smallest hold of `inboxes`, held under their lock, on the main track:
    /// whether it rose, or went. Nothing for a main track whose place was never opened.
    fn publish_hold(&self, inboxes: &[ScriptInbox]) -> bool {
        self.swap_replay_hold(
            TrackId::MAIN,
            ScriptInboxes::smallest_hold(inboxes, TrackId::MAIN),
        )
    }

    /// The replay `run` holds each track of `holds`, other than the main one, before the step given
    /// with it, and no other: the step where it applied, in the session, the version of the settings
    /// the next global line of the replay makes. A hold that rose or went wakes the loop. Called by
    /// the job of the replay before it gives its lines, off a frame: node S2, which dates the version,
    /// reads the hold of the line it applies. Nothing for a replay whose inbox is closed.
    pub(crate) fn hold_tracks_for_replay(
        &self,
        run: u32,
        holds: &[crate::version_steps::TrackStep],
    ) {
        let Ok(mut inboxes) = self.scripts.inboxes.lock() else {
            return;
        };
        let Some(at) = inboxes.iter().position(|inbox| inbox.run == run) else {
            return;
        };
        if inboxes[at].holds == holds {
            return;
        }
        let before = core::mem::replace(&mut inboxes[at].holds, holds.to_vec());
        let mut rose = false;
        for (track, _) in before.iter().chain(holds) {
            rose |= self.swap_replay_hold(*track, ScriptInboxes::smallest_hold(&inboxes, *track));
        }
        drop(inboxes);
        if rose {
            self.wake_service_now();
        }
    }

    /// The table of `track`, another than the main one, opens: the step the replays hold it at is
    /// published again, under the lock of the inboxes, so that a hold that goes or moves meanwhile is
    /// never written over by the one read before it.
    pub(crate) fn hold_at_birth(&self, track: TrackId) {
        if let Ok(inboxes) = self.scripts.inboxes.lock() {
            let hold = ScriptInboxes::smallest_hold(&inboxes, track);
            #[cfg(test)]
            crate::boundary::test_pause(&crate::boundary::AT_BIRTH_HOLD);
            self.swap_replay_hold(track, hold);
        }
    }

    /// The step the version of the settings a lot of service makes is dated at on `track`, another
    /// than the main one: the step a replay holds it at, while the line of a version that replay
    /// forces is given and not answered (`ScriptRun`). `None` the rest of the time: a setting a person
    /// writes during a replay applies at once, as without one. One atomic read without a replay. Node
    /// S2 reads it before its pass: read as the lot leaves, it would miss a line given since.
    pub fn version_hold(&self, track: TrackId) -> Option<TickIndex> {
        if self.scripts.versions_given.load(Ordering::Acquire) == 0 {
            return None;
        }
        self.replay_hold(track)
    }

    /// The hold of a replay that ended goes: the main track holds at the smallest hold of the
    /// replays left, and the loop is woken when it rose.
    fn release_hold(&self) {
        if self
            .scripts
            .inboxes
            .lock()
            .is_ok_and(|inboxes| self.publish_hold(&inboxes))
        {
            self.wake_service_now();
        }
    }

    /// Wakes the replay of `script.run` whose source is `source`: a person approved one of
    /// its calls, which it takes again at its next step. Nothing for a live source, or when no
    /// replay runs.
    pub(crate) fn wake_replay(&self, source: SourceId) {
        if let Some(job) = self.scripts.of_run(source.run, |inbox| inbox.job) {
            self.wake_job(job);
        }
    }

    /// Wakes each replay of `script.run` asleep until a step of `track`, whose table just
    /// closed or was born again: no step of the table it counts comes any more, and the replay
    /// would otherwise sleep for ever, or past its line
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/
    /// 005-commandes-la-porte-unique-et-l-enveloppe.md, « Le pas d'une ligne rejouée »). Woken,
    /// it gives its line at once, undated, on a table closed, and the gate answers it; on a
    /// table born, it counts the line from its first step. Any other job asleep on the
    /// track keeps its sleep: a table opened again at its place finds it (`open_track`).
    /// Called once the table is closed for good (`close_track`, `close_track_for_good`) or born
    /// again (`open_track`), after the exchange that changed it: a replay that sleeps after
    /// this look reads that change itself (`script_run`). Off a frame; nothing
    /// allocated when no replay sleeps on the track.
    pub(crate) fn wake_replays_asleep_on(&self, track: TrackId) {
        if self.scripts.active.load(Ordering::Acquire) == 0 {
            return;
        }
        let asleep: Vec<JobId> = {
            let Ok(inboxes) = self.scripts.inboxes.lock() else {
                return;
            };
            inboxes
                .iter()
                .map(|inbox| inbox.job)
                .filter(|job| self.sleep_of(job.raw().index(), track).is_some())
                .collect()
        };
        // Out of the lock of the inboxes, as an answer wakes its replay.
        for job in asleep {
            self.wake_job(job);
        }
    }

    /// The end of the job `job`, whatever the end, given what it keeps between its steps:
    /// for a replay of `script.run`, `close_replay`. Nothing for any other job.
    pub(crate) fn close_script_job(&self, job: JobId, state: Option<&mut (dyn Any + Send)>) {
        if let Some(state) = state.and_then(|state| state.downcast_mut::<ScriptJob>()) {
            self.close_replay(job, &mut state.run);
        }
    }

    /// The end of the replay `run` of the job `job`: its inbox closed and, under the same lock,
    /// the marks of its end handed over, the answers the inbox held no longer awaited; then,
    /// out of that lock, the end of the replay (`ScriptRun::end`). Twice, nothing the second
    /// time but a look.
    fn close_replay(&self, job: JobId, run: &mut ScriptRun) {
        // Nothing runs for a replay ended: the jobs the answers it did not read started, noted
        // under the lock, stopped out of it. Nothing allocated when there is none.
        let mut started = Vec::new();
        self.hold_tracks_for_replay(run.run_number(), &[]);
        self.scripts.close_job(job, |answers| {
            for envelope in answers {
                run.forget_answer(envelope.invocation);
                started.extend(crate::record::started_job(envelope));
            }
            run.hand_over_marks(self);
        });
        for job in started {
            let _stopped = self.cancel_job(job);
        }
        self.release_hold();
        run.end(self);
    }

    /// The answer `envelope` to a call of the replay `run` of `script.run`, come after that
    /// replay ended: the mark of its end may wait for it (`plays`), the job its call started
    /// stops, and it comes back.
    fn replay_gone(&self, run: u32, plays: bool, envelope: Box<Envelope>) -> Option<Box<Envelope>> {
        if plays {
            self.answered_after_end(run, envelope.track, envelope.invocation);
        }
        // Its first answer `pending`, come after the replay read its last: nothing runs for a
        // replay ended. A job ended meanwhile has nothing to stop.
        if let Some(job) = crate::record::started_job(&envelope) {
            let _stopped = self.cancel_job(job);
        }
        Some(envelope)
    }

    /// The track `track` owes the mark that a source `left` (a replay or a connection ended, a source
    /// that plays for another player), once its game actions `awaited` there, given in the generation
    /// `generation` of its table, are answered.
    pub(crate) fn owe_mark(
        &self,
        left: SourceLeft,
        (track, generation): (TrackId, u64),
        awaited: Vec<InvocationId>,
    ) {
        let Ok(mut marks) = self.scripts.marks.lock() else {
            return;
        };
        // A live source that left again: its last leaving says the one before too, and the marks owed
        // to a track whose queue stays full are one a source.
        let again = marks.iter_mut().find(|mark| {
            left.source.run == 0
                && mark.left.source == left.source
                && (mark.track, mark.generation) == (track, generation)
        });
        if let Some(mark) = again {
            mark.left = left;
            return;
        }
        marks.push(OwedMark {
            left,
            track,
            generation,
            awaited,
        });
        self.scripts.set_owed(&marks);
    }

    /// The game action `invocation` of the replay `run` on `track` answered after the end of
    /// that replay: the mark it owes goes once none it awaits is left. An answer it does not
    /// await changes nothing. Nothing but one atomic read when no mark is owed.
    fn answered_after_end(&self, run: u32, track: TrackId, invocation: InvocationId) {
        if self.scripts.owed.load(Ordering::Acquire) == 0 {
            return;
        }
        let Ok(mut marks) = self.scripts.marks.lock() else {
            return;
        };
        let Some((at, rank)) = marks.iter().enumerate().find_map(|(at, mark)| {
            if mark.left.source.run != run || mark.track != track {
                return None;
            }
            let rank = mark
                .awaited
                .iter()
                .position(|awaited| *awaited == invocation)?;
            Some((at, rank))
        }) else {
            return;
        };
        marks[at].awaited.swap_remove(rank);
        if self.done_with(&marks[at]) {
            marks.swap_remove(at);
            self.scripts.set_owed(&marks);
        }
    }

    /// Marks that a live source left ([`SourceLeft`]) on the tracks it played on, `played_on`, each with
    /// the generation of its table: at once, or at a later pass of the service on a track whose queue is
    /// full. Nothing for a source that never played.
    pub(crate) fn mark_live_left(
        &self,
        left: SourceLeft,
        played_on: impl IntoIterator<Item = (TrackId, u64)>,
    ) {
        for track in played_on {
            self.owe_mark(left, track, Vec::new());
        }
        self.deposit_owed_marks();
    }

    /// Deposits the marks owed whose game actions are all answered; one whose queue is full
    /// stays, deposited again at a later pass of the service (`service_storage`). A mark owed
    /// to a track closed, opened again since or not, goes: an answer it awaits may never come, and
    /// the windows its replay took places in went with the table. Nothing but one atomic read when
    /// no mark is owed.
    pub(crate) fn deposit_owed_marks(&self) {
        if self.scripts.owed.load(Ordering::Acquire) == 0 {
            return;
        }
        let Ok(mut marks) = self.scripts.marks.lock() else {
            return;
        };
        marks.retain(|mark| !self.done_with(mark));
        self.scripts.set_owed(&marks);
    }

    /// Whether nothing is owed for `mark` any more: the table its game actions were given in is
    /// closed, or they are all answered and the mark enters the queue of its track now.
    fn done_with(&self, mark: &OwedMark) -> bool {
        self.track_generation(mark.track) != Some(mark.generation)
            || (mark.awaited.is_empty()
                && crate::boundary::mark_source_left(self, mark.left, mark.track))
    }

    /// Takes the calls of the replay `source` out of the table of confirmations: a request
    /// that still waited for a person is said withdrawn (`confirmation.resolved`, outcome 3;
    /// expired, 2, once past its time), and the endpoint woken to carry it. The approved calls
    /// taken out.
    pub(crate) fn withdraw_replay(&self, source: SourceId) -> u32 {
        let mut withdrawn = Vec::new();
        let approved = self.confirmations.withdraw(source, &mut withdrawn);
        if withdrawn.is_empty() {
            return approved;
        }
        let now = self.clock.now().0;
        for call in withdrawn {
            self.emit_core(
                crate::events::CoreTopic::ConfirmationResolved,
                call.track,
                TickIndex(0),
                call.invocation,
                [call.token, call.outcome(now), 0],
            );
        }
        self.wake();
        approved
    }

    /// Whether a stop of the job of the replay of `script.run` whose source is `source` was
    /// asked (`job.cancel`): it ends at its next step, which plays nothing more.
    pub(crate) fn replay_cancel_asked(&self, source: SourceId) -> bool {
        self.scripts
            .of_run(source.run, |inbox| inbox.job)
            .is_some_and(|job| self.job_cancel_asked(job))
    }

    /// The job of the replay of `script.run` whose source made the request `token`, and the
    /// line of the script that waits for it (0 when the replay has not said it yet): what
    /// `confirmation.list` gives of a request. `None` for another source.
    pub(crate) fn replay_request(&self, source: SourceId, token: u64) -> Option<(JobId, usize)> {
        self.scripts.of_run(source.run, |inbox| {
            let line = inbox
                .waits_for_person
                .filter(|(waited, _)| *waited == token)
                .map_or(0, |(_, line)| line);
            (inbox.job, line)
        })
    }

    /// The token of the request the replay of `script.run` of the job `job` waits a person
    /// for: what `job.status` gives. `None` for any other job, or a replay that waits for no
    /// one.
    pub(crate) fn replay_waits_for(&self, job: JobId) -> Option<u64> {
        if self.scripts.active.load(Ordering::Acquire) == 0 {
            return None;
        }
        let inboxes = self.scripts.inboxes.lock().ok()?;
        let inbox = inboxes.iter().find(|inbox| inbox.job == job)?;
        inbox.waits_for_person.map(|(token, _)| token)
    }
}

/// When the calls of a replayed script are given.
#[crate::command_args]
#[reflect(name = "script.timing", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScriptTiming {
    /// At their recorded step, counted from the start of the replay.
    #[default]
    Recorded,
    /// Each as soon as the one before answered.
    Asap,
}

/// The arguments of `script.run`.
#[crate::command_args]
#[reflect(name = "script.run_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptRunArgs {
    /// The script, `t3dd.script.v1`; or empty, and `path` names it.
    pub script: String,
    /// A logical path `root:relative` of the script, when `script` is empty.
    #[reflect(length(0..=crate::commands::PATH_ARG_MAX_BYTES), path)]
    pub path: String,
    /// Stop at the first failed call; `script.stop_on_error` when absent.
    pub stop_on_error: Option<bool>,
    /// When the calls are given.
    pub timing: ScriptTiming,
}

/// What a replay did.
#[crate::command_result]
#[reflect(name = "script.report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptReport {
    /// `done`, or `stopped` at a failure.
    #[reflect(trusted)]
    pub status: String,
    /// The code that stopped it.
    #[reflect(trusted)]
    pub stopped: String,
    /// The envelope of each call, JSON, in the order they answered: at most
    /// `command.list_limit_max`, the answer stays bounded.
    #[reflect(untrusted)]
    pub lines: Vec<String>,
    /// The envelopes past that bound: counted, not given.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub lines_dropped: u64,
    /// The calls whose result differs from the one expected.
    pub differs: u32,
    /// The checkpoints met: the fingerprint of the world is checked by the host that
    /// drives a replay, not by a job.
    pub unchecked_checkpoints: u32,
    /// The ends of jobs that came at an earlier step than their line of end: not held back,
    /// counted; the lines after such an end may have run before their recorded order.
    pub ends_early: u32,
    /// The call lines that applied late: given once their step had begun on the track that paces
    /// them (a game action as `command.play.late_policy` says), or global and answered once a track
    /// had played past the step it took their change at. The main track waits for its lines
    /// `script.hold_max_ms` at most, another track for the settings it applied in the session.
    pub lines_late: u32,
}

/// What the job of `script.run` keeps between its steps.
struct ScriptJob {
    run: ScriptRun,
    number: u32,
    unchecked: u32,
    /// The line that waits for a person, as last written in the inbox.
    published: Option<(u64, usize)>,
}

/// The scopes of a replay: those of its caller, never more. Each call of the script, read as
/// the gate will play it, is checked against them; a class under confirmation is granted only
/// when a person confirmed the script, given whole at the gate (`confirmed`); a script read
/// from a path was not seen by that person, so such a line refuses the run. A line that waits
/// gets the classes its check asks (`classes_asked`), or its class when it declares no check;
/// the replay holds them all, for every line. A script that plays another read from a path, at
/// any depth, gives each line that waits its class alone: the lines of that file, which nobody
/// saw, get no class a check would have asked.
fn replay_grants(
    registry: &Registry,
    script: &Script,
    caller: Grants,
    confirmed: bool,
) -> Result<Grants, CommandError> {
    let mut grants = caller.without_approve();
    // Read once, at the first line that waits: nothing for a script where none does.
    let mut from_path = None;
    for line in &script.lines {
        let ScriptLine::Call(call) = line else {
            continue;
        };
        let played = played_line(registry, call)?;
        if !line_waits(registry, &played, caller)? {
            continue;
        }
        if !confirmed {
            return Err(built(
                codes::PERMISSION_DENIED,
                format!(
                    "line {}: {} waits for a person, who did not see a script read from a path; give the script whole to have it confirmed",
                    played.line, played.name
                ),
            ));
        }
        let plays_a_file = match from_path {
            Some(plays_a_file) => plays_a_file,
            None => *from_path.insert(plays_a_script_from_a_path(registry, script)?),
        };
        if plays_a_file || played.decl.gate_check.is_none() {
            grants = grants.grant(played.decl.effect());
            continue;
        }
        let asked = classes_asked(caller.without_approve(), |grants| {
            played.check(registry, grants).unwrap_or(Ok(true))
        })
        .map_err(|error| played.at_command(&error))?;
        grants = Effect::ALL
            .into_iter()
            .filter(|effect| asked.grants(*effect))
            .fold(grants, Grants::grant);
    }
    Ok(grants)
}

/// The grants of a line whose check is `waits`, for `caller`: its classes under confirmation
/// that the line asks, granted. Every class under confirmation is granted first, and a line
/// that still waits is refused; then, from the strongest class to the weakest, each is put
/// back under confirmation when the line does not wait without it. When several sets of
/// classes content the line, it gets the weakest.
fn classes_asked(
    caller: Grants,
    waits: impl Fn(Grants) -> Result<bool, CommandError>,
) -> Result<Grants, CommandError> {
    let confirmed = Effect::ALL
        .into_iter()
        .filter(|effect| caller.confirms(*effect));
    let mut asked = confirmed.clone().fold(caller, Grants::grant);
    if waits(asked)? {
        return Err(waits_whatever_granted());
    }
    for effect in confirmed.rev() {
        let without = asked.under_confirmation(effect);
        if !waits(without)? {
            asked = without;
        }
    }
    Ok(asked)
}

/// Whether `script` plays a script read from a path, at any depth: `script.run` with a path,
/// on a line of its own or called by `command.call`, in this script or in a script given
/// whole that one of its lines plays.
fn plays_a_script_from_a_path(registry: &Registry, script: &Script) -> Result<bool, CommandError> {
    for line in &script.lines {
        let ScriptLine::Call(call) = line else {
            continue;
        };
        let played = played_line(registry, call)?;
        let Some(args) = played.args.as_deref().and_then(value_as::<ScriptRunArgs>) else {
            continue;
        };
        if args.script.is_empty()
            || plays_a_script_from_a_path(registry, &Script::parse(&args.script)?)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The check of the scopes of `script.run`: every call of a script given whole, against
/// the grants of the caller; a script named by a path is checked line by line when it runs.
pub(crate) fn check_script(
    registry: &Registry,
    args: &ScriptRunArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    if args.script.is_empty() {
        if args.path.is_empty() {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                "script.run takes a script or a path".to_owned(),
            ));
        }
        return check_named_script(registry, grants);
    }
    let script = Script::parse(&args.script)?;
    let mut confirm = false;
    for line in &script.lines {
        if let ScriptLine::Call(call) = line {
            // As before a replay from a path, each line as the gate will play it.
            confirm |= line_waits(registry, &played_line(registry, call)?, grants)?;
        }
    }
    Ok(confirm)
}

/// A line of a script as the gate will play it: a line `command.call` unwrapped once, into the
/// command it names.
struct PlayedLine {
    /// The declaration of the command played: the one the line names, or the one its
    /// `command.call` names; for a command a provider inscribed, the declaration of the jobs
    /// of its class, its scopes those of its entry.
    decl: &'static CommandDecl,
    /// The name of the command played, what the messages say: that of a command a provider
    /// inscribed, not that of the declaration of its jobs.
    name: &'static str,
    /// Its arguments, read once, when it declares a check of its scopes.
    args: Option<Box<dyn Reflect>>,
    /// A dry run asked by `command.call`: it never waits for a person.
    dry_run: bool,
    /// The line, from 1.
    line: usize,
}

impl PlayedLine {
    /// `error`, said with the line.
    fn at_line(&self, error: &CommandError) -> CommandError {
        at_line(self.line, error)
    }

    /// `error`, said with the line and the command played.
    fn at_command(&self, error: &CommandError) -> CommandError {
        built(
            error.code(),
            format!("line {}: {} {}", self.line, self.name, error.0),
        )
    }

    /// The check of its scopes on `grants`, when it declares one: whether it waits for a
    /// person.
    fn check(&self, registry: &Registry, grants: Grants) -> Option<Result<bool, CommandError>> {
        let check = self.decl.gate_check?;
        let args = self.args.as_deref()?;
        Some(check(registry, args, grants))
    }
}

/// The line `call` of a script as the gate will play it: the declaration of the command played
/// and its arguments, read once when it declares a check; a line `command.call` read as the
/// gate reads it, the command it names in its place, with its dry run. A name unknown, a
/// `command.call` that names itself or arguments that do not read are refused, as the gate
/// refuses them.
fn played_line(
    registry: &Registry,
    call: &crate::record::ScriptCall,
) -> Result<PlayedLine, CommandError> {
    let command = line_command(registry, &call.name, call.provider.as_deref(), call.line)
        .map_err(|error| at_line(call.line, &error))?;
    let mut played = PlayedLine {
        decl: command.decl,
        name: command.name,
        args: None,
        dry_run: false,
        line: call.line,
    };
    let mut text = call.args.as_str();
    let read;
    if !command.federated && played.decl.name == crate::batch::CALL_BY_NAME {
        read = registry
            .read_registered_args(played.decl, text)
            .map_err(|error| played.at_line(&error))?;
        let inner =
            crate::batch::named_call(read.as_ref()).map_err(|error| played.at_line(&error))?;
        let named = line_command(registry, &inner.name, None, call.line)
            .map_err(|error| at_line(call.line, &error))?;
        played.decl = named.decl;
        played.name = named.name;
        played.dry_run = inner.dry_run;
        text = &inner.args;
    }
    if played.decl.gate_check.is_some() {
        played.args = Some(
            registry
                .read_registered_args(played.decl, text)
                .map_err(|error| played.at_line(&error))?,
        );
    }
    Ok(played)
}

/// The command a line of a script names, as the gate will play it.
pub(crate) struct LineCommand {
    /// Its declaration; for a command a provider inscribed, that of the jobs of its class and its
    /// need of `admin`.
    pub(crate) decl: &'static CommandDecl,
    /// Its name.
    pub(crate) name: &'static str,
    /// Whether a provider inscribed it: its arguments are read by the gate of the provider, not
    /// here.
    pub(crate) federated: bool,
}

/// The command `name` of the line `line` of a script, recorded from `provider` when given
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3): looked up among the commands of the
/// host first, as the gate does, then, under the option `federation`, among those the providers
/// inscribed. A line that names its provider is played by that provider alone: a name the host
/// now declares itself, one another provider inscribes, or one no provider held here inscribes
/// is refused `command.unavailable`, with the line and the provider, before anything plays. A
/// line without a provider, its name unknown, is refused `unknown_command`, as at the gate.
pub(crate) fn line_command(
    registry: &Registry,
    name: &str,
    provider: Option<&str>,
    line: usize,
) -> Result<LineCommand, CommandError> {
    if let Some(provider) = provider
        && let Some(error) = held_elsewhere(registry, name, provider, line)
    {
        return Err(error);
    }
    if let Some(decl) = registry.find(name).and_then(|id| registry.decl(id)) {
        return Ok(LineCommand {
            decl,
            name: decl.name,
            federated: false,
        });
    }
    #[cfg(feature = "federation")]
    if let Some(federated) = registry.find_federated_call(name) {
        return Ok(LineCommand {
            decl: federated.carrier(),
            name: federated.name,
            federated: true,
        });
    }
    let Some(provider) = provider else {
        return Err(registry.unknown(name));
    };
    let held = if cfg!(feature = "federation") {
        "which this host does not hold: declare it, or switch it on"
    } else {
        "which this host does not hold: this build has no federation"
    };
    Err(not_its_provider(
        line,
        provider,
        None,
        format!("`{name}` belongs to the provider `{provider}`, {held}"),
    ))
}

/// The refusal of the line `line`, recorded from `provider`, when another than that provider
/// holds its name `name` now: the host, which declares it itself, or another provider, which
/// inscribes it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3). `None` when the name is
/// that provider's, or nobody's: the gate then says it, as for any call. Read before a
/// replay and again as each such line is given (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.8.3).
pub(crate) fn held_elsewhere(
    registry: &Registry,
    name: &str,
    provider: &str,
    line: usize,
) -> Option<CommandError> {
    if registry.find(name).is_some() {
        return Some(not_its_provider(
            line,
            provider,
            Some(HOST_HOLDS),
            format!(
                "recorded from the provider `{provider}`, but this host declares `{name}` itself"
            ),
        ));
    }
    #[cfg(feature = "federation")]
    if let Some(holder) = registry
        .federated_holder(name)
        .filter(|holder| *holder != provider)
    {
        return Some(not_its_provider(
            line,
            provider,
            Some(holder),
            format!("recorded from the provider `{provider}`, inscribed now by `{holder}`"),
        ));
    }
    None
}

/// Fixed (format): what `details.held_by` says of a name the host declares itself.
const HOST_HOLDS: &str = "host";

/// The template of the refusal of a line whose provider is not the one that would play it: the
/// list of the providers is the command to call, omitted by a build that has none.
static NOT_ITS_PROVIDER: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "{what}",
    &["what"],
    None,
    Some(crate::commands::PROVIDER_LIST),
);

/// The refusal `command.unavailable` of the line `line`, recorded from `provider`, the name held
/// by `held_by` when it is held: `text` says why.
fn not_its_provider(
    line: usize,
    provider: &str,
    held_by: Option<&str>,
    text: String,
) -> CommandError {
    let mut details = vec![
        (
            "line",
            t3dd_base::BuiltDetail::Unsigned(u64::try_from(line).unwrap_or(u64::MAX)),
        ),
        (
            "provider",
            t3dd_base::BuiltDetail::Text(provider.to_owned()),
        ),
    ];
    if let Some(held_by) = held_by {
        details.push(("held_by", t3dd_base::BuiltDetail::Text(held_by.to_owned())));
    }
    CommandError::built(codes::UNAVAILABLE, &NOT_ITS_PROVIDER, text, details)
}

/// `error`, said with the line `line` of its script; its template and its details kept.
pub(crate) fn at_line(line: usize, error: &CommandError) -> CommandError {
    match &error.0.message {
        t3dd_base::ErrorMessage::Built(message) => CommandError::built(
            error.code(),
            message.template,
            format!("line {line}: {}", message.text),
            message.details.clone(),
        ),
        t3dd_base::ErrorMessage::Encoded { .. } => {
            built(error.code(), format!("line {line}: {}", error.0))
        }
    }
}

/// The refusal of a call that waits for a person whatever the classes granted: a write marked
/// `admin`, which a person confirms alone, at its own call, never within a script.
fn waits_whatever_granted() -> CommandError {
    built(
        codes::PERMISSION_DENIED,
        "waits for a person whatever the classes granted; call it alone: a person confirms it"
            .to_owned(),
    )
}

/// Whether the line `played` of a script waits for a person for `grants`: its class and
/// `admin`, or, for a command whose class follows from its arguments, the check it declares,
/// on its arguments read. The availability is checked when the line is called (a module the
/// script switches on is off before it starts). A call that would still wait with every class
/// granted (`admin` kept as the caller holds it) waits for a forced confirmation, a write
/// marked `admin`: a person confirms it alone, at its own call, never within a script, which
/// is refused before anything plays. A dry run never waits, as at the gate: its class or its
/// check refuses it all the same, the check of the lines of a script or the steps of a batch
/// included.
fn line_waits(
    registry: &Registry,
    played: &PlayedLine,
    grants: Grants,
) -> Result<bool, CommandError> {
    let Some(waits) = played.check(registry, grants) else {
        let waits = Registry::admit_scopes(played.decl, grants, true)
            .map_err(|error| played.at_line(&error))?;
        return Ok(waits && !played.dry_run);
    };
    Registry::admit_scopes(played.decl, grants, false).map_err(|error| played.at_line(&error))?;
    let waits = waits.map_err(|error| played.at_line(&error))?;
    if !waits || played.dry_run {
        return Ok(false);
    }
    let forced = played
        .check(registry, grants.grant_all())
        .transpose()
        .map_err(|error| played.at_line(&error))?;
    if forced == Some(true) {
        return Err(played.at_command(&waits_whatever_granted()));
    }
    Ok(true)
}

/// The check of the scopes of `script.validate`: `observe` for a script given whole; a
/// script named by a path is read from the files of the project, and passes the check of
/// `script.run` named by a path (`check_named_script`).
pub(crate) fn check_validate(
    registry: &Registry,
    args: &crate::commands::ScriptArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    if args.script.is_empty() && !args.path.is_empty() {
        return check_named_script(registry, grants);
    }
    registry.admit_class(crate::decl::Effect::Observe, grants)
}

/// The check of a script named by a path, for `script.run` and `script.validate`: reading a
/// file of the project needs `persist`; its lines are checked when it runs.
fn check_named_script(registry: &Registry, grants: Grants) -> Result<bool, CommandError> {
    registry.admit_class(crate::decl::Effect::Persist, grants)
}

/// The logical path `root:relative` of a script named by `text`.
pub(crate) fn script_path(text: &str) -> Result<StoragePath, CommandError> {
    StoragePath::parse(text).ok_or_else(|| built(codes::INVALID_ARGUMENTS, text.to_owned()))
}

/// The text of the script at `path`, read through `files`.
pub(crate) fn read_script(
    mut files: persist::StorageReads<'_>,
    path: &StoragePath,
) -> Result<String, CommandError> {
    let bytes = files.read(path).map_err(persist::io)?;
    String::from_utf8(bytes)
        .map_err(|_| built(codes::INVALID_ARGUMENTS, "a script is text".to_owned()))
}

/// `script.run`: one step of the replay.
pub(crate) fn script_run(
    args: &ScriptRunArgs,
    out: &mut ScriptReport,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let registry = ctx.registry;
    let job = ctx.job();
    let caller = ctx.caller_grants();
    // A script given whole passed the gate line by line, with its confirmation if a line
    // needed one; a script read from a path is checked here.
    let confirmed = !args.script.is_empty();
    // The script named by a path is read once, at the first step: the job keeps it after.
    let text = if args.script.is_empty() && ctx.control.state.is_none() {
        let path = script_path(&args.path)?;
        read_script(ctx.files(), &path)?
    } else {
        String::new()
    };
    let state = ctx.state(|registry| {
        let script = Script::parse(if args.script.is_empty() {
            &text
        } else {
            &args.script
        })?;
        if let Some((line, error)) = registry.validate_script(&script).into_iter().next() {
            return Err(at_line(line, &error));
        }
        let grants = replay_grants(registry, &script, caller, confirmed)?;
        let number = registry.take_replay_number().ok_or_else(|| {
            CommandError::new(
                codes::LIMIT_EXCEEDED,
                t3dd_base::message!("the numbers of the sources and of the replays of this host are spent: start it again"),
            )
        })?;
        let stop_on_error = args
            .stop_on_error
            .unwrap_or_else(|| registry.live.script_stop_on_error.load(Ordering::Relaxed));
        let kept =
            usize::try_from(LiveSettings::get(&registry.live.list_limit_max)).unwrap_or(usize::MAX);
        let mut run = ScriptRun::new(script, number, grants, stop_on_error)
            .keep_results(kept)
            .holding_main();
        if args.timing == ScriptTiming::Asap {
            run = run.asap();
        }
        registry.scripts.open(number, job);
        Ok(ScriptJob {
            run,
            number,
            unchecked: 0,
            published: None,
        })
    })?;
    // The step of this turn, read first: the answers collected now came by it.
    state.run.at_step(state.run.step_now(registry));
    for envelope in registry.scripts.take(state.number) {
        state.run.collect(registry, &envelope);
    }
    // A line that waits for a person: the call approved is taken again, with this source.
    state.run.take_approved(registry);
    // Read again after the answers: on a track paused, an answer is what makes the line after the
    // pause due, and no step comes to wake this job. The main track and the track that paces the
    // next line are both read: another track has its own pause.
    let steps = |run: &ScriptRun| (run.step_now(registry), run.step_now_of_next_line(registry));
    let mut given_at = steps(&state.run);
    loop {
        // The first turn at its recorded steps, or a pause that ended by the answers collected,
        // holds the main track at once, before `submit_due` reads its start: no lot plans a step
        // from then on until the replay holds it further.
        if state.run.starts_now() {
            registry.hold_for_replay(state.number, Some(TickIndex(0)));
        }
        if let Some(holds) = state.run.track_holds() {
            registry.hold_tracks_for_replay(state.number, holds);
        }
        while state.run.submit_due(registry, given_at.0).is_some() {
            state.unchecked += 1;
        }
        let mut answered = false;
        for envelope in registry.scripts.take(state.number) {
            answered |= state.run.collect(registry, &envelope);
        }
        let now = steps(&state.run);
        // A pause that ended by the answers collected gives its lines again, held first, even at
        // the same steps: its start moves at its `submit_due`. So does any answer: a line may have
        // waited for it at the step it is due at (a call of a track behind a global one).
        if now == given_at && !answered && !state.run.starts_now() && !state.run.track_holds_moved()
        {
            break;
        }
        given_at = now;
    }
    // The main track held at the step of its next line, once the lines due are in their queues:
    // a lot that reads the hold reads their calls too.
    registry.hold_for_replay(state.number, state.run.main_hold(registry));
    // The pause said where `confirmation.list` and `job.status` read it, when it changed.
    let wait = state.run.waits_for_person();
    if wait != state.published {
        registry.scripts.publish_wait(state.number, wait);
        state.published = wait;
    }
    if !state.run.is_done() {
        // The step of the next line, counted as the step the track that paces it plays next:
        // the boundary of the step before it on that track wakes it, the one that makes it the
        // next, so that the line reaches its track before that step begins. Never a turn for
        // nothing, whether answers are awaited too (the end of a job runs on beside the lines
        // that follow it) or not.
        let due = state.run.next_due(registry);
        if let Some((track, due)) = due {
            registry.sleep_until(job, track, TickIndex(due.0.saturating_sub(1)));
            // Another track closed or born again meanwhile: no step of the table counted comes,
            // and the sweep of the closing or of the opening may have missed this sleep. Against
            // that sweep, which changes the table, passes a fence, then reads the sleep
            // (`Registry::wake_replays_asleep_on`): the sleep written, a fence, then the table
            // read; one of the two sees the other. A turn more gives the line at once, undated,
            // on a track closed, or counts it from the first step of the table born. The main
            // track is not looked at: its lines keep their step, and a turn more gives nothing.
            core::sync::atomic::fence(Ordering::SeqCst);
            // The step before the line played meanwhile: the hold published above lets the track
            // play up to that line, and a boundary that read no sleeper yet wakes nobody. Held at the
            // line, or paused, the track plays no later one, which would. The same two sides: the
            // step of the track written, then the sleepers read; the sleep written, then the step
            // read. Only when that step moved since the lines were given: a turn more gives the line.
            let came = state
                .run
                .step_now_on(registry, track)
                .is_some_and(|now| now >= due)
                && steps(&state.run) != given_at;
            if came || !state.run.paces_current_table(registry, track) {
                return Ok(JobStep::Continue);
            }
        }
        if due.is_some() || state.run.answers_awaited() {
            // Its answers wake it too, and so does the approval of the line that waits for a
            // person.
            ctx.sleep();
        }
        return Ok(JobStep::Continue);
    }
    registry.close_replay(job, &mut state.run);
    let report = ScriptReport {
        status: if state.run.stopped().is_some() {
            "stopped"
        } else {
            "done"
        }
        .to_owned(),
        stopped: state
            .run
            .stopped()
            .map(|error| error.code().as_str().to_owned())
            .unwrap_or_default(),
        lines: state
            .run
            .results()
            .iter()
            .map(|line| line.envelope.clone())
            .collect(),
        lines_dropped: state.run.results_dropped(),
        differs: state.run.differs(),
        unchecked_checkpoints: state.unchecked,
        ends_early: state.run.ends_early(),
        lines_late: state.run.lines_late(),
    };
    *out = report;
    Ok(JobStep::Done)
}

/// The arguments of `session.export_script`.
#[crate::command_args]
#[reflect(name = "session.export_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportArgs {
    /// The track; the main one when absent.
    #[reflect(range(0..=crate::commands::TRACK_ARG_MAX))]
    pub track: Option<u32>,
    /// The first step exported, included.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub from: Option<u64>,
    /// The last step exported, included.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub to: Option<u64>,
    /// A logical path `root:relative` to write the script to; given back when absent.
    #[reflect(length(1..=crate::commands::PATH_ARG_MAX_BYTES), path)]
    pub path: Option<String>,
    /// Take the game actions of the other players too, which needs the class `control`; left aside
    /// otherwise, and counted in `other_actions_left`.
    pub other_players: bool,
}

/// A script exported.
#[crate::command_result]
#[reflect(name = "session.export_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportResult {
    /// The script, `t3dd.script.v1`, when no path was given.
    #[reflect(untrusted)]
    pub script: String,
    /// The path written.
    #[reflect(untrusted)]
    pub path: String,
    /// The job that writes it.
    #[reflect(trusted)]
    pub job: String,
    /// The calls the ring of the record lost in the range exported: the script may miss
    /// them (`session.calls_capacity` keeps more). At most: the ring keeps no trace of
    /// the source of a call it lost, so the calls of other sources count too.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub lost_calls: u64,
    /// The global calls of the source an export of another track than the main one leaves
    /// aside: they count the steps of the main track, whose export holds them.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub global_calls_left: u64,
    /// The game actions the inputs made for other players than yours, left out of the script;
    /// `other_players` takes them.
    #[reflect(range(0..=crate::commands::COUNTER_MAX))]
    pub other_actions_left: u64,
}

/// The check of the scopes of `session.export_script`: `observe`, `control` for the actions of
/// the other players, as to play for one of them (`play.binding.set`), and `persist` with a path,
/// which waits for a person on a file of settings ([`crate::FilesGuard`]).
pub(crate) fn check_export(
    registry: &Registry,
    args: &ExportArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let mut confirm = registry.admit_class(crate::decl::Effect::Observe, grants)?;
    if args.other_players {
        confirm |= registry.admit_class(crate::decl::Effect::Control, grants)?;
    }
    if let Some(path) = args.path.as_deref() {
        confirm |= crate::write_waits_at(registry, crate::decl::Effect::Persist, path, grants)?;
    }
    Ok(confirm)
}

/// `session.export_script`: on the caller's thread, which holds the journal of its
/// arguments; a path is written by a job.
pub(crate) fn export_script(
    args: &ExportArgs,
    result: &mut ExportResult,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let track = crate::commands::track_of(args.track);
    let registry = ctx.site.registry;
    let source = ctx.site.source.as_deref_mut().ok_or_else(|| {
        built(
            codes::UNAVAILABLE,
            "an export reads the calls of its own source".to_owned(),
        )
    })?;
    let seed = (registry.host.session_seed, 0);
    let exported = registry.export_script(
        source,
        track,
        seed,
        crate::record::ExportScope {
            from: args.from,
            to: args.to,
            other_players: args.other_players,
        },
    )?;
    let script = exported.script;
    result.lost_calls = exported.lost_calls;
    result.global_calls_left = exported.global_calls_left;
    result.other_actions_left = exported.other_actions_left;
    let Some(path) = &args.path else {
        result.script = script.to_text();
        return Ok(Applied::Done);
    };
    StoragePath::parse(path).ok_or_else(|| built(codes::INVALID_ARGUMENTS, path.clone()))?;
    // The write is the caller's (its origin, its author, its scopes) under an invocation
    // of its own: this call answers `pending` with the job, the job answers at its end.
    let (origin, author, grants) = (source.origin, source.author, source.grants);
    let client = crate::consent::client_word(source);
    let invocation = registry.job_invocation(Some(source));
    let mut envelope = Envelope::new(invocation, track, origin, author);
    envelope.grants = grants;
    envelope.client = client;
    envelope.command = registry.find("session.export_script");
    envelope.args = Some(Box::new(WriteTextArgs {
        path: path.clone(),
        text: script.to_text(),
    }));
    envelope.result = Some(Box::new(crate::commands::NoResult::default()));
    registry.start_job(&mut envelope, &WRITE_TEXT);
    if let Some(error) = envelope.error {
        return Err(error);
    }
    result.path = path.clone();
    result.job = envelope.job.map(|job| job.to_string()).unwrap_or_default();
    Ok(Applied::Pending)
}

/// A text to write.
#[crate::command_args]
#[reflect(name = "session.write_text_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WriteTextArgs {
    /// The logical path.
    #[reflect(path)]
    pub path: String,
    /// The text.
    pub text: String,
}

/// The write of an exported script: a `persist` job, not in the catalogue.
static WRITE_TEXT: CommandDecl = CommandDecl::new(
    "session.export_script",
    "Write an exported script.",
    <WriteTextArgs as t3dd_reflect::Reflected>::TYPE_DESC,
    <crate::commands::NoResult as t3dd_reflect::Reflected>::TYPE_DESC,
    Entry::Persist(write_text),
);

fn write_text(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut PersistCtx<'_>,
) -> HandlerResult {
    let args = value_as::<WriteTextArgs>(raw).ok_or_else(crate::gate::internal)?;
    let path = StoragePath::parse(&args.path)
        .ok_or_else(|| built(codes::INVALID_ARGUMENTS, args.path.clone()))?;
    ctx.replace_file(&path, args.text.as_bytes())?;
    Ok(Applied::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A caller granted `observe`, with `classes` under confirmation.
    fn confirming(classes: &[Effect]) -> Grants {
        classes
            .iter()
            .fold(Grants::NONE.grant(Effect::Observe), |grants, class| {
                grants.under_confirmation(*class)
            })
    }

    /// The classes `grants` grants.
    fn granted(grants: Grants) -> Vec<Effect> {
        Effect::ALL
            .into_iter()
            .filter(|class| grants.grants(*class))
            .collect()
    }

    #[test]
    fn the_replay_grants_only_the_classes_a_line_asks() -> Result<(), CommandError> {
        let caller = confirming(&[Effect::Persist, Effect::Destroy, Effect::External]);
        let waits = |grants: Grants| {
            Ok(!(grants.grants(Effect::Persist) && grants.grants(Effect::Destroy)))
        };
        let asked = classes_asked(caller, waits)?;
        assert_eq!(
            granted(asked),
            [Effect::Observe, Effect::Persist, Effect::Destroy]
        );
        assert!(asked.confirms(Effect::External));
        Ok(())
    }

    #[test]
    fn a_line_asking_one_class_of_two_gets_one() -> Result<(), CommandError> {
        let caller = confirming(&[Effect::Edit, Effect::Persist]);
        let waits =
            |grants: Grants| Ok(!(grants.grants(Effect::Edit) || grants.grants(Effect::Persist)));
        let asked = classes_asked(caller, waits)?;
        assert_eq!(granted(asked), [Effect::Observe, Effect::Edit]);
        assert!(!waits(asked)?, "the line waits no more with it");
        Ok(())
    }

    #[test]
    fn a_line_waiting_whatever_is_granted_is_refused() {
        let caller = confirming(&[Effect::Control, Effect::Persist]);
        let refused = classes_asked(caller, |_| Ok(true));
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(codes::PERMISSION_DENIED)
        );
    }
}
