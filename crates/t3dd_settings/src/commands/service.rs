//! The state the service batch of the main track lends to nodes S1 and S2: the registry, owned and
//! moved, never shared; the entries that come from no command; the output of the pass; the compiler
//! of the profiles; the files of the player to write.
//!
//! The order of a service batch: S1 calls `begin_lot`, `apply_waiting` and `start_due_saves`;
//! S2 runs the commands `setting.*`, each through `apply`, in the total order of the main
//! track; after S2, `close_pass` gives the one version of the pass, which the code of the
//! service batch deposits in the dated queue of each track; S3 reads `take_changed_sets`; S5
//! calls `free_released`, off the step.

use t3dd_base::{NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_reflect::value_as;

use t3dd_command::{
    CallRequest, CallSource, CallTicket, EventPayload, InvocationId, Registry, SourceId, Status,
    TopicId,
};

use crate::address::{Address, TrackName, UserProfileId, split_address};
use crate::commands::declared::FileSettings;
use crate::commands::observe::Aim;
use crate::commands::topics::{
    CONTENT_HEAD_BYTES, EventTarget, FACT_CHANGED, FILE_CHANGED, ORIGIN_CHANGED, PENDING_CHANGED,
    PendingState, SETTING_CHANGED, fact_words, file_words, pending_words, setting_changed_words,
};
use crate::decl::{ReloadTarget, Source};
use crate::fact::{FactSet, FactValue};
use crate::index::SettingKey;
use crate::registry::publish::{PublishTarget, SettingsVersion, TrackDelta};
use crate::registry::types::{
    ClearWhat, Note, Position, ReplyOutcome, SettingTarget, SettingsBatch, SettingsEntry,
    SettingsReply, VersionOut, WriteStatus,
};
use crate::registry::{
    Ctx, ProfileCompiler, SettingsError, SettingsRegistry, WaitStep, release_into,
};
use crate::source::{FileLayer, FileOrigin, PreparedSource, SourceSnapshot};
use crate::value::SettingValue;

/// A wait of a value of a world for the reload of its target (`SettingsService::pending_reloads`):
/// the world, the setting, and the value resolved that waits, or the end of the wait.
#[derive(Clone, PartialEq, Debug)]
pub struct PendingReload {
    /// The world that waits, by its track.
    pub track: TrackId,
    /// The setting.
    pub key: SettingKey,
    /// The value that waits to become the running one, when its wait begins or the value that
    /// waits changes; `None` when the wait ends, by a write that brings the running value back,
    /// by its reload, or by its context removed: nothing waits any more.
    pub value: Option<SettingValue>,
}

/// A wait of the common value of a setting for the reload of its target
/// (`SettingsService::pending_common_reloads`): the value no world holds of its own, as a
/// setting of `scope = global` has it, or the common entry of a setting of another scope.
#[derive(Clone, PartialEq, Debug)]
pub struct PendingCommonReload {
    /// The setting.
    pub key: SettingKey,
    /// The value that waits to become the running one, when its wait begins or the value that
    /// waits changes; `None` when the wait ends, by a write that brings the running value back,
    /// or by its reload: nothing waits any more.
    pub value: Option<SettingValue>,
}

/// A wait a lot said, of a world or of the common value: what [`ReloadWaits`] keeps.
trait SaidWait {
    /// The world (`None` for the common value) and the setting: a lot keeps one wait of each.
    fn place(&self) -> (Option<TrackId>, SettingKey);
    /// The value that waited, to be freed off the frame.
    fn into_value(self) -> Option<SettingValue>;
}

impl SaidWait for PendingReload {
    fn place(&self) -> (Option<TrackId>, SettingKey) {
        (Some(self.track), self.key)
    }

    fn into_value(self) -> Option<SettingValue> {
        self.value
    }
}

impl SaidWait for PendingCommonReload {
    fn place(&self) -> (Option<TrackId>, SettingKey) {
        (None, self.key)
    }

    fn into_value(self) -> Option<SettingValue> {
        self.value
    }
}

/// The waits for the reload of their target that began, changed or ended since the start of
/// the lot, grouped by target, the last of each place and setting, in the order of the writes:
/// those of the worlds and those of the common values are each kept so, by the same code. The
/// lists keep their room from one lot to the next.
struct ReloadWaits<W> {
    waits: Vec<W>,
    /// The target each of `waits` waits for, at the same rank.
    targets: Vec<ReloadTarget>,
}

impl<W: SaidWait> ReloadWaits<W> {
    const fn new() -> Self {
        Self {
            waits: Vec::new(),
            targets: Vec::new(),
        }
    }

    /// The waits of `target`: a read, nothing allocated.
    fn of(&self, target: ReloadTarget) -> &[W] {
        let Some(first) = self.targets.iter().position(|held| *held == target) else {
            return &[];
        };
        let count = self.targets[first..]
            .iter()
            .take_while(|held| **held == target)
            .count();
        &self.waits[first..first + count]
    }

    /// The wait of `place` leaves the list, its value into `released`.
    fn forget(&mut self, place: (Option<TrackId>, SettingKey), released: &mut Vec<SettingValue>) {
        if let Some(at) = self.waits.iter().position(|held| held.place() == place) {
            let gone = self.waits.remove(at);
            self.targets.remove(at);
            if let Some(value) = gone.into_value() {
                release_into(value, released);
            }
        }
    }

    /// `wait`, of `target`, is kept after the waits of its target.
    fn keep(&mut self, wait: W, target: ReloadTarget) {
        let at = self
            .targets
            .iter()
            .rposition(|held| *held == target)
            .map_or(self.waits.len(), |last| last + 1);
        self.waits.insert(at, wait);
        self.targets.insert(at, target);
    }

    /// Every wait leaves, the values that hold memory into `released`.
    fn release(&mut self, released: &mut Vec<SettingValue>) {
        self.targets.clear();
        for wait in self.waits.drain(..) {
            if let Some(value) = wait.into_value() {
                release_into(value, released);
            }
        }
    }
}

/// The moment a write stopped until the next change, or a file held with nothing to write, is
/// due: never.
const STALLED: Nanos = Nanos(u64::MAX);

/// A file of the player to write: the file of the user (`profile` empty) or that of one user
/// profile, `setting.user_save_delay_ms` after the last change of its values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UserSave {
    /// The profile; `None` for the file of the user.
    pub profile: Option<UserProfileId>,
    /// When its file is due.
    pub due: Nanos,
    /// The count of changes of its values: a write that copied an older count leaves it due.
    pub generation: u64,
    /// Whether its write runs: one at a time.
    pub writing: bool,
    /// The count of changes the stop of the host last tried to write; 0 before it.
    tried_at_the_stop: u64,
    /// Whether another program changed the file: nothing is written over it until the file is read
    /// again (`setting.file.reload`).
    overtaken: bool,
}

impl UserSave {
    /// Whether the stop has still to start its write: a change it tried no write of, none running.
    pub fn waits_for_the_stop(&self) -> bool {
        !self.writing && self.generation != 0 && self.tried_at_the_stop != self.generation
    }
}

/// The topics the service emits: their identity in the registry of commands, found once, when one
/// has a subscriber (`SettingsService::hear`).
#[derive(Clone, Copy, Default)]
struct Listened {
    changed: Option<TopicId>,
    origin: Option<TopicId>,
    pending: Option<TopicId>,
    file: Option<TopicId>,
    fact: Option<TopicId>,
}

impl Listened {
    /// The five topics of the domain in `commands`, by their names: found once, at the first
    /// service batch, since their identities never change after the freeze.
    fn of(commands: &Registry) -> Self {
        Self {
            changed: commands.topic(SETTING_CHANGED.name),
            origin: commands.topic(ORIGIN_CHANGED.name),
            pending: commands.topic(PENDING_CHANGED.name),
            file: commands.topic(FILE_CHANGED.name),
            fact: commands.topic(FACT_CHANGED.name),
        }
    }
}

/// The state lent to the service batch of the main track.
pub struct SettingsService {
    registry: SettingsRegistry,
    /// The entries that come from no command: facts, reloads, bounded by
    /// `setting.queue_capacity`.
    batch: SettingsBatch,
    out: VersionOut,
    compiler: Option<ProfileCompiler>,
    /// The identity of the local source by which the service calls `setting.user.save`: the
    /// facade keeps the source itself and lends it to `start_due_saves`, so that the service,
    /// lent to S2 to every thread, holds nothing that cannot be shared.
    saves: SourceId,
    users: Vec<UserSave>,
    /// Whether no file of them is due by its delay any more: the host stops (`hold_user_saves`).
    users_held: bool,
    /// The profiles the registry posed itself, taken from it at the end of each entry.
    posed: Vec<UserProfileId>,
    /// The values that began to wait, changed while they wait, or ended to wait, taken from the
    /// registry at the end of each entry.
    waits: Vec<crate::registry::Wait>,
    /// The waits of the values of a world for the reload of their target that began, changed
    /// or ended since the start of the lot, grouped by target (`pending_reloads`); the start of
    /// the next lot releases them.
    reloads: ReloadWaits<PendingReload>,
    /// The same, of the common values (`pending_common_reloads`).
    common_reloads: ReloadWaits<PendingCommonReload>,
    /// The last world, output or profile an event named, with its word: a name is hashed
    /// once for a run of events about it.
    last_place: Option<(PublishTarget, u64)>,
    /// The sets the last pass changed, as S3 took them: the output of the pass is emptied.
    changed_sets: Vec<usize>,
    /// The events of the pass besides `setting.changed`, emitted with it at its close.
    events: Vec<(TopicId, EventPayload, InvocationId)>,
    /// The topics of the domain, found at the first service batch, listened to or not.
    topics: Option<Listened>,
    listened: Listened,
    now: Nanos,
    open: bool,
    /// Whether the journal said that the settings of the player are not written: once.
    unkept_said: bool,
    /// The defaults of the settings of the files, read when their set is not declared.
    defaults: FileSettings,
    /// The facts a call simulates (`setting.fact.simulate`), each with the value of the
    /// machine it replaces, given back by `setting.fact.clear`.
    simulated: Vec<(Box<str>, FactValue)>,
    /// The entries marked `admin` that a file says otherwise than the registry holds them: read for
    /// a caller without the scope `admin`, they wait for it, and the file keeps them as written.
    unapplied: Vec<(FileLayer, SettingKey)>,
}

impl SettingsService {
    /// The service of `registry`, frozen, with the compiler of its profiles and the identity of
    /// the local source of calls the facade keeps for it (`start_due_saves`).
    pub fn new(registry: SettingsRegistry, compiler: ProfileCompiler, saves: SourceId) -> Self {
        Self {
            registry,
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            compiler: Some(compiler),
            saves,
            users: Vec::new(),
            users_held: false,
            posed: Vec::new(),
            waits: Vec::new(),
            reloads: ReloadWaits::new(),
            common_reloads: ReloadWaits::new(),
            last_place: None,
            changed_sets: Vec::new(),
            events: Vec::new(),
            topics: None,
            listened: Listened::default(),
            now: Nanos(0),
            open: false,
            unkept_said: false,
            defaults: FileSettings::default(),
            simulated: Vec::new(),
            unapplied: Vec::new(),
        }
    }

    /// Whether the file of `layer` holds an entry that waits for the scope `admin`.
    pub(crate) fn has_unapplied(&self, layer: FileLayer) -> bool {
        self.unapplied_of(layer).next().is_some()
    }

    /// The entries of the file of `layer` that wait for the scope `admin`.
    pub(crate) fn unapplied_of(&self, layer: FileLayer) -> impl Iterator<Item = SettingKey> + '_ {
        self.unapplied
            .iter()
            .filter(move |(held, _)| *held == layer)
            .map(|(_, key)| *key)
    }

    /// The file of `layer` was read: `keys` are its entries that wait for the scope `admin`.
    pub(crate) fn say_unapplied(&mut self, layer: FileLayer, keys: &[SettingKey]) {
        self.unapplied.retain(|(held, _)| *held != layer);
        self.unapplied.extend(keys.iter().map(|key| (layer, *key)));
    }

    /// Node S2, the file of `profile` was changed by another program: its write waits until the file
    /// is read again. Said once in the journal.
    pub(crate) fn user_file_overtaken(&mut self, profile: Option<UserProfileId>, path: &str) {
        let Some(save) = self.users.iter_mut().find(|save| save.profile == profile) else {
            return;
        };
        save.writing = false;
        save.due = STALLED;
        if !core::mem::replace(&mut save.overtaken, true) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "{}: another program changed it; the settings of the player are not written over it: call setting.file.reload, then write them again",
                path
            );
        }
    }

    /// The registry, to read: what a command that observes reads at S2.
    pub fn registry(&self) -> &SettingsRegistry {
        &self.registry
    }

    /// The registry, to write outside a pass entry: `track_born`, `track_removed`, `impose`
    /// at S2.
    pub fn registry_mut(&mut self) -> &mut SettingsRegistry {
        &mut self.registry
    }

    /// The start of a service batch, at `now`: which topics of the domain have a subscriber
    /// (`hear`), for the entries that come from no command.
    pub fn begin_lot(&mut self, now: Nanos, commands: &Registry) {
        self.now = now;
        self.release_former_notes();
        self.release_former_reloads();
        self.hear(commands);
    }

    /// Reads which topics of the domain have a subscriber now, for the pass open or the next one.
    /// Their identities are found once, at the first batch, by name; then only their counts of
    /// subscribers are read, by identity (`Registry::subscribers`), five reads and no name
    /// compared.
    fn hear(&mut self, commands: &Registry) {
        let topics = *self.topics.get_or_insert_with(|| Listened::of(commands));
        let heard = |topic: Option<TopicId>| topic.filter(|topic| commands.subscribers(*topic) > 0);
        self.listened = Listened {
            changed: heard(topics.changed),
            origin: heard(topics.origin),
            pending: heard(topics.pending),
            file: heard(topics.file),
            fact: heard(topics.fact),
        };
        self.registry
            .follow_changes(self.listened.changed.is_some());
        self.registry.follow_origins(self.listened.origin.is_some());
    }

    /// Adds an entry that comes from no command (facts, a target reloaded), applied at the next
    /// S1. Past `setting.queue_capacity` waiting entries, the entry is given back: its sender
    /// tries again at a later batch.
    pub fn push(&mut self, entry: SettingsEntry) -> Result<(), SettingsEntry> {
        let capacity = usize::try_from(self.file_settings().queue_capacity).unwrap_or(usize::MAX);
        if self.batch.entries.len() >= capacity {
            return Err(entry);
        }
        self.batch.push(0, entry);
        Ok(())
    }

    /// Takes back a buffer a world applied: its former texts go to be freed off the frame.
    pub fn give_back(&mut self, delta: TrackDelta) {
        self.batch.give_back(delta);
    }

    /// Takes back a version whose buffers were not all handed out (no world took them).
    pub fn give_back_version(&mut self, version: SettingsVersion) {
        self.batch.give_back_version(version);
    }

    /// Node S1: applies the entries that wait, the facts whose wait is over and the values an
    /// authority imposed or released, in a pass opened for them. Their answers are in
    /// `replies`.
    pub fn apply_waiting(&mut self) {
        let due = self
            .registry
            .next_fact_due()
            .is_some_and(|due| due <= self.now);
        if self.batch.entries.is_empty() && !due && !self.registry.has_imposed_work() {
            return;
        }
        self.open_pass();
        let mut entries = core::mem::take(&mut self.batch.entries);
        for (invocation, entry) in entries.drain(..) {
            let outcome = self.apply(invocation, entry);
            self.out.replies.push(SettingsReply {
                invocation,
                outcome,
            });
        }
        // The list keeps its capacity for the next batch.
        self.batch.entries = entries;
    }

    /// Node S2: applies the entry of a command in the pass and answers it at once. A write of
    /// the user source marks the file of its profile to write when it poses something new,
    /// even when the effective value stays (the entry is new: the person chose it).
    pub fn apply(&mut self, invocation: u64, mut entry: SettingsEntry) -> ReplyOutcome {
        // A fact a call simulates stays simulated until `setting.fact.clear`: a value its
        // provider pushes meanwhile is the value of the machine, kept to give back.
        // Taken out of the entry in place; what goes is freed off the frame.
        if let SettingsEntry::Facts(facts) = &mut entry
            && !self.simulated.is_empty()
        {
            let (simulated, out) = (&mut self.simulated, &mut self.out);
            facts.retain(|name, value| {
                let Some((_, real)) = simulated.iter_mut().find(|(held, _)| **held == **name)
                else {
                    return true;
                };
                out.released_fact_values
                    .push(core::mem::replace(real, core::mem::take(value)));
                out.released_values
                    .push(SettingValue::Text(core::mem::take(name)));
                false
            });
        }
        self.apply_entry(invocation, entry, true)
    }

    /// Node S2: applies the entry of the call `call` in the pass, as `apply` does with its word
    /// (`invocation_word`). A call replayed (its source derived for a replay) marks no file of
    /// the player to write, neither for its own write nor for what the registry posed because
    /// of it: a replay writes no file. Who listens is read again in `commands` at each call: one who
    /// subscribed since the batch began, before this call was made, hears of it (request 307).
    pub fn apply_call(
        &mut self,
        call: InvocationId,
        commands: &Registry,
        entry: SettingsEntry,
    ) -> ReplyOutcome {
        self.hear(commands);
        self.apply_entry(invocation_word(call), entry, !replayed(call))
    }

    /// The refusals of the judgment of a change whose command keeps no place for them (the session
    /// given up after a write to a file, a profile created without its starting values): notes of
    /// the lot, never dropped.
    pub(crate) fn note_refused(
        &mut self,
        refused: &[(Box<str>, FileLayer, crate::source::FileError)],
    ) {
        for (path, _, error) in refused {
            self.out
                .notes
                .push(crate::registry::types::line_refusal_note(path, error));
        }
    }

    /// Applies `entry`, marking the files of the player it changes when `marks_files`.
    fn apply_entry(
        &mut self,
        invocation: u64,
        entry: SettingsEntry,
        marks_files: bool,
    ) -> ReplyOutcome {
        self.open_pass();
        let user = user_target(&entry);
        let named = (user.is_some() && !self.unapplied.is_empty())
            .then(|| self.user_entry_named(&entry))
            .flatten();
        let file = match &entry {
            SettingsEntry::SwapSource(prepared) => Some((
                prepared.layer,
                prepared.snapshot.origin.as_ref().map(|origin| {
                    let mut head = [0_u8; CONTENT_HEAD_BYTES];
                    head.copy_from_slice(&origin.content.0[..CONTENT_HEAD_BYTES]);
                    head
                }),
            )),
            _ => None,
        };
        let outcome = self.registry.apply_entry(invocation, entry, &mut self.out);
        match &outcome {
            ReplyOutcome::Written(Ok(written))
                if !written.dry_run
                    && (written.status == WriteStatus::Done
                        || (written.status == WriteStatus::Unchanged
                            && self.registry.wrote_new_entry())) =>
            {
                self.settle_unapplied(user, named);
                if let Some(profiles) = user.filter(|_| marks_files) {
                    self.mark_users(profiles);
                }
            }
            ReplyOutcome::Cleared(Ok(cleared)) if cleared.removed > 0 => {
                self.settle_unapplied(user, named);
                if let Some(profiles) = user.filter(|_| marks_files) {
                    self.mark_users(profiles);
                }
            }
            ReplyOutcome::Swapped(swapped) => {
                if let Some((layer, content)) = file {
                    self.note(
                        self.listened.file,
                        file_words(layer, content, swapped.changed),
                        invocation,
                    );
                }
            }
            ReplyOutcome::Facts(facts) if facts.applied > 0 || facts.waiting > 0 => {
                self.note(
                    self.listened.fact,
                    fact_words(facts.applied, facts.waiting),
                    invocation,
                );
            }
            _ => {}
        }
        if marks_files {
            self.take_posed();
        } else {
            self.drop_posed();
        }
        self.take_waits();
        outcome
    }

    /// The end of node S2: the one version of the pass, if anything changed, which the code of
    /// the service batch deposits in the dated queue of each track; `setting.changed` and the
    /// other events of the pass go to their subscribers. `None` when no pass is open; the
    /// waits a context removed outside a pass ended are said all the same.
    pub fn close_pass(&mut self, commands: &Registry) -> Option<SettingsVersion> {
        // For the waits a call said again, taken here.
        self.hear(commands);
        let was_open = self.open;
        self.open = false;
        let version = if was_open {
            self.registry.close_pass(&mut self.out)
        } else {
            None
        };
        self.take_posed();
        self.take_waits();
        if was_open {
            let listened = [
                (self.listened.changed, &self.out.events),
                (self.listened.origin, &self.out.origin_events),
            ];
            for (topic, events) in listened {
                let Some(topic) = topic else {
                    continue;
                };
                for event in events {
                    let word = place_word(&mut self.last_place, event.target);
                    let track = match event.target {
                        Some(PublishTarget::Track(track)) => track,
                        _ => TrackId::MAIN,
                    };
                    // The step 0: the step the version takes effect at is known only at node 1
                    // of the track.
                    commands.emit(
                        topic,
                        track,
                        TickIndex(0),
                        invocation_of(event.invocation),
                        setting_changed_words(event, word),
                    );
                }
            }
        }
        for (topic, words, call) in self.events.drain(..) {
            commands.emit(topic, TrackId::MAIN, TickIndex(0), call, words);
        }
        version
    }

    /// The answers of the entries applied by S1 since the last pass opened.
    pub fn replies(&self) -> &[SettingsReply] {
        &self.out.replies
    }

    /// The notes of a series closed since the start of the lot (a refusal no answer took, a
    /// value brought back within its bounds), which node S2 of the loop writes to the journal
    /// whenever there are some: empty when no series closed in this lot, or when the one that
    /// closed left none. A read, nothing allocated; the start of the next lot releases them.
    pub fn notes(&self) -> &[Note] {
        &self.out.notes
    }

    /// The start of a lot: the notes of a series of a lot before go with what the lot frees
    /// (the list node S5 empties), so that `notes` gives each note once. Nothing allocated
    /// when there are none.
    fn release_former_notes(&mut self) {
        if !self.out.notes.is_empty() {
            self.out.released_notes.append(&mut self.out.notes);
        }
    }

    /// The waits of the values of a world for the reload of `target` that began, changed or
    /// ended in a series closed since the start of the lot, the last of each world and setting,
    /// in the order of the writes: what the loop reloads its resource with before it says the
    /// target reloaded (`Reloaded`), so that the value becomes the running one at the lot
    /// where it takes effect, never before; a wait that ended (`value` `None`) leaves nothing
    /// to reload. A read, nothing allocated; the start of the next lot releases them.
    pub fn pending_reloads(&self, target: ReloadTarget) -> &[PendingReload] {
        self.reloads.of(target)
    }

    /// The waits of the common values for the reload of `target` that began, changed or ended
    /// in a series closed since the start of the lot, as `pending_reloads` gives those of the
    /// worlds: the last of each setting, in the order of the writes. What reads a resource made
    /// once for every world reads them — node S3 for the graph of steps, which a new count of
    /// passes compiles again —, before it says the target reloaded (`Reloaded`). A read,
    /// nothing allocated; the start of the next lot releases them.
    pub fn pending_common_reloads(&self, target: ReloadTarget) -> &[PendingCommonReload] {
        self.common_reloads.of(target)
    }

    /// The start of a lot: the values of `pending_reloads` and `pending_common_reloads` of a
    /// lot before go with what the lot frees, those that hold memory only. Nothing allocated
    /// when there are none.
    fn release_former_reloads(&mut self) {
        self.reloads.release(&mut self.out.released_values);
        self.common_reloads.release(&mut self.out.released_values);
    }

    /// The value of `key` for the world `track` (`None`: the common value) began to wait for
    /// `target`, or changed while it waits (`waits`), or its wait ended: kept for
    /// `pending_reloads` (`pending_common_reloads`), after the waits of its target, in place
    /// of what the lot said of it before.
    fn follow_reload(
        &mut self,
        track: Option<TrackId>,
        key: SettingKey,
        target: ReloadTarget,
        waits: bool,
    ) {
        let released = &mut self.out.released_values;
        match track {
            Some(_) => self.reloads.forget((track, key), released),
            None => self.common_reloads.forget((track, key), released),
        }
        let value = if waits {
            let address = track.map_or(Address::Common, |track| {
                Address::Track(TrackName::Id(track))
            });
            let Some(value) = self.registry.effective(key, address).cloned() else {
                return;
            };
            Some(value)
        } else {
            None
        };
        match track {
            Some(track) => self
                .reloads
                .keep(PendingReload { track, key, value }, target),
            None => self
                .common_reloads
                .keep(PendingCommonReload { key, value }, target),
        }
    }

    /// Node S3: the ranks of the sets whose common values the last pass changed (the modules'
    /// `settings_changed`), and of those where the origin alone of a common value moved, which
    /// `SettingsRegistry::changed_set` does not give. Taken once: the next call gives
    /// nothing until a pass marks a set.
    pub fn take_changed_sets(&mut self) -> &[usize] {
        self.changed_sets.clear();
        core::mem::swap(&mut self.changed_sets, &mut self.out.changed_sets);
        &self.changed_sets
    }

    /// Node S5, off the step: frees what the passes released.
    pub fn free_released(&mut self) {
        self.out.free_released();
    }

    /// When the service next has work: entries waiting in its queue, or values an authority
    /// imposed or released (now); a fact that settles; a file of the player to write.
    ///
    /// A deadline equal to the instant of the lot (`begin_lot`) does not name an instant of the
    /// clock: it says « the next lot has work », and is served by the next lot, whose node S1
    /// applies what waited (a lot that then applies nothing is counted idle by the conductor,
    /// `service_lots_idle`). Any other deadline is the instant of the clock at which a fact
    /// settles or a file of the player is to be written. Once a lot applied what waited, and
    /// with no fact nor file due, `None`.
    pub fn next_due(&self) -> Option<Nanos> {
        if !self.batch.entries.is_empty() || self.registry.has_imposed_work() {
            return Some(self.now);
        }
        // A write stopped until the next change (`stall_user_save`) is due never.
        let save = self
            .users
            .iter()
            .filter(|save| !self.users_held && !save.writing && save.due < STALLED)
            .map(|save| save.due)
            .min();
        match (self.registry.next_fact_due(), save) {
            (Some(fact), Some(save)) => Some(fact.min(save)),
            (fact, save) => fact.or(save),
        }
    }

    /// Node S1: calls `setting.user.save` for each file of the player that is due and not being
    /// written, through `source`, the local source the facade keeps for the service (the one
    /// whose identity it gave `new`). A call refused at once is tried again
    /// `setting.user_save_delay_ms` later. The writes started.
    pub fn start_due_saves(
        &mut self,
        commands: &Registry,
        source: &mut CallSource,
        now: Nanos,
    ) -> u32 {
        if self.users_held {
            return 0;
        }
        self.start_saves(commands, source, now, false)
    }

    /// The stop of the host: from now on no file of the player is due by its delay; only
    /// `start_saves_at_the_stop` starts a write.
    pub fn hold_user_saves(&mut self) {
        self.users_held = true;
    }

    /// The stop of the host ended the jobs: each file of the player left is tried once more, its
    /// write refused before for want of a place among the jobs, maybe.
    pub fn try_user_saves_again(&mut self) {
        for save in &mut self.users {
            save.tried_at_the_stop = 0;
        }
    }

    /// `start_due_saves` at the stop of the host: each change of a file of the player is tried
    /// once, whatever its delay. The writes started.
    pub fn start_saves_at_the_stop(&mut self, commands: &Registry, source: &mut CallSource) -> u32 {
        self.start_saves(commands, source, self.now, true)
    }

    /// Starts the write of each file of the player that is due at `now` or, `at_the_stop`, whose
    /// last change the stop has not tried yet.
    fn start_saves(
        &mut self,
        commands: &Registry,
        source: &mut CallSource,
        now: Nanos,
        at_the_stop: bool,
    ) -> u32 {
        debug_assert_eq!(
            source.id(),
            self.saves,
            "the source the facade lends is the one whose identity it gave `new`"
        );
        // The wait of a profile removed goes with it.
        let registry = &self.registry;
        self.users.retain(|save| {
            save.profile
                .is_none_or(|profile| registry.context_of(Address::User(profile)).is_some())
        });
        let delay = self.save_delay();
        let mut started = 0_u32;
        for at in 0..self.users.len() {
            let save = self.users[at];
            let starts = if at_the_stop {
                save.waits_for_the_stop()
            } else {
                !save.writing && save.due <= now
            };
            if !starts {
                continue;
            }
            let args = match save.profile {
                Some(profile) => format!("{{\"profile\":\"{}\"}}", profile.0.as_str()),
                None => String::from("{}"),
            };
            let ticket = commands.call(
                source,
                CallRequest::json(super::commands::UserSaveCommand::NAME, &args),
            );
            let (refused, busy) = match ticket {
                CallTicket::Ready(envelope) => (
                    envelope.status == Status::Failed,
                    envelope.error_code() == Some(t3dd_command::codes::BUSY),
                ),
                CallTicket::Queued(_) => (false, false),
            };
            if let Some(held) = self.users.get_mut(at) {
                // The queue of the calls full: nothing was tried, the next pass, which empties it,
                // tries.
                if at_the_stop && !busy {
                    held.tried_at_the_stop = save.generation;
                }
                if refused {
                    held.due = now.saturating_add(delay);
                } else {
                    held.writing = true;
                    started = started.saturating_add(1);
                }
            }
        }
        started
    }

    /// The files of the player to write, and those being written.
    pub fn user_saves(&self) -> &[UserSave] {
        &self.users
    }

    /// The values of `profile` changed (`None`: the file of the user): its file is due
    /// `setting.user_save_delay_ms` from now, the delay starting again at each change.
    pub fn mark_user_changed(&mut self, profile: Option<UserProfileId>) {
        let due = self.now.saturating_add(self.save_delay());
        match self.users.iter_mut().find(|save| save.profile == profile) {
            Some(save) => {
                save.generation += 1;
                // Written over by another program: read again first, whatever changes here.
                if !save.overtaken {
                    save.due = due;
                }
            }
            None => self.users.push(UserSave {
                profile,
                due,
                generation: 1,
                writing: false,
                tried_at_the_stop: 0,
                overtaken: false,
            }),
        }
    }

    /// The count of changes of `profile`, which the write copies with its source.
    pub fn user_generation(&self, profile: Option<UserProfileId>) -> u64 {
        self.users
            .iter()
            .find(|save| save.profile == profile)
            .map_or(0, |save| save.generation)
    }

    /// The write of `profile` ended, made from its values at `generation`: written if nothing
    /// changed since, due again otherwise; a write that failed is tried again
    /// `setting.user_save_delay_ms` later.
    pub fn user_saved(&mut self, profile: Option<UserProfileId>, generation: u64, written: bool) {
        let delay = self.save_delay();
        let Some(at) = self.users.iter().position(|save| save.profile == profile) else {
            return;
        };
        // A file held with no change to write (by a caller other than the service) has
        // nothing due, written or not.
        let generation_now = self.users[at].generation;
        if (written && generation_now == generation) || generation_now == 0 {
            self.users.swap_remove(at);
        } else if let Some(save) = self.users.get_mut(at) {
            save.writing = false;
            if !written {
                save.due = self.now.saturating_add(delay);
            }
        }
    }

    /// Node S2: holds the file of `profile` (`None`: the file of the user) while a prepared call
    /// works on it (`setting.user.save` of any caller, `user.remove`, `file.migrate`,
    /// `file.reload`), until its end applied: one work on a file of the player at a time, so that
    /// no write starts on it meanwhile. `false` while another work holds it: the call then waits
    /// for its end.
    pub fn hold_user_file(&mut self, profile: Option<UserProfileId>) -> bool {
        match self.users.iter_mut().find(|save| save.profile == profile) {
            Some(save) if save.writing => false,
            Some(save) => {
                save.writing = true;
                true
            }
            None => {
                // Held without a change to write: nothing is due once it is let go.
                self.users.push(UserSave {
                    profile,
                    due: STALLED,
                    generation: 0,
                    writing: true,
                    tried_at_the_stop: 0,
                    overtaken: false,
                });
                true
            }
        }
    }

    /// Node S2, a source prepared and not swapped in: it goes off the frame.
    pub(crate) fn release_prepared(&mut self, prepared: Box<PreparedSource>) {
        self.out.released_prepared.push(prepared);
    }

    /// Node S2, a source a work copied leaves, freed off the frame.
    pub(crate) fn release_source(&mut self, source: crate::source::SourceSnapshot) {
        self.out.released_sources.push(source);
    }

    /// Node S2, a reading of the file of `profile` took what the file says in place of a
    /// change not written yet: nothing is due for it any more; let go, it is forgotten.
    pub(crate) fn forget_user_change(&mut self, profile: Option<UserProfileId>) {
        if let Some(save) = self.users.iter_mut().find(|save| save.profile == profile) {
            save.generation = 0;
            save.overtaken = false;
        }
    }

    /// Node S2, a call that held the file of `profile` stops before its work starts: the file
    /// is let go as it was, its change due when it was.
    pub(crate) fn unhold_user_file(&mut self, profile: Option<UserProfileId>) {
        self.let_go_user_file(profile, None);
    }

    /// Lets the file of `profile` go: forgotten when it was held with no change to write,
    /// otherwise its change stays due, never later than `due_by` when given.
    fn let_go_user_file(&mut self, profile: Option<UserProfileId>, due_by: Option<Nanos>) {
        let Some(at) = self.users.iter().position(|save| save.profile == profile) else {
            return;
        };
        if self.users[at].generation == 0 {
            self.users.swap_remove(at);
        } else if let Some(save) = self.users.get_mut(at) {
            save.writing = false;
            // A write stopped until the next change (`stall_user_save`, due never) stays
            // stopped: a work on its file is no change of its values.
            if let Some(by) = due_by
                && save.due != STALLED
            {
                save.due = save.due.min(by);
            }
        }
    }

    /// Node S2, a write of a file of the player ended well: the registry holds `origin`, the
    /// file as it is now, in place of the one it read (`setting.file.list` names it; a reading
    /// of it unchanged swaps nothing). What it held goes off the frame; nothing is allocated
    /// but the first time a list of what leaves grows.
    pub(crate) fn user_file_written(&mut self, origin: FileOrigin) {
        let held = match origin.layer {
            FileLayer::UserProfile(id) => self
                .registry
                .context_of(Address::User(id))
                .and_then(|ctx| self.registry.context_mut(ctx))
                .map(|context| &mut context.own.origin),
            _ => Some(&mut self.registry.user_origin),
        };
        let gone = match held {
            Some(held) => held.replace(origin),
            // A profile removed meanwhile: the origin goes, as its file did.
            None => Some(origin),
        };
        if let Some(gone) = gone {
            self.out.released_sources.push(SourceSnapshot {
                origin: Some(gone),
                ..SourceSnapshot::default()
            });
        }
    }

    /// The hash of the file of `profile` as the registry last read or wrote it; none when it did not.
    pub(crate) fn user_file_held(&self, profile: Option<UserProfileId>) -> Option<ContentHash> {
        let origin = match profile {
            Some(id) => {
                let ctx = self.registry.context_of(Address::User(id))?;
                self.registry.context(ctx)?.own.origin.as_ref()
            }
            None => self.registry.user_origin.as_ref(),
        };
        origin.map(|origin| origin.content)
    }

    /// Node S2, the work that held the file of `profile` ended without removing it: the file
    /// is let go. A change made before or during the work stays due, never later than
    /// `setting.user_save_delay_ms` from now.
    pub fn release_user_file(&mut self, profile: Option<UserProfileId>) {
        let by = self.now.saturating_add(self.save_delay());
        self.let_go_user_file(profile, Some(by));
    }

    /// Node S2, the service's own write of `profile` cannot start for a cause that does not change
    /// by itself (no place of the files published): its retries stop until the next change of the
    /// profile; the journal says it, and the failed answer of that call, in the record of the
    /// calls, says why.
    ///
    /// Said once in the life of the service, with its true cause, and only when a write did
    /// stop: a shipped game on a system without a folder of configuration keeps no setting of
    /// the player, whatever changes.
    pub fn stall_user_save(&mut self, profile: Option<UserProfileId>) {
        let Some(save) = self.users.iter_mut().find(|save| save.profile == profile) else {
            return;
        };
        save.writing = false;
        save.due = STALLED;
        if self.unkept_said {
            return;
        }
        self.unkept_said = true;
        if crate::commands::answer::shipped(&self.registry)
            && self.file_settings().user_file.is_empty()
        {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the settings of the player are not kept: this system gives no folder of \
                 configuration"
            );
            return;
        }
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the files of the player are not written, and not tried again until they change: \
             the place of the files of the player is not published"
        );
    }

    /// The source by which the service calls `setting.user.save`: its own calls are those
    /// whose write it marked as running.
    pub fn save_source(&self) -> SourceId {
        self.saves
    }

    /// Node S2, `setting.user.create`: the user profile `id` comes in, in the pass, its file to
    /// write; gives the starting values written from the facts of the platform. A replayed
    /// call marks no file to write.
    pub fn create_user(
        &mut self,
        call: InvocationId,
        commands: &Registry,
        id: UserProfileId,
    ) -> Result<Vec<(SettingKey, SettingValue)>, SettingsError> {
        self.hear(commands);
        self.open_pass();
        // No owner holds copies of a user profile yet: they go at once.
        let (_copies, posed) = self.registry.user_create(id)?;
        if !replayed(call) {
            self.mark_user_changed(Some(id));
            self.take_posed();
        } else {
            self.drop_posed();
        }
        self.take_waits();
        Ok(posed)
    }

    /// Node S2, `setting.user.remove`: the user profile `id` goes, in the pass; a write of its
    /// file that waits goes with it.
    pub fn remove_user(&mut self, commands: &Registry, id: UserProfileId) {
        self.hear(commands);
        self.open_pass();
        self.registry.user_removed(id);
        self.users.retain(|save| save.profile != Some(id));
        self.take_waits();
    }

    /// The facts a call simulates, each with the value of the machine it replaces.
    pub fn simulated_facts(&self) -> &[(Box<str>, FactValue)] {
        &self.simulated
    }

    /// The value last given for the fact `name`: one that waits `setting.fact_settle_ms`, or the
    /// one in force.
    fn fact_given(&self, name: &str) -> &FactValue {
        self.registry
            .waiting_facts
            .iter()
            .find(|waiting| &*waiting.name == name)
            .map_or_else(|| self.registry.facts().get(name), |waiting| &waiting.value)
    }

    /// The value a call simulates for the fact `name`; none for a fact of the machine.
    pub(crate) fn simulated_value(&self, name: &str) -> Option<&FactValue> {
        self.simulated
            .iter()
            .any(|(held, _)| **held == *name)
            .then(|| self.fact_given(name))
    }

    /// Node S2, `setting.fact.simulate`: `facts` replace those of the machine, in the pass; the
    /// values of the machine are kept, to give back: a value that waits
    /// `setting.fact_settle_ms` is the machine's (the simulation replaces it). A name the
    /// registry does not know is not kept as simulated.
    pub fn simulate_facts(
        &mut self,
        call: InvocationId,
        commands: &Registry,
        facts: FactSet,
    ) -> ReplyOutcome {
        for (name, _) in facts.iter() {
            if !self.simulated.iter().any(|(held, _)| &**held == name) {
                let real = self.fact_given(name).clone();
                self.simulated.push((Box::from(name), real));
            }
        }
        let outcome = self.apply_call(call, commands, SettingsEntry::Facts(facts));
        if let ReplyOutcome::Facts(facts) = &outcome
            && !facts.unknown.is_empty()
        {
            self.simulated
                .retain(|(held, _)| !facts.unknown.contains(held));
        }
        outcome
    }

    /// Node S2, `setting.fact.clear`: the facts `names` (every simulated fact when empty) take
    /// back the values of the machine.
    pub fn clear_simulated(
        &mut self,
        call: InvocationId,
        commands: &Registry,
        names: &[String],
    ) -> ReplyOutcome {
        let mut facts = FactSet::new();
        self.simulated.retain(|(name, real)| {
            let given = names.is_empty() || names.iter().any(|wanted| **wanted == **name);
            if given {
                facts.set(name, real.clone());
            }
            !given
        });
        self.apply_call(call, commands, SettingsEntry::Facts(facts))
    }

    /// The compiler of the profiles, taken by a work on the files of the author: one at a
    /// time; `None` while one runs.
    pub fn take_compiler(&mut self) -> Option<ProfileCompiler> {
        self.compiler.take()
    }

    /// The compiler given back by the pose of the work that took it.
    pub fn give_back_compiler(&mut self, compiler: ProfileCompiler) {
        self.compiler = Some(compiler);
    }

    /// Opens the pass of the batch, once.
    fn open_pass(&mut self) {
        if self.open {
            return;
        }
        self.open = true;
        self.events.clear();
        let subscribed = self.listened.changed.is_some();
        self.registry.open_pass(self.now, subscribed, &mut self.out);
        // The buffers the worlds applied since come back, their capacity reused.
        self.registry.recycle(&mut self.batch, &mut self.out);
    }

    /// Keeps an event for the close of the pass, when its topic has a subscriber.
    fn note(&mut self, topic: Option<TopicId>, words: EventPayload, invocation: u64) {
        if let Some(topic) = topic {
            self.events.push((topic, words, invocation_of(invocation)));
        }
    }

    /// The profiles the registry posed itself are to be written.
    fn take_posed(&mut self) {
        self.registry.take_users_posed(&mut self.posed);
        while let Some(profile) = self.posed.pop() {
            self.mark_user_changed(Some(profile));
        }
    }

    /// The profiles the registry posed itself because of a replayed call: not written.
    fn drop_posed(&mut self) {
        self.registry.take_users_posed(&mut self.posed);
        self.posed.clear();
    }

    /// A call `call` wrote the common entry of `key` in `source`: its wait is said again
    /// (`say_written_waits_again`).
    pub fn say_waits_again(&mut self, call: InvocationId, key: SettingKey, source: Source) {
        self.say_written_waits_again(call, key, Aim::Direct(Position::direct(source, false)));
    }

    /// A call `call` wrote `key` in what `aim` fills — an entry of a file of the author, of a
    /// platform, of a profile, of the player —: when a value it gives, itself or by the profile
    /// it chooses, still waits for the reload of its target, its wait is said again for
    /// `pending_common_reloads` (and `pending_reloads` for each world that follows it), so that
    /// what reloads the target tries once more, a reload it refused first of all. A file written
    /// the same is not swapped, so its write alone asks it; a value the swap changed was said
    /// already, the same, and a value in force asks nothing. The wait is said with the others, by
    /// the close of the next pass (`close_pass`, at node S2), even when no pass is open now. A walk
    /// of the waits; the list of the waits of the pass keeps its room from one pass to the next.
    pub(crate) fn say_written_waits_again(
        &mut self,
        call: InvocationId,
        key: SettingKey,
        aim: Aim,
    ) {
        self.registry.say_waits_again(
            (key, Ctx::Common),
            |registry, ctx, position| {
                registry.address_of(ctx).is_some_and(|address| {
                    aim.resolved(registry, (key, address))
                        .is_filled_by(position)
                })
            },
            invocation_word(call),
        );
    }

    /// A call `call` wrote a limit of the platform `platform` on `key`: the wait of the value it
    /// bounds is said again, as `say_written_waits_again`.
    #[cfg(feature = "author-files")]
    pub(crate) fn say_bounded_waits_again(
        &mut self,
        call: InvocationId,
        limited: (SettingKey, t3dd_base::NameKey),
    ) {
        self.registry
            .say_bounded_waits_again(limited, invocation_word(call));
    }

    /// A call `call` saved the session value of `key` in what `aim` fills (`setting.save`): the
    /// value that waits comes from there once the session gave it up, from the session while it
    /// holds it. The wait of either is said again, as `say_written_waits_again`.
    pub(crate) fn say_saved_waits_again(&mut self, call: InvocationId, key: SettingKey, aim: Aim) {
        self.say_written_waits_again(call, key, aim);
        self.say_waits_again(call, key, Source::Session);
    }

    /// The values that began to wait, changed while they wait, or ended to wait: each followed
    /// for `pending_reloads`; `setting.pending.changed` once for a beginning and once for an
    /// end, with the call that made it (none for an authority or a context removed), never for
    /// a value that changed while it waits.
    fn take_waits(&mut self) {
        self.registry.take_waits(&mut self.waits);
        let topic = self.listened.pending;
        for at in 0..self.waits.len() {
            let wait = self.waits[at];
            let waits = wait.step != WaitStep::Ends;
            match wait.place {
                Some(PublishTarget::Track(track)) => {
                    self.follow_reload(Some(track), wait.key, wait.target, waits);
                }
                None => self.follow_reload(None, wait.key, wait.target, waits),
                Some(PublishTarget::Output(_) | PublishTarget::User(_)) => {}
            }
            let state = match wait.step {
                WaitStep::Begins => PendingState::Waiting,
                WaitStep::Ends => PendingState::Ended,
                WaitStep::Changes => continue,
            };
            let word = place_word(&mut self.last_place, wait.place);
            self.note(
                topic,
                pending_words((wait.key, word), state, wait.target),
                wait.invocation,
            );
        }
        self.waits.clear();
    }

    /// The setting of the file of the user that `entry` writes or clears, when it names one.
    fn user_entry_named(&self, entry: &SettingsEntry) -> Option<SettingKey> {
        let target = match entry {
            SettingsEntry::Write(request) => &request.target,
            SettingsEntry::Clear(request) => match &request.what {
                ClearWhat::One(target) => target,
                ClearWhat::Prefix(_) | ClearWhat::All => return None,
            },
            _ => return None,
        };
        match target {
            SettingTarget::Ref(reference, _) => self.registry.key_of(*reference),
            SettingTarget::Name(text) => match self
                .registry
                .decl_index()
                .lookup(crate::address::bare_name(text))
            {
                crate::index::Lookup::Found { key, .. } => Some(key),
                _ => None,
            },
        }
    }

    /// A setting marked `admin` written or cleared by its name was allowed by `admin` or by a person:
    /// the registry is right again, over what the file of the user said. `named`: that setting; none
    /// with `Every`: all of them.
    fn settle_unapplied(&mut self, user: Option<UserTargets>, named: Option<SettingKey>) {
        match user {
            Some(UserTargets::One(None)) if named.is_some() => self
                .unapplied
                .retain(|(layer, key)| *layer != FileLayer::User || Some(*key) != named),
            Some(UserTargets::Every) => self
                .unapplied
                .retain(|(layer, _)| *layer != FileLayer::User),
            _ => {}
        }
    }

    /// Marks the files of `profiles` to write.
    fn mark_users(&mut self, profiles: UserTargets) {
        match profiles {
            UserTargets::One(profile) => self.mark_user_changed(profile),
            UserTargets::Every => {
                self.mark_user_changed(None);
                for at in 0..self.registry.users.len() {
                    if let Some(crate::registry::ContextName::User(id)) =
                        self.registry.users.get(at).map(|context| context.name)
                    {
                        self.mark_user_changed(Some(id));
                    }
                }
            }
        }
    }

    /// `setting.user_save_delay_ms`, in nanoseconds.
    fn save_delay(&self) -> t3dd_base::NanoDuration {
        NanoDuration::from_millis(u64::from(self.file_settings().user_save_delay_ms))
    }

    /// The settings of the files as the registry runs them; their defaults when the facade
    /// did not declare their set.
    pub(crate) fn file_settings(&self) -> &FileSettings {
        self.registry
            .current(FileSettings::DECL, None)
            .and_then(|set| value_as::<FileSettings>(set))
            .unwrap_or(&self.defaults)
    }
}

/// The word of the world, output or profile `place` (`EventTarget::word`): the name of the last
/// one named, kept in `last`, is not hashed again.
fn place_word(last: &mut Option<(PublishTarget, u64)>, place: Option<PublishTarget>) -> u64 {
    let Some(place) = place else {
        return 0;
    };
    if let Some((held, word)) = *last
        && held == place
    {
        return word;
    }
    let word = EventTarget::word(Some(EventTarget::of(place)));
    *last = Some((place, word));
    word
}

/// Whether `call` is replayed (its source derived for a replay): a replay writes no file of
/// the player.
pub(crate) fn replayed(call: InvocationId) -> bool {
    call.source.run != 0
}

/// The number an entry of the settings carries for the call `call`: the number of its live
/// source above, its rank below; 0 for no call. The word 0 is also the call of rank 0 of the
/// source 0, which never exists: the rank of a call starts at 1. The run of a replay is not
/// carried: a replayed call is said as the live call it copies.
pub fn invocation_word(call: InvocationId) -> u64 {
    if call == InvocationId::NONE {
        return 0;
    }
    t3dd_base::word_of_halves(call.seq, call.source.number)
}

/// The call an entry of the settings carries as `word` (`invocation_word`); `NONE` for 0.
pub fn invocation_of(word: u64) -> InvocationId {
    if word == 0 {
        return InvocationId::NONE;
    }
    InvocationId {
        source: t3dd_command::SourceId::live(t3dd_base::high_half(word)),
        seq: t3dd_base::low_half(word),
    }
}

/// The files of the player an entry of the user source writes to.
#[derive(Clone, Copy)]
enum UserTargets {
    /// The file of the user (`None`) or of one profile.
    One(Option<UserProfileId>),
    /// The file of the user and every profile: a clear by prefix or of everything.
    Every,
}

/// The files of the player `entry` changes, when it writes or clears the user source.
fn user_target(entry: &SettingsEntry) -> Option<UserTargets> {
    let of_target = |target: &SettingTarget| {
        let address = match target {
            SettingTarget::Ref(_, address) => *address,
            SettingTarget::Name(text) => split_address(text).ok()?.1,
        };
        match address {
            Address::User(profile) => Some(UserTargets::One(Some(profile))),
            Address::Common => Some(UserTargets::One(None)),
            Address::Track(_) | Address::Output(_) => None,
        }
    };
    match entry {
        SettingsEntry::Write(request) if request.source == Source::User && !request.dry_run => {
            of_target(&request.target)
        }
        SettingsEntry::Clear(request) if request.source == Source::User => match &request.what {
            ClearWhat::One(target) => of_target(target),
            ClearWhat::Prefix(_) | ClearWhat::All => Some(UserTargets::Every),
        },
        _ => None,
    }
}

/// The service is lent to node S2 as a resource of what the service batch lends
/// (`GlobalInput::lent`), which threads share: checked when compiling.
const _: fn() = || {
    fn assert_sync<T: Send + Sync>() {}
    assert_sync::<SettingsService>();
};

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, Nanos};
    use t3dd_command::SourceId;

    use super::SettingsService;
    use crate::commands::declare_sets;
    use crate::registry::SettingsBuilder;
    use crate::source::{FileError, FileLayer, FilePosition};
    use crate::test_support::{freeze, frozen_sets};

    /// The refusal of a line no answer takes, as a judgment gives it.
    fn refusal(message: &str) -> (Box<str>, FileLayer, FileError) {
        (
            Box::from("settings/user.toml"),
            FileLayer::User,
            FileError::of_entry(
                crate::codes::OUT_OF_RANGE,
                FilePosition { line: 3, column: 1 },
                Box::from(message),
                None,
            ),
        )
    }

    /// The notes a series leaves are read after
    /// it closes, once: a lot without a series gives none, and the next series replaces them.
    #[test]
    fn the_notes_of_a_series_are_read_after_it() {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        assert!(declare_sets(&mut builder).is_ok(), "the sets of the files");
        let registry = freeze(builder);
        let compiler = registry.profile_compiler();
        let mut service = SettingsService::new(registry, compiler, SourceId::live(1));
        assert!(service.notes().is_empty(), "no series yet");
        service.now = Nanos(1);
        service.open_pass();
        service.note_refused(&[refusal("out of its bounds")]);
        // The series closes, as `close_pass` closes it, without a registry of commands.
        let _ = service.registry.close_pass(&mut service.out);
        service.open = false;
        let notes = service.notes();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].code, crate::codes::OUT_OF_RANGE);
        assert!(notes[0].message.contains("out of its bounds"));
        // The next lot begins, as `begin_lot` begins it, and opens no series: nothing to read
        // again, the note goes with what the lot frees.
        service.release_former_notes();
        assert!(service.notes().is_empty());
        assert_eq!(service.out.released_notes.len(), 1);
        // A series of that lot leaves a note: it is read; the next series opens: it leaves.
        service.open_pass();
        service.note_refused(&[refusal("out of its bounds")]);
        let _ = service.registry.close_pass(&mut service.out);
        service.open = false;
        assert_eq!(service.notes().len(), 1);
        service.open_pass();
        assert!(service.notes().is_empty());
    }

    /// Two settings of a world, each waiting for the reload of its own resource.
    #[derive(Clone, Debug, PartialEq, crate::Settings, t3dd_reflect::Reflect)]
    #[reflect(name = "probe.reload_settings", version = 1, default)]
    #[settings(domain = "probe", group = none)]
    struct ProbeReloads {
        /// Reloaded with the ring of the world.
        #[reflect(range(1..=100), unit = "count(slots)")]
        #[setting(default = 2, machine = none, origin = "reasoning: a test",
                  scope = track, sources = "session", writer = author,
                  takes_effect = reload(resource("probe_ring"), reason = "the ring is reserved again"))]
        ring: u32,
        /// Reloaded with the clock of the world.
        #[reflect(range(1..=100), unit = "ticks")]
        #[setting(default = 3, machine = none, origin = "reasoning: a test",
                  scope = track, sources = "session", writer = author,
                  takes_effect = reload(resource("probe_clock"), reason = "the clock is anchored again"))]
        steps: u32,
        /// One value for every world, reloaded with a resource they all share.
        #[reflect(range(1..=100), unit = "count(nodes)")]
        #[setting(default = 4, machine = none, origin = "reasoning: a test",
                  sources = "session", writer = author,
                  takes_effect = reload(resource("probe_shape"), reason = "the shape is made again"))]
        shape: u32,
    }

    /// A write of `value` to `name` in the session.
    fn session(name: &str, value: u64) -> crate::SettingsEntry {
        crate::test_support::named_write(
            crate::Source::Session,
            name,
            crate::EntryValue::Value(crate::SettingValue::Unsigned(value)),
        )
    }

    /// The worlds of the tests of the waits.
    const ONE: t3dd_base::TrackId = t3dd_base::TrackId::from_raw(1);
    const TWO: t3dd_base::TrackId = t3dd_base::TrackId::from_raw(2);

    /// A service of the settings of `ProbeReloads`, in which the worlds `ONE` and `TWO` are
    /// born under their names.
    fn probe_service() -> SettingsService {
        let registry = frozen_sets(HostKind::Game, &[("probe", ProbeReloads::DECL)]);
        let compiler = registry.profile_compiler();
        let mut service = SettingsService::new(registry, compiler, SourceId::live(1));
        for (track, name) in [(ONE, "one"), (TWO, "two")] {
            let name = t3dd_base::NameKey::new(name).ok();
            let _copies = service.registry_mut().track_born(track, name, None);
        }
        service.now = Nanos(1);
        service
    }

    /// A lot of `service` whose series writes `writes` in the session, in their order: the
    /// waits of the lot before released first, as `begin_lot` does, and the series closed, as
    /// `close_pass` closes it, without a registry of commands.
    fn series(service: &mut SettingsService, writes: &[(&str, u64)]) {
        service.release_former_reloads();
        for &(name, value) in writes {
            assert!(service.push(session(name, value)).is_ok());
        }
        service.apply_waiting();
        let _ = service.registry.close_pass(&mut service.out);
        service.open = false;
    }

    #[test]
    fn a_stopped_write_stays_stopped_when_its_file_is_let_go() {
        let mut service = probe_service();
        service.mark_user_changed(None);
        assert!(service.hold_user_file(None));
        // The service's own write cannot start: stopped until the next change.
        service.stall_user_save(None);
        // A reading of the file by its path held it, then lets it go.
        assert!(service.hold_user_file(None));
        service.release_user_file(None);
        assert_eq!(service.user_saves()[0].due, super::STALLED);
        // A change of its values starts it again.
        service.mark_user_changed(None);
        assert_ne!(service.user_saves()[0].due, super::STALLED);
    }

    /// The resource of the ring of `ProbeReloads`.
    const RING: crate::ReloadTarget = crate::ReloadTarget::Resource("probe_ring");

    /// The values of a world whose wait for a target began in the series are read by target
    /// after it, with their world, their setting and the value that waits; a wait that began
    /// and ended in the series is said ended; the next lot releases them.
    #[test]
    fn the_pending_values_of_a_target_are_read_after_the_series() {
        let mut service = probe_service();
        series(
            &mut service,
            &[
                ("probe.ring@one", 5),
                ("probe.steps@two", 7),
                ("probe.ring@two", 9),
                // Written back to its running value: its wait ends in the series.
                ("probe.ring@two", 2),
            ],
        );
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, Some(5)), (TWO, None)]
        );
        let clock = crate::ReloadTarget::Resource("probe_clock");
        assert_eq!(
            crate::test_support::reload_waits(&service, clock),
            [(TWO, Some(7))]
        );
        let ring = service.pending_reloads(RING);
        assert_eq!(
            ring.first()
                .map(|reload| service.registry().decl_index().name(reload.key)),
            Some("probe.ring")
        );
        // The next lot begins: nothing to read again.
        service.release_former_reloads();
        assert!(service.pending_reloads(RING).is_empty());
        assert!(service.pending_reloads(clock).is_empty());
    }

    /// The common values of `service` whose wait for `target` the last lot said: each setting
    /// and the value that waits.
    fn common_waits(
        service: &SettingsService,
        target: crate::ReloadTarget,
    ) -> Vec<(&str, Option<u64>)> {
        let index = service.registry().decl_index();
        service
            .pending_common_reloads(target)
            .iter()
            .map(|reload| {
                (
                    index.name(reload.key),
                    reload
                        .value
                        .as_ref()
                        .and_then(crate::SettingValue::as_unsigned),
                )
            })
            .collect()
    }

    /// The common values whose wait for a target moved in the series are read by target after
    /// it, apart from the waits of the worlds: a setting of every world, and the common entry
    /// of a setting per world (each world that follows it says its own wait); a wait written
    /// back to the running value is said ended, in a later lot as in the same; the next lot
    /// releases them.
    #[test]
    fn the_common_waits_of_a_target_are_read_after_the_series() {
        let mut service = probe_service();
        let shape = crate::ReloadTarget::Resource("probe_shape");
        series(&mut service, &[("probe.shape", 9), ("probe.ring", 5)]);
        assert_eq!(common_waits(&service, shape), [("probe.shape", Some(9))]);
        assert_eq!(common_waits(&service, RING), [("probe.ring", Some(5))]);
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, Some(5)), (TWO, Some(5))]
        );
        assert!(
            crate::test_support::reload_waits(&service, shape).is_empty(),
            "no world holds a value of its own of a setting of every world"
        );
        // Written again while it waits, then back to the running value in a later lot.
        series(&mut service, &[("probe.shape", 7)]);
        assert_eq!(common_waits(&service, shape), [("probe.shape", Some(7))]);
        assert!(common_waits(&service, RING).is_empty());
        series(&mut service, &[("probe.shape", 4)]);
        assert_eq!(common_waits(&service, shape), [("probe.shape", None)]);
        // The next lot begins: nothing to read again.
        service.release_former_reloads();
        assert!(service.pending_common_reloads(shape).is_empty());
    }

    /// A value that waits, written back to the running one in a later lot: its wait ends
    /// there, and that lot says it, so that the reader of the waits reloads nothing with the
    /// value it was told before.
    #[test]
    fn a_value_written_then_put_back_ends_its_pending_reload() {
        let mut service = probe_service();
        series(&mut service, &[("probe.ring@one", 5)]);
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, Some(5))]
        );
        series(&mut service, &[("probe.ring@one", 2)]);
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, None)]
        );
    }

    /// A value that waits, written again while it waits, in the same lot or in a later one:
    /// the lot says the last value that waits.
    #[test]
    fn a_value_written_twice_tells_its_last_pending_value() {
        let mut service = probe_service();
        series(
            &mut service,
            &[("probe.ring@one", 5), ("probe.ring@one", 6)],
        );
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, Some(6))]
        );
        series(&mut service, &[("probe.ring@one", 7)]);
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, Some(7))]
        );
        // A lot without a write of it says nothing of it.
        series(&mut service, &[("probe.steps@two", 4)]);
        assert!(crate::test_support::reload_waits(&service, RING).is_empty());
    }

    /// The status of the last write `service` answered.
    fn last_status(service: &SettingsService) -> Option<crate::WriteStatus> {
        service
            .replies()
            .iter()
            .rev()
            .find_map(|reply| match &reply.outcome {
                crate::ReplyOutcome::Written(Ok(written)) => Some(written.status),
                _ => None,
            })
    }

    /// A value that waits, written again the same in a later lot: the value stays, and the lot
    /// says its wait again, so that what reloads its target tries once more (a reload refused
    /// first). The common entry of a setting per world is said again with each world that follows
    /// it. A value in force written again the same says nothing: nothing waits. Faults caught: a
    /// reload refused that no write can try again; a value in force that asks its reload again.
    #[test]
    fn a_value_that_waits_written_again_the_same_is_said_again() {
        let mut service = probe_service();
        let shape = crate::ReloadTarget::Resource("probe_shape");
        series(&mut service, &[("probe.ring@one", 5), ("probe.shape", 9)]);
        series(&mut service, &[("probe.ring@one", 5), ("probe.shape", 9)]);
        assert_eq!(last_status(&service), Some(crate::WriteStatus::Unchanged));
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(ONE, Some(5))],
            "the value of a world that waits is said again"
        );
        assert_eq!(
            common_waits(&service, shape),
            [("probe.shape", Some(9))],
            "the common value that waits is said again"
        );
        // The common entry of a setting per world: each world that follows it says its wait.
        series(&mut service, &[("probe.ring", 7)]);
        series(&mut service, &[("probe.ring", 7)]);
        assert_eq!(common_waits(&service, RING), [("probe.ring", Some(7))]);
        assert_eq!(
            crate::test_support::reload_waits(&service, RING),
            [(TWO, Some(7))],
            "the world with an entry of its own does not follow the common entry"
        );
        // Back to the value in force, then written again the same: nothing waits, nothing said.
        series(&mut service, &[("probe.shape", 4)]);
        series(&mut service, &[("probe.shape", 4)]);
        assert_eq!(last_status(&service), Some(crate::WriteStatus::Unchanged));
        assert!(
            common_waits(&service, shape).is_empty(),
            "a value in force written again asks nothing"
        );
    }

    #[test]
    fn next_due_is_none_once_a_lot_applied_what_waited() {
        let mut service = probe_service();
        assert!(service.push(session("probe.ring@one", 5)).is_ok());
        // Entries waiting: the next lot has work, said by the instant of the lot.
        assert_eq!(service.next_due(), Some(service.now));
        service.apply_waiting();
        // Applied: nothing more is due, no fact settling and no file to write.
        assert_eq!(service.next_due(), None);
        let _ = service.registry.close_pass(&mut service.out);
        service.open = false;
        // A file of the player to write: its instant, once what waited is applied.
        service.mark_user_changed(None);
        let save = service.user_saves().first().map(|save| save.due);
        assert!(save.is_some_and(|due| due > service.now));
        assert!(service.push(session("probe.ring@one", 6)).is_ok());
        service.apply_waiting();
        assert_eq!(service.next_due(), save);
    }
}
