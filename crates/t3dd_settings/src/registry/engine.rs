//! The settings task: one writer at a time, by ownership, without a lock. It applies a batch
//! of entries in order, resolves only what changed, and gives back one version of the changed
//! values (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, §3.10). No allocation for a scalar write in a
//! steady state: the work list, the buffers and the outputs keep their capacity.

use core::cmp::Reverse;
use core::fmt::Write as _;

use t3dd_base::{NameKey, NanoDuration, Nanos, TickIndex, TrackId};
use t3dd_reflect::{Admitted, NumericRange, Reflect, ReflectError, check_bounds, resolve};

use crate::address::{Address, UserProfileId, split_address};
use crate::codes;
use crate::decl::{
    CombinationError, DefaultRule, FieldIndex, ReloadTarget, Scope, Selects, Source, TakesEffect,
    Writer,
};
use crate::fact::{FactSet, FactValue, SettingLookup, known_fact, name_matches};
use crate::index::{Lookup, SettingKey};
use crate::own::RegistrySettings;
use crate::registry::device::{DeviceLimit, LimitOrigin, LimitSide, Side, fact_side};
use crate::registry::kind::{KindRefusal, Shape};
use crate::registry::publish::{PublishTarget, PublishedCopies, SettingsVersion, TrackDelta};
use crate::registry::types::{
    Cause, ClearOutcome, ClearRequest, ClearWhat, FactsOutcome, Note, Outweighing, Position,
    ReadRequest, Refusal, ReplyOutcome, SettingChanged, SettingTarget, SettingsBatch,
    SettingsEntry, SettingsReply, SwapOutcome, VersionOut, WriteOutcome, WriteRequest, WriteStatus,
};
use crate::registry::{
    CandidateRef, Context, ContextName, Ctx, ImposedValues, Pending, RESOLVED_VALUE_FITS,
    RUNNING_VALUE_FITS, Resolved, SettingsError, SettingsRegistry, WaitingFact, copies_for, put_at,
    read_at, release_into, running_of, sorted_get, write_at,
};
use crate::source::{
    ConditionTest, EntryValue, FileError, FileLayer, FilePosition, PreparedSource, SourceEntry,
    SourceSnapshot, ValueOrigin,
};
use crate::value::SettingValue;

/// The pass of settings of one service batch: opened at its first entry (node S1, or the first
/// command of settings at node S2), closed at the end of node S2, one version at most for the whole
/// pass. Each entry is answered at once; the number a write announces is that of the pass, reserved
/// at its first change and kept even when the pass ends without a version (a number skipped, never
/// given twice).
#[derive(Debug, Default)]
pub(crate) struct Pass {
    /// Whether a pass is open.
    open: bool,
    /// The instant the pass was opened at: the facts that mature, the waits.
    now: Nanos,
    /// Whether `setting.changed` has a subscriber: the events are made only then.
    subscribed: bool,
    /// Whether `setting.origin.changed` has a subscriber (`follow_origins`): its events are made
    /// only then. Kept from one pass to the next, until said again.
    origins_followed: bool,
    /// The number of the version of the pass, once reserved.
    number: Option<u64>,
    /// The contexts born in the pass, with the count of values touched before their birth:
    /// a context takes from the version only what changed after it was born.
    born: Vec<(ContextName, usize)>,
    /// The user profiles whose own source the registry posed itself (the values of the
    /// platform written when `setting.user.follow_platform` turns off): their files are to be
    /// written.
    users_posed: Vec<UserProfileId>,
    /// The values that began to wait for the reload of their target (`true`) or ended to wait
    /// without it (`false`), with the world, output or profile that waits, in their order:
    /// `setting.pending.changed`. Kept until taken, from one pass to the next: the end of a
    /// wait said outside a pass (a context removed) is not lost.
    waits: Vec<Wait>,
    /// The furthest position of `touched` a context caught up to in the pass: a common value
    /// changed again before it moves to the end of the list, so that the contexts caught up
    /// past it take it again, and nothing else.
    caught_max: usize,
    /// Whether the last write posed an entry its source did not hold (a new entry, or a new
    /// value): the file of the player then has something new to write.
    entry_changed: bool,
    /// Whether a swap of the file of the project lowered the cap of every list in the pass: a
    /// shape compiled before at the former cap is judged again as it comes in.
    list_cap_lowered: bool,
    /// The rank of each set a pass marked (its changed bits raised, or the origin of a common
    /// value moved), once each, since the opening of the pass that last cleared them: the next opening clears these sets only, never a walk of
    /// every set. Room for every set is reserved at the freeze: a pass never grows it. Put in
    /// the order of the ranks at the closing: the sets the last batch changed read from it.
    marked_sets: Vec<usize>,
}

/// A value that began to wait for the reload of its target, that changed while it waits, or
/// whose wait ended: `setting.pending.changed` for a beginning and an end.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Wait {
    /// The setting.
    pub(crate) key: SettingKey,
    /// The world, output or profile that waits; `None` for the common value.
    pub(crate) place: Option<PublishTarget>,
    /// What became of the wait.
    pub(crate) step: WaitStep,
    /// The moment the value waits for.
    pub(crate) target: ReloadTarget,
    /// The call that made it begin, change or end: 0 for none (a value an authority imposed or
    /// released, a context removed), never the call of a later entry.
    pub(crate) invocation: u64,
}

/// What became of the wait of a value for the reload of its target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WaitStep {
    /// The wait begins.
    Begins,
    /// The value that waits changed; it still waits, for the same target.
    Changes,
    /// The wait ends.
    Ends,
}

/// Whether a value at `position` follows its rule, so the facts of the platform: its derived
/// default, or `"auto"` from a source the person does not write (the project, a platform
/// file). What the person or the session chose is theirs, never posed for them: the file for
/// all the projects is the person's choice too (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`).
fn follows_rule(position: Position) -> bool {
    match position {
        Position::Default { derived } => derived,
        Position::Direct { auto, source, .. } => {
            auto && !matches!(source, Source::AllProjects | Source::User | Source::Session)
        }
        _ => false,
    }
}

/// Whether the value resolved at `at` is the one of an entry posed at `written`: the same source,
/// aimed at the same place.
fn wins_at(at: Position, written: Position) -> bool {
    match (at, written) {
        (
            Position::Direct {
                source, addressed, ..
            },
            Position::Direct {
                source: wanted,
                addressed: aimed,
                ..
            },
        ) => source == wanted && addressed == aimed,
        _ => false,
    }
}

/// Whether the value listed at `listed` belongs to the context `gone`.
fn of_gone(listed: &Option<(SettingKey, Ctx)>, gone: Ctx) -> bool {
    matches!(listed, Some((_, ctx)) if *ctx == gone)
}

/// What becomes of the wait of a value whose effective value changed: the decision of
/// `settle_running`, which `tried` reads too.
#[derive(Clone, Copy, PartialEq, Debug)]
enum WaitAfter {
    /// Nothing waits: the new value runs.
    Runs,
    /// The wait ends: the new value runs at once.
    Ends,
    /// The wait ends: the new value is the one that runs already.
    Back,
    /// The value still waits, for the target it waited for.
    Keeps(ReloadTarget),
    /// The value begins to wait for this target.
    Begins(ReloadTarget),
}

/// The wait after a change of the effective value to `after`: `target` is the moment the new
/// value waits for, `held` the value that waits already, if one does.
fn wait_after(
    target: Option<ReloadTarget>,
    held: Option<&Pending>,
    after: &SettingValue,
) -> WaitAfter {
    match (target, held) {
        (None, None) => WaitAfter::Runs,
        (None, Some(_)) => WaitAfter::Ends,
        (Some(_), Some(held)) if held.running == *after => WaitAfter::Back,
        (Some(_), Some(held)) => WaitAfter::Keeps(held.target),
        (Some(target), None) => WaitAfter::Begins(target),
    }
}

impl SettingsRegistry {
    /// The settings task, for a batch: opens a pass, applies `batch` in order, answers each
    /// entry in `out`, and closes the pass, which gives back the version of the changed
    /// values, if any. The batch is emptied, its capacity kept; the buffers it gives back are
    /// reused. The same code as a pass entry by entry (`open_pass`, `apply_entry`,
    /// `close_pass`): the same answers, the same version.
    pub fn apply_batch(
        &mut self,
        batch: &mut SettingsBatch,
        out: &mut VersionOut,
    ) -> Option<SettingsVersion> {
        if self.pass.open {
            // A pass opened entry by entry takes the batch in: from now on at the instant of
            // the batch, and with its subscriber, as a pass the batch opened would be.
            self.pass.now = self.pass.now.max(batch.now);
            self.pass.subscribed |= batch.subscribed;
        } else {
            self.open_pass(batch.now, batch.subscribed, out);
        }
        self.recycle(batch, out);
        for (invocation, entry) in batch.entries.drain(..) {
            let outcome = self.apply_entry(invocation, entry, out);
            out.replies.push(SettingsReply {
                invocation,
                outcome,
            });
        }
        let version = self.close_pass(out);
        // Without the service, nobody takes the waits: they go with the batch.
        self.pass.waits.clear();
        version
    }

    /// Whether `setting.changed` has a subscriber, in the pass open from now on: its events are made
    /// only then. A pass opened later says it itself (`open_pass`). The service says it at each batch
    /// and at each call.
    pub fn follow_changes(&mut self, followed: bool) {
        self.pass.subscribed = followed;
    }

    /// Whether `setting.origin.changed` has a subscriber, from now on: its events are made only
    /// then. The service says it at each batch and at each call; without it, none is made.
    pub fn follow_origins(&mut self, followed: bool) {
        self.pass.origins_followed = followed;
    }

    /// Opens the pass of a service batch, at `now`, `subscribed` when `setting.changed` has a
    /// subscriber: the answers of the former pass go to be freed, the changed bits it raised are
    /// cleared, the facts whose wait is over apply, and so do the values imposed or
    /// released since. Nothing when a pass is open already.
    pub fn open_pass(&mut self, now: Nanos, subscribed: bool, out: &mut VersionOut) {
        if self.pass.open {
            return;
        }
        out.clear();
        for &set in &self.pass.marked_sets {
            if let Some(state) = self.sets.get_mut(set) {
                state.changed.clear();
                state.marked = false;
            }
        }
        self.pass.marked_sets.clear();
        self.pass.open = true;
        self.pass.now = now;
        self.pass.subscribed = subscribed;
        self.pass.number = None;
        self.pass.born.clear();
        self.pass.list_cap_lowered = false;
        // The profiles posed and not taken by the former pass are not carried over; the waits
        // are, until the service takes them (an end said by a context removed outside a pass).
        self.pass.users_posed.clear();
        self.mature_facts(now, subscribed, out);
        self.drain(Cause::Imposed, 0, subscribed, out);
        // What the judgment refused for the facts that matured: notes of the batch.
        self.note_judged_refusals(out);
        self.dirty = false;
    }

    /// Applies one entry in the pass, and answers it at once: a write is validated, posed and
    /// resolved, and reads back what it put in place. A pass is opened when none is, at the
    /// instant of the former one and without subscriber.
    pub fn apply_entry(
        &mut self,
        invocation: u64,
        entry: SettingsEntry,
        out: &mut VersionOut,
    ) -> ReplyOutcome {
        if !self.pass.open {
            self.open_pass(self.pass.now, false, out);
        }
        let (now, subscribed) = (self.pass.now, self.pass.subscribed);
        // Values imposed or released since the last entry apply first, under their own cause:
        // never under the call of an entry that does not touch them.
        self.drain_imposed(out);
        let mut outcome = match entry {
            SettingsEntry::Write(request) => {
                ReplyOutcome::Written(self.apply_write(request, invocation, subscribed, out))
            }
            SettingsEntry::Clear(request) => {
                let cleared = self.apply_clear(&request, invocation, subscribed, out);
                // The name read leaves to be freed off the frame.
                match request.what {
                    ClearWhat::One(SettingTarget::Name(name)) | ClearWhat::Prefix(name) => {
                        release_into(SettingValue::Text(name), &mut out.released_values);
                    }
                    ClearWhat::One(SettingTarget::Ref(..)) | ClearWhat::All => {}
                }
                ReplyOutcome::Cleared(cleared)
            }
            SettingsEntry::SwapSource(prepared) => {
                ReplyOutcome::Swapped(self.swap_source(prepared, invocation, subscribed, out))
            }
            SettingsEntry::Facts(facts) => {
                ReplyOutcome::Facts(self.take_facts(facts, now, invocation, subscribed, out))
            }
            SettingsEntry::Reloaded(reloaded) => ReplyOutcome::Reloaded {
                applied: self.apply_reload(reloaded, invocation, out),
            },
            SettingsEntry::Read(request) => {
                let read = self.read(&request, out);
                if let SettingTarget::Name(name) = request.target {
                    release_into(SettingValue::Text(name), &mut out.released_values);
                }
                ReplyOutcome::Read(read)
            }
        };
        // What the judgment refused for a change no answer carries: notes of the batch.
        self.note_judged_refusals(out);
        if let ReplyOutcome::Written(Ok(written)) = &mut outcome
            && written.status == WriteStatus::Done
            && !written.dry_run
            && written.version.is_none()
            && written.masked_by.is_none()
        {
            written.version = Some(self.reserve_number());
        }
        outcome
    }

    /// Closes the pass: one version of every value the pass changed, the buffers by target, the
    /// changed bits of the sets; the events take its number. `None` when nothing changed, or
    /// when no pass is open.
    pub fn close_pass(&mut self, out: &mut VersionOut) -> Option<SettingsVersion> {
        if !self.pass.open {
            return None;
        }
        // Values imposed or released after the last entry go in this version, at their step.
        self.drain_imposed(out);
        let version = self.publish(out);
        out.released_values.append(&mut self.leaving);
        // A step given by an authority dates only the buffer of this pass: the next change
        // is not dated with a step already played.
        for context in self
            .tracks
            .iter_mut()
            .chain(self.outputs.iter_mut())
            .chain(self.users.iter_mut())
        {
            context.apply_at = None;
        }
        // The registry reads its own settings: a change applies to it from the next pass.
        if self
            .own_rank
            .is_some_and(|own| out.changed_sets.contains(&own))
        {
            self.refresh_own();
        }
        // The number of the pass: reserved by its first write, or by `publish`.
        if let Some(number) = self.pass.number {
            for event in out.events.iter_mut().chain(out.origin_events.iter_mut()) {
                event.version = number;
            }
        }
        // The sets changed read in the order of their ranks, in place: no allocation.
        self.pass.marked_sets.sort_unstable();
        self.pass.open = false;
        self.pass.number = None;
        self.pass.born.clear();
        version
    }

    /// Reserves, once every set is declared, room for each in the list of the sets a pass
    /// marked: a pass then never grows it.
    pub(crate) fn reserve_marked_sets(&mut self) {
        self.pass.marked_sets.reserve_exact(self.sets.len());
    }

    /// The ranks of the sets the pass marked, each once: after the closing of a pass, in the
    /// order of the ranks.
    pub(super) fn marked_sets(&self) -> &[usize] {
        &self.pass.marked_sets
    }

    /// Moves into `into` the user profiles whose own source the registry posed itself since
    /// the last call: their files are to be written.
    pub(crate) fn take_users_posed(&mut self, into: &mut Vec<UserProfileId>) {
        into.append(&mut self.pass.users_posed);
    }

    /// Moves into `into` the values that began to wait, changed while they wait, or ended to
    /// wait for the reload of their target (`WaitStep`) since the last call.
    pub(crate) fn take_waits(&mut self, into: &mut Vec<Wait>) {
        into.append(&mut self.pass.waits);
    }

    /// Whether the last write posed an entry its source did not hold: a new entry, or a new
    /// value. An `Unchanged` write of the user source that did not saves nothing new.
    pub(crate) fn wrote_new_entry(&self) -> bool {
        self.pass.entry_changed
    }

    /// Whether values imposed or released by an authority wait for a pass.
    pub(crate) fn has_imposed_work(&self) -> bool {
        self.dirty
    }

    /// Applies, in the open pass, the values imposed or released since the last drain, under
    /// their own cause and without invocation.
    fn drain_imposed(&mut self, out: &mut VersionOut) {
        if self.dirty {
            let subscribed = self.pass.subscribed;
            self.drain(Cause::Imposed, 0, subscribed, out);
            self.dirty = false;
            // What the judgment refused for them: notes of this series, never the answer of
            // the entry that follows.
            self.note_judged_refusals(out);
        }
    }

    /// The number of the version of the pass, reserved at its first use.
    fn reserve_number(&mut self) -> u64 {
        match self.pass.number {
            Some(number) => number,
            None => {
                self.version += 1;
                self.pass.number = Some(self.version);
                self.version
            }
        }
    }

    /// Takes back the buffers the worlds applied: their former texts leave to be freed off
    /// the frame, their capacity is kept.
    pub(crate) fn recycle(&mut self, batch: &mut SettingsBatch, out: &mut VersionOut) {
        for mut delta in batch.returned.drain(..) {
            delta.drain_values(&mut out.released_values);
            self.spare_deltas.push(delta);
        }
        for version in batch.returned_versions.drain(..) {
            let mut shell = version.into_shell();
            for mut delta in shell.drain(..) {
                delta.drain_values(&mut out.released_values);
                self.spare_deltas.push(delta);
            }
            self.spare_versions.push(shell);
        }
    }

    // ----- writes ----------------------------------------------------------------------

    /// The setting and the address a target names.
    fn target_key(&self, target: &SettingTarget) -> Result<(SettingKey, Address), Refusal> {
        match target {
            SettingTarget::Ref(reference, address) => self
                .key_of(*reference)
                .map(|key| (key, *address))
                .ok_or(Refusal::Unknown {
                    suggestions: Default::default(),
                }),
            SettingTarget::Name(text) => {
                let (name, address) = split_address(text).map_err(|_| {
                    self.address_refusal(text)
                        .unwrap_or_else(|| self.unknown(text))
                })?;
                match self.index.lookup(name) {
                    Lookup::Found { key, .. } => Ok((key, address)),
                    Lookup::ModuleAbsent(module) => Err(Refusal::ModuleAbsent { module }),
                    Lookup::Unknown => Err(self.unknown(name)),
                }
            }
        }
    }

    /// For a target whose address is badly written: when the name before its `@` is that of
    /// a setting, the refusal names the address, not the name.
    pub(crate) fn address_refusal(&self, text: &str) -> Option<Refusal> {
        let name = crate::address::addressed_name(text)?;
        match self.index.lookup(name) {
            Lookup::Found { .. } => Some(Refusal::AddressInvalid),
            // The name is that of a module the project does not take: say so first.
            Lookup::ModuleAbsent(module) => Some(Refusal::ModuleAbsent { module }),
            Lookup::Unknown => None,
        }
    }

    /// The refusal of a name no setting has, with the names close to it; an address badly
    /// written proposes the names close to what comes before its `@`.
    pub(crate) fn unknown(&self, text: &str) -> Refusal {
        let name = crate::address::bare_name(text);
        Refusal::Unknown {
            suggestions: self.index.suggest(
                name,
                usize::try_from(self.own.suggestions).unwrap_or_default(),
                usize::try_from(self.own.suggestion_max_distance).unwrap_or_default(),
            ),
        }
    }

    /// The context an address gives `key`: refused when the setting has no value per such
    /// context, or when the context is not live.
    fn address_ctx(&self, key: SettingKey, address: Address) -> Result<Ctx, Refusal> {
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        let (wanted, not_per, unknown) = match address {
            Address::Common => return Ok(Ctx::Common),
            Address::Track(_) => (Scope::Track, Refusal::NotPerTrack, Refusal::UnknownTrack),
            Address::Output(_) => (Scope::Output, Refusal::NotPerOutput, Refusal::UnknownOutput),
            Address::User(_) => (Scope::User, Refusal::NotPerUser, Refusal::UnknownUser),
        };
        if scope != wanted {
            return Err(not_per);
        }
        self.context_of(address).ok_or(unknown)
    }

    /// Checks a value for `key`: its kind, its width, the caps of texts and lists, the
    /// profile a selector names, its bounds through the reflection, and, when `direct`, the
    /// limits of the device and the check of the set on the running values of the common
    /// context, the value posed (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8). Leaves the value in the
    /// canonical form of its kind.
    pub(crate) fn check_value(
        &mut self,
        key: SettingKey,
        value: &mut SettingValue,
        direct: bool,
    ) -> Result<(), Refusal> {
        let plan = self.check_plan(key, value, direct)?;
        let check = if direct {
            self.sets.get(plan.set).and_then(|state| state.decl.check)
        } else {
            None
        };
        self.check_in_reference(Ctx::Common, &plan, value, check)
    }

    /// Checks the value a command writes for `key`, before it is posed: what `check_value` checks
    /// for a direct write, except the check of the set. The judgment that follows the series is its
    /// one judge, on the resolved structure, as for every source: a value a stronger source masks
    /// is not judged, a value that waits for a reload counts.
    pub(crate) fn check_written(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        value: &mut SettingValue,
    ) -> Result<(), Refusal> {
        let plan = self.check_plan(key, value, true)?;
        self.check_in_reference(ctx, &plan, value, None)
    }

    /// Checks `value` in the reference of its set for `ctx`: its bounds through the
    /// reflection, and `check` when given.
    ///
    /// The value is swapped into the reference, checked there, and swapped back: a text or a
    /// list moves, nothing is copied nor freed. A setting per key and a color space, which
    /// hold no heap, are written and read back instead.
    fn check_in_reference(
        &mut self,
        ctx: Ctx,
        plan: &ValuePlan,
        value: &mut SettingValue,
        check: Option<SetCheckFn>,
    ) -> Result<(), Refusal> {
        self.catch_up_copy(ctx);
        let reference = self
            .reference_mut(plan.set, ctx)
            .ok_or(Refusal::WrongType {
                expected: plan.kind,
            })?;
        let (checked, former) = check_on_reference(reference, plan, value, check);
        if let Some(former) = former {
            release_into(former, &mut self.leaving);
        }
        checked
    }

    // ----- the dry run of a write: the verdict of the write, nothing posed ----------------
    //
    // A dry run of a write, and a command that writes a file of the author, check the set of a
    // value on the structure the write would resolve: the resolved values, those that wait for a
    // reload included, and, for each setting tried, the value its tried resolution gives, an `auto`
    // as a value; a common value in the common context and in each context that holds a copy of its
    // set, as the series judges it. One logic gives the verdict, `dry_values` then `dry_verdict`,
    // on two supports: the reference itself where the caller holds the registry to write
    // (`judge_tried`, through `check_posed`, the check of the judgment, the value tried moved in
    // and given back, nothing copied of the set nor allocated for scalars), a copy where it only
    // reads it (`judge_tried_on_copy`, for `try_write`); and the steps of a dry run are written
    // once, `dry_run_steps`, for both. The derived defaults of the set judged that read a setting
    // tried, or a default recomputed, are resolved again on the values tried, in the order of the
    // dependencies (`dry_derived`). What it does not play again, and leaves to the judgment of the
    // series: another line that would leave in place of the one written, and a derived default of
    // another set that reads the setting written (only the set of a setting tried is judged).

    /// The values the check of `set` in `ctx` is given, each to `pose`: every member whose
    /// resolved value differs from the running one, and, for a dry run, for each setting of
    /// `tried` the resolution puts in force at `posed`, the value it gives, which the check may
    /// take and give back (`DryValue::Tried`). For a dry run, first, each derived default of the
    /// set that reads a setting tried in force, or a default already recomputed, resolved again
    /// with its rule reading those values (`dry_derived`), in the order of the dependencies:
    /// the check sees the defaults the write would give, not the running ones. They are kept in
    /// `derived`, a buffer of the caller (empty when given; the caller releases its values), and
    /// posed before any value tried is taken; a rule's value not of its kind goes to `released`.
    fn dry_values(
        &self,
        (set, ctx): (usize, Ctx),
        mut tried: Option<(Position, &mut [(SettingKey, Resolved)])>,
        (derived, released): (&mut Vec<(SettingKey, SettingValue)>, &mut Vec<SettingValue>),
        pose: &mut dyn FnMut(SettingKey, DryValue<'_>),
    ) {
        let Some(state) = self.sets.get(set) else {
            return;
        };
        if let Some((posed, tried)) = tried.as_mut() {
            self.dry_derived(state, ctx, (*posed, tried), (&mut *derived, &mut *released));
            for (member, value) in derived.iter() {
                pose(*member, DryValue::Resolved(value));
            }
        }
        for &member in &state.members {
            if let Some((posed, tried)) = tried.as_mut()
                && let Some((_, after)) = tried.iter_mut().find(|(key, _)| *key == member)
                && same_place(after.position, *posed)
            {
                pose(member, DryValue::Tried(&mut after.value));
                continue;
            }
            // A setting tried that a stronger position masks keeps its resolved value, as any
            // other member: one that waits for a reload is posed, as the series reads it.
            if derived.iter().any(|(key, _)| *key == member) {
                continue;
            }
            let at_ctx = self.ctx_for(member, ctx);
            if let Some(resolved) = self.resolved_at(member, at_ctx)
                && self.running_at(member, at_ctx) != Some(&resolved.value)
            {
                pose(member, DryValue::Resolved(&resolved.value));
            }
        }
    }

    /// For a dry run, in the order of the dependencies (`derived_members`), each derived default
    /// of `state` whose rule reads (`reads_settings`, a family included) a setting of `tried` in
    /// force at `posed`, or a default already recomputed, its rule reading those values first
    /// (`TriedLookup`):
    /// - not itself tried: resolved again in `ctx` as the resolution resolves it (an `auto` at
    ///   any position, the rule's bounds, the limit of the device), and kept in `derived` only
    ///   when it differs from its resolved value, so that what reads it is not recomputed for
    ///   nothing;
    /// - tried as an `auto` in force at `posed`: its value tried computed again on the other
    ///   values tried, in place in `tried`, with the limit of the device, as `resolve_tried`
    ///   gives it.
    ///
    /// A member the setting tried reaches only through a derived default or a derived fact of
    /// another set is not followed: its rule reads that default or fact at its running value.
    ///
    /// A rule is user code, and may panic: nothing tried has been taken yet, nothing is posed
    /// in a reference, and the buffers the caller took out of the registry only lose their
    /// room (the values in `released` are dropped by the unwinding); the registry stays as a
    /// panic of a rule leaves it in any resolution. Nothing is allocated once `derived` has its
    /// room.
    fn dry_derived(
        &self,
        state: &crate::registry::SetState,
        ctx: Ctx,
        (posed, tried): (Position, &mut [(SettingKey, Resolved)]),
        (derived, released): (&mut Vec<(SettingKey, SettingValue)>, &mut Vec<SettingValue>),
    ) {
        for &member in &state.derived_members {
            let tried_at = tried.iter().position(|(key, _)| *key == member);
            if let Some(at) = tried_at
                && !tried.get(at).is_some_and(|(_, after)| {
                    matches!(after.position, Position::Direct { auto: true, .. })
                        && same_place(after.position, posed)
                })
            {
                continue;
            }
            let Some(info) = self.info(member) else {
                continue;
            };
            let moved = info.reads_settings.iter().any(|read| {
                tried
                    .iter()
                    .any(|(key, after)| key == read && same_place(after.position, posed))
                    || derived.iter().any(|(key, _)| key == read)
            });
            if !moved {
                continue;
            }
            let at_ctx = self.ctx_for(member, ctx);
            let lookup = TriedLookup {
                registry: self,
                ctx: at_ctx,
                posed,
                tried: &*tried,
                derived: &derived[..],
            };
            match tried_at {
                Some(at) => {
                    let (value, _) = self.derive_through(member, &lookup, &mut *released);
                    let (value, _) = match self.limit_of(member) {
                        Some(limit) => limit.clamp(value),
                        None => (value, false),
                    };
                    if let Some((_, after)) = tried.get_mut(at) {
                        let before = core::mem::replace(&mut after.value, value);
                        release_into(before, released);
                    }
                }
                None => {
                    let again = self.resolve_through(member, at_ctx, &lookup, &mut *released);
                    let unchanged = self
                        .resolved_at(member, at_ctx)
                        .is_some_and(|held| held.value == again.value);
                    if unchanged {
                        release_into(again.value, released);
                    } else {
                        derived.push((member, again.value));
                    }
                }
            }
        }
    }

    /// The check a dry run judges `set` by: none when the set has no check, or when no setting
    /// of `tried`, of `set`, is in force at `posed` (a value a stronger source masks, or the entry
    /// it replaces), and the set is not judged.
    fn dry_check(
        &self,
        set: usize,
        posed: Position,
        tried: &[(SettingKey, Resolved)],
    ) -> Option<crate::decl::SetCheck> {
        let check = self.sets.get(set).and_then(|state| state.decl.check)?;
        tried
            .iter()
            .any(|(key, after)| {
                same_place(after.position, posed)
                    && self.info(*key).is_some_and(|info| info.set == set)
            })
            .then_some(check)
    }

    /// The verdict of a dry run on what the check of `set` said: refused, by
    /// `setting.invalid_combination`, when the check refuses and names a setting tried in force,
    /// or names no setting of the set.
    fn dry_verdict(
        &self,
        set: usize,
        (posed, tried): (Position, &[(SettingKey, Resolved)]),
        refused: Option<CombinationError>,
    ) -> Result<(), Refusal> {
        let Some(error) = refused else {
            return Ok(());
        };
        let members = self
            .sets
            .get(set)
            .map_or(&[][..], |state| &state.members[..]);
        let names_tried = tried
            .iter()
            .any(|(key, after)| same_place(after.position, posed) && self.named_by(*key, &error));
        if names_tried || !members.iter().any(|&member| self.named_by(member, &error)) {
            Err(Refusal::InvalidCombination { error })
        } else {
            Ok(())
        }
    }

    /// The verdict of a dry run on `set` in `ctx`, in place: the check of the judgment
    /// (`check_posed`) on the structure `dry_values` gives. Nothing is judged when no setting
    /// of `tried` is in force at `posed`.
    fn judge_tried(
        &mut self,
        (set, ctx): (usize, Ctx),
        (posed, tried): (Position, &mut [(SettingKey, Resolved)]),
    ) -> Result<(), Refusal> {
        let Some(check) = self.dry_check(set, posed, tried) else {
            return Ok(());
        };
        let refused = self.check_posed((set, ctx), Some((posed, &mut *tried)), check);
        self.dry_verdict(set, (posed, tried), refused)
    }

    /// The verdict of a dry run on `set`, on `copy`, the copy of its reference that a caller
    /// that only reads the registry makes (`try_write`): the same values, the same verdict.
    fn judge_tried_on_copy(
        &self,
        (set, ctx): (usize, Ctx),
        (posed, tried): (Position, &mut [(SettingKey, Resolved)]),
        (copy, leaving): (
            &mut dyn crate::decl::SettingSetValue,
            &mut Vec<SettingValue>,
        ),
    ) -> Result<(), Refusal> {
        let Some(check) = self.dry_check(set, posed, tried) else {
            return Ok(());
        };
        // On copies this call makes and frees: the defaults recomputed in a buffer of its own.
        let mut derived = Vec::new();
        let mut released = Vec::new();
        self.dry_values(
            (set, ctx),
            Some((posed, &mut *tried)),
            (&mut derived, &mut released),
            &mut |key, value| {
                if let Some(info) = self.info(key) {
                    let written =
                        put_at(&mut *copy, info.field, info.key_slot, value.read(), leaving);
                    debug_assert!(written.is_ok(), "{RESOLVED_VALUE_FITS}");
                }
            },
        );
        for (_, value) in derived {
            release_into(value, leaving);
        }
        leaving.append(&mut released);
        let refused = checked_by(check, &*copy).err();
        self.dry_verdict(set, (posed, tried), refused)
    }

    /// Checks values a command writes to a file of the author, before the file is written, each as
    /// a dry run checks it, posed at `posed`: each value its kind, its width, its caps, the profile
    /// it names, its bounds and the limit of the device, in its canonical form; then each set with
    /// a check they touch judged once, in place, on the structure they would give together, an
    /// `auto` by the value its rule gives, in the common context and in each context that holds a
    /// copy of the set. Only what is judged is resolved: nothing for a value whose set has no
    /// check, nothing at all when no set has one. Without a place (a value of a profile, or of a
    /// platform that is not the one the program runs on), each value is checked alone, as its file
    /// reads it: the set is judged where the file is read. The setting refused, and why.
    #[cfg(feature = "author-files")]
    pub(crate) fn check_for_file(
        &mut self,
        posed: Option<Position>,
        entries: &mut [(SettingKey, EntryValue)],
    ) -> Result<(), (SettingKey, Refusal)> {
        for (key, entry) in entries.iter_mut() {
            let EntryValue::Value(value) = entry else {
                continue;
            };
            let checked = match posed {
                Some(_) => self.check_written(*key, Ctx::Common, value),
                None => self.check_value(*key, value, false),
            };
            checked.map_err(|refusal| (*key, refusal))?;
        }
        let Some(posed) = posed.filter(|_| self.judging.on) else {
            return Ok(());
        };
        // The values whose set has a check, by set: each set is then one run of the list.
        let mut judged: Vec<(usize, usize)> = entries
            .iter()
            .enumerate()
            .filter_map(|(at, (key, _))| {
                let set = self.info(*key)?.set;
                self.sets.get(set)?.decl.check.map(|_| (set, at))
            })
            .collect();
        judged.sort_unstable();
        // The values tried of a set, each with its entry, pushed together: a value and its entry
        // always pair.
        let mut tried: Vec<(SettingKey, Resolved)> = Vec::new();
        let mut aside: Vec<SetAside<'_>> = Vec::new();
        let mut released = core::mem::take(&mut self.leaving);
        let mut judgment = Ok(());
        for run in judged.chunk_by(|(set, _), (other, _)| set == other) {
            let Some(&(set, _)) = run.first() else {
                continue;
            };
            // Each value resolved once, in common.
            for &(_, at) in run {
                if let Some((key, entry)) = entries.get(at) {
                    let place = with_auto(posed, entry);
                    let after = self.resolve_tried(
                        *key,
                        Ctx::Common,
                        (place, candidate_of(entry)),
                        &mut released,
                    );
                    tried.push((*key, after));
                    aside.push((entry, None));
                }
            }
            let judged_run = judge_everywhere(
                &mut InPlace(self),
                (set, Ctx::Common, posed),
                (&mut tried, &mut aside),
                &mut released,
            );
            if let (Err(refusal), Some(&(first, _))) = (judged_run, tried.first()) {
                let key = self.refused_by(&tried, &refusal, first);
                judgment = Err((key, refusal));
            }
            for (_, after) in tried.drain(..) {
                release_into(after.value, &mut released);
            }
            aside.clear();
            if judgment.is_err() {
                break;
            }
        }
        // The judgments gave back to `released` itself: the registry left nothing aside.
        debug_assert!(
            self.leaving.is_empty(),
            "a judgment gives back to `released`"
        );
        self.leaving = released;
        judgment
    }

    /// The setting a refusal of the check of a set is said of: the first of `tried`, the values
    /// of that set, the check names, else `first`, the first of them.
    #[cfg(feature = "author-files")]
    fn refused_by(
        &self,
        tried: &[(SettingKey, Resolved)],
        refusal: &Refusal,
        first: SettingKey,
    ) -> SettingKey {
        let Refusal::InvalidCombination { error } = refusal else {
            return first;
        };
        tried
            .iter()
            .map(|(key, _)| *key)
            .find(|&key| self.named_by(key, error))
            .unwrap_or(first)
    }

    /// The contexts beside the common one where a common value of `set` is judged too, by the
    /// series (`note_judged`) as by a dry run: each live context of a scope whose fields the set
    /// holds, which keeps a copy of it. None for a set without such fields. Borrows nothing.
    fn copying_contexts(&self, set: usize) -> impl Iterator<Item = Ctx> + use<> {
        let scoped = self.sets.get(set).map(|state| state.scoped);
        [Scope::Track, Scope::Output, Scope::User]
            .map(|scope| {
                let copied = scoped
                    .zip(crate::registry::scope_rank(scope))
                    .and_then(|(scoped, rank)| scoped.get(rank).copied())
                    .unwrap_or(false);
                copied.then(|| self.contexts_of_scope(scope))
            })
            .into_iter()
            .flatten()
            .flatten()
    }

    /// The platform `name`, when it applies.
    #[cfg(feature = "author-files")]
    fn applying_platform(&self, name: NameKey) -> Option<&crate::registry::PlatformState> {
        self.applying
            .iter()
            .filter_map(|&at| self.platforms.get(at))
            .find(|state| state.name == name)
    }

    /// Where a value written to the file of `source` stands in the resolution, for
    /// `check_for_file`: the project, or the platform `platform` when it applies; `None` for a
    /// platform that does not apply, or that no file declares yet, whose values take no part.
    /// The files of the author alone are written by such a command.
    #[cfg(feature = "author-files")]
    pub(crate) fn posed_in(&self, source: Source, platform: Option<NameKey>) -> Option<Position> {
        if source != Source::Platform {
            return Some(Position::direct(source, false));
        }
        let state = self.applying_platform(platform?)?;
        Some(Position::Direct {
            source,
            addressed: false,
            platform: state.rank?,
            auto: false,
        })
    }

    // ----- the judgment of the sets with a check -----------------------------------------

    /// Notes that `key` took another value or position in `ctx`: its set, when it has a check, is
    /// judged before the pass ends. A common value reaches the copies the contexts hold of the set:
    /// they are judged too. Nothing when no set has a check.
    fn note_judged(&mut self, key: SettingKey, ctx: Ctx) {
        if !self.judging.on {
            return;
        }
        let Some(set) = self.info(key).map(|info| info.set) else {
            return;
        };
        if !self
            .sets
            .get(set)
            .is_some_and(|state| state.decl.check.is_some())
        {
            return;
        }
        self.judging.note(set, ctx);
        if ctx != Ctx::Common {
            return;
        }
        for context in self.copying_contexts(set) {
            self.judging.note(set, context);
        }
    }

    /// Notes every set with a check for a judgment in `ctx`: at the freeze, in the common
    /// context; at the birth of a context, those with fields of its scope.
    pub(crate) fn note_all_judged(&mut self, ctx: Ctx, scope: Option<Scope>) {
        if !self.judging.on {
            return;
        }
        for set in 0..self.sets.len() {
            let Some(state) = self
                .sets
                .get(set)
                .filter(|state| state.decl.check.is_some())
            else {
                continue;
            };
            let concerned = match scope {
                None => true,
                Some(scope) => crate::registry::scope_rank(scope)
                    .and_then(|rank| state.scoped.get(rank).copied())
                    .unwrap_or(false),
            };
            if concerned {
                self.judging.note(set, ctx);
            }
        }
    }

    /// One step of the judgment of the sets the pass touched: each is judged on its resolved
    /// structure, in the context where it holds; while its check refuses, one line leaves, and this
    /// step gives it, to be resolved again before the set is judged once more. `None` once every
    /// set touched passes, or is refused only for what no line mends (its defaults).
    pub(crate) fn judge_step(&mut self) -> Option<Removed> {
        while let Some(&(set, ctx)) = self.judging.pending.last() {
            if let Some(removed) = self.judge_set(set, ctx) {
                return Some(removed);
            }
            self.judging.pending.pop();
            self.judging.noted.remove(&(set, ctx));
        }
        None
    }

    /// Resolves again, out of a pass (the freeze, a birth), what the work list holds, in the order
    /// of the dependencies, the way `drain_work` does in a pass: each value that changes goes into
    /// its reference, notes its set for the judgment, and marks what it reaches. Nothing is
    /// published or waits: no context runs these values yet.
    pub(crate) fn resettle(&mut self) {
        while let Some(Reverse((_, number, ctx))) = self.work.pop() {
            let key = SettingKey(number);
            let mut leaving = core::mem::take(&mut self.leaving);
            let fresh = self.resolve(key, ctx, &mut leaving);
            self.leaving = leaving;
            let Some(held) = self.resolved_at_mut(key, ctx) else {
                continue;
            };
            held.queued = false;
            let value_changed = held.value != fresh.value;
            let moved = held.position != fresh.position;
            let source_changed = held.position.source() != fresh.position.source();
            if !value_changed && !moved && held.clamped == fresh.clamped {
                release_into(fresh.value, &mut self.leaving);
                continue;
            }
            let previous = core::mem::replace(&mut held.value, fresh.value);
            if value_changed {
                held.changes = held.changes.wrapping_add(1);
            }
            held.position = fresh.position;
            held.clamped = fresh.clamped;
            held.derived_clamped = fresh.derived_clamped;
            if value_changed || moved {
                self.note_judged(key, ctx);
            }
            if value_changed {
                self.settle_reference(key, ctx);
                self.mark_dependents(key, ctx);
            }
            if value_changed || source_changed {
                self.mark_profile_change(key, ctx, &previous);
            }
            release_into(previous, &mut self.leaving);
        }
    }

    /// The judgment of `set` in `ctx`: the line that leaves, when its check refuses and a
    /// line can leave.
    fn judge_set(&mut self, set: usize, ctx: Ctx) -> Option<Removed> {
        let check = self.sets.get(set)?.decl.check?;
        if !self.caught_up(ctx) {
            return None;
        }
        let Some(error) = self.check_posed((set, ctx), None, check) else {
            self.judging.mended(set, ctx);
            return None;
        };
        self.remove_one_line(set, ctx, error)
    }

    /// The sets no line mends at the end of a series, still refused and not said since they were
    /// last found right, each once; the list empties.
    pub(crate) fn next_unmended(&mut self) -> Option<(Ctx, &'static str)> {
        while let Some((set, ctx)) = self.judging.declared.pop() {
            if self.judging.said.contains(&(set, ctx)) {
                continue;
            }
            self.judging.said.push((set, ctx));
            if let Some(state) = self.sets.get(set) {
                return Some((ctx, state.decl.type_name));
            }
        }
        None
    }

    /// What is said of a set no line mends, in `ctx`, while the registry runs.
    fn unmended_message(&self, type_name: &str, ctx: Ctx) -> Box<str> {
        let mut message = format!(
            "{type_name}: its check refuses, and no line can leave: its defaults, or a fact its \
             rules read, are in cause"
        );
        if ctx != Ctx::Common {
            message.push_str("; refused in ");
            message.push_str(&self.context_text(ctx));
        }
        message.into_boxed_str()
    }

    /// The check of `set` on its resolved structure in `ctx`, all sources in place, or, for a
    /// dry run, on the structure `tried` would give (`dry_values`): the reference holds the
    /// running values; a value that waits for a reload, or a value tried, takes its place for
    /// the check, then goes back, in the buffer the judgment keeps: the set is not copied, a
    /// value resolved is (a text or a list allocates), and nothing is allocated for scalars
    /// once the buffer has its room. A value tried is moved in, not copied, and given back to
    /// `tried`. The refusal, if any.
    fn check_posed(
        &mut self,
        (set, ctx): (usize, Ctx),
        mut tried: Option<(Position, &mut [(SettingKey, Resolved)])>,
        check: crate::decl::SetCheck,
    ) -> Option<CombinationError> {
        let mut held = core::mem::take(&mut self.judging.held);
        held.clear();
        let mut derived = core::mem::take(&mut self.judging.derived);
        let mut released = core::mem::take(&mut self.leaving);
        let given = tried.as_mut().map(|(posed, tried)| (*posed, &mut **tried));
        self.dry_values(
            (set, ctx),
            given,
            (&mut derived, &mut released),
            &mut |key, value| {
                held.push((key, value.held()));
            },
        );
        // The defaults recomputed were copied into `held`: their buffer keeps its room.
        for (_, value) in derived.drain(..) {
            release_into(value, &mut released);
        }
        self.judging.derived = derived;
        self.leaving = released;
        // Posed in the reference, the values posed first in the buffer: a value that does not
        // go in stays after them, never taken back.
        let mut posed_count = 0;
        for at in 0..held.len() {
            let Some((key, value)) = held.get_mut(at) else {
                continue;
            };
            let key = *key;
            if self.put_in_reference(set, ctx, key, value) {
                held.swap(at, posed_count);
                posed_count += 1;
            }
        }
        let refused = self
            .reference(set, ctx)
            .and_then(|reference| checked_by(check, reference).err());
        // The reference takes its running values back, in the reverse order.
        for at in (0..posed_count).rev() {
            if let Some((key, value)) = held.get_mut(at) {
                let key = *key;
                let back = self.put_in_reference(set, ctx, key, value);
                debug_assert!(back, "a field held takes a value of its kind back");
            }
        }
        // A value tried goes back to `tried`, the empty value it left there dropped: only a
        // value resolved, a copy, is released.
        for (key, value) in held.drain(..) {
            let back = tried
                .as_mut()
                .and_then(|(_, tried)| tried.iter_mut().find(|(tried_key, _)| *tried_key == key));
            match back {
                Some((_, after)) => after.value = value,
                None => release_into(value, &mut self.leaving),
            }
        }
        self.judging.held = held;
        refused
    }

    /// Takes one line of `set` out, by the rule of the judgment: among the settings `error` names
    /// (all those of the set when it names none of them), those whose value comes from a line;
    /// first a line of the source that arrives, the last written; otherwise a line of the strongest
    /// source, the last written in it. A selector the change that arrives posed, whose profile
    /// gives one of them, is the cause: its line leaves before any other. None when no such line
    /// exists: the defaults alone are in cause, which the freeze says as a fault of the
    /// declaration.
    fn remove_one_line(
        &mut self,
        set: usize,
        ctx: Ctx,
        error: CombinationError,
    ) -> Option<Removed> {
        let members = self
            .sets
            .get(set)
            .map_or(&[][..], |state| &state.members[..]);
        let any_named = members.iter().any(|&key| self.named_by(key, &error));
        // A name that is none of the settings of the set is a fault of its declaration, which
        // the coverage says.
        let misnamed = error
            .settings
            .iter()
            .any(|named| !members.iter().any(|&key| self.names_setting(key, named)));
        if misnamed && !self.judging.misnamed.contains(&set) {
            self.judging.misnamed.push(set);
        }
        // The settings in cause: those named (all, when none is), and, from one to the next, those
        // the rule of a derived default in cause reads. Made on a refusal alone.
        let mut cause_keys: Vec<SettingKey> = members
            .iter()
            .copied()
            .filter(|&key| !any_named || self.named_by(key, &error))
            .collect();
        let mut at = 0;
        while let Some(&key) = cause_keys.get(at) {
            at += 1;
            let derived = self
                .resolved_at(key, self.ctx_for(key, ctx))
                .is_some_and(|held| follows_rule(held.position));
            let reads = match self.info(key).map(|info| &info.decl.default) {
                Some(DefaultRule::Derived { reads, .. }) if derived => *reads,
                _ => &[],
            };
            for name in reads {
                if let Lookup::Found { key: read, .. } = self.decl_index().lookup(name)
                    && !cause_keys.contains(&read)
                {
                    cause_keys.push(read);
                }
            }
        }
        // The selector that arrives, first; then the best line so far: its key, its context,
        // where it stands, and its rank.
        let mut cause: Option<(SettingKey, Ctx, Line)> = None;
        let mut best: Option<(SettingKey, Ctx, Line, LineRank)> = None;
        for &key in &cause_keys {
            let at_ctx = self.ctx_for(key, ctx);
            let Some(position) = self.resolved_at(key, at_ctx).map(|held| held.position) else {
                continue;
            };
            if cause.is_none()
                && let Position::Profile { selector, .. } = position
            {
                cause = self.arriving_selector(selector, at_ctx);
            }
            let Some((line, origin)) = self.line_of(key, at_ctx, position) else {
                continue;
            };
            let arriving = self.arrives(key, at_ctx, position);
            if self.judging.own_only && !arriving && !line.is_own() {
                continue;
            }
            let rank = LineRank {
                foreign: !arriving,
                strength: if arriving {
                    (0, 0)
                } else {
                    self.strength(position)
                },
                written: Reverse(origin.place()),
            };
            if best.as_ref().is_none_or(|(_, _, _, held)| rank < *held) {
                best = Some((key, at_ctx, line, rank));
            }
        }
        let (key, at_ctx, line, restore) = match (cause, best) {
            (Some((selector, at_ctx, line)), _) => (selector, at_ctx, line, true),
            (None, Some((key, at_ctx, line, rank))) => (key, at_ctx, line, !rank.foreign),
            // No line can leave: the values imposed on the settings in cause or on the members of
            // the set leave; with none, no line mends the set.
            (None, None) => {
                for &member in self
                    .sets
                    .get(set)
                    .map_or(&[][..], |state| &state.members[..])
                {
                    if !cause_keys.contains(&member) {
                        cause_keys.push(member);
                    }
                }
                if let Some(removed) = self.withdraw_imposition(set, ctx, &cause_keys, &error) {
                    return Some(removed);
                }
                if !self.judging.declared.contains(&(set, ctx)) {
                    self.judging.declared.push((set, ctx));
                }
                return None;
            }
        };
        let mut message = self.refusal_message(set, ctx, key, &error);
        // A common line refused in one context alone leaves everywhere: the refusal says where.
        if ctx != Ctx::Common && !line.is_own() {
            message.push_str("; refused in ");
            message.push_str(&self.context_text(ctx));
        }
        let (entry, path, layer, file) = self.take_line(key, at_ctx, line, restore)?;
        // A place only for a line of a file, the file it names.
        let at = if path.is_empty() {
            FilePosition::default()
        } else {
            entry.origin.place()
        };
        let refusal = FileError::of_entry(
            codes::INVALID_COMBINATION,
            at,
            message.into_boxed_str(),
            Some(key),
        );
        // A line of the file for all the projects that leaves is said on its row too, at a place
        // kept: it goes again if the line comes back.
        let all_projects_said = matches!(line, Line::AllProjects).then(|| {
            self.all_projects_errors.push(refusal.clone());
            self.all_projects_errors.len() - 1
        });
        self.judging.errors.push((path, layer, refusal));
        // In a series of values imposed, the line is kept: it comes back if the imposition itself
        // leaves.
        if self.judging.imposing {
            self.judging.withdrawn.push(Withdrawn {
                key,
                ctx: at_ctx,
                line,
                entry,
                file,
                said: self.judging.errors.len() - 1,
                all_projects_said,
            });
        } else if let EntryValue::Value(value) = entry.value {
            release_into(value, &mut self.leaving);
        }
        Some(Removed {
            key,
            ctx: at_ctx,
            everywhere: !line.is_own(),
        })
    }

    /// The values imposed on `keys` (the settings in cause and the members of `set`, judged in
    /// `judged`) leave, refused by the check of `set` when no line can leave: as if they had not
    /// been posed in this series, the values imposed before come back for those keys, or none, and
    /// every line kept since the series began comes back, whatever set it left for; the sets they
    /// touch are judged again with the impositions that stay. The refusal is a note of the series,
    /// each key with its value and what comes back. Runs on such a refusal alone.
    fn withdraw_imposition(
        &mut self,
        set: usize,
        judged: Ctx,
        keys: &[SettingKey],
        error: &CombinationError,
    ) -> Option<Removed> {
        let type_name = self.sets.get(set).map(|state| state.decl.type_name)?;
        // The setting the refusal is said of: the first whose value imposed leaves, else the
        // first that comes back; and what is said of each key.
        let mut withdrawn: Option<(SettingKey, Ctx)> = None;
        let mut came_back: Option<(SettingKey, Ctx)> = None;
        let mut released = Vec::new();
        let mut said = String::new();
        for &key in keys {
            let ctx = self.ctx_for(key, judged);
            // The key is sought first, without a mutable borrow: one imposed neither now nor
            // before says nothing and costs nothing.
            let held = self.context(ctx).is_some_and(|context| {
                context
                    .imposed
                    .binary_search_by_key(&key, |(held, _)| *held)
                    .is_ok()
                    || (context.before_kept
                        && context
                            .imposed_before
                            .binary_search_by_key(&key, |(held, _)| *held)
                            .is_ok())
            });
            if !held {
                continue;
            }
            if !said.is_empty() {
                said.push_str("; ");
            }
            said.push_str(self.name(key));
            let Some(context) = self.context_mut(ctx) else {
                continue;
            };
            // The former value of this imposition, taken: the next refusal takes none.
            let former = if context.before_kept {
                let before = &mut context.imposed_before;
                before
                    .binary_search_by_key(&key, |(held, _)| *held)
                    .ok()
                    .map(|at| before.remove(at).1)
            } else {
                None
            };
            // Writing in a string does not fail.
            let refused = match (
                context
                    .imposed
                    .binary_search_by_key(&key, |(held, _)| *held),
                former,
            ) {
                (Ok(at), Some(value)) => {
                    let _ = write!(
                        said,
                        " = {}, back to {value} imposed before",
                        context.imposed[at].1
                    );
                    Some(core::mem::replace(&mut context.imposed[at].1, value))
                }
                (Ok(at), None) => {
                    let refused = context.imposed.remove(at).1;
                    let _ = write!(said, " = {refused}, none imposed before");
                    Some(refused)
                }
                // A key the former imposition held and the new one no longer does comes back too.
                (Err(at), Some(value)) => {
                    let _ = write!(said, " released, back to {value} imposed before");
                    context.imposed.insert(at, (key, value));
                    None
                }
                // Sought above: it holds one, now or before.
                (Err(_), None) => continue,
            };
            match refused {
                Some(refused) => {
                    release_into(refused, &mut released);
                    withdrawn.get_or_insert((key, ctx));
                }
                None => {
                    came_back.get_or_insert((key, ctx));
                }
            }
            self.mark(key, ctx);
        }
        let (key, ctx) = withdrawn.or(came_back)?;
        for value in released {
            release_into(value, &mut self.leaving);
        }
        let members = self.sets.get(set).map(|state| state.members.clone())?;
        for &member in &members {
            self.mark(member, judged);
        }
        // Every line kept since the series began comes back, the last first, and what was said
        // of it goes: its refusal lies after those of the lines kept before it. The sets they
        // reach are judged again with the impositions that stay, which may take lines out
        // again. This ends: each withdrawal takes at least one value imposed out, or a value
        // imposed before, of which there are a finite number.
        while let Some(kept) = self.judging.withdrawn.pop() {
            // Only two kinds of refusals come in during a series of values imposed, the lines
            // that leave and the impositions that leave, and none is taken out but here: the
            // place kept is still that of its refusal.
            debug_assert!(
                self.judging
                    .errors
                    .get(kept.said)
                    .is_some_and(|(_, _, error)| error.key == Some(kept.key)),
                "the refusal of a line kept lies at its place"
            );
            if kept.said < self.judging.errors.len() {
                self.judging.errors.remove(kept.said);
            }
            // A line of the file for all the projects that comes back is no longer refused on its
            // row: the last kept first, so its place is still its own.
            if let Some(at) = kept.all_projects_said
                && at < self.all_projects_errors.len()
            {
                let removed = self.all_projects_errors.remove(at);
                debug_assert_eq!(
                    removed.key,
                    Some(kept.key),
                    "the refusal of a line of the file for all the projects lies at its place"
                );
            }
            let everywhere = !kept.line.is_own();
            self.put_line(kept.key, kept.ctx, kept.line, kept.entry, kept.file);
            if everywhere {
                self.mark_everywhere(kept.key);
            } else {
                self.mark(kept.key, kept.ctx);
            }
        }
        // Values imposed are no line of a file: they count as the session.
        self.judging.errors.push((
            Box::default(),
            FileLayer::Session,
            FileError::of_entry(
                codes::INVALID_COMBINATION,
                FilePosition::default(),
                format!(
                    "{type_name}: its check refuses the values imposed by its authority in {}: {}; \
                     they leave: {}",
                    self.context_text(ctx),
                    error.reason,
                    said
                )
                .into_boxed_str(),
                Some(key),
            ),
        ));
        Some(Removed {
            key,
            ctx,
            everywhere: false,
        })
    }

    /// The line of `selector`, read in `ctx`, when the change that arrives posed it: the cause
    /// of a refusal its profile brings.
    fn arriving_selector(&self, selector: SettingKey, ctx: Ctx) -> Option<(SettingKey, Ctx, Line)> {
        if !self.judging.arriving_keys.contains(&selector) {
            return None;
        }
        let at_ctx = self.ctx_for(selector, ctx);
        let position = self.resolved_at(selector, at_ctx)?.position;
        if !self.arrives(selector, at_ctx, position) {
            return None;
        }
        let (line, _) = self.line_of(selector, at_ctx, position)?;
        Some((selector, at_ctx, line))
    }

    /// How a context is named in a refusal.
    fn context_text(&self, ctx: Ctx) -> String {
        match self.context(ctx).map(|context| context.name) {
            Some(ContextName::Track(_, Some(name))) => format!("the world {name}"),
            Some(ContextName::Track(id, None)) => format!("the world {id}"),
            Some(ContextName::Output(name)) => format!("the output {name}"),
            Some(ContextName::User(id)) => format!("the user profile {id}"),
            None => String::from("the common values"),
        }
    }

    /// Whether `error` names `key`: by its name, or by the name of its declaration for a
    /// setting per key (`name.*`).
    fn named_by(&self, key: SettingKey, error: &CombinationError) -> bool {
        error
            .settings
            .iter()
            .any(|named| self.names_setting(key, named))
    }

    /// Whether `named` is the name of `key`, or that of its declaration for a setting per key.
    fn names_setting(&self, key: SettingKey, named: &str) -> bool {
        self.name(key) == named || self.info(key).is_some_and(|info| info.decl.name == named)
    }

    /// What a refusal says: the setting, the reason, and the others in cause with the source
    /// of each.
    fn refusal_message(
        &self,
        set: usize,
        ctx: Ctx,
        key: SettingKey,
        error: &CombinationError,
    ) -> String {
        let mut message = if self
            .info(key)
            .is_some_and(|info| info.decl.selects.is_some())
        {
            // A selector is no member of the set: the profile it chooses is the cause.
            format!(
                "{}: {} it chooses breaks the check of {}: {}",
                self.name(key),
                self.profile_text(key, ctx),
                self.sets
                    .get(set)
                    .map_or("its set", |state| state.decl.type_name),
                error.reason
            )
        } else {
            format!("{}: {}", self.name(key), error.reason)
        };
        let members = self
            .sets
            .get(set)
            .map_or(&[][..], |state| &state.members[..]);
        let mut first = true;
        for &other in members {
            if other == key || !self.named_by(other, error) {
                continue;
            }
            message.push_str(if first { "; in cause: " } else { ", " });
            first = false;
            message.push_str(self.name(other));
            match self
                .resolved_at(other, self.ctx_for(other, ctx))
                .map(|held| held.position)
            {
                Some(Position::Profile { selector, .. }) => {
                    message.push_str(" from ");
                    message.push_str(&self.profile_text(selector, ctx));
                }
                // A value no source gives.
                Some(Position::Imposed { .. }) => message.push_str(" imposed by its authority"),
                position => {
                    message.push_str(" from ");
                    message.push_str(
                        &position
                            .map_or(Source::Declared, |position| position.source())
                            .to_string(),
                    );
                }
            }
        }
        message
    }

    /// The profile the selector `selector` chooses in `ctx`, for a person.
    fn profile_text(&self, selector: SettingKey, ctx: Ctx) -> String {
        let at_ctx = self.ctx_for(selector, ctx);
        match (
            self.info(selector).and_then(|info| info.decl.selects),
            self.resolved_at(selector, at_ctx).map(|held| &held.value),
        ) {
            (Some(Selects::Group(_)), Some(SettingValue::Name(name))) => {
                format!("the profile {}", t3dd_collections::name_text(*name))
            }
            (Some(Selects::Free(name)), _) => format!("the free profile {name}"),
            _ => String::from("its profile"),
        }
    }

    /// The line that gives `key` its value at `position` in `ctx`, and where it was written;
    /// none for a value imposed, a default, or a value no line holds.
    fn line_of(
        &self,
        key: SettingKey,
        ctx: Ctx,
        position: Position,
    ) -> Option<(Line, ValueOrigin)> {
        let context = self.context(ctx);
        let found = match position {
            Position::Direct {
                source: Source::Session,
                addressed: true,
                ..
            } => (
                Line::SessionAimed,
                sorted_get(&context?.session, key)?.origin,
            ),
            Position::Direct {
                source: Source::Session,
                ..
            } => (
                Line::SessionCommon,
                self.session.get(key.index())?.as_ref()?.origin,
            ),
            Position::Direct {
                source: Source::User,
                addressed: true,
                ..
            } => (Line::UserOwn, context?.own.get(key)?.origin),
            Position::Direct {
                source: Source::User,
                ..
            } => (
                Line::UserCommon,
                self.user.get(key.index())?.as_ref()?.origin,
            ),
            Position::Direct {
                source: Source::Scene,
                ..
            } => (Line::Scene, context?.own.get(key)?.origin),
            Position::Direct {
                source: Source::Platform,
                platform,
                ..
            } => {
                let at = self.applying.iter().copied().find(|at| {
                    self.platforms.get(*at).and_then(|held| held.rank) == Some(platform)
                })?;
                (
                    Line::Platform(at),
                    self.platforms.get(at)?.snapshot.get(key)?.origin,
                )
            }
            Position::Direct {
                source: Source::Project,
                ..
            } => (Line::Project, self.project.get(key)?.origin),
            Position::Direct {
                source: Source::AllProjects,
                ..
            } => (Line::AllProjects, self.all_projects.get(key)?.origin),
            Position::Profile { selector, .. } => {
                let name = match self.info(selector)?.decl.selects? {
                    Selects::Group(_) => match self
                        .resolved_at(selector, self.ctx_for(selector, ctx))?
                        .value
                    {
                        SettingValue::Name(name) => Some(name),
                        _ => return None,
                    },
                    Selects::Free(_) => None,
                };
                let profile = match name {
                    Some(name) => self.book.find(selector, name),
                    None => self.book.free(selector),
                }?;
                (Line::Profile(selector, name), profile.get(key)?.origin)
            }
            _ => return None,
        };
        Some(found)
    }

    /// Whether the line of `key` at `position` in `ctx` is one of the source that arrives.
    fn arrives(&self, key: SettingKey, ctx: Ctx, position: Position) -> bool {
        let Some(arriving) = self.judging.arriving else {
            return false;
        };
        let place = |position: Position| match position {
            Position::Direct {
                source,
                addressed,
                platform,
                ..
            } => Some((source, addressed, platform)),
            _ => None,
        };
        let same = place(position).is_some_and(|here| place(arriving.position) == Some(here));
        let in_context = arriving.ctx == Ctx::Common || arriving.ctx == ctx;
        let posed = !arriving.keys_only || self.judging.arriving_keys.contains(&key);
        same && in_context && posed
    }

    /// The strength of `position`, the strongest first: its place in the walk of the
    /// resolution (`Place`), then, in one place, the last platform of the order of the project
    /// or the first free profile of the order of the book.
    fn strength(&self, position: Position) -> (u8, u16) {
        let profile_rank = |selector: SettingKey| {
            let order = &self.book.free_order;
            let at = order
                .iter()
                .position(|held| *held == selector)
                .unwrap_or(order.len());
            t3dd_base::saturated_u16(at)
        };
        let rank = match position {
            // The last platform of the order of the project is the strongest.
            Position::Direct {
                source: Source::Platform,
                platform,
                ..
            } => u16::MAX - platform,
            Position::Profile { selector, .. } => profile_rank(selector),
            _ => 0,
        };
        (place_of(position) as u8, rank)
    }

    /// Takes out the line of `key` in `ctx` that `line` says, and the path of its file. With
    /// `restore`, a line the change that arrives posed gives back the entry it replaced, when it
    /// replaced one.
    fn take_line(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        line: Line,
        restore: bool,
    ) -> Option<(SourceEntry, Box<str>, FileLayer, usize)> {
        // The path of the file of a line, only when it comes from a file: a line a command posed
        // has none.
        let path_of =
            |entry: &SourceEntry, origin: Option<&crate::source::FileOrigin>| -> Box<str> {
                match (entry.origin, origin) {
                    (ValueOrigin::File(_), Some(origin)) => origin.path.clone(),
                    _ => Box::default(),
                }
            };
        // A line of the session names the file of the import that posed it now, and no other.
        let imported = matches!(line, Line::SessionCommon)
            && self.judging.import_origin.is_some()
            && self.judging.arriving_keys.contains(&key);
        // The line is taken first, and only then its former entry, when it comes back (N4).
        let taken = match line {
            Line::SessionCommon => {
                let taken = self.session.get_mut(key.index())?.take()?;
                let path = if imported {
                    path_of(&taken, self.judging.import_origin.as_ref())
                } else {
                    Box::default()
                };
                (taken, path, FileLayer::Session, 0)
            }
            Line::SessionAimed => {
                let taken = sorted_pose(&mut self.context_mut(ctx)?.session, key, None)?;
                (taken, Box::default(), FileLayer::Session, 0)
            }
            Line::UserCommon => {
                let taken = self.user.get_mut(key.index())?.take()?;
                let path = path_of(&taken, self.user_origin.as_ref());
                (taken, path, FileLayer::User, 0)
            }
            Line::UserOwn | Line::Scene => {
                let context = self.context_mut(ctx)?;
                let layer = context.name.own_layer();
                let own = &mut context.own;
                let taken = sorted_pose(&mut own.values, key, None)?;
                let path = path_of(&taken, own.origin.as_ref());
                (taken, path, layer, 0)
            }
            Line::Platform(at) => {
                let platform = self.platforms.get_mut(at)?;
                let layer = FileLayer::Platform(platform.name);
                let snapshot = &mut platform.snapshot;
                let taken = sorted_pose(&mut snapshot.values, key, None)?;
                let path = path_of(&taken, snapshot.origin.as_ref());
                (taken, path, layer, 0)
            }
            Line::Project => {
                let taken = sorted_pose(&mut self.project.values, key, None)?;
                let path = path_of(&taken, self.project.origin.as_ref());
                (taken, path, FileLayer::Project, 0)
            }
            Line::AllProjects => {
                let taken = sorted_pose(&mut self.all_projects.values, key, None)?;
                let path = path_of(&taken, self.all_projects.origin.as_ref());
                (taken, path, FileLayer::AllProjects, 0)
            }
            // A value of a profile names the file of its profile, and its layer.
            Line::Profile(selector, name) => {
                let profile = self.book.profile_mut(selector, name)?;
                let taken = profile.take(key)?;
                let (path, layer) =
                    crate::registry::profiles::profile_file(&profile.files, taken.file);
                (
                    SourceEntry {
                        value: taken.value,
                        origin: taken.origin,
                    },
                    path,
                    layer,
                    taken.file,
                )
            }
        };
        // The entry the change replaced comes back in its place; a profile holds none.
        if restore && let Some(former) = self.take_stashed(key) {
            if matches!(line, Line::Profile(..)) {
                if let EntryValue::Value(value) = former.value {
                    release_into(value, &mut self.leaving);
                }
            } else {
                self.put_line(key, ctx, line, former, 0);
            }
        }
        Some(taken)
    }

    /// Puts back the line `line` of `key` in `ctx`, taken out for an imposition that left; `file`
    /// is the file of a value of a profile.
    fn put_line(&mut self, key: SettingKey, ctx: Ctx, line: Line, entry: SourceEntry, file: usize) {
        let former = match line {
            Line::SessionCommon => self
                .session
                .get_mut(key.index())
                .and_then(|slot| slot.replace(entry)),
            Line::SessionAimed => self
                .context_mut(ctx)
                .and_then(|context| sorted_pose(&mut context.session, key, Some(entry))),
            Line::UserCommon => self
                .user
                .get_mut(key.index())
                .and_then(|slot| slot.replace(entry)),
            Line::UserOwn | Line::Scene => self
                .context_mut(ctx)
                .and_then(|context| sorted_pose(&mut context.own.values, key, Some(entry))),
            Line::Platform(at) => self
                .platforms
                .get_mut(at)
                .and_then(|held| sorted_pose(&mut held.snapshot.values, key, Some(entry))),
            Line::Project => sorted_pose(&mut self.project.values, key, Some(entry)),
            Line::AllProjects => sorted_pose(&mut self.all_projects.values, key, Some(entry)),
            Line::Profile(selector, name) => {
                if let Some(profile) = self.book.profile_mut(selector, name) {
                    profile.put(
                        key,
                        crate::registry::profiles::ProfileEntry {
                            value: entry.value,
                            origin: entry.origin,
                            file,
                        },
                    );
                }
                None
            }
        };
        if let Some(SourceEntry {
            value: EntryValue::Value(value),
            ..
        }) = former
        {
            release_into(value, &mut self.leaving);
        }
    }

    /// The entry the change that arrives replaced for `key`, taken back; none when it posed a
    /// new one. The key is no longer one the change posed.
    fn take_stashed(&mut self, key: SettingKey) -> Option<SourceEntry> {
        let posed = self
            .judging
            .arriving_keys
            .iter()
            .position(|held| *held == key)?;
        self.judging.arriving_keys.swap_remove(posed);
        let at = self
            .judging
            .stash
            .iter()
            .position(|(held, _)| *held == key)?;
        Some(self.judging.stash.swap_remove(at).1)
    }

    /// A copy of the running values of the set of rank `set`, for a check that writes in it
    /// (the coverage of the declarations).
    pub(crate) fn set_copy(&self, set: usize) -> Option<Box<dyn crate::decl::SettingSetValue>> {
        self.sets.get(set).map(|state| state.reference.clone_set())
    }

    /// The sets whose check, refusing, named a setting they do not hold: a fault of their
    /// declaration.
    pub(crate) fn misnamed_checks(
        &self,
    ) -> impl Iterator<Item = &'static crate::decl::SettingSetDecl> + '_ {
        self.judging
            .misnamed
            .iter()
            .filter_map(|&set| self.sets.get(set).map(|state| state.decl))
    }

    /// Takes the refusals of the judgment that no answer took (a write, a clear, facts): each
    /// a note of the batch, with its file and its place.
    fn note_judged_refusals(&mut self, out: &mut VersionOut) {
        for (path, _, error) in self.judging.errors.drain(..) {
            out.notes
                .push(crate::registry::types::line_refusal_note(&path, &error));
        }
    }

    /// The source whose lines a swap of `layer` brings, in `ctx`: its own lines leave first.
    /// None for a file of profiles (its values are lines of the profiles, judged when chosen)
    /// and for a platform out of the order of the project (it gives nothing).
    fn arriving_of(&self, layer: FileLayer, ctx: Ctx) -> Option<Arriving> {
        let common = |source, keys_only| Arriving {
            position: Position::direct(source, false),
            ctx: Ctx::Common,
            keys_only,
        };
        match layer {
            FileLayer::AllProjects => Some(common(Source::AllProjects, false)),
            FileLayer::Project => Some(common(Source::Project, false)),
            FileLayer::User => Some(common(Source::User, false)),
            FileLayer::Session => Some(common(Source::Session, true)),
            FileLayer::Platform(name) => {
                let rank = self
                    .platforms
                    .iter()
                    .find(|held| held.name == name)
                    .and_then(|held| held.rank)?;
                Some(Arriving {
                    position: Position::Direct {
                        source: Source::Platform,
                        addressed: false,
                        platform: rank,
                        auto: false,
                    },
                    ctx: Ctx::Common,
                    keys_only: false,
                })
            }
            FileLayer::Scene(_) => Some(Arriving {
                position: Position::direct(Source::Scene, false),
                ctx,
                keys_only: false,
            }),
            FileLayer::UserProfile(_) => Some(Arriving {
                position: Position::direct(Source::User, true),
                ctx,
                keys_only: false,
            }),
            FileLayer::EngineProfiles | FileLayer::ProjectProfiles => None,
        }
    }

    /// Puts `value` in the field of `key` in the reference of `set` for `ctx`, the former
    /// value left in `value`: whether it went in.
    fn put_in_reference(
        &mut self,
        set: usize,
        ctx: Ctx,
        key: SettingKey,
        value: &mut SettingValue,
    ) -> bool {
        let Some((field, slot)) = self.info(key).map(|info| (info.field, info.key_slot)) else {
            return false;
        };
        let Some(reference) = self.reference_mut(set, ctx) else {
            return false;
        };
        match slot {
            None => reference.swap(field, value).is_ok(),
            // A setting per key holds a scalar: read and written, nothing is copied.
            Some(_) => {
                let former = read_at(reference, field, slot);
                let written = write_at(reference, field, slot, value).is_ok();
                if written {
                    *value = former;
                }
                written
            }
        }
    }

    /// The checks of a value that need no reference: its kind and width, the caps of texts
    /// and lists, and, for a direct write, the profile a selector names and the limits of the
    /// device. Gives what the check on the reference needs.
    fn check_plan(
        &self,
        key: SettingKey,
        value: &SettingValue,
        direct: bool,
    ) -> Result<ValuePlan, Refusal> {
        let Some(info) = self.info(key) else {
            return Err(Refusal::Unknown {
                suggestions: Default::default(),
            });
        };
        let plan = ValuePlan {
            kind: info.kind,
            leaf: info.leaf,
            set: info.set,
            field: info.field,
            key_slot: info.key_slot,
            path: info.path,
        };
        let selects = info.decl.selects;
        let kind = plan.kind;
        kind.check(value).map_err(|refusal| match refusal {
            KindRefusal::WrongType => Refusal::WrongType { expected: kind },
            KindRefusal::NotInChoices => Refusal::NotInChoices,
            KindRefusal::OutOfWidth(range) => Refusal::OutOfRange {
                admitted: Admitted::Range(range),
            },
        })?;
        self.check_caps(value)?;
        // A file may choose a profile another file brings: only a command is refused a
        // profile that does not exist yet.
        if direct
            && let (Some(Selects::Group(_)), SettingValue::Name(name)) = (selects, value)
            && self.book.find(key, *name).is_none()
        {
            return Err(Refusal::ProfileUnknown);
        }
        if direct
            && let Some(limit) = self.limit_of(key)
            && let Some((_, origin)) = limit.crossed(value)
        {
            // What the setting admits here: its limits, and its declared bounds where the
            // device gives none.
            let (least, greatest) = declared_bounds(info.leaf.range);
            let side = |side: &LimitSide, declared| {
                side.as_ref().map(|(value, _)| value.clone()).or(declared)
            };
            return Err(Refusal::BeyondDeviceLimit {
                min: side(&limit.min, least),
                max: side(&limit.max, greatest),
                origin: origin.clone(),
                value: value.clone(),
            });
        }
        Ok(plan)
    }

    /// The caps of every text and list: `setting.max_text_bytes`, `setting.max_list_items`.
    fn check_caps(&self, value: &SettingValue) -> Result<(), Refusal> {
        let max_text = self.own.max_text_bytes;
        let max_items = self.own.max_list_items;
        let text_fits = |text: &str| u32::try_from(text.len()).is_ok_and(|len| len <= max_text);
        match value {
            SettingValue::Text(text) if !text_fits(text) => {
                Err(Refusal::TextTooLong { max: max_text })
            }
            SettingValue::List(items) => {
                if u32::try_from(items.len()).is_ok_and(|len| len <= max_items) {
                    items.iter().try_for_each(|item| self.check_caps(item))
                } else {
                    Err(Refusal::ListTooLong { max: max_items })
                }
            }
            _ => Ok(()),
        }
    }

    /// What the other settings of the set of `key` do to it in `ctx`, `value` being its
    /// effective value (REG-14, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): the setting whose
    /// value outweighs it, and those whose value it outweighs, by the rule its set declares
    /// (`SettingSetDecl::outweighs`). Read on the reference of the set for `ctx`, what the
    /// consumers read, `value` posed in a copy of the set only when it differs from the value
    /// there (a dry run, a value that waits for a reload: the copy is then made whether the
    /// setting takes part in a pair or not, the rule saying it only on the values). A pair the
    /// declaration does not admit (two scopes, a setting per key) is set aside. A read of the
    /// commands, never of a frame: nothing is allocated for a set without a rule or a setting
    /// per key; with a rule and the value in place, no list when nothing is outweighed.
    pub(crate) fn outweighing(
        &self,
        key: SettingKey,
        ctx: Ctx,
        value: &SettingValue,
    ) -> Outweighing {
        // The rule first: a set without one, almost every set, looks up nothing more.
        let Some((info, state, rule)) = self.outweighs_rule(key) else {
            return Outweighing::default();
        };
        let Some(reference) = self.reference(info.set, ctx) else {
            return Outweighing::default();
        };
        let derived = self.derived_after(state, ctx, &[(key, value)]);
        let fields = core::iter::once((info.field, value)).chain(self.derived_fields(&derived));
        let mut copied = None;
        let Some(set) = posed_set(reference, fields, &mut copied) else {
            return Outweighing::default();
        };
        outweighing_on(info, state, rule, set)
    }

    /// The derived defaults of `state` that the values `posed` move, each resolved again with
    /// its rule reading them, as a dry run gives them (`dry_derived`): the pair a value takes
    /// part in is read with the defaults the write would give, never the running ones. Empty,
    /// allocating nothing, for a set without a derived default, almost every set.
    fn derived_after(
        &self,
        state: &crate::registry::SetState,
        ctx: Ctx,
        posed: &[(SettingKey, &SettingValue)],
    ) -> Vec<(SettingKey, SettingValue)> {
        let mut derived = Vec::new();
        if state.derived_members.is_empty() {
            return derived;
        }
        // The values posed stand at one place of their own: none of them an `auto`.
        let place = Position::direct(Source::Session, false);
        let mut tried: Vec<(SettingKey, Resolved)> = posed
            .iter()
            .map(|&(key, value)| (key, Resolved::new(value.clone(), place)))
            .collect();
        // A read of the commands: what the rules let go is dropped here.
        let mut released = Vec::new();
        self.dry_derived(
            state,
            ctx,
            (place, &mut tried),
            (&mut derived, &mut released),
        );
        derived
    }

    /// The fields of the defaults `derived` recomputed, with their values; a setting per key
    /// left out, as a pair never holds one.
    fn derived_fields<'v>(
        &'v self,
        derived: &'v [(SettingKey, SettingValue)],
    ) -> impl Iterator<Item = (FieldIndex, &'v SettingValue)> + Clone + 'v {
        derived.iter().filter_map(|(key, value)| {
            let info = self.info(*key).filter(|info| info.key_slot.is_none())?;
            Some((info.field, value))
        })
    }

    /// What the other settings of its set do to each value of `posed` in `ctx`, in the order of
    /// `posed`, the values of one set standing together (a write of several values of a file of
    /// the author, `001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`): the values are grouped by set once,
    /// each set with a rule posed in one copy, and each value judged on it as
    /// [`Self::outweighing`] judges one. `posed` names each setting once.
    pub(crate) fn outweighing_together(
        &self,
        ctx: Ctx,
        posed: &[(SettingKey, &SettingValue)],
    ) -> Vec<Outweighing> {
        let mut out: Vec<Outweighing> = core::iter::repeat_with(Outweighing::default)
            .take(posed.len())
            .collect();
        // The values whose set has a rule, grouped by set: one sort, never a search per value.
        // Each with its declaration, its set and its rule, looked up once.
        let mut ruled: Vec<(usize, usize, Ruled<'_>)> = posed
            .iter()
            .enumerate()
            .filter_map(|(at, (key, _))| {
                let ruled = self.outweighs_rule(*key)?;
                Some((ruled.0.set, at, ruled))
            })
            .collect();
        ruled.sort_unstable_by_key(|&(set, at, _)| (set, at));
        for group in ruled.chunk_by(|a, b| a.0 == b.0) {
            let Some(&(set_rank, _, (_, state, _))) = group.first() else {
                continue;
            };
            let Some(reference) = self.reference(set_rank, ctx) else {
                continue;
            };
            let group_posed: Vec<(SettingKey, &SettingValue)> = group
                .iter()
                .filter_map(|&(_, at, _)| posed.get(at).copied())
                .collect();
            let derived = self.derived_after(state, ctx, &group_posed);
            let fields = group
                .iter()
                .filter_map(|&(_, at, (info, _, _))| {
                    posed.get(at).map(|(_, value)| (info.field, *value))
                })
                .chain(self.derived_fields(&derived));
            let mut copied = None;
            let Some(set) = posed_set(reference, fields, &mut copied) else {
                continue;
            };
            for &(_, at, (info, state, rule)) in group {
                if let Some(slot) = out.get_mut(at) {
                    *slot = outweighing_on(info, state, rule, set);
                }
            }
        }
        out
    }

    /// The declaration of `key`, its set and the rule of what outweighs what in it; none for a
    /// set without a rule, almost every set, or a setting per key.
    fn outweighs_rule(&self, key: SettingKey) -> Option<Ruled<'_>> {
        let info = self.info(key).filter(|info| info.key_slot.is_none())?;
        let state = self.sets.get(info.set)?;
        Some((info, state, state.decl.outweighs?))
    }

    /// The reference of `set` for `ctx`, to read: that of the context for a set with fields
    /// of its scope, the common one otherwise.
    fn reference(
        &self,
        set: usize,
        ctx: Ctx,
    ) -> Option<&(dyn crate::decl::SettingSetValue + 'static)> {
        if let Some((_, reference)) = self
            .context(ctx)
            .and_then(|context| context.references.iter().find(|(held, _)| *held == set))
        {
            return Some(&**reference);
        }
        self.sets.get(set).map(|state| &*state.reference)
    }

    /// The reference of `set` for `ctx`: that of the context for a set with fields of its
    /// scope, the common one otherwise.
    fn reference_mut(
        &mut self,
        set: usize,
        ctx: Ctx,
    ) -> Option<&mut (dyn crate::decl::SettingSetValue + 'static)> {
        let in_context = self
            .context(ctx)
            .is_some_and(|context| context.references.iter().any(|(held, _)| *held == set));
        if in_context {
            return self
                .context_mut(ctx)?
                .references
                .iter_mut()
                .find(|(held, _)| *held == set)
                .map(|(_, reference)| &mut **reference);
        }
        self.sets.get_mut(set).map(|state| &mut *state.reference)
    }

    /// A write: its target, its value and what it read back. Whatever leaves it, a name, a
    /// value refused, the former values, goes to be freed off the frame.
    fn apply_write(
        &mut self,
        request: WriteRequest,
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) -> Result<WriteOutcome, Refusal> {
        let WriteRequest {
            target,
            mut value,
            source,
            dry_run,
        } = request;
        let written = self.write_entry(
            &target,
            &mut value,
            (source, dry_run),
            invocation,
            subscribed,
            out,
        );
        // Taken by the write, the value is `auto`, which holds nothing.
        if let EntryValue::Value(value) = value {
            release_into(value, &mut out.released_values);
        }
        if let SettingTarget::Name(name) = target {
            release_into(SettingValue::Text(name), &mut out.released_values);
        }
        written
    }

    /// The verdict of a write and what it would read back, with nothing posed and no number taken:
    /// what a dry run answers (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8). The same admission and the same
    /// checks as the write itself; the check of its set is made on the structure the write would
    /// resolve (the resolved values, those that wait for a reload included, and the value written
    /// where the resolution puts it, an `auto` by the value its rule gives), here on copies of the
    /// set this call makes and frees: in its context, and, for a common value, in each context that
    /// holds a copy of the set, as the series judges it. A value a stronger source masks is not
    /// judged: it is done, and masked.
    ///
    /// The same verdict as the write: admitted or refused alike, with the same code,
    /// `setting.invalid_combination`. The form of a refusal differs: the write answers the
    /// judgment of its series (`Refusal::Judged`, the lines that left), a dry run the error of
    /// the check (`Refusal::InvalidCombination`), since nothing left. The derived defaults of
    /// the set judged that read the setting written are resolved again on it, in the order of
    /// the dependencies. What it does not play again, and the judgment of the series alone
    /// decides: another line that would leave in place of the one written, and a derived default
    /// of another set that reads the setting written.
    pub fn try_write(&self, request: &WriteRequest) -> Result<WriteOutcome, Refusal> {
        let (key, ctx, set) = self.admit_write(&request.target, &request.value, request.source)?;
        let mut value = request.value.clone();
        let mut released = Vec::new();
        let mut support = OnCopies {
            registry: self,
            copy: None,
        };
        let after = dry_run_steps(
            &mut support,
            (key, ctx, set),
            (request.source, &mut value),
            &mut released,
        )?;
        Ok(self.tried((key, ctx, set), request.source, after, &mut released))
    }

    /// A copy of the reference of `set` for `ctx`, as the reference reads it: with the common
    /// values the pass listed since the context caught up. The former values go to `leaving`.
    /// None when the set has no reference there.
    fn reference_caught_up(
        &self,
        set: usize,
        ctx: Ctx,
        leaving: &mut Vec<SettingValue>,
    ) -> Option<Box<dyn crate::decl::SettingSetValue>> {
        let mut copy = self.reference(set, ctx)?.clone_set();
        let scope = match ctx {
            Ctx::Track(_) => Some(Scope::Track),
            Ctx::Output(_) => Some(Scope::Output),
            Ctx::User(_) => Some(Scope::User),
            Ctx::Common => None,
        };
        let since = self
            .context(ctx)
            .filter(|context| context.references.iter().any(|(held, _)| *held == set))
            .and_then(|context| self.touched.get(context.caught..))
            .filter(|since| !since.is_empty());
        if let (Some(scope), Some(since)) = (scope, since) {
            let mut copies = [(set, copy)];
            catch_up(
                &mut copies,
                scope,
                (since, &self.settings, &self.pending, &self.common),
                leaving,
            );
            let [(_, caught)] = copies;
            copy = caught;
        }
        Some(copy)
    }

    /// The settings `request` would remove an entry of, nothing removed, each with the address
    /// its states are read back at: its own for a name; the common one, which reads every
    /// context, for a prefix or every entry (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`). A
    /// command's read, before the clear: never on the path of a frame.
    pub(crate) fn cleared_keys(&self, request: &ClearRequest) -> Vec<(SettingKey, Address)> {
        match &request.what {
            ClearWhat::One(target) => self
                .target_key(target)
                .ok()
                .filter(|&(key, address)| {
                    self.address_ctx(key, address)
                        .is_ok_and(|ctx| self.has_entry(key, ctx, request.source))
                })
                .into_iter()
                .collect(),
            // Each place that holds an entry, by its own address: an entry held on one track
            // alone is judged on the row of that track, never on the common row.
            ClearWhat::Prefix(_) | ClearWhat::All => self
                .keys_reached(&request.what)
                .flat_map(|key| {
                    self.contexts_holding(key, request.source)
                        .filter_map(move |ctx| Some((key, self.address_of(ctx)?)))
                })
                .collect(),
        }
    }

    /// The address that names the place `ctx`; none for a context that is gone.
    pub(crate) fn address_of(&self, ctx: Ctx) -> Option<Address> {
        if ctx == Ctx::Common {
            return Some(Address::Common);
        }
        Some(match self.context(ctx)?.name {
            ContextName::Track(id, _) => Address::Track(crate::address::TrackName::Id(id)),
            ContextName::Output(name) => Address::Output(name),
            ContextName::User(id) => Address::User(id),
        })
    }

    /// The settings a clear by a prefix, or of every entry, reaches; every setting for a name,
    /// which its caller resolves on its own.
    fn keys_reached<'a>(&'a self, what: &'a ClearWhat) -> impl Iterator<Item = SettingKey> + 'a {
        let prefix = match what {
            ClearWhat::Prefix(prefix) => Some(&**prefix),
            ClearWhat::One(_) | ClearWhat::All => None,
        };
        (0..self.settings.len())
            .filter_map(crate::registry::key_at)
            .filter(move |key| prefix.is_none_or(|prefix| self.name(*key).starts_with(prefix)))
    }

    /// The verdict of a clear, with nothing removed: the count of entries it would remove.
    /// The same admission as the clear itself.
    pub fn try_clear(&self, request: &ClearRequest) -> Result<ClearOutcome, Refusal> {
        check_clear_source(request.source)?;
        let removed = match &request.what {
            ClearWhat::One(target) => {
                let (key, address) = self.target_key(target)?;
                let ctx = self.address_ctx(key, address)?;
                u32::from(self.has_entry(key, ctx, request.source))
            }
            ClearWhat::Prefix(_) | ClearWhat::All => self
                .keys_reached(&request.what)
                .map(|key| self.entries_everywhere(key, request.source))
                .sum(),
        };
        Ok(ClearOutcome {
            removed,
            refused: Vec::new(),
        })
    }

    /// What a write of `value` to `target` in `source` may do, before its value is checked:
    /// its setting, its context and its set, or the refusal of its name, its source, its
    /// writer, its address, an authority that imposes it, the build that fixes it, or an
    /// `auto` without a rule.
    fn admit_write(
        &self,
        target: &SettingTarget,
        value: &EntryValue,
        source: Source,
    ) -> Result<(SettingKey, Ctx, usize), Refusal> {
        let (key, address) = self.target_key(target)?;
        let info = self.info(key).ok_or(Refusal::Unknown {
            suggestions: Default::default(),
        })?;
        let decl = info.decl;
        let (kind, set) = (info.kind, info.set);
        // Fixed by the build, it has no source: the refusal says how to change it instead.
        if let TakesEffect::Build { .. } = decl.takes_effect {
            return Err(Refusal::BuildTime);
        }
        if !matches!(source, Source::Session | Source::User) || !decl.sources.contains(source) {
            return Err(Refusal::SourceNotAllowed {
                allowed: decl.sources,
            });
        }
        if crate::registry::build::is_shipped(self.profile) && decl.writer == Writer::Author {
            return Err(Refusal::NotWritableByPlayer);
        }
        let ctx = self.address_ctx(key, address)?;
        if source == Source::User && matches!(ctx, Ctx::Track(_) | Ctx::Output(_)) {
            return Err(Refusal::SourceNotAllowed {
                allowed: decl.sources,
            });
        }
        if let Some(context) = self.context(ctx)
            && let Some(authority) = context.authority
            && decl.simulation
            && sorted_get(&context.imposed, key).is_some()
        {
            return Err(Refusal::ImposedByAuthority { authority });
        }
        if matches!(value, EntryValue::Auto) && !decl.default.is_derived() {
            return Err(Refusal::WrongType { expected: kind });
        }
        Ok((key, ctx, set))
    }

    /// What a write would read back, nothing posed: `after`, its tried resolution (made once,
    /// by the caller, for its check too), against the value in place.
    fn tried(
        &self,
        (key, ctx, set): (SettingKey, Ctx, usize),
        source: Source,
        after: Resolved,
        released: &mut Vec<SettingValue>,
    ) -> WriteOutcome {
        let written = Position::direct(source, ctx != Ctx::Common);
        let now = self.resolved_at(key, ctx);
        let changed = now.is_none_or(|held| held.value != after.value);
        // What would wait after the write, as `settle_running` decides it: a changed value
        // waits for its target, from the value that runs; a value back to the running one
        // ends its wait.
        let waits = if changed {
            let held = self
                .pending
                .iter()
                .find(|pending| pending.key == key && pending.ctx == ctx);
            let target = self.effect_for(key, ctx, Some(after.position));
            match wait_after(target, held, &after.value) {
                WaitAfter::Runs | WaitAfter::Ends | WaitAfter::Back => Some(None),
                WaitAfter::Keeps(target) => Some(held.map(|held| (target, held.running.clone()))),
                WaitAfter::Begins(target) => now.map(|now| Some((target, now.value.clone()))),
            }
        } else {
            now.is_some_and(|now| self.leaves_wait(key, ctx, (now.position, after.position)))
                .then_some(None)
        };
        let mut outcome = self.outcome((key, ctx, set), written, changed, after, source);
        if let Some(waits) = waits {
            let (pending, running) = waits.unzip();
            outcome.pending = pending;
            if let Some(former) = core::mem::replace(&mut outcome.running, running) {
                release_into(former, released);
            }
        }
        outcome.dry_run = true;
        outcome
    }

    /// Resolves `key` in `ctx` as it would be with `value` posed at `position`: the entry it
    /// replaces is passed over, nothing in the registry changes.
    fn resolve_tried(
        &self,
        key: SettingKey,
        ctx: Ctx,
        (position, tried): (Position, CandidateRef<'_>),
        released: &mut Vec<SettingValue>,
    ) -> Resolved {
        let rank = self.strength(position);
        let mut tried = Some(tried);
        let mut found: Option<(Position, SettingValue, bool)> = None;
        // The value a candidate gives, when the resolution takes it.
        let take = |at: Position, candidate: CandidateRef<'_>, released: &mut Vec<SettingValue>| {
            if !self.admits(key, at, &candidate) {
                return None;
            }
            Some(match candidate {
                CandidateRef::Value(value, _) => (at, value.clone(), false),
                CandidateRef::Auto(_) | CandidateRef::Default => {
                    let (value, derived_clamped) = self.derive(key, ctx, released);
                    (at, value, derived_clamped)
                }
            })
        };
        self.visit_candidates(key, ctx, &mut |at, candidate| {
            let here = self.strength(at);
            if here >= rank
                && let Some(value) = tried.take()
            {
                found = take(position, value, released);
                if found.is_some() {
                    return true;
                }
                if here == rank {
                    // The entry the write replaces.
                    return false;
                }
            }
            found = take(at, candidate, released);
            found.is_some()
        });
        if found.is_none()
            && let Some(value) = tried
        {
            found = take(position, value, released);
        }
        let (position, value, derived_clamped) = found.unwrap_or((
            Position::Default { derived: false },
            SettingValue::Empty,
            false,
        ));
        let (value, clamped) = match self.limit_of(key) {
            Some(limit) => limit.clamp(value),
            None => (value, false),
        };
        Resolved {
            clamped,
            derived_clamped,
            ..Resolved::new(value, position)
        }
    }

    /// Checks and poses `value` for `target` in `source` (or only tries it, for a dry run).
    /// The value is taken when it is posed.
    fn write_entry(
        &mut self,
        target: &SettingTarget,
        value: &mut EntryValue,
        (source, dry_run): (Source, bool),
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) -> Result<WriteOutcome, Refusal> {
        let (key, ctx, set) = self.admit_write(target, value, source)?;
        if dry_run {
            // Tried, never written: the steps of `try_write`, the set judged in place: no copy,
            // nothing freed in the task.
            let after = dry_run_steps(
                &mut InPlace(self),
                (key, ctx, set),
                (source, &mut *value),
                &mut out.released_values,
            )?;
            return Ok(self.tried((key, ctx, set), source, after, &mut out.released_values));
        }
        // The check of the set is the judgment's, after the series: a write into a set with a check
        // pays one check, on the resolved structure.
        if let EntryValue::Value(value) = value {
            self.check_written(key, ctx, value)?;
        }
        let entry = SourceEntry {
            value: core::mem::replace(value, EntryValue::Auto),
            origin: ValueOrigin::Invocation(invocation),
        };
        let written = Position::direct(source, ctx != Ctx::Common);
        // Resolved once, by `drain`: the answer reads what it put in place. Whether the value
        // changed comes from its count of changes, which assumes `drain` resolves a key once
        // at most: the work list takes keys in the order of their dependencies, and a key
        // comes after every key it reads, so nothing marks it again behind it.
        let before = self.resolved_at(key, ctx).map(|held| held.changes);
        let former = self.pose(key, ctx, source, Some(entry));
        self.pass.entry_changed = former.as_ref().map(|former| &former.value)
            != self.entry_in(key, ctx, source).map(|posed| &posed.value);
        // The line written is the one that arrives: judged first, and its former entry kept until
        // the judgment ends, to come back when it leaves.
        let judged = self.judging.on;
        if judged {
            self.judging.arriving = Some(Arriving {
                position: written,
                ctx,
                keys_only: true,
            });
            self.judging.arriving_keys.push(key);
            if let Some(former) = former {
                self.judging.stash.push((key, former));
            }
        } else {
            release_entry(former, out);
        }
        self.mark_for(key, ctx);
        self.drain(Cause::Write, invocation, subscribed, out);
        let mut refused = Vec::new();
        if judged {
            self.judging.arriving = None;
            // The line written left when the judgment took it back: it is no longer a key the write
            // posed.
            let left = !self.judging.arriving_keys.contains(&key);
            self.release_stash(out);
            refused = self.take_judged_refusals();
            if left && !refused.is_empty() {
                return Err(Refusal::Judged { refused });
            }
        }
        // The player chose a value: a list of their file refused for the cap is no longer kept
        // for its next write.
        if source == Source::User {
            self.forget_refused_list(key, ctx);
        }
        let after = self.resolved_at(key, ctx).cloned().unwrap_or_else(|| {
            Resolved::new(SettingValue::Empty, Position::Default { derived: false })
        });
        debug_assert!(
            !refused.is_empty()
                || before.is_none_or(|before| after.changes.wrapping_sub(before) <= 1),
            "a key resolved more than once by one drain"
        );
        let changed = before != Some(after.changes);
        if !changed {
            self.say_waits_again(
                (key, ctx),
                |_, _, position| wins_at(position, written),
                invocation,
            );
        }
        let mut outcome = self.outcome((key, ctx, set), written, changed, after, source);
        outcome.refused = refused;
        Ok(outcome)
    }

    /// The one rule of a write that leaves the value of `key` as it was, its entry posed in `ctx`,
    /// whatever the source written: each value of `key` that still waits for the reload of its
    /// target and comes from that entry — in `ctx`, or, for a common entry, in each context that
    /// follows it, as `written` says of the context and the position of its value — or from the
    /// profile a selector chooses by that entry (`comes_from`), is said again
    /// (`WaitStep::Changes`), so that what reloads its target tries once more, a reload it
    /// refused first of all. A reader that keeps the value it reloads for (the port of end) keeps
    /// a reload under way for the same value; one that keeps none (the graph of steps) builds
    /// once more, off the frame. A value in force waits for nothing: the write asks nothing. A
    /// walk of the waits, none at rest; the list of the waits of the pass keeps its room from
    /// one pass to the next, so a write grows it only past the most waits a pass held.
    pub(crate) fn say_waits_again(
        &mut self,
        (key, ctx): (SettingKey, Ctx),
        written: impl Fn(&Self, Ctx, Position) -> bool,
        invocation: u64,
    ) {
        self.say_again_where(
            |registry, held| registry.comes_from(held, (key, ctx), &written),
            invocation,
        );
    }

    /// The same rule for a limit of the platform `platform` on `key`, written again: the value of
    /// `key` that waits is said again where it is the bound that limit gives. A value the limit
    /// leaves as it is, or that another platform bounds, comes from elsewhere.
    #[cfg(feature = "author-files")]
    pub(crate) fn say_bounded_waits_again(
        &mut self,
        (key, platform): (SettingKey, NameKey),
        invocation: u64,
    ) {
        self.say_again_where(
            |registry, (held, of)| held == key && registry.is_bounded_by(held, of, platform),
            invocation,
        );
    }

    /// Whether the value of `held` in `of` is a bound of the limit the platform `platform`, which
    /// applies, sets on it.
    #[cfg(feature = "author-files")]
    fn is_bounded_by(&self, held: SettingKey, of: Ctx, platform: NameKey) -> bool {
        let Some(resolved) = self
            .resolved_at(held, of)
            .filter(|resolved| resolved.clamped)
        else {
            return false;
        };
        self.applying_platform(platform)
            .and_then(|state| state.snapshot.limits.iter().find(|limit| limit.key == held))
            .is_some_and(|limit| {
                [&limit.min, &limit.max].into_iter().flatten().any(|bound| {
                    resolved.value.compare_number(bound) == Some(core::cmp::Ordering::Equal)
                })
            })
    }

    /// Whether the value of `held` in `of` comes from the entry of `key` in `ctx` that `written`
    /// recognizes: that entry gives it, or gives the choice of the selector whose profile gives
    /// it, from selector to selector. The freeze refuses a group that waits on itself, so the
    /// selectors end.
    fn comes_from(
        &self,
        (held, of): (SettingKey, Ctx),
        (key, ctx): (SettingKey, Ctx),
        written: &impl Fn(&Self, Ctx, Position) -> bool,
    ) -> bool {
        let (mut at, mut within) = (held, of);
        while let Some(resolved) = self.resolved_at(at, within) {
            if at == key {
                return (within == ctx || ctx == Ctx::Common)
                    && written(self, within, resolved.position);
            }
            let Position::Profile { selector, .. } = resolved.position else {
                return false;
            };
            within = self.ctx_for(selector, within);
            at = selector;
        }
        false
    }

    /// Says again the wait of each value that waits and that `again` admits, by its setting and
    /// its context.
    fn say_again_where(
        &mut self,
        again: impl Fn(&Self, (SettingKey, Ctx)) -> bool,
        invocation: u64,
    ) {
        for at in 0..self.pending.len() {
            let Some(&Pending {
                key: held,
                ctx: of,
                target,
                ..
            }) = self.pending.get(at)
            else {
                break;
            };
            if again(self, (held, of)) {
                let place = self.target_of(of);
                self.pass.waits.push(Wait {
                    key: held,
                    place,
                    step: WaitStep::Changes,
                    target,
                    invocation,
                });
            }
        }
    }

    /// The setting `key` of the file of the player of `ctx` (the common one: the file of the
    /// user) is no longer one whose list was refused for the cap.
    fn forget_refused_list(&mut self, key: SettingKey, ctx: Ctx) {
        let refused = match ctx {
            Ctx::Common => Some(&mut self.user_refused_lists),
            Ctx::User(_) => self
                .context_mut(ctx)
                .map(|context| &mut context.refused_lists),
            _ => None,
        };
        if let Some(refused) = refused
            && let Some(at) = refused.iter().position(|held| *held == key)
        {
            refused.swap_remove(at);
        }
    }

    /// The refusals of the judgment of a change, for its answer: none taken, nothing allocated,
    /// the list kept with its capacity.
    fn take_judged_refusals(&mut self) -> crate::registry::build::RefusedLines {
        if self.judging.errors.is_empty() {
            Vec::new()
        } else {
            core::mem::take(&mut self.judging.errors)
        }
    }

    /// The entries the change kept until its judgment ended: those no refusal gave back leave
    /// to be freed off the frame.
    fn release_stash(&mut self, out: &mut VersionOut) {
        for (_, entry) in self.judging.stash.drain(..) {
            release_entry(Some(entry), out);
        }
        self.judging.arriving_keys.clear();
    }

    /// The state read back after a write: the value read back moves into the answer, which
    /// the task never frees (`VersionOut::clear` hands it to `released_values`).
    fn outcome(
        &self,
        (key, ctx, set): (SettingKey, Ctx, usize),
        written: Position,
        changed: bool,
        after: Resolved,
        source: Source,
    ) -> WriteOutcome {
        let decl = self.info(key).map(|info| info.decl);
        let wins = wins_at(after.position, written);
        let pending = self
            .pending
            .iter()
            .find(|pending| pending.key == key && pending.ctx == ctx);
        let host_reload = decl.is_some_and(|decl| {
            matches!(
                decl.takes_effect,
                TakesEffect::Reload {
                    target: ReloadTarget::Host,
                    ..
                }
            )
        });
        let masked_by = (!wins && !changed).then(|| (after.position, after.value.clone()));
        WriteOutcome {
            status: if changed || !wins {
                WriteStatus::Done
            } else {
                WriteStatus::Unchanged
            },
            key,
            position: after.position,
            running: pending.map(|pending| pending.running.clone()),
            pending: pending.map(|pending| pending.target),
            masked_by,
            module_off: !self.module_on(set),
            lost_at_close: source == Source::Session && host_reload,
            clamped: after.clamped,
            value: after.value,
            version: None,
            dry_run: false,
            refused: Vec::new(),
        }
    }

    /// The entry `source` holds for `key` in `ctx`, where `pose` puts it.
    fn entry_in(&self, key: SettingKey, ctx: Ctx, source: Source) -> Option<&SourceEntry> {
        match (source, ctx) {
            (Source::Session, Ctx::Common) => self.session.get(key.index())?.as_ref(),
            (Source::User, Ctx::Common) => self.user.get(key.index())?.as_ref(),
            (Source::Session, _) => sorted_get(&self.context(ctx)?.session, key),
            (Source::User, Ctx::User(_)) => self.context(ctx)?.own.get(key),
            _ => None,
        }
    }

    /// Poses `entry` (or removes the entry, with `None`) in a source; gives the former one.
    fn pose(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        source: Source,
        entry: Option<SourceEntry>,
    ) -> Option<SourceEntry> {
        match (source, ctx) {
            (Source::Session, Ctx::Common) => {
                let slot = self.session.get_mut(key.index())?;
                core::mem::replace(slot, entry)
            }
            (Source::User, Ctx::Common) => {
                let slot = self.user.get_mut(key.index())?;
                core::mem::replace(slot, entry)
            }
            (Source::Session, _) => sorted_pose(&mut self.context_mut(ctx)?.session, key, entry),
            (Source::User, Ctx::User(_)) => {
                sorted_pose(&mut self.context_mut(ctx)?.own.values, key, entry)
            }
            _ => None,
        }
    }

    fn apply_clear(
        &mut self,
        request: &ClearRequest,
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) -> Result<ClearOutcome, Refusal> {
        check_clear_source(request.source)?;
        let mut removed = 0_u32;
        match &request.what {
            ClearWhat::One(target) => {
                let (key, address) = self.target_key(target)?;
                let ctx = self.address_ctx(key, address)?;
                if let Some(entry) = self.pose(key, ctx, request.source, None) {
                    release_entry(Some(entry), out);
                    removed += 1;
                    self.mark_for(key, ctx);
                }
            }
            ClearWhat::Prefix(prefix) => {
                for at in 0..self.settings.len() {
                    let Some(key) = crate::registry::key_at(at) else {
                        continue;
                    };
                    if self.name(key).starts_with(&**prefix) {
                        removed += self.clear_everywhere(key, request.source, out);
                    }
                }
            }
            ClearWhat::All => {
                for at in 0..self.settings.len() {
                    if let Some(key) = crate::registry::key_at(at) {
                        removed += self.clear_everywhere(key, request.source, out);
                    }
                }
            }
        }
        self.drain(Cause::Clear, invocation, subscribed, out);
        // What the judgment refused: the answer of this clear.
        let refused = self.take_judged_refusals();
        Ok(ClearOutcome { removed, refused })
    }

    /// Removes every entry of `key` in `source`, common and aimed at a context; the entries
    /// removed leave to be freed off the frame.
    fn clear_everywhere(&mut self, key: SettingKey, source: Source, out: &mut VersionOut) -> u32 {
        let mut removed = 0;
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        for ctx in core::iter::once(Ctx::Common).chain(self.contexts_of_scope(scope)) {
            if let Some(entry) = self.pose(key, ctx, source, None) {
                release_entry(Some(entry), out);
                removed += 1;
                self.mark_for(key, ctx);
            }
        }
        removed
    }

    /// Whether `source` holds an entry of `key` for `ctx`: what a clear would remove.
    fn has_entry(&self, key: SettingKey, ctx: Ctx, source: Source) -> bool {
        self.entry_at(key, ctx, source).is_some()
    }

    /// A copy of the values of the player's file, as the registry holds them.
    pub(crate) fn user_snapshot(&self) -> SourceSnapshot {
        SourceSnapshot {
            values: self
                .user
                .iter()
                .enumerate()
                .filter_map(|(at, entry)| {
                    Some((crate::registry::key_at(at)?, entry.as_ref()?.clone()))
                })
                .collect(),
            ..SourceSnapshot::default()
        }
    }

    /// The entry of `key` the session or the user source holds at the place `ctx` alone; none for
    /// another source.
    pub(crate) fn entry_at(
        &self,
        key: SettingKey,
        ctx: Ctx,
        source: Source,
    ) -> Option<&SourceEntry> {
        match (source, ctx) {
            (Source::Session, Ctx::Common) => self.session.get(key.index())?.as_ref(),
            (Source::User, Ctx::Common) => self.user.get(key.index())?.as_ref(),
            (Source::Session, _) => sorted_get(&self.context(ctx)?.session, key),
            (Source::User, Ctx::User(_)) => sorted_get(&self.context(ctx)?.own.values, key),
            _ => None,
        }
    }

    /// The entries of `key` in `source`, common and aimed at a context.
    fn entries_everywhere(&self, key: SettingKey, source: Source) -> u32 {
        t3dd_base::saturated_u32(self.contexts_holding(key, source).count())
    }

    /// The contexts, the common one first, where `source` holds an entry of `key`.
    fn contexts_holding(&self, key: SettingKey, source: Source) -> impl Iterator<Item = Ctx> + '_ {
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        core::iter::once(Ctx::Common)
            .chain(self.contexts_of_scope(scope))
            .filter(move |ctx| self.has_entry(key, *ctx, source))
    }

    fn read(
        &self,
        request: &ReadRequest,
        out: &mut VersionOut,
    ) -> Result<crate::registry::types::Provenance, Refusal> {
        let (key, address) = self.target_key(&request.target)?;
        if address != Address::Common {
            self.address_ctx(key, address)?;
        }
        self.provenance_into(key, address, &mut out.released_values)
            .ok_or(Refusal::Unknown {
                suggestions: Default::default(),
            })
    }

    // ----- sources ---------------------------------------------------------------------

    /// The cap of every list the file of the project `snapshot` brings: its entry
    /// `setting.max_list_items`, judged first, or the default when it has none or it is
    /// refused.
    fn arriving_list_cap(&mut self, snapshot: &mut SourceSnapshot) -> u32 {
        let key = RegistrySettings::list_cap_key(&self.index);
        let entry = key.and_then(|key| Some((key, snapshot.get_mut(key)?)));
        let admitted = match entry {
            Some((key, entry)) => self
                .check_entry(key, Source::Project, &mut entry.value)
                .is_none()
                .then_some(&entry.value),
            None => None,
        };
        RegistrySettings::list_cap_brought(admitted)
    }

    /// Swaps a prepared source in; the former one leaves to be freed off the frame.
    fn swap_source(
        &mut self,
        mut prepared: Box<PreparedSource>,
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) -> SwapOutcome {
        // Its content moves out; the box, with what is left (the list of its changes, its
        // kept entries), leaves to be freed off the frame.
        let (layer, shape_changed, moved, whole_refused) = (
            prepared.layer,
            prepared.shape_changed,
            prepared.moved,
            prepared.whole_refused,
        );
        // The file for all the projects, on a host without that source (`Source::read_by`), is
        // never swapped in, so that no reading makes it enter (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
        // `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 5). Nothing of it is posed; the refusal is its one error.
        if layer == FileLayer::AllProjects && !Source::AllProjects.read_by(self.profile) {
            out.released_prepared.push(prepared);
            let errors = vec![FileError::at_start(
                codes::ALL_PROJECTS_ABSENT,
                codes::all_projects_absent_text(self.profile),
            )];
            return SwapOutcome {
                changed: 0,
                posed: 0,
                read_errors: errors.len(),
                errors,
                refused: Vec::new(),
            };
        }
        let mut snapshot = core::mem::take(&mut prepared.snapshot);
        let mut errors = core::mem::take(&mut prepared.errors);
        let shape = prepared.shape.take();
        let read_errors = errors.len();
        // The file of the project gives the cap of every list: from its swap on, the cap it
        // brings is the registry's for everything the pass judges, its own lists first. Two
        // integers compared: a cap that does not go down costs nothing more.
        let mut lowered = false;
        if layer == FileLayer::Project {
            let brought = self.arriving_list_cap(&mut snapshot);
            lowered = brought < self.own.max_list_items;
            self.own.max_list_items = brought;
            self.pass.list_cap_lowered |= lowered;
        }
        self.validate_snapshot(layer, &mut snapshot, &mut errors);
        // A selector it poses or changes arrives: refused, its line leaves first and its former
        // entry comes back. An entry of a selector holds a scalar: kept without a heap.
        if self.judging.on && layer_arrives_by_its_changes(layer) {
            for &key in &prepared.changed {
                if self
                    .info(key)
                    .is_none_or(|info| info.decl.selects.is_none())
                {
                    continue;
                }
                self.judging.arriving_keys.push(key);
                if let Some(former) = self.layer_entry(layer, key).cloned() {
                    self.judging.stash.push((key, former));
                }
            }
        }
        let mut posed = 0_u32;
        // How many lists of a file of the session are still posed once checked: the first ones of
        // `prepared.session_lists`.
        let mut posed_lists = 0;
        let count = t3dd_base::saturated_u32(prepared.changed.len());
        // What depends on the shape of the files is rebuilt only when that shape changed, or
        // when a file of platform or of profiles comes in.
        let mut reshape = shape_changed;
        let ctx = match layer {
            FileLayer::AllProjects => {
                let former = core::mem::replace(&mut self.all_projects, snapshot);
                out.released_sources.push(former);
                Ctx::Common
            }
            FileLayer::Project => {
                let former = core::mem::replace(&mut self.project, snapshot);
                out.released_sources.push(former);
                Ctx::Common
            }
            FileLayer::Platform(name) => {
                reshape |= self.put_platform(name, snapshot, out);
                Ctx::Common
            }
            FileLayer::EngineProfiles | FileLayer::ProjectProfiles => {
                let path = snapshot.origin.as_ref().map(|origin| &origin.path);
                let held = self.profile_files.iter().position(|(held, file)| {
                    *held == layer && file.origin.as_ref().map(|origin| &origin.path) == path
                });
                match held {
                    Some(at) => {
                        let former = core::mem::replace(&mut self.profile_files[at].1, snapshot);
                        out.released_sources.push(former);
                    }
                    None => {
                        self.profile_files.push((layer, snapshot));
                        reshape = true;
                    }
                }
                Ctx::Common
            }
            FileLayer::User => {
                // The origin moves in, the former one out with the snapshot, freed off the
                // frame: nothing allocated.
                core::mem::swap(&mut self.user_origin, &mut snapshot.origin);
                // Its lists refused for the cap are those of this loading.
                lists_refused_for_cap(&errors, &mut self.user_refused_lists);
                // The entries the user wrote and did not save go with the former file: they
                // are resolved again too.
                // Each entry taken out leaves on its own to be freed off the frame: no list
                // is made for them.
                for at in 0..self.user.len() {
                    let (Some(entry), Some(key)) =
                        (self.user[at].take(), crate::registry::key_at(at))
                    else {
                        continue;
                    };
                    release_entry(Some(entry), out);
                    self.mark_for(key, Ctx::Common);
                }
                for (key, entry) in snapshot.values.drain(..) {
                    if let Some(slot) = self.user.get_mut(key.index()) {
                        *slot = Some(entry);
                    }
                }
                out.released_sources.push(snapshot);
                Ctx::Common
            }
            FileLayer::Session => {
                // The lists it poses keep its file in the table of the lists of the session, once
                // the judgment kept them: those its check kept move to the front, in place.
                let lists = &mut prepared.session_lists;
                for at in 0..lists.len() {
                    if snapshot.get(lists[at].0).is_some() {
                        lists.swap(posed_lists, at);
                        posed_lists += 1;
                    }
                }
                // Its lines that leave name its file: its origin moved out while it is judged,
                // given back to it after, never copied.
                if self.judging.on {
                    self.judging.import_origin = snapshot.origin.take();
                    self.judging.import_returned_to = out.released_sources.len();
                }
                // Posed, what an import says: each entry whose value changes the session (one it
                // did not hold, or held with another value), counted in the same pass. Each entry
                // it replaces is kept until the judgment ends: a line it refuses gives the value of
                // the session back.
                for (key, entry) in snapshot.values.drain(..) {
                    if let Some(slot) = self.session.get_mut(key.index()) {
                        if slot.as_ref().is_none_or(|held| held.value != entry.value) {
                            posed = posed.saturating_add(1);
                        }
                        let replaced = slot.replace(entry);
                        if self.judging.on {
                            self.judging.arriving_keys.push(key);
                            if let Some(replaced) = replaced {
                                self.judging.stash.push((key, replaced));
                            }
                        } else {
                            release_entry(replaced, out);
                        }
                    }
                }
                out.released_sources.push(snapshot);
                Ctx::Common
            }
            FileLayer::UserProfile(_) | FileLayer::Scene(_) => {
                // The own source of a live user profile or world; none waits for one not born.
                let live = match layer {
                    FileLayer::UserProfile(id) => self.context_of(Address::User(id)),
                    FileLayer::Scene(track) => self.track_ctx(track),
                    _ => None,
                };
                let Some(ctx) = live else {
                    out.released_sources.push(snapshot);
                    out.released_prepared.push(prepared);
                    self.release_stash(out);
                    return SwapOutcome {
                        changed: 0,
                        posed,
                        errors,
                        read_errors,
                        refused: Vec::new(),
                    };
                };
                if let Some(context) = self.context_mut(ctx) {
                    let former = core::mem::replace(&mut context.own, snapshot);
                    out.released_sources.push(former);
                    if matches!(layer, FileLayer::UserProfile(_)) {
                        lists_refused_for_cap(&errors, &mut context.refused_lists);
                    }
                }
                ctx
            }
        };
        // A platform file swapped in, compiled or not: its conditions and limits apply.
        if shape.is_none() && matches!(layer, FileLayer::Platform(_)) {
            self.apply_platforms(true);
        }
        // Compiled off the frame at the cap of its preparation: once the cap went down in the
        // pass, the profiles it brings are judged again too.
        let rejudged = lowered || (shape.is_some() && self.pass.list_cap_lowered);
        match shape {
            // Compiled off the frame: swapped in, the former one handed back.
            Some(mut compiled) => {
                core::mem::swap(&mut self.book, &mut compiled.book);
                for platform in &mut self.platforms {
                    platform.rank = compiled.rank_of(platform.name);
                }
                out.notes.append(&mut compiled.notes);
                self.apply_platforms(true);
                if reshape {
                    self.mark_all();
                }
                out.released_shapes.push(compiled);
            }
            // The shape changed and the reader did not compile it: the task never compiles
            // (it would free what it rebuilds). The values apply; the profiles and the order
            // of the platforms stay as they were, and the swap says why.
            None if reshape || moved => {
                errors.push(FileError::unplaced(
                    codes::SHAPE_NOT_COMPILED,
                    SHAPE_NOT_COMPILED_MESSAGE,
                ));
            }
            None => {}
        }
        // The faults of the reading of the file for all the projects, before the refusals of the
        // cap and of the judgment of this swap, which add to them on its row.
        if layer == FileLayer::AllProjects {
            self.all_projects_errors.clone_from(&errors);
            self.all_projects_unreadable = whole_refused;
        }
        // The cap went down: every list the registry holds is judged at it in this swap, before
        // the pass publishes, as a launch with the same files would. Each list refused falls to
        // the next source, resolved in this pass; its refusal goes with those of the swap, and
        // into the notes of the batch.
        let mut cap_refused = Vec::new();
        if rejudged {
            self.refuse_held_lists(self.own.max_list_items, &mut cap_refused, true);
            for (path, _, error) in &cap_refused {
                out.notes
                    .push(crate::registry::types::line_refusal_note(path, error));
            }
        }
        for &key in &prepared.changed {
            self.mark_for(key, ctx);
        }
        // The sets its lines touch are judged once resolved, its own lines leaving first; the
        // refusals are its answer's, at their place, after those of the reading.
        self.judging.arriving = self.arriving_of(layer, ctx);
        self.drain(Cause::File, invocation, subscribed, out);
        self.judging.arriving = None;
        // The lists the session took from its file, still posed once judged: the path of each
        // moves into the table, and the one it replaces leaves with the prepared source, freed
        // off the frame.
        for (key, path) in prepared.session_lists.iter_mut().take(posed_lists) {
            if !self.judging.on || self.judging.arriving_keys.contains(key) {
                crate::registry::build::set_list_file(&mut self.session_list_files, *key, path);
            }
        }
        out.released_prepared.push(prepared);
        self.release_stash(out);
        // The origin of an import goes back to its file, which leaves to be freed off the frame.
        if let Some(origin) = self.judging.import_origin.take()
            && let Some(snapshot) = out
                .released_sources
                .get_mut(self.judging.import_returned_to)
        {
            snapshot.origin = Some(origin);
        }
        // What the judgment refused: the answer of this swap, each line with its own file, which
        // may be another one, in the order of the files.
        let mut refused = self.take_judged_refusals();
        refused.append(&mut cap_refused);
        refused.sort_by(|(a, _, first), (b, _, second)| {
            (a, first.at.line, first.at.column).cmp(&(b, second.at.line, second.at.column))
        });
        SwapOutcome {
            changed: count,
            posed,
            errors,
            read_errors,
            refused,
        }
    }

    /// What `layer` holds now of the settings marked `admin`: their values and their limits. A file
    /// read for a caller without the scope `admin` leaves them as they are.
    pub(crate) fn marked_of(&self, layer: FileLayer) -> SourceSnapshot {
        let index = self.decl_index();
        let marked = |key: SettingKey| index.decl(key).is_some_and(|decl| decl.admin);
        let limits = match layer {
            FileLayer::Platform(name) => self
                .platforms
                .iter()
                .find(|held| held.name == name)
                .map_or(&[][..], |held| &held.snapshot.limits),
            _ => &[],
        };
        SourceSnapshot {
            values: (0..index.len())
                .filter_map(crate::registry::key_at)
                .filter(|key| marked(*key))
                .filter_map(|key| Some((key, self.layer_entry(layer, key)?.clone())))
                .collect(),
            limits: limits
                .iter()
                .filter(|limit| marked(limit.key))
                .cloned()
                .collect(),
            ..SourceSnapshot::default()
        }
    }

    /// The entry `layer` holds for `key` now, before a swap replaces it.
    fn layer_entry(&self, layer: FileLayer, key: SettingKey) -> Option<&SourceEntry> {
        match layer {
            FileLayer::AllProjects => self.all_projects.get(key),
            FileLayer::Project => self.project.get(key),
            FileLayer::Platform(name) => self
                .platforms
                .iter()
                .find(|held| held.name == name)?
                .snapshot
                .get(key),
            FileLayer::User => self.user.get(key.index())?.as_ref(),
            FileLayer::Scene(track) => self.context(self.track_ctx(track)?)?.own.get(key),
            FileLayer::UserProfile(id) => self
                .context(self.context_of(Address::User(id))?)?
                .own
                .get(key),
            FileLayer::Session | FileLayer::EngineProfiles | FileLayer::ProjectProfiles => None,
        }
    }

    /// Marks every setting, in every context: the shape of the files changed.
    fn mark_all(&mut self) {
        for at in 0..self.settings.len() {
            if let Some(key) = crate::registry::key_at(at) {
                self.mark_everywhere(key);
            }
        }
    }

    /// Removes from a snapshot the entries its source does not admit, and the values their
    /// settings refuse: each an error at its place; the rest applies.
    pub(crate) fn validate_snapshot(
        &mut self,
        layer: FileLayer,
        snapshot: &mut SourceSnapshot,
        errors: &mut Vec<FileError>,
    ) {
        let source = crate::file::source_of(layer);
        // The file of a world or of a user profile poses only the settings of its scope.
        let only = match layer {
            FileLayer::Scene(_) => Some((Scope::Track, codes::NOT_PER_TRACK)),
            FileLayer::UserProfile(_) => Some((Scope::User, codes::NOT_PER_USER)),
            _ => None,
        };
        // The entries kept move to the front, in their order; the refused ones, at the end,
        // leave to be freed off the frame.
        let mut kept = 0;
        for at in 0..snapshot.values.len() {
            let (key, entry) = &mut snapshot.values[at];
            let key = *key;
            let place = entry.origin.place();
            let scope = self.info(key).map(|info| info.decl.scope);
            let refusal = match only {
                Some((wanted, code)) if scope != Some(wanted) => Some(code),
                _ => self.check_entry(key, source, &mut snapshot.values[at].1.value),
            };
            match refusal {
                Some(code) => errors.push(FileError::of_entry(
                    code,
                    place,
                    Box::from(self.name(key)),
                    Some(key),
                )),
                None => {
                    snapshot.values.swap(kept, at);
                    kept += 1;
                }
            }
        }
        for (_, entry) in snapshot.values.drain(kept..) {
            if let EntryValue::Value(value) = entry.value {
                release_into(value, &mut self.leaving);
            }
        }
    }

    /// Why an entry of a file is refused, if it is; an entry kept takes the canonical form
    /// of its kind.
    fn check_entry(
        &mut self,
        key: SettingKey,
        source: Source,
        value: &mut EntryValue,
    ) -> Option<t3dd_base::ErrorCode> {
        let info = self.info(key)?;
        // Fixed by the build, it has no source: the refusal says how to change it instead.
        if matches!(info.decl.takes_effect, TakesEffect::Build { .. }) {
            return Some(codes::BUILD_TIME);
        }
        if !info.decl.sources.contains(source) {
            return Some(codes::SOURCE_NOT_ALLOWED);
        }
        if crate::registry::build::is_shipped(self.profile)
            && source == Source::User
            && info.decl.writer == Writer::Author
        {
            return Some(codes::NOT_WRITABLE_BY_PLAYER);
        }
        self.check_entry_value(key, value)
    }

    /// Why the value of an entry of a file or a profile is refused, if it is: `auto` for a
    /// default that is not derived, or a value its setting does not admit. A value kept takes
    /// the canonical form of its kind.
    pub(crate) fn check_entry_value(
        &mut self,
        key: SettingKey,
        value: &mut EntryValue,
    ) -> Option<t3dd_base::ErrorCode> {
        let derived = self.info(key)?.decl.default.is_derived();
        match value {
            EntryValue::Auto if derived => None,
            EntryValue::Auto => Some(codes::WRONG_TYPE),
            EntryValue::Value(value) => match self.check_value(key, value, false) {
                Ok(()) => None,
                Err(refusal) => refusal.code(),
            },
        }
    }

    /// Puts a platform file in, by name; whether it is a platform not seen before.
    fn put_platform(
        &mut self,
        name: NameKey,
        snapshot: SourceSnapshot,
        out: &mut VersionOut,
    ) -> bool {
        match self
            .platforms
            .binary_search_by(|held| held.name.as_str().cmp(name.as_str()))
        {
            Ok(at) => {
                let former = core::mem::replace(&mut self.platforms[at].snapshot, snapshot);
                out.released_sources.push(former);
                false
            }
            Err(at) => {
                self.platforms.insert(
                    at,
                    crate::registry::PlatformState {
                        name,
                        snapshot,
                        rank: None,
                        applies: false,
                    },
                );
                true
            }
        }
    }

    /// Rebuilds what depends on the shape of the files: the profiles, the order and the
    /// conditions of the platforms, the limits. The notes say what was refused.
    pub(crate) fn reshape(&mut self) -> Vec<Note> {
        let mut notes = self.compile_profiles();
        notes.extend(self.rank_platforms());
        // Room for every limit the platforms and the facts can give at once: a fact or a
        // platform that changes later allocates nothing.
        let most = self.index.fact_limits().len()
            + self
                .platforms
                .iter()
                .map(|platform| platform.snapshot.limits.len())
                .sum::<usize>();
        for limits in [&mut self.limits, &mut self.limits_spare] {
            limits.reserve(most.saturating_sub(limits.len()));
        }
        self.apply_platforms(false);
        notes
    }

    /// Ranks the platforms in the order of the project: an unlisted file never applies, a
    /// listed name without a file is said.
    pub(crate) fn rank_platforms(&mut self) -> Vec<Note> {
        let mut notes = Vec::new();
        let order = self.project.platform_order.clone().unwrap_or_default();
        for platform in &mut self.platforms {
            platform.rank = order
                .iter()
                .position(|listed| *listed == platform.name)
                .and_then(|rank| u16::try_from(rank).ok());
            if platform.rank.is_none() {
                notes.push(Note {
                    code: codes::PLATFORM_NOT_LISTED,
                    key: None,
                    message: Box::from(platform.name.as_str()),
                });
            }
            let named_only = !platform.snapshot.conditions.is_empty()
                && platform.snapshot.conditions.iter().all(|condition| {
                    known_fact(&condition.fact).is_some_and(|fact| fact.names_machine)
                });
            if named_only {
                notes.push(Note {
                    code: codes::warnings::PLATFORM_MATCHES_BY_NAME_ONLY,
                    key: None,
                    message: Box::from(platform.name.as_str()),
                });
            }
            for condition in &platform.snapshot.conditions {
                if known_fact(&condition.fact).is_none() {
                    notes.push(Note {
                        code: codes::FACT_UNKNOWN,
                        key: None,
                        message: condition.fact.clone(),
                    });
                }
            }
        }
        for listed in &order {
            if !self
                .platforms
                .iter()
                .any(|platform| platform.name == *listed)
            {
                notes.push(Note {
                    code: codes::PLATFORM_UNKNOWN,
                    key: None,
                    message: Box::from(listed.as_str()),
                });
            }
        }
        notes
    }

    /// Evaluates the conditions of every platform on the facts, and merges the limits of
    /// those that apply with those the facts give; with `mark`, marks the settings whose platform
    /// values or limits may have changed. Its lists are kept from one call to the next: nothing is
    /// freed.
    pub(crate) fn apply_platforms(&mut self, mark: bool) {
        for at in 0..self.platforms.len() {
            let platform = &self.platforms[at];
            let applies = platform.rank.is_some()
                && platform.snapshot.conditions.iter().all(|condition| {
                    condition_holds(&self.facts, &condition.fact, &condition.test)
                });
            if applies == platform.applies {
                continue;
            }
            self.platforms[at].applies = applies;
            if mark {
                for entry in 0..self.platforms[at].snapshot.values.len() {
                    let key = self.platforms[at].snapshot.values[entry].0;
                    self.mark_everywhere(key);
                }
                for limit in 0..self.platforms[at].snapshot.limits.len() {
                    let key = self.platforms[at].snapshot.limits[limit].key;
                    self.mark_everywhere(key);
                }
            }
        }
        let platforms = &self.platforms;
        self.applying.clear();
        self.applying
            .extend((0..platforms.len()).filter(|at| platforms[*at].applies));
        self.applying.sort_unstable_by_key(|at| platforms[*at].rank);
        let mut limits = core::mem::take(&mut self.limits_spare);
        limits.clear();
        for &at in &self.applying {
            let platform = &self.platforms[at];
            for limit in &platform.snapshot.limits {
                let side = |bound: &Option<SettingValue>| {
                    let origin = LimitOrigin::Platform {
                        platform: platform.rank.unwrap_or_default(),
                        at: limit.at,
                    };
                    bound.clone().map(|bound| (bound, origin))
                };
                let merged = DeviceLimit {
                    min: side(&limit.min),
                    max: side(&limit.max),
                };
                narrow_in(&mut limits, limit.key, merged);
            }
        }
        for (key, limit) in self.index.fact_limits() {
            let Some(info) = self.settings.get(key.index()) else {
                continue;
            };
            let side = |fact: Option<&'static str>, side| {
                let fact = fact?;
                let value = self.facts.get(fact);
                fact_side((fact, value), info.kind.scalar, info.leaf.range, side)
            };
            let given = DeviceLimit {
                min: side(limit.min, Side::Min),
                max: side(limit.max, Side::Max),
            };
            if given != DeviceLimit::default() {
                narrow_in(&mut limits, *key, given);
            }
        }
        if limits != self.limits {
            core::mem::swap(&mut self.limits, &mut limits);
            // Only a setting whose limit moved is resolved again: limits that differ by their
            // place in the file alone are taken for their place.
            if mark {
                for at in 0..self.limits.len() {
                    let (key, limit) = &self.limits[at];
                    let key = *key;
                    if !sorted_get(&limits, key).is_some_and(|held| held.same_bounds(limit)) {
                        self.mark_everywhere(key);
                    }
                }
                for (key, _) in &limits {
                    if self.limit_of(*key).is_none() {
                        self.mark_everywhere(*key);
                    }
                }
            }
        }
        self.limits_spare = limits;
    }

    // ----- facts -----------------------------------------------------------------------

    /// Takes new facts: a fact that withdraws means applies at once, one that gives some back
    /// waits `setting.fact_settle_ms`; only the settings that read a changed fact, and the
    /// platforms whose conditions change, are resolved again. The facts given and the
    /// values they replace leave to be freed off the frame.
    fn take_facts(
        &mut self,
        mut facts: FactSet,
        now: t3dd_base::Nanos,
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) -> FactsOutcome {
        let mut outcome = FactsOutcome::default();
        let settle = NanoDuration::from_millis(u64::from(self.own.fact_settle_ms));
        let mut any = false;
        // The names and values move out of the set given: nothing is copied.
        for (name, value) in facts.drain() {
            let known = known_fact(&name);
            let derived = self.derived_facts.iter().any(|(fact, _)| **fact == *name);
            if known.is_none() && !derived {
                outcome.unknown.push(name);
                out.released_fact_values.push(value);
                continue;
            }
            // A value of this fact that waited is replaced.
            if let Some(at) = self
                .waiting_facts
                .iter()
                .position(|waiting| waiting.name == name)
            {
                let gone = self.waiting_facts.swap_remove(at);
                release_into(SettingValue::Text(gone.name), &mut out.released_values);
                out.released_fact_values.push(gone.value);
            }
            let current = self.facts.get(&name);
            if *current == value {
                release_into(SettingValue::Text(name), &mut out.released_values);
                out.released_fact_values.push(value);
                continue;
            }
            let gives_back = known.is_some_and(|fact| fact.means.gives_back(current, &value));
            if gives_back && settle.0 > 0 {
                self.waiting_facts.push(WaitingFact {
                    name,
                    value,
                    due: now.saturating_add(settle),
                });
                outcome.waiting += 1;
            } else {
                self.mark_fact_readers(&name);
                let (former, name) = self.facts.replace_owned(name, value);
                if let Some(former) = former {
                    out.released_fact_values.push(former);
                }
                if let Some(name) = name {
                    release_into(SettingValue::Text(name), &mut out.released_values);
                }
                any = true;
                outcome.applied += 1;
            }
        }
        out.released_facts.push(facts);
        if any {
            self.facts_changed(invocation, subscribed, out);
        }
        outcome
    }

    /// Applies the facts whose wait is over.
    fn mature_facts(&mut self, now: t3dd_base::Nanos, subscribed: bool, out: &mut VersionOut) {
        let mut any = false;
        let mut at = 0;
        while at < self.waiting_facts.len() {
            if self.waiting_facts[at].due > now {
                at += 1;
                continue;
            }
            let fact = self.waiting_facts.swap_remove(at);
            self.mark_fact_readers(&fact.name);
            let (former, name) = self.facts.replace_owned(fact.name, fact.value);
            if let Some(former) = former {
                out.released_fact_values.push(former);
            }
            if let Some(name) = name {
                release_into(SettingValue::Text(name), &mut out.released_values);
            }
            any = true;
        }
        if any {
            self.facts_changed(0, subscribed, out);
        }
    }

    /// Marks the settings whose rule reads the fact `name`.
    fn mark_fact_readers(&mut self, name: &str) {
        for at in 0..self.fact_readers.len() {
            let (pattern, key) = self.fact_readers[at];
            if name_matches(pattern, name) {
                self.mark_everywhere(key);
            }
        }
    }

    /// Resolves again what the facts changed: the platforms whose conditions follow, and the
    /// settings marked.
    fn facts_changed(&mut self, invocation: u64, subscribed: bool, out: &mut VersionOut) {
        self.facts_generation = self.facts_generation.wrapping_add(1);
        self.apply_platforms(true);
        self.drain(Cause::Fact, invocation, subscribed, out);
    }

    // ----- reloads ---------------------------------------------------------------------

    /// The values that waited for `reloaded` become the running ones.
    fn apply_reload(
        &mut self,
        reloaded: crate::registry::types::Reloaded,
        invocation: u64,
        out: &mut VersionOut,
    ) -> u32 {
        let mut applied = 0;
        let mut at = 0;
        while at < self.pending.len() {
            let pending = &self.pending[at];
            let module = self
                .info(pending.key)
                .and_then(|info| self.sets.get(info.set))
                .and_then(|state| self.modules.get(state.module))
                .map(|module| module.name);
            let track = match pending.ctx {
                Ctx::Track(index) => {
                    self.tracks
                        .get(index)
                        .and_then(|context| match context.name {
                            ContextName::Track(id, _) => Some(id),
                            _ => None,
                        })
                }
                _ => None,
            };
            let matches = pending.target == reloaded.target
                && reloaded.module.is_none_or(|wanted| module == Some(wanted))
                && reloaded
                    .track
                    .is_none_or(|wanted| track.is_none_or(|id| id == wanted));
            if matches {
                let pending = self.pending.swap_remove(at);
                // The end of this wait, with the context that waited.
                let place = self.target_of(pending.ctx);
                self.pass.waits.push(Wait {
                    key: pending.key,
                    place,
                    step: WaitStep::Ends,
                    target: pending.target,
                    invocation,
                });
                self.touch(pending.key, pending.ctx);
                release_into(pending.running, &mut out.released_values);
                applied += 1;
            } else {
                at += 1;
            }
        }
        applied
    }

    // ----- propagation -----------------------------------------------------------------

    /// Puts `key` on the work list, once, in the context of its scope that `ctx` reads: the
    /// common one for a setting of another scope, whatever changed it.
    pub(crate) fn mark(&mut self, key: SettingKey, ctx: Ctx) {
        let Some(topo) = self.info(key).map(|info| info.topo) else {
            return;
        };
        let ctx = self.ctx_for(key, ctx);
        let Some(resolved) = self.resolved_at_mut(key, ctx) else {
            return;
        };
        if !resolved.queued {
            resolved.queued = true;
            self.work.push(Reverse((topo, key.0, ctx)));
        }
    }

    /// Marks `key` where an entry of `ctx` reaches: everywhere for a common entry.
    fn mark_for(&mut self, key: SettingKey, ctx: Ctx) {
        if ctx == Ctx::Common {
            self.mark_everywhere(key);
        } else {
            self.mark(key, ctx);
        }
    }

    /// Marks `key` in the common context and in every live context of its scope.
    pub(crate) fn mark_everywhere(&mut self, key: SettingKey) {
        self.mark(key, Ctx::Common);
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        for ctx in self.contexts_of_scope(scope) {
            self.mark(key, ctx);
        }
    }

    /// Marks `key` in each of its contexts where `source` reads as it does in `from`.
    fn mark_reached(&mut self, key: SettingKey, source: SettingKey, from: Ctx) {
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        for ctx in core::iter::once(Ctx::Common).chain(self.contexts_of_scope(scope)) {
            if self.ctx_for(source, ctx) == from {
                self.mark(key, ctx);
            }
        }
    }

    /// Marks each setting whose rule reads `key`, where `key` reads as it does in `ctx`: the
    /// value of `key` changed there.
    fn mark_dependents(&mut self, key: SettingKey, ctx: Ctx) {
        let count = self.info(key).map_or(0, |info| info.dependents.len());
        for at in 0..count {
            let Some(dependent) = self
                .info(key)
                .and_then(|info| info.dependents.get(at))
                .copied()
            else {
                continue;
            };
            self.mark_reached(dependent, key, ctx);
        }
    }

    /// Resolves again every setting on the work list, in the order of the dependencies, and
    /// marks what each change reaches.
    pub(crate) fn drain(
        &mut self,
        cause: Cause,
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) {
        // Resolved, then judged: a line a check refuses leaves, and what it reached is resolved
        // again, until every set touched passes. In the series of values imposed, the lines that
        // leave are kept, to come back if the imposition itself leaves. A series that resolves
        // values imposed since the last one (a fact that matured before them) keeps its lines too:
        // the work is one list.
        self.judging.imposing = cause == Cause::Imposed || self.judging.imposed_kept;
        loop {
            self.drain_work(cause, invocation, subscribed, out);
            match self.judge_step() {
                Some(removed) if removed.everywhere => self.mark_everywhere(removed.key),
                Some(removed) => self.mark(removed.key, removed.ctx),
                None => break,
            }
        }
        if self.judging.imposing {
            self.end_impositions();
        }
        // A set still refused at the end of the series that no line mends (its defaults, a fact its
        // rules read): a note of the series, never silence, once while it lasts.
        while let Some((ctx, type_name)) = self.next_unmended() {
            let message = self.unmended_message(type_name, ctx);
            out.notes.push(Note {
                code: codes::INVALID_COMBINATION,
                key: None,
                message,
            });
        }
    }

    /// The end of a series of values imposed: the lines kept for them and the former
    /// impositions leave to be freed off the frame.
    fn end_impositions(&mut self) {
        self.judging.imposing = false;
        while let Some(kept) = self.judging.withdrawn.pop() {
            if let EntryValue::Value(value) = kept.entry.value {
                release_into(value, &mut self.leaving);
            }
        }
        // Nothing kept since the last series: no world is read.
        if !core::mem::take(&mut self.judging.imposed_kept) {
            return;
        }
        let mut leaving = core::mem::take(&mut self.leaving);
        for context in &mut self.tracks {
            give_up_imposed_before(context, &mut leaving);
        }
        self.leaving = leaving;
    }

    /// Resolves again every setting on the work list, in the order of the dependencies, and
    /// marks what each change reaches; a set with a check that a change touches is noted for
    /// its judgment.
    fn drain_work(
        &mut self,
        cause: Cause,
        invocation: u64,
        subscribed: bool,
        out: &mut VersionOut,
    ) {
        while let Some(Reverse((_, number, ctx))) = self.work.pop() {
            let key = SettingKey(number);
            let fresh = self.resolve(key, ctx, &mut out.released_values);
            let event_values = self.own.event_values;
            let Some(held) = self.resolved_at_mut(key, ctx) else {
                continue;
            };
            held.queued = false;
            let value_changed = held.value != fresh.value;
            let source_changed = held.position.source() != fresh.position.source();
            if !value_changed && held.position == fresh.position && held.clamped == fresh.clamped {
                release_into(fresh.value, &mut out.released_values);
                continue;
            }
            let previous = core::mem::replace(&mut held.value, fresh.value);
            if value_changed {
                held.changes = held.changes.wrapping_add(1);
            }
            let previous_position = held.position;
            let previous_from = (previous_position, held.clamped);
            held.position = fresh.position;
            held.clamped = fresh.clamped;
            let origin_moved = previous_position.by_rule() != held.position.by_rule();
            let newly_out_of_bounds = fresh.derived_clamped && !held.derived_clamped;
            held.derived_clamped = fresh.derived_clamped;
            let moved = held.position != previous_position;
            if newly_out_of_bounds {
                let name = self.name(key);
                t3dd_journal::journal!(
                    error,
                    crate::CHANNEL,
                    "the rule of {} gave a value out of its bounds",
                    name
                );
                out.notes.push(Note {
                    code: codes::warnings::DERIVED_OUT_OF_BOUNDS,
                    key: Some(key),
                    message: Box::from(name),
                });
            }
            // Said at the passage to "brought within", once per context, whatever made it: a fact
            // that falls, a platform that starts to apply, a file read again.
            if fresh.clamped && !previous_from.1 {
                out.notes.push(Note {
                    code: codes::warnings::CLAMPED,
                    key: Some(key),
                    message: self.clamp_message(key, ctx),
                });
            }
            if value_changed || moved {
                self.note_judged(key, ctx);
            }
            // Where the value comes from moved, the value or not, a default of fixed value
            // included: what the core shows of it is read again.
            if previous_from != (fresh.position, fresh.clamped) && ctx == Ctx::Common {
                self.mark_set(key, out);
            }
            if value_changed {
                if subscribed {
                    // Values only when both are scalars: an event holds no heap, and emptying
                    // the events frees nothing.
                    let new_scalar = self
                        .resolved_at(key, ctx)
                        .is_some_and(|held| held.value.is_scalar());
                    let scalars = event_values && previous.is_scalar() && new_scalar;
                    let new = scalars
                        .then(|| self.resolved_at(key, ctx).map(|held| held.value.clone()))
                        .flatten();
                    out.events.push(SettingChanged {
                        key,
                        target: self.target_of(ctx),
                        position: self
                            .resolved_at(key, ctx)
                            .map_or(previous_position, |held| held.position),
                        cause,
                        version: 0,
                        invocation,
                        old: scalars.then(|| previous.clone()),
                        new,
                    });
                }
                self.mark_dependents(key, ctx);
            } else if moved && self.pass.origins_followed {
                // The value stayed, where it comes from moved: no `setting.changed` (the copies
                // and the modules see no value move), the event of the origin alone. It takes the
                // number of the pass, reserved for it when no version goes out: a follower orders
                // it after what it read before.
                self.reserve_number();
                out.origin_events.push(SettingChanged {
                    key,
                    target: self.target_of(ctx),
                    position: fresh.position,
                    cause,
                    version: 0,
                    invocation,
                    old: None,
                    new: None,
                });
            }
            if value_changed || source_changed {
                self.mark_profile_change(key, ctx, &previous);
            }
            // The person turns the following off: a value of the session (a test, the CI) is
            // no choice of theirs, and poses nothing.
            if value_changed
                && matches!(ctx, Ctx::User(_))
                && previous == SettingValue::Bool(true)
                && matches!(
                    self.resolved_at(key, ctx).map(|held| held.position),
                    Some(Position::Direct {
                        source: Source::User,
                        ..
                    })
                )
                && self.info(key).is_some_and(|info| {
                    core::ptr::eq(info.decl, crate::commands::follow_platform_decl())
                })
            {
                self.stop_following(ctx);
            }
            // Written to the value its rule made wait for a setting it reads, it waits for
            // nothing any more: it runs at once.
            if value_changed || self.leaves_wait(key, ctx, (previous_position, fresh.position)) {
                self.settle_running(key, ctx, (previous, previous_from, invocation), out);
            } else {
                release_into(previous, &mut out.released_values);
                // The same value, given by the rule now or no longer: the origin of what runs
                // is published alone, at once, with nothing to reload. While a value waits,
                // what runs keeps its origin.
                if origin_moved && !self.waits(key, ctx) {
                    self.touch_origin(key, ctx);
                }
            }
        }
    }

    /// When a selector changes, marks the settings of its former and its new profile.
    fn mark_profile_change(&mut self, key: SettingKey, ctx: Ctx, previous: &SettingValue) {
        let Some(selects) = self.info(key).and_then(|info| info.decl.selects) else {
            return;
        };
        // A selector holds a boolean or a name: both scalars, read without a copy to free.
        let name_of = |value: Option<&SettingValue>| match value {
            Some(SettingValue::Name(name)) => Some(*name),
            _ => None,
        };
        let free = matches!(selects, Selects::Free(_));
        // The free profile once, or the former and the new profile of the group.
        let chosen: [Option<Option<t3dd_collections::NameId>>; CHOSEN_PROFILES] = if free {
            [Some(None), None]
        } else {
            let new = self.resolved_at(key, ctx).map(|held| &held.value);
            [name_of(Some(previous)).map(Some), name_of(new).map(Some)]
        };
        for name in chosen.into_iter().flatten() {
            let count = self
                .profile_of(key, name, free)
                .map_or(0, |profile| profile.values.len());
            for at in 0..count {
                let Some(profile_key) = self
                    .profile_of(key, name, free)
                    .and_then(|profile| profile.values.get(at))
                    .map(|(held, _)| *held)
                else {
                    continue;
                };
                self.mark_reached(profile_key, key, ctx);
            }
        }
    }

    /// The profile `name` of the group selector `selector`, or, without a name, the profile
    /// of the free selector `selector`.
    fn profile_of(
        &self,
        selector: SettingKey,
        name: Option<t3dd_collections::NameId>,
        free: bool,
    ) -> Option<&crate::registry::profiles::CompiledProfile> {
        match name {
            Some(name) => self.book.find(selector, name),
            None if free => self.book.free(selector),
            None => None,
        }
    }

    /// After the effective value of `key` in `ctx` changed: the running value follows, or
    /// waits for the reload of its target.
    fn settle_running(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        (previous, previous_from, invocation): (SettingValue, (Position, bool), u64),
        out: &mut VersionOut,
    ) {
        let Some(after) = self.resolved_at(key, ctx) else {
            release_into(previous, &mut out.released_values);
            return;
        };
        let by_rule = after.position.by_rule();
        let target = self.effect_for(key, ctx, Some(after.position));
        let held = self
            .pending
            .iter()
            .position(|pending| pending.key == key && pending.ctx == ctx);
        let decided = wait_after(
            target,
            held.and_then(|at| self.pending.get(at)),
            &after.value,
        );
        match (decided, held) {
            (WaitAfter::Ends | WaitAfter::Back, Some(at)) => {
                let pending = self.pending.swap_remove(at);
                let place = self.target_of(ctx);
                self.pass.waits.push(Wait {
                    key,
                    place,
                    step: WaitStep::Ends,
                    target: pending.target,
                    invocation,
                });
                release_into(pending.running, &mut out.released_values);
                release_into(previous, &mut out.released_values);
                if decided == WaitAfter::Ends {
                    self.touch(key, ctx);
                } else if by_rule != pending.running_from.0.by_rule() {
                    // Back to the value that runs, given from elsewhere: its origin alone.
                    self.touch_origin(key, ctx);
                }
            }
            (WaitAfter::Begins(target), _) => {
                let place = self.target_of(ctx);
                self.pass.waits.push(Wait {
                    key,
                    place,
                    step: WaitStep::Begins,
                    target,
                    invocation,
                });
                self.pending.push(Pending {
                    key,
                    ctx,
                    running: previous,
                    running_from: previous_from,
                    target,
                });
            }
            (WaitAfter::Keeps(target), _) => {
                // The value that waits changed: said, so that what reads the waits takes the
                // new one, never the one it replaced.
                let place = self.target_of(ctx);
                self.pass.waits.push(Wait {
                    key,
                    place,
                    step: WaitStep::Changes,
                    target,
                    invocation,
                });
                release_into(previous, &mut out.released_values);
            }
            (WaitAfter::Runs | WaitAfter::Ends | WaitAfter::Back, _) => {
                release_into(previous, &mut out.released_values);
                self.touch(key, ctx);
            }
        }
    }

    /// The target a new value of `key` in `ctx`, given at `position`, waits for: its own
    /// moment, or the later moment of a setting its rule reads that waits.
    fn effect_for(
        &self,
        key: SettingKey,
        ctx: Ctx,
        position: Option<Position>,
    ) -> Option<ReloadTarget> {
        let info = self.info(key)?;
        let mut target = match info.decl.takes_effect {
            TakesEffect::Reload { target, .. } => Some(target),
            TakesEffect::NextBoundary | TakesEffect::Build { .. } => None,
        };
        if position.is_some_and(|position| position.by_rule()) {
            for read in &info.reads_settings {
                let inner = self.ctx_for(*read, ctx);
                if let Some(pending) = self
                    .pending
                    .iter()
                    .find(|pending| pending.key == *read && pending.ctx == inner)
                    && target.is_none_or(|own| pending.target.lateness() > own.lateness())
                {
                    target = Some(pending.target);
                }
            }
        }
        target
    }

    /// The running value of `key` in `ctx` changed: it is written into the reference of its
    /// set at once, so that what reads the state in the pass (a write that checks its
    /// combination, a world born in the pass) sees it, and `key` is listed among the values to
    /// publish, once. Listed already before a context born since, or, for a common value,
    /// before the position a context caught up to, it moves to the end: its former entry
    /// empties, and every context takes it once.
    fn touch(&mut self, key: SettingKey, ctx: Ctx) {
        self.settle_reference(key, ctx);
        self.list(key, ctx, true);
    }

    /// The running value of `key` in `ctx` stays, but comes from its rule now, or no longer:
    /// `key` is listed for its origin alone, unless its value is listed already. A setting per
    /// key publishes no origin: its field has one per key.
    fn touch_origin(&mut self, key: SettingKey, ctx: Ctx) {
        if self.info(key).is_some_and(|info| info.key_slot.is_none()) {
            self.list(key, ctx, false);
        }
    }

    /// Lists the set of `key` among those the pass marked, once: room was reserved at the
    /// freeze.
    fn mark_set(&mut self, key: SettingKey, out: &mut VersionOut) {
        let Some(set) = self.info(key).map(|info| info.set) else {
            return;
        };
        if let Some(state) = self.sets.get_mut(set)
            && !core::mem::replace(&mut state.marked, true)
        {
            out.changed_sets.push(set);
            self.pass.marked_sets.push(set);
        }
    }

    /// Whether the value of `key` in `ctx` waits for a reload.
    fn waits(&self, key: SettingKey, ctx: Ctx) -> bool {
        crate::registry::waiting(&self.pending, key, ctx).is_some()
    }

    /// Whether the value of `key` in `ctx`, which stays but goes from the position `before` to
    /// `after`, waits for a target it has no more to wait for: the one of a setting its rule
    /// read.
    fn leaves_wait(
        &self,
        key: SettingKey,
        ctx: Ctx,
        (before, after): (Position, Position),
    ) -> bool {
        before.by_rule() != after.by_rule()
            && self.waits(key, ctx)
            && self.effect_for(key, ctx, Some(after)).is_none()
    }

    /// Lists `key` in `ctx` among what the pass publishes: its value when `value_moved`, or its
    /// origin alone (`touch`, `touch_origin`).
    fn list(&mut self, key: SettingKey, ctx: Ctx, value_moved: bool) {
        let common = self.ctx_for(key, ctx) == Ctx::Common;
        let end = self.touched.len();
        // Moved past this position: a context born after it, or caught up past it.
        let born_at = self.pass.born.last().map_or(0, |&(_, before)| before);
        let past = if common {
            born_at.max(self.pass.caught_max)
        } else {
            born_at
        };
        let Some(held) = self.resolved_at_mut(key, ctx) else {
            return;
        };
        held.value_listed |= value_moved;
        let listed = held
            .listed
            .map(|at| usize::try_from(at).unwrap_or(usize::MAX));
        match listed {
            None => {
                held.listed = u32::try_from(end).ok();
                self.touched.push(Some((key, ctx)));
            }
            Some(at) if at < past => {
                held.listed = u32::try_from(end).ok();
                if let Some(entry) = self.touched.get_mut(at) {
                    *entry = None;
                }
                self.touched.push(Some((key, ctx)));
            }
            Some(_) => {}
        }
    }

    /// Writes the running value of `key` in `ctx` into the reference that holds it: the common
    /// reference of its set, or the copy of the context. The copies the other contexts hold of
    /// a common value follow at the end of the pass (`publish_one`), once. The former texts
    /// and lists leave to be freed off the frame; the value is read in place, never copied.
    fn settle_reference(&mut self, key: SettingKey, ctx: Ctx) {
        let Some(info) = self.info(key) else {
            return;
        };
        let (set, field, key_slot, slot) = (info.set, info.field, info.key_slot, info.slot);
        let ctx = self.ctx_for(key, ctx);
        let Self {
            pending,
            common,
            sets,
            tracks,
            outputs,
            users,
            leaving,
            ..
        } = self;
        let (value, reference) = match ctx {
            Ctx::Common => (
                running_of(pending, key, ctx, common.get(key.index())),
                sets.get_mut(set).map(|state| &mut *state.reference),
            ),
            Ctx::Track(at) | Ctx::Output(at) | Ctx::User(at) => {
                let contexts = match ctx {
                    Ctx::Track(_) => tracks,
                    Ctx::Output(_) => outputs,
                    _ => users,
                };
                let Some(Context {
                    values, references, ..
                }) = contexts.get_mut(at)
                else {
                    return;
                };
                (
                    running_of(pending, key, ctx, values.get(slot)),
                    references
                        .iter_mut()
                        .find(|(held, _)| *held == set)
                        .map(|(_, reference)| &mut **reference),
                )
            }
        };
        if let (Some(value), Some(reference)) = (value, reference) {
            // A running value is of the kind of its setting: the write cannot miss.
            let written = put_at(reference, field, key_slot, value, leaving);
            debug_assert!(written.is_ok(), "{RUNNING_VALUE_FITS}");
        }
    }

    /// Writes into the copies the context `ctx` holds the common values the pass changed
    /// since they last caught up: a check in the context sees the earlier entries of the pass,
    /// as a check on the common reference does. Only what was listed since is read: a run of
    /// writes in a context catches up once, and writes alternated with common changes catch up
    /// each change once.
    fn catch_up_copy(&mut self, ctx: Ctx) {
        let end = self.touched.len();
        let Self {
            touched,
            settings,
            pending,
            common,
            tracks,
            outputs,
            users,
            leaving,
            pass,
            ..
        } = self;
        let (contexts, scope, at) = match ctx {
            Ctx::Common => return,
            Ctx::Track(at) => (tracks, Scope::Track, at),
            Ctx::Output(at) => (outputs, Scope::Output, at),
            Ctx::User(at) => (users, Scope::User, at),
        };
        let Some(context) = contexts.get_mut(at) else {
            return;
        };
        if context.caught >= end {
            return;
        }
        let since = touched.get(context.caught..).unwrap_or_default();
        catch_up(
            &mut context.references,
            scope,
            (since, settings, pending, common),
            leaving,
        );
        context.caught = end;
        pass.caught_max = pass.caught_max.max(end);
    }

    /// Whether a set can be judged in `ctx`: the common context, or a live one, whose copies
    /// then catch up (`catch_up_copy`).
    fn caught_up(&mut self, ctx: Ctx) -> bool {
        if ctx == Ctx::Common {
            return true;
        }
        if self.context(ctx).is_none() {
            return false;
        }
        self.catch_up_copy(ctx);
        true
    }

    /// Whether the context `ctx` was born in the pass after the value listed at `entry` was
    /// touched: its copies hold that value already, the version does not carry it to it.
    fn born_after(&self, ctx: Ctx, entry: usize) -> bool {
        if self.pass.born.is_empty() {
            return false;
        }
        let Some(name) = self.context(ctx).map(|context| context.name) else {
            return false;
        };
        self.pass
            .born
            .iter()
            .any(|(born, before)| *born == name && entry < *before)
    }

    // ----- publication -----------------------------------------------------------------

    /// Makes the version of the touched values: one buffer per target, the changed bits of
    /// the sets updated; the references hold the values already (`touch`).
    fn publish(&mut self, out: &mut VersionOut) -> Option<SettingsVersion> {
        if self.touched.is_empty() {
            return None;
        }
        let number = self.reserve_number();
        let mut deltas = self.spare_versions.pop().unwrap_or_default();
        let mut touched = core::mem::take(&mut self.touched);
        for (entry, listed) in touched.iter().enumerate() {
            // An entry emptied: its value moved after a birth, and is published there.
            let Some((key, ctx)) = *listed else {
                continue;
            };
            let value_moved = self.resolved_at_mut(key, ctx).is_some_and(|held| {
                held.listed = None;
                core::mem::take(&mut held.value_listed)
            });
            self.publish_one(key, ctx, (number, entry, value_moved), &mut deltas, out);
        }
        touched.clear();
        self.touched = touched;
        let capacity = crate::registry::delta_capacity(&self.own);
        for delta in &mut deltas {
            delta.finish();
            if delta.len() > capacity {
                t3dd_journal::journal!(
                    info,
                    crate::CHANNEL,
                    t3dd_base::joined_text!(
                        "a version held {} fields for one target, past ",
                        crate::RegistrySettings::DELTA_CAPACITY_NAME
                    ),
                    delta.len()
                );
            }
        }
        self.pass.caught_max = 0;
        for context in self
            .tracks
            .iter_mut()
            .chain(self.outputs.iter_mut())
            .chain(self.users.iter_mut())
        {
            // Every copy holds every common value of the pass now; the list starts again.
            context.caught = 0;
            if let Some(at) = context.delta.take()
                && let Some(tick) = context.apply_at.take()
                && let Some(delta) = deltas.get_mut(at)
            {
                delta.set_tick(tick);
            }
        }
        Some(SettingsVersion::new(number, deltas))
    }

    /// Publishes the running value of `key` in `ctx`, listed at `entry` of the pass, to every
    /// target it reaches, but a context born in the pass after it was touched. Without
    /// `value_moved`, its origin alone: no copy is written, no field marked changed.
    fn publish_one(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        (number, entry, value_moved): (u64, usize, bool),
        deltas: &mut Vec<TrackDelta>,
        out: &mut VersionOut,
    ) {
        let Some(info) = self.info(key) else {
            return;
        };
        let (set, field, key_slot, scope) = (info.set, info.field, info.key_slot, info.decl.scope);
        let Some(by_rule) = self.running_by_rule_at(key, ctx) else {
            return;
        };
        let value = if value_moved {
            let Some(value) = self.running_at(key, ctx) else {
                return;
            };
            Some(value.clone())
        } else {
            None
        };
        let Some(state) = self.sets.get(set) else {
            return;
        };
        let (decl, scoped) = (state.decl, state.scoped);
        match ctx {
            Ctx::Common => {
                if value_moved {
                    self.mark_set(key, out);
                    if let Some(state) = self.sets.get_mut(set) {
                        state.changed.mark(field);
                    }
                }
                // Each target reached, and whether its contexts hold a copy of the set.
                let holds = |scope: Scope| {
                    crate::registry::scope_rank(scope).is_some_and(|slot| scoped[slot])
                };
                let reach = [
                    (
                        scope != Scope::Track,
                        holds(Scope::Track),
                        self.tracks.len(),
                        Ctx::Track as fn(usize) -> Ctx,
                    ),
                    (
                        scope != Scope::Output && holds(Scope::Output),
                        true,
                        self.outputs.len(),
                        Ctx::Output,
                    ),
                    (
                        scope != Scope::User && holds(Scope::User),
                        true,
                        self.users.len(),
                        Ctx::User,
                    ),
                ];
                for (reached, copies, count, make) in reach {
                    if !reached {
                        continue;
                    }
                    for at in 0..count {
                        if self.born_after(make(at), entry) {
                            continue;
                        }
                        if copies && let Some(value) = &value {
                            self.copy_common(make(at), (set, field, key_slot), value, entry);
                        }
                        self.push_delta(
                            make(at),
                            (set, decl, field, key_slot),
                            (value.clone(), by_rule),
                            number,
                            (deltas, &mut out.released_values),
                        );
                    }
                }
                release_moved(value, &mut out.released_values);
            }
            _ if self.born_after(ctx, entry) => release_moved(value, &mut out.released_values),
            _ => self.push_delta(
                ctx,
                (set, decl, field, key_slot),
                (value, by_rule),
                number,
                (deltas, &mut out.released_values),
            ),
        }
    }

    /// Writes `value`, the running common value of a field of `set` the pass listed at `entry`,
    /// into the copy the context `ctx` holds of the set, if it holds one: once per pass, at
    /// its publication (`publish_one`), unless the context caught up past it already.
    fn copy_common(
        &mut self,
        ctx: Ctx,
        (set, field, key_slot): (usize, FieldIndex, Option<u32>),
        value: &SettingValue,
        entry: usize,
    ) {
        let Self {
            tracks,
            outputs,
            users,
            leaving,
            ..
        } = self;
        let context = match ctx {
            Ctx::Track(at) => tracks.get_mut(at),
            Ctx::Output(at) => outputs.get_mut(at),
            Ctx::User(at) => users.get_mut(at),
            Ctx::Common => None,
        };
        // A context that caught up past the entry holds the value already.
        if let Some((_, copy)) = context
            .filter(|context| context.caught <= entry)
            .and_then(|context| context.references.iter_mut().find(|(held, _)| *held == set))
        {
            let written = put_at(&mut **copy, field, key_slot, value, leaving);
            debug_assert!(written.is_ok(), "{RUNNING_VALUE_FITS}");
        }
    }

    fn push_delta(
        &mut self,
        ctx: Ctx,
        (set, decl, field, key_slot): (
            usize,
            &'static crate::decl::SettingSetDecl,
            FieldIndex,
            Option<u32>,
        ),
        (value, by_rule): (Option<SettingValue>, bool),
        number: u64,
        (deltas, released): (&mut Vec<TrackDelta>, &mut Vec<SettingValue>),
    ) {
        let capacity = crate::registry::delta_capacity(&self.own);
        let Some((held, target)) = self
            .context(ctx)
            .map(|context| (context.delta, context.target()))
        else {
            // A context gone: the value it would have taken leaves to be freed off the frame.
            release_moved(value, released);
            return;
        };
        let at = match held {
            Some(at) => at,
            None => {
                let mut delta = self
                    .spare_deltas
                    .pop()
                    .unwrap_or_else(|| TrackDelta::with_capacity(capacity));
                delta.reset(target, number);
                deltas.push(delta);
                let at = deltas.len() - 1;
                if let Some(context) = self.context_mut(ctx) {
                    context.delta = Some(at);
                }
                at
            }
        };
        match deltas.get_mut(at) {
            Some(delta) => delta.push(set, decl, (field, key_slot), (value, by_rule)),
            None => release_moved(value, released),
        }
    }

    // ----- worlds, outputs, user profiles ------------------------------------------------

    /// A world is born (node S2 of the service batch, after it made the world): its settings
    /// per world are resolved, its scene included, and its copies are made, to insert before
    /// its step 0.
    pub fn track_born(
        &mut self,
        track: TrackId,
        name: Option<NameKey>,
        scene: Option<PreparedSource>,
    ) -> PublishedCopies {
        if let Some(ctx) = self.track_ctx(track) {
            return copies_for(self, ctx);
        }
        let (own, errors) = self.own_file(FileLayer::Scene(track), scene);
        self.born(ContextName::Track(track, name), Scope::Track, own, errors)
    }

    /// A world is removed: its entries and values go.
    pub fn track_removed(&mut self, track: TrackId) {
        if let Some(Ctx::Track(at)) = self.track_ctx(track) {
            let gone = self.tracks.remove(at);
            self.forget_context(Ctx::Track(at), gone.target());
        }
    }

    /// An output stage is born: its settings per output are resolved, and its copies made.
    pub fn output_born(&mut self, name: NameKey) -> PublishedCopies {
        if let Some(ctx) = self.context_of(Address::Output(name)) {
            return copies_for(self, ctx);
        }
        self.born(
            ContextName::Output(name),
            Scope::Output,
            SourceSnapshot::default(),
            Vec::new(),
        )
    }

    /// An output stage is removed.
    pub fn output_removed(&mut self, name: NameKey) {
        if let Some(Ctx::Output(at)) = self.context_of(Address::Output(name)) {
            let gone = self.outputs.remove(at);
            self.forget_context(Ctx::Output(at), gone.target());
        }
    }

    /// A user profile comes in, with its file when it has one.
    pub fn user_born(
        &mut self,
        id: UserProfileId,
        file: Option<PreparedSource>,
    ) -> PublishedCopies {
        if let Some(ctx) = self.context_of(Address::User(id)) {
            return copies_for(self, ctx);
        }
        let (own, errors) = self.own_file(FileLayer::UserProfile(id), file);
        self.born(ContextName::User(id), Scope::User, own, errors)
    }

    /// The own file of a context born, of `layer`, checked (`validate_snapshot`): its entries
    /// kept, and the lines its reading and its check refused. Empty, allocating nothing, when
    /// the context is born without a file.
    fn own_file(
        &mut self,
        layer: FileLayer,
        file: Option<PreparedSource>,
    ) -> (SourceSnapshot, Vec<FileError>) {
        let Some(prepared) = file else {
            return (SourceSnapshot::default(), Vec::new());
        };
        let (mut own, mut errors) = (prepared.snapshot, prepared.errors);
        self.validate_snapshot(layer, &mut own, &mut errors);
        (own, errors)
    }

    /// A user profile is created: the settings per user whose default reads the facts of
    /// accessibility of the platform (`platform.a11y.*`) are written into its file as its
    /// starting values, then kept stable. Gives its copies and the values written, for the
    /// file. A profile that is live already is refused: its file is never written again.
    pub fn user_create(
        &mut self,
        id: UserProfileId,
    ) -> Result<(PublishedCopies, Vec<(SettingKey, SettingValue)>), SettingsError> {
        if self.context_of(Address::User(id)).is_some() {
            return Err(SettingsError::UserProfileExists(id));
        }
        let copies = self.user_born(id, None);
        let Some(ctx) = self.context_of(Address::User(id)) else {
            return Ok((copies, Vec::new()));
        };
        // A profile that follows the platform poses nothing: without an entry, its settings
        // follow the facts.
        if self.follows_platform(ctx) {
            return Ok((copies, Vec::new()));
        }
        let mut written = Vec::new();
        for at in 0..self.settings.len() {
            let Some(key) = crate::registry::key_at(at) else {
                continue;
            };
            let Some(info) = self.info(key) else {
                continue;
            };
            if info.decl.scope != Scope::User || !reads_platform(info.decl) {
                continue;
            }
            let value = self
                .resolved_at(key, ctx)
                .map(|held| held.value.clone())
                .unwrap_or_default();
            let entry = SourceEntry {
                value: EntryValue::Value(value.clone()),
                origin: ValueOrigin::Code,
            };
            self.pose(key, ctx, Source::User, Some(entry));
            written.push((key, value));
        }
        Ok((copies, written))
    }

    /// Whether the user profile `ctx` follows the facts of the platform
    /// (`setting.user.follow_platform`); not when the set of the setting is not declared.
    fn follows_platform(&self, ctx: Ctx) -> bool {
        self.key_of(crate::commands::UserSettings::FOLLOW_PLATFORM)
            .and_then(|key| self.resolved_at(key, ctx))
            .is_some_and(|held| held.value == SettingValue::Bool(true))
    }

    /// `setting.user.follow_platform` turned off by the person for the user profile `ctx`: the
    /// settings that followed the platform, still at their derived default, get their value of
    /// the moment posed in the profile, the choice of the person from now on; a value a source
    /// gives (the session, the file of the player) is left to it. No value changes; the
    /// profile's file is to be written.
    fn stop_following(&mut self, ctx: Ctx) {
        let follow = crate::commands::follow_platform_decl();
        let Some(rank) = crate::registry::scope_rank(Scope::User) else {
            return;
        };
        let mut posed = false;
        for at in 0..self.scoped[rank].len() {
            let key = self.scoped[rank][at];
            let Some(info) = self.info(key) else {
                continue;
            };
            if core::ptr::eq(info.decl, follow) || !reads_platform(info.decl) {
                continue;
            }
            let Some(value) = self
                .resolved_at(key, ctx)
                .filter(|held| follows_rule(held.position))
                .map(|held| held.value.clone())
            else {
                continue;
            };
            let entry = SourceEntry {
                value: EntryValue::Value(value),
                origin: ValueOrigin::Code,
            };
            self.pose(key, ctx, Source::User, Some(entry));
            // Resolved again in this drain: the same value, now from the profile.
            self.mark(key, ctx);
            posed = true;
        }
        if posed && let Some(ContextName::User(id)) = self.context(ctx).map(|context| context.name)
        {
            self.pass.users_posed.push(id);
        }
    }

    /// A user profile goes.
    pub fn user_removed(&mut self, id: UserProfileId) {
        if let Some(Ctx::User(at)) = self.context_of(Address::User(id)) {
            let gone = self.users.remove(at);
            self.forget_context(Ctx::User(at), gone.target());
        }
    }

    /// Makes a context, resolves its settings in the order of the dependencies, and gives
    /// its copies. `errors` are the lines its own file `own` lost at its reading and at its
    /// check (`validate_snapshot`). A reload of the same file answers them apart from what its
    /// judgment refuses (`SwapOutcome::errors` and `SwapOutcome::refused`,
    /// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
    /// point 49 (c)); a birth has one list, `PublishedCopies::refused`, which holds both: these
    /// lines first, then those the judgment takes out.
    fn born(
        &mut self,
        name: ContextName,
        scope: Scope,
        own: SourceSnapshot,
        errors: Vec<FileError>,
    ) -> PublishedCopies {
        let Some(rank) = crate::registry::scope_rank(scope) else {
            return PublishedCopies::default();
        };
        // The lists of the file of a user profile refused for the cap are those of this
        // loading, as at a swap of its file.
        let mut refused_lists = Vec::new();
        if scope == Scope::User {
            lists_refused_for_cap(&errors, &mut refused_lists);
        }
        // Every value is resolved below, in the order of the dependencies: nothing is read
        // before it is resolved, so nothing is copied as a provisional value.
        let values = (0..self.scoped[rank].len())
            .map(|_| Resolved::new(SettingValue::Empty, Position::Default { derived: false }))
            .collect();
        let references = self
            .sets
            .iter()
            .enumerate()
            .filter(|(_, state)| state.scoped[rank])
            .map(|(at, state)| (at, state.reference.clone_set()))
            .collect();
        let context = Context {
            name,
            values,
            session: Vec::new(),
            own,
            refused_lists,
            imposed: Vec::new(),
            imposed_before: Vec::new(),
            before_kept: false,
            authority: None,
            apply_at: None,
            references,
            delta: None,
            // Its copies are made from the common references: they hold every common value.
            caught: self.touched.len(),
        };
        let ctx = match scope {
            Scope::Track => {
                self.tracks.push(context);
                Ctx::Track(self.tracks.len() - 1)
            }
            Scope::Output => {
                self.outputs.push(context);
                Ctx::Output(self.outputs.len() - 1)
            }
            _ => {
                self.users.push(context);
                Ctx::User(self.users.len() - 1)
            }
        };
        // Born in a pass: its copies hold the state of the moment; the version carries to it
        // only what changes after its birth. A value touched before and changed again after
        // moves after the birth (`touch`).
        if self.pass.open {
            self.pass.born.push((name, self.touched.len()));
        }
        // The command line aimed at this context, waiting for it.
        for at in 0..self.deferred.len() {
            if self.context_of(self.deferred[at].0) != Some(ctx) {
                continue;
            }
            let (_, key, entry) = self.deferred[at].clone();
            if let Some(context) = self.context_mut(ctx) {
                sorted_pose(&mut context.session, key, Some(entry));
            }
        }
        self.resolve_born(ctx, rank);
        // Its own file judged in it, on the structure it gives: a line refused leaves, the context
        // is resolved again without it, and the copies say the refusal. Only its own lines leave:
        // the common structure was judged already, and the context differs from it by them.
        let own = match scope {
            Scope::Track => Some(Position::direct(Source::Scene, false)),
            Scope::User => Some(Position::direct(Source::User, true)),
            _ => None,
        };
        // Without a line of its own, its structure is the common one, judged already: nothing
        // is judged.
        let own_lines = self
            .context(ctx)
            .is_some_and(|context| !context.own.values.is_empty() || !context.session.is_empty());
        // Only the refusals of this birth go with its copies: first the lines its file lost at
        // its reading and its check, each at its place in its file, then those the judgment
        // takes out.
        let before = self.judging.errors.len();
        if !errors.is_empty() {
            // The file and the layer of the context when it is there; otherwise no file, the
            // session's layer: the refusals are kept all the same.
            let context = self.context(ctx);
            let path = context
                .and_then(|context| context.own.origin.as_ref())
                .map(|origin| origin.path.clone())
                .unwrap_or_default();
            let layer = context.map_or(FileLayer::Session, |context| context.name.own_layer());
            self.judging
                .errors
                .extend(errors.into_iter().map(|error| (path.clone(), layer, error)));
        }
        if let (Some(position), true, true) = (own, self.judging.on, own_lines) {
            self.judging.arriving = Some(Arriving {
                position,
                ctx,
                keys_only: false,
            });
            self.judging.own_only = true;
            self.note_all_judged(ctx, Some(scope));
            // The work waiting for the next pass (values imposed on another world) is set aside,
            // its capacity kept, and given back after.
            core::mem::swap(&mut self.work, &mut self.judging.waiting);
            // The path of a pass: the line that leaves is marked in the context, what it reaches is
            // resolved again, and each set a new value reaches is judged again.
            while let Some(removed) = self.judge_step() {
                self.mark(removed.key, removed.ctx);
                self.resettle();
            }
            core::mem::swap(&mut self.work, &mut self.judging.waiting);
            self.judging.arriving = None;
            self.judging.own_only = false;
            // A set no line of the world mends is said with the refusals of the birth.
            while let Some((at_ctx, type_name)) = self.next_unmended() {
                let message = format!(
                    "{type_name}: its check refuses in {}, and no line of its own can leave",
                    self.context_text(at_ctx)
                )
                .into_boxed_str();
                let layer = self
                    .context(at_ctx)
                    .map_or(FileLayer::Session, |context| context.name.own_layer());
                self.judging.errors.push((
                    Box::default(),
                    layer,
                    FileError::unplaced(codes::INVALID_COMBINATION, message),
                ));
            }
        }
        let mut copies = copies_for(self, ctx);
        copies.take_refused(&mut self.judging.errors, before);
        copies
    }

    /// Resolves every setting of the context `ctx`, of the scope of rank `rank`, in the order
    /// of the dependencies, and writes each into the references of the context.
    fn resolve_born(&mut self, ctx: Ctx, rank: usize) {
        let mut leaving = core::mem::take(&mut self.leaving);
        for at in 0..self.scoped_order[rank].len() {
            let key = self.scoped_order[rank][at];
            let fresh = self.resolve(key, ctx, &mut leaving);
            let field = self
                .info(key)
                .map(|info| (info.set, info.field, info.key_slot));
            if let Some((set, field, key_slot)) = field
                && let Some(context) = self.context_mut(ctx)
                && let Some((_, reference)) =
                    context.references.iter_mut().find(|(held, _)| *held == set)
            {
                // A resolved value is of the kind of its setting: the write cannot miss.
                let written = write_at(&mut **reference, field, key_slot, &fresh.value);
                debug_assert!(written.is_ok(), "{RESOLVED_VALUE_FITS}");
            }
            if let Some(held) = self.resolved_at_mut(key, ctx) {
                *held = fresh;
            }
        }
        self.leaving = leaving;
    }

    /// Forgets a context removed, which was `place`: its waiting values go and their waits end
    /// (`setting.pending.changed`), the contexts after it move down.
    fn forget_context(&mut self, gone: Ctx, place: PublishTarget) {
        let shift = |ctx: Ctx| match (ctx, gone) {
            (Ctx::Track(at), Ctx::Track(removed)) if at > removed => Ctx::Track(at - 1),
            (Ctx::Output(at), Ctx::Output(removed)) if at > removed => Ctx::Output(at - 1),
            (Ctx::User(at), Ctx::User(removed)) if at > removed => Ctx::User(at - 1),
            (other, _) => other,
        };
        // Each wait of the context gone ends with it, and says so.
        let waits = &mut self.pass.waits;
        self.pending.retain(|pending| {
            let kept = pending.ctx != gone;
            if !kept {
                waits.push(Wait {
                    key: pending.key,
                    place: Some(place),
                    step: WaitStep::Ends,
                    target: pending.target,
                    invocation: 0,
                });
            }
            kept
        });
        for pending in &mut self.pending {
            pending.ctx = shift(pending.ctx);
        }
        // The sets said refused in the context gone go with it; the others follow theirs.
        self.judging.said.retain(|(_, ctx)| *ctx != gone);
        for (_, ctx) in &mut self.judging.said {
            *ctx = shift(*ctx);
        }
        // The work waiting for the next batch (values imposed, released) follows its
        // context, and that of the context gone goes with it.
        if !self.work.is_empty() {
            let mut work = core::mem::take(&mut self.work).into_vec();
            work.retain(|Reverse((_, _, ctx))| *ctx != gone);
            for Reverse((_, _, ctx)) in &mut work {
                *ctx = shift(*ctx);
            }
            self.work = work.into();
        }
        // The positions kept in the list of the values the pass changed (a birth, what a
        // context caught up to) lose the entries of the context gone placed before them.
        let any_gone = self.touched.iter().any(|listed| of_gone(listed, gone));
        if any_gone {
            self.forget_listed(gone);
        }
        // The contexts after the one gone move down, in the list as in their arrays: done
        // before the positions are given back, which find each value by its context.
        for (_, ctx) in self.touched.iter_mut().flatten() {
            *ctx = shift(*ctx);
        }
        if any_gone {
            self.relist();
        }
    }

    /// Gives each value listed its position in the list of the values the pass changed.
    fn relist(&mut self) {
        for at in 0..self.touched.len() {
            if let Some((key, ctx)) = self.touched[at]
                && let Some(held) = self.resolved_at_mut(key, ctx)
            {
                held.listed = u32::try_from(at).ok();
            }
        }
    }

    /// Takes the values listed by the context `gone` out of the list of the values the pass
    /// changed: the positions kept (a birth, what a context caught up to) move down; the
    /// values listed are given their positions after the contexts are shifted (`relist`).
    fn forget_listed(&mut self, gone: Ctx) {
        let touched = &self.touched;
        let moved = |position: usize| {
            position
                - touched.get(..position).map_or(0, |before| {
                    before.iter().filter(|entry| of_gone(entry, gone)).count()
                })
        };
        for (_, before) in &mut self.pass.born {
            *before = moved(*before);
        }
        self.pass.caught_max = moved(self.pass.caught_max);
        for context in self
            .tracks
            .iter_mut()
            .chain(self.outputs.iter_mut())
            .chain(self.users.iter_mut())
        {
            context.caught = moved(context.caught);
        }
        self.touched.retain(|listed| !of_gone(listed, gone));
    }

    /// Imposes on the world `track` the values of its authority, valid from `tick`
    /// (DEC-136): they win over every source of the world, as a replay does; a write aimed
    /// at them is refused. Applied at the next batch.
    pub fn impose(
        &mut self,
        track: TrackId,
        values: &ImposedValues,
        tick: TickIndex,
    ) -> Result<(), SettingsError> {
        let ctx = self
            .track_ctx(track)
            .ok_or(SettingsError::UnknownTrack(track))?;
        let mut imposed: Vec<(SettingKey, SettingValue)> = Vec::with_capacity(values.len());
        for (key, value) in values.iter() {
            let info = self.info(key).ok_or(SettingsError::NotSimulation(""))?;
            if !info.decl.simulation || info.decl.scope != Scope::Track {
                return Err(SettingsError::NotSimulation(info.decl.name));
            }
            if info.kind.check(value).is_err() {
                return Err(SettingsError::NotSimulation(info.decl.name));
            }
            imposed.push((key, value.clone()));
        }
        imposed.sort_by_key(|(key, _)| *key);
        let Some(context) = self.context_mut(ctx) else {
            return Err(SettingsError::UnknownTrack(track));
        };
        let mut former = core::mem::replace(&mut context.imposed, imposed);
        context.authority = Some(values.authority);
        context.apply_at = Some(tick);
        let keys: Vec<SettingKey> = former
            .iter()
            .map(|(key, _)| *key)
            .chain(values.iter().map(|(key, _)| key))
            .collect();
        // What was imposed before this series comes back when a check refuses the imposition: kept,
        // moved, never copied; a second imposition in the same series keeps the first former one.
        // Moved into the buffer the world keeps: `former`, emptied, is freed here, off the task, as
        // before the series kept it.
        if !context.before_kept {
            context.before_kept = true;
            context.imposed_before.clear();
            context.imposed_before.append(&mut former);
            self.judging.imposed_kept = true;
        } else {
            for (_, value) in former {
                release_into(value, &mut self.leaving);
            }
        }
        for key in keys {
            self.mark(key, ctx);
        }
        self.dirty = true;
        Ok(())
    }

    /// The world `track` leaves its pair: its own sources decide again, and it keeps nothing
    /// of its authority, not even the imposition of before this series, which a refusal would
    /// otherwise bring back.
    pub fn release_imposed(&mut self, track: TrackId) {
        let Some(ctx) = self.track_ctx(track) else {
            return;
        };
        let mut leaving = core::mem::take(&mut self.leaving);
        let Some(context) = self.context_mut(ctx) else {
            self.leaving = leaving;
            return;
        };
        let former = core::mem::take(&mut context.imposed);
        context.authority = None;
        context.apply_at = None;
        // As at the end of a series.
        give_up_imposed_before(context, &mut leaving);
        // The values of the imposition in force leave by the same way, off the frame.
        for (key, value) in former {
            self.mark(key, ctx);
            release_into(value, &mut leaving);
        }
        self.leaving = leaving;
        self.dirty = true;
    }
}

/// The imposition of before the series that `context` keeps, given up: its values leave to be
/// freed off the frame, into `leaving`; the buffer stays with its world.
fn give_up_imposed_before(context: &mut Context, leaving: &mut Vec<SettingValue>) {
    context.before_kept = false;
    for (_, value) in context.imposed_before.drain(..) {
        release_into(value, leaving);
    }
}

/// Why a file that changed its shape left the profiles and the platforms as they were.
const SHAPE_NOT_COMPILED_MESSAGE: &str =
    "the shape of the file was not compiled by the task that reads the files";

/// What a check of a value needs of its setting, read once from what the registry knows.
struct ValuePlan {
    kind: crate::registry::kind::SettingKind,
    leaf: &'static t3dd_reflect::FieldDesc,
    set: usize,
    field: FieldIndex,
    key_slot: Option<u32>,
    path: t3dd_base::FieldPath,
}

/// The check of a set, written by a module, run on `set`: a check that panics refuses the
/// combination, never leaves a value tried in a reference (in a build that unwinds; one that
/// aborts stops there).
fn checked_by(
    check: crate::decl::SetCheck,
    set: &dyn crate::decl::SettingSetValue,
) -> Result<(), CombinationError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(set))).unwrap_or(Err(
        CombinationError {
            settings: &[],
            reason: "the check of the set failed: it stopped on a fault of its module",
        },
    ))
}

/// The check of a set: the combination of its values.
type SetCheckFn =
    fn(&dyn crate::decl::SettingSetValue) -> Result<(), crate::decl::CombinationError>;

/// What `catch_up` reads of the registry: the values the pass listed since the copies caught
/// up, the settings, the values that wait, the common values.
type PassState<'a> = (
    &'a [Option<(SettingKey, Ctx)>],
    &'a [crate::registry::SettingInfo],
    &'a [Pending],
    &'a [Resolved],
);

/// A value published, done with (`release_into`); nothing for an origin published alone.
fn release_moved(value: Option<SettingValue>, released: &mut Vec<SettingValue>) {
    if let Some(value) = value {
        release_into(value, released);
    }
}

/// Writes into `copies`, the copies a context of `scope` holds, the running common values of
/// the fields of another scope listed in `since`: one walk, each value to the copy of its set.
/// The former texts and lists go to `leaving`.
fn catch_up(
    copies: &mut [(usize, Box<dyn crate::decl::SettingSetValue>)],
    scope: Scope,
    (since, settings, pending, common): PassState<'_>,
    leaving: &mut Vec<SettingValue>,
) {
    for &(key, _) in since
        .iter()
        .flatten()
        .filter(|(_, ctx)| *ctx == Ctx::Common)
    {
        let Some(info) = settings
            .get(key.index())
            .filter(|info| info.decl.scope != scope)
        else {
            continue;
        };
        let Some((_, copy)) = copies.iter_mut().find(|(held, _)| *held == info.set) else {
            continue;
        };
        if let Some(value) = running_of(pending, key, Ctx::Common, common.get(key.index())) {
            let written = put_at(&mut **copy, info.field, info.key_slot, value, leaving);
            debug_assert!(written.is_ok(), "{RUNNING_VALUE_FITS}");
        }
    }
}

/// Checks `value` on `reference` as it would be after the write: its bounds through the
/// reflection and, when given, the check of the set. The value goes in and comes back in the
/// canonical form of its kind (`120` for a rate is `120/1`); for a setting per key, the former
/// value of the key is written back and given, for the caller to release, and only the cell
/// of that key is checked, as the reading of a file checks it: one check whatever the count of
/// keys, and the other keys never answer for it.
fn check_on_reference(
    reference: &mut dyn crate::decl::SettingSetValue,
    plan: &ValuePlan,
    value: &mut SettingValue,
    check: Option<SetCheckFn>,
) -> (Result<(), Refusal>, Option<SettingValue>) {
    let (kind, leaf) = (plan.kind, plan.leaf);
    let wrong = Refusal::WrongType { expected: kind };
    let cell = plan.key_slot.and_then(|slot| usize::try_from(slot).ok());
    let checked = |reference: &dyn crate::decl::SettingSetValue| {
        let reflected: &dyn Reflect = reference;
        let bounded = resolve(reflected, &plan.path)
            .and_then(|held| match cell {
                Some(slot) => held.field(slot).ok_or(ReflectError::NoSuchField),
                None => Ok(held),
            })
            .and_then(|held| check_bounds(leaf, held));
        match (bounded, check) {
            (Ok(()), Some(check)) => {
                checked_by(check, reference).map_err(|error| Refusal::InvalidCombination { error })
            }
            (Ok(()), None) => Ok(()),
            (Err(error), _) => Err(bounds_refusal(error, kind, leaf)),
        }
    };
    if plan.key_slot.is_none() {
        // In, checked, back out: a text or a list moves, nothing is copied nor freed.
        if reference.swap(plan.field, value).is_err() {
            return (Err(wrong), None);
        }
        let combined = checked(&*reference);
        if reference.swap(plan.field, value).is_err() {
            return (Err(wrong), None);
        }
        return (combined, None);
    }
    // A key of a setting per key holds a scalar: the former value is read, the value written,
    // checked, read back in the canonical form of its field (`Signed(5)` of an unsigned key is
    // `Unsigned(5)`), and the former written back.
    let former = read_at(&*reference, plan.field, plan.key_slot);
    if write_at(&mut *reference, plan.field, plan.key_slot, value).is_err() {
        return (Err(wrong), Some(former));
    }
    let combined = checked(&*reference);
    *value = read_at(&*reference, plan.field, plan.key_slot);
    if write_at(&mut *reference, plan.field, plan.key_slot, &former).is_err() {
        return (Err(wrong), Some(former));
    }
    (combined, Some(former))
}

/// Fixed (structure): the profiles a change of a selector touches at most: the former and the
/// new profile of a group (a free profile, once).
const CHOSEN_PROFILES: usize = 2;

/// The places of the resolution, from the strongest: the one table of their order, which
/// `visit_candidates` walks, and `strength` ranks the lines and a tried entry by.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Place {
    Imposed,
    SessionAimed,
    Session,
    SessionProfile,
    UserAimed,
    User,
    UserProfile,
    Scene,
    SceneProfile,
    Platform,
    PlatformProfile,
    Project,
    ProjectProfile,
    AllProjects,
    AllProjectsProfile,
    DeclaredProfile,
    Default,
}

/// The place of `position` in the walk of the resolution.
fn place_of(position: Position) -> Place {
    match position {
        Position::Imposed { .. } => Place::Imposed,
        Position::Direct {
            source, addressed, ..
        } => match (source, addressed) {
            (Source::Session, true) => Place::SessionAimed,
            (Source::Session, false) => Place::Session,
            (Source::User, true) => Place::UserAimed,
            (Source::User, false) => Place::User,
            (Source::Scene, _) => Place::Scene,
            (Source::Platform, _) => Place::Platform,
            (Source::Project, _) => Place::Project,
            (Source::AllProjects, _) => Place::AllProjects,
            (Source::Declared, _) => Place::Default,
        },
        Position::Profile { source, .. } => match source {
            Source::Session => Place::SessionProfile,
            Source::User => Place::UserProfile,
            Source::Scene => Place::SceneProfile,
            Source::Platform => Place::PlatformProfile,
            Source::Project => Place::ProjectProfile,
            Source::AllProjects => Place::AllProjectsProfile,
            Source::Declared => Place::DeclaredProfile,
        },
        Position::Default { .. } => Place::Default,
    }
}

/// Where a write of `value` in `source`, in `ctx`, stands in the resolution: its direct place,
/// `auto` when the value is the rule.
fn tried_position(source: Source, ctx: Ctx, value: &EntryValue) -> Position {
    with_auto(Position::direct(source, ctx != Ctx::Common), value)
}

/// Whether `at` is the place `posed`, whatever says whether its entry is the rule (`auto`): a
/// value and an `auto` written at one place stand at that place.
fn same_place(at: Position, posed: Position) -> bool {
    auto_at(at, false) == auto_at(posed, false)
}

/// The place `posed` of `entry`: `auto` when the entry is the rule.
fn with_auto(posed: Position, entry: &EntryValue) -> Position {
    auto_at(posed, matches!(entry, EntryValue::Auto))
}

/// `position`, a direct place said `auto` or not as `auto` says; any other place as it is.
fn auto_at(position: Position, auto: bool) -> Position {
    match position {
        Position::Direct {
            source,
            addressed,
            platform,
            ..
        } => Position::Direct {
            source,
            addressed,
            platform,
            auto,
        },
        other => other,
    }
}

/// What the resolution is given for `entry`: its value, or the rule.
fn candidate_of(entry: &EntryValue) -> CandidateRef<'_> {
    match entry {
        EntryValue::Value(value) => CandidateRef::Value(value, ValueOrigin::Code),
        EntryValue::Auto => CandidateRef::Auto(ValueOrigin::Code),
    }
}

/// A value `dry_values` gives the check of a set: one the registry resolved, which it keeps,
/// or one of a dry run, which the caller owns and may take while the check runs.
enum DryValue<'v> {
    /// A resolved value of the registry: read, or copied.
    Resolved(&'v SettingValue),
    /// A value tried: in place, taken, then given back, never copied; on a copy, read.
    Tried(&'v mut SettingValue),
}

/// The settings the rule of a derived default reads in a dry run, in `ctx`: a setting tried in
/// force at `posed` by its value tried, a default already recomputed by its new value, any other
/// as the registry resolved it.
struct TriedLookup<'r> {
    registry: &'r SettingsRegistry,
    ctx: Ctx,
    posed: Position,
    tried: &'r [(SettingKey, Resolved)],
    derived: &'r [(SettingKey, SettingValue)],
}

impl SettingLookup for TriedLookup<'_> {
    fn setting(&self, name: &str) -> Option<&SettingValue> {
        let Lookup::Found { key, .. } = self.registry.decl_index().lookup(name) else {
            return None;
        };
        if let Some((_, after)) = self
            .tried
            .iter()
            .find(|(tried_key, after)| *tried_key == key && same_place(after.position, self.posed))
        {
            return Some(&after.value);
        }
        if let Some((_, value)) = self.derived.iter().find(|(held, _)| *held == key) {
            return Some(value);
        }
        self.registry
            .resolved_at(key, self.registry.ctx_for(key, self.ctx))
            .map(|resolved| &resolved.value)
    }
}

impl DryValue<'_> {
    /// The value, to read.
    fn read(&self) -> &SettingValue {
        match self {
            Self::Resolved(value) => value,
            Self::Tried(value) => value,
        }
    }

    /// The value to hold for the check: a resolved one copied, a tried one taken, the empty
    /// value left in its place until it is given back.
    fn held(self) -> SettingValue {
        match self {
            Self::Resolved(value) => value.clone(),
            Self::Tried(value) => core::mem::take(value),
        }
    }
}

/// Where a dry run checks its value and judges a set: the registry itself, held to write
/// (`InPlace`), or a registry only read, on copies of the sets (`OnCopies`, `try_write`).
trait DrySupport {
    /// The registry, to read.
    fn registry(&self) -> &SettingsRegistry;
    /// The checks of `value` for `key` in `ctx` as a direct write checks it, leaving it in its
    /// canonical form.
    fn check_value(
        &mut self,
        at: (SettingKey, Ctx),
        value: &mut SettingValue,
        released: &mut Vec<SettingValue>,
    ) -> Result<(), Refusal>;
    /// The verdict on `set` in `ctx` of what `tried` gives at `posed`.
    fn judge(
        &mut self,
        judged: (usize, Ctx),
        tried: (Position, &mut [(SettingKey, Resolved)]),
        released: &mut Vec<SettingValue>,
    ) -> Result<(), Refusal>;
}

/// A dry run on the registry itself: in place, nothing copied.
struct InPlace<'r>(&'r mut SettingsRegistry);

impl DrySupport for InPlace<'_> {
    fn registry(&self) -> &SettingsRegistry {
        self.0
    }

    fn check_value(
        &mut self,
        (key, ctx): (SettingKey, Ctx),
        value: &mut SettingValue,
        _released: &mut Vec<SettingValue>,
    ) -> Result<(), Refusal> {
        self.0.check_written(key, ctx, value)
    }

    fn judge(
        &mut self,
        (set, ctx): (usize, Ctx),
        (posed, tried): (Position, &mut [(SettingKey, Resolved)]),
        released: &mut Vec<SettingValue>,
    ) -> Result<(), Refusal> {
        // What the judgment gives back goes to `released`, the list of the caller, which has
        // its room: the registry holds it while it judges, then gives it back.
        core::mem::swap(released, &mut self.0.leaving);
        let judged = if self.0.caught_up(ctx) {
            self.0.judge_tried((set, ctx), (posed, tried))
        } else {
            Ok(())
        };
        core::mem::swap(released, &mut self.0.leaving);
        judged
    }
}

/// A dry run on a registry only read: on copies, the one its value was checked on kept for
/// the judgment of its set in its context.
struct OnCopies<'r> {
    registry: &'r SettingsRegistry,
    copy: Option<(usize, Ctx, Box<dyn crate::decl::SettingSetValue>)>,
}

impl DrySupport for OnCopies<'_> {
    fn registry(&self) -> &SettingsRegistry {
        self.registry
    }

    fn check_value(
        &mut self,
        (key, ctx): (SettingKey, Ctx),
        value: &mut SettingValue,
        released: &mut Vec<SettingValue>,
    ) -> Result<(), Refusal> {
        let plan = self.registry.check_plan(key, value, true)?;
        let mut copy = self
            .registry
            .reference_caught_up(plan.set, ctx, released)
            .ok_or(Refusal::WrongType {
                expected: plan.kind,
            })?;
        // Its bounds, and its canonical form.
        check_on_reference(&mut *copy, &plan, value, None).0?;
        self.copy = Some((plan.set, ctx, copy));
        Ok(())
    }

    fn judge(
        &mut self,
        (set, ctx): (usize, Ctx),
        (posed, tried): (Position, &mut [(SettingKey, Resolved)]),
        released: &mut Vec<SettingValue>,
    ) -> Result<(), Refusal> {
        let kept = self
            .copy
            .take()
            .filter(|(held, at, _)| (*held, *at) == (set, ctx))
            .map(|(_, _, copy)| copy);
        let Some(mut copy) = kept.or_else(|| self.registry.reference_caught_up(set, ctx, released))
        else {
            return Ok(());
        };
        self.registry
            .judge_tried_on_copy((set, ctx), (posed, tried), (&mut *copy, released))
    }
}

/// The steps of a dry run of a write of `entry` for `key` in `ctx` from `source`, written once for
/// both supports: its value checked as a write checks it; its tried resolution, made once, which
/// the answer reads; its set judged on what the write would give, an `auto` by the value its rule
/// gives, in `ctx` and, for a common value, in each context that holds a copy of the set. Nothing
/// more for a set without a check. Refused as the write would be.
fn dry_run_steps(
    support: &mut dyn DrySupport,
    (key, ctx, set): (SettingKey, Ctx, usize),
    (source, entry): (Source, &mut EntryValue),
    released: &mut Vec<SettingValue>,
) -> Result<Resolved, Refusal> {
    let at = tried_position(source, ctx, entry);
    if let EntryValue::Value(value) = entry {
        support.check_value((key, ctx), value, released)?;
    }
    let entry = &*entry;
    let after = support
        .registry()
        .resolve_tried(key, ctx, (at, candidate_of(entry)), released);
    let checked = support
        .registry()
        .sets
        .get(set)
        .is_some_and(|state| state.decl.check.is_some());
    if !checked {
        return Ok(after);
    }
    // One value, kept on the stack: nothing allocated for a dry run.
    let mut tried = [(key, after)];
    let mut aside = [(entry, None)];
    let judged = judge_everywhere(support, (set, ctx, at), (&mut tried, &mut aside), released);
    let [(_, after)] = tried;
    match judged {
        Ok(()) => Ok(after),
        Err(refusal) => {
            // Nothing freed in the frame: the value it would read back leaves with the others.
            release_into(after.value, released);
            Err(refusal)
        }
    }
}

/// The entry of a value tried, and its common resolution while a context judges with its own.
type SetAside<'e> = (&'e EntryValue, Option<Resolved>);

/// The judgment of `set` on what `tried` gives at `posed`, written once for a dry run (one setting)
/// and for a command that writes a file of the author (several): in `ctx`, and, for a common value,
/// in each context that holds a copy of the set, as the series judges it. The caller resolves each
/// value once, in `ctx`; a context resolves again only a setting with a value per context, put in
/// `tried` for its judgment while its common resolution waits in `aside`, then given back; a
/// setting without one reads its common resolution there. `aside` pairs each value of `tried`, by
/// rank, with its entry. Stops at the first refusal; nothing allocated, whatever is resolved again
/// leaves with `released`.
fn judge_everywhere(
    support: &mut dyn DrySupport,
    (set, ctx, posed): (usize, Ctx, Position),
    (tried, aside): (&mut [(SettingKey, Resolved)], &mut [SetAside<'_>]),
    released: &mut Vec<SettingValue>,
) -> Result<(), Refusal> {
    let mut judged = support.judge((set, ctx), (posed, &mut *tried), released);
    if ctx != Ctx::Common {
        return judged;
    }
    for context in support.registry().copying_contexts(set) {
        if judged.is_err() {
            break;
        }
        for ((key, after), (entry, slot)) in tried.iter_mut().zip(aside.iter_mut()) {
            let at_ctx = support.registry().ctx_for(*key, context);
            if at_ctx == Ctx::Common {
                continue;
            }
            let in_context = support.registry().resolve_tried(
                *key,
                at_ctx,
                (with_auto(posed, entry), candidate_of(entry)),
                released,
            );
            *slot = Some(core::mem::replace(after, in_context));
        }
        judged = support.judge((set, context), (posed, &mut *tried), released);
        for ((_, after), (_, slot)) in tried.iter_mut().zip(aside.iter_mut()) {
            if let Some(common) = slot.take() {
                release_into(core::mem::replace(after, common).value, released);
            }
        }
    }
    judged
}

/// A clear removes entries of the session or of the user only.
fn check_clear_source(source: Source) -> Result<(), Refusal> {
    if matches!(source, Source::Session | Source::User) {
        Ok(())
    } else {
        Err(Refusal::SourceNotAllowed {
            allowed: crate::decl::SourceSet::of(&[Source::Session, Source::User]),
        })
    }
}

/// Whether the default of `decl` is a rule on the facts of accessibility of the platform.
fn reads_platform(decl: &crate::decl::SettingDecl) -> bool {
    match decl.default {
        DefaultRule::Derived { reads, .. } => reads
            .iter()
            .any(|read| read.starts_with(crate::fact_names::PLATFORM_A11Y_PREFIX)),
        _ => false,
    }
}

/// The settings whose list a file of the player just loaded had refused for the cap of every
/// list, its reading's or the registry's, in `errors`: they replace those of its former loading
/// in `refused`.
fn lists_refused_for_cap(errors: &[FileError], refused: &mut Vec<SettingKey>) {
    refused.clear();
    for error in errors {
        if let Some(key) = error.key.filter(|_| error.code == codes::LIST_TOO_LONG) {
            crate::registry::build::remember_refused(refused, key);
        }
    }
}

/// An entry that leaves a source: its text or list goes to be freed off the frame.
fn release_entry(entry: Option<SourceEntry>, out: &mut VersionOut) {
    if let Some(SourceEntry {
        value: EntryValue::Value(value),
        ..
    }) = entry
    {
        release_into(value, &mut out.released_values);
    }
}

/// Poses (or removes, with `None`) the entry of `key` in a sorted table; gives the former.
fn sorted_pose(
    table: &mut Vec<(SettingKey, SourceEntry)>,
    key: SettingKey,
    entry: Option<SourceEntry>,
) -> Option<SourceEntry> {
    match (table.binary_search_by_key(&key, |(held, _)| *held), entry) {
        (Ok(at), Some(entry)) => Some(core::mem::replace(&mut table[at].1, entry)),
        (Ok(at), None) => Some(table.remove(at).1),
        (Err(at), Some(entry)) => {
            table.insert(at, (key, entry));
            None
        }
        (Err(_), None) => None,
    }
}

/// Narrows the limit of `key` in `limits`, sorted by key, by `given`.
fn narrow_in(limits: &mut Vec<(SettingKey, DeviceLimit)>, key: SettingKey, given: DeviceLimit) {
    match limits.binary_search_by_key(&key, |(held, _)| *held) {
        Ok(found) => limits[found].1.narrow(given),
        Err(found) => limits.insert(found, (key, given)),
    }
}

/// The declared bounds of a number, least then greatest.
fn declared_bounds(range: Option<NumericRange>) -> (Option<SettingValue>, Option<SettingValue>) {
    match range {
        Some(NumericRange::Signed { min, max }) => (
            Some(SettingValue::Signed(min)),
            Some(SettingValue::Signed(max)),
        ),
        Some(NumericRange::Unsigned { min, max }) => (
            Some(SettingValue::Unsigned(min)),
            Some(SettingValue::Unsigned(max)),
        ),
        Some(NumericRange::Float { min, max }) => (
            Some(SettingValue::Float(min)),
            Some(SettingValue::Float(max)),
        ),
        None => (None, None),
    }
}

/// Whether a condition of a platform file holds on `facts`; an absent fact holds none.
fn condition_holds(facts: &FactSet, name: &str, test: &ConditionTest) -> bool {
    let fact = facts.get(name);
    match test {
        ConditionTest::Equals(wanted) => match (fact.as_number(), wanted.as_number()) {
            (Some(held), Some(wanted)) if !matches!(fact, FactValue::Levels(_)) => held == wanted,
            _ => fact == wanted,
        },
        ConditionTest::Within { min, max } => fact.as_number().is_some_and(|held| {
            min.is_none_or(|min| held >= min) && max.is_none_or(|max| held <= max)
        }),
    }
}

/// The refusal a check of bounds gives.
fn bounds_refusal(
    error: ReflectError,
    kind: crate::registry::kind::SettingKind,
    leaf: &t3dd_reflect::FieldDesc,
) -> Refusal {
    let max_length = leaf.length.map_or(u32::MAX, |length| length.max);
    match error {
        ReflectError::TooLong if kind.shape == Shape::List => {
            Refusal::ListTooLong { max: max_length }
        }
        ReflectError::TooLong => Refusal::TextTooLong { max: max_length },
        ReflectError::OutOfRange => Refusal::OutOfRange {
            admitted: leaf.range.map_or(Admitted::Nothing, Admitted::Range),
        },
        ReflectError::TooShort => Refusal::OutOfRange {
            admitted: leaf.length.map_or(Admitted::Nothing, Admitted::Length),
        },
        ReflectError::PatternMismatch => Refusal::OutOfRange {
            admitted: leaf.pattern.map_or(Admitted::Nothing, |pattern| {
                Admitted::Pattern(pattern.text())
            }),
        },
        _ => Refusal::WrongType { expected: kind },
    }
}

/// A line the judgment took out (`SettingsRegistry::judge_step`): its setting, the context of
/// its value, and whether the line was common (resolved again everywhere) or of that context
/// alone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Removed {
    /// The setting.
    pub(crate) key: SettingKey,
    /// The context of its value.
    pub(crate) ctx: Ctx,
    /// Whether every context resolves it again.
    pub(crate) everywhere: bool,
}

/// Whether the lines a swap of `layer` posed are its changes alone: a file that replaces its
/// whole source. An import adds to the session, and a file of profiles gives no line.
fn layer_arrives_by_its_changes(layer: FileLayer) -> bool {
    !matches!(
        layer,
        FileLayer::Session | FileLayer::EngineProfiles | FileLayer::ProjectProfiles
    )
}

/// The source whose lines arrive, judged first: the position of its entries and the context of its
/// file.
#[derive(Clone, Copy, Debug)]
struct Arriving {
    /// The position of its entries: a direct entry of a source.
    position: Position,
    /// The context of its file: the common one, a world, a user profile.
    ctx: Ctx,
    /// Whether only the entries it posed are its own: an import into the session, which
    /// adds to it.
    keys_only: bool,
}

/// Where a line that gives a value lies, to take it out.
#[derive(Clone, Copy, Debug)]
enum Line {
    /// The common entry of the session.
    SessionCommon,
    /// The entry of the session aimed at a context.
    SessionAimed,
    /// The entry of the file of the player.
    UserCommon,
    /// The entry of the file of a user profile.
    UserOwn,
    /// The entry of the scene of a world.
    Scene,
    /// The entry of the platform at this index.
    Platform(usize),
    /// The entry of the file of the project.
    Project,
    /// The entry of the file for all the projects.
    AllProjects,
    /// The value of the profile of this selector, by its name (none for a free one).
    Profile(SettingKey, Option<t3dd_collections::NameId>),
}

impl Line {
    /// Whether the line belongs to a context alone: its own file, or the session aimed at it.
    fn is_own(self) -> bool {
        matches!(self, Self::SessionAimed | Self::UserOwn | Self::Scene)
    }
}

/// The rank of a line that may leave, the first to leave the least: a line of the source that
/// arrives first, then the strongest source, and in one source the last written.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct LineRank {
    /// Not of the source that arrives.
    foreign: bool,
    /// The strength of its position, the strongest the least.
    strength: (u8, u16),
    /// Where it was written, the last the least; a line of no file (no place) first.
    written: Reverse<FilePosition>,
}

/// The judgment of the sets with a check and its lists, kept by the registry from one pass to
/// the next: once grown, a judgment allocates nothing but a refusal.
#[derive(Default)]
pub(crate) struct JudgeScratch {
    /// Whether a set has a check: fixed at the freeze, which opens the judgment.
    pub(crate) on: bool,
    /// The sets to judge, each in a context.
    pending: Vec<(usize, Ctx)>,
    /// The same, to note each once without a search.
    noted: t3dd_collections::FastSet<(usize, Ctx)>,
    /// The fields held in a reference for a check: the setting and the value it held.
    held: Vec<(SettingKey, SettingValue)>,
    /// The derived defaults a dry run recomputes, before they are held (`dry_derived`).
    derived: Vec<(SettingKey, SettingValue)>,
    /// The lines refused, each with the path of its file.
    pub(crate) errors: crate::registry::build::RefusedLines,
    /// The source whose lines arrive, if one does.
    arriving: Option<Arriving>,
    /// Whether only the lines of a context may leave: its birth.
    own_only: bool,
    /// The settings the change that arrives posed: the key of a write, the entries an import
    /// into the session posed, and the selectors a file that replaces another one changes.
    arriving_keys: Vec<SettingKey>,
    /// The entries a change replaced, until the judgment ends.
    stash: Vec<(SettingKey, SourceEntry)>,
    /// The origin of the file an import into the session reads, moved out of it while it is
    /// judged, and where it goes back.
    import_origin: Option<crate::source::FileOrigin>,
    import_returned_to: usize,
    /// The work of a pass set aside while a context is born.
    waiting: std::collections::BinaryHeap<crate::registry::Work>,
    /// Whether the drain judges a series of values imposed: the lines that leave are kept.
    imposing: bool,
    /// Whether a world keeps its former imposition since the last series of values imposed.
    imposed_kept: bool,
    /// The lines that left in a series of values imposed, all kept to come back when a value
    /// imposed leaves, whatever set they left for; freed at the end of the series.
    withdrawn: Vec<Withdrawn>,
    /// The sets refused in a context that no line mends, in the series.
    declared: Vec<(usize, Ctx)>,
    /// The same, said since they were last found right: said once while they last.
    said: Vec<(usize, Ctx)>,
    /// The sets whose check named a setting they do not hold.
    misnamed: Vec<usize>,
}

/// A line that left in a series of values imposed, kept to come back.
#[derive(Debug)]
struct Withdrawn {
    key: SettingKey,
    ctx: Ctx,
    line: Line,
    entry: SourceEntry,
    /// The file of a value of a profile.
    file: usize,
    /// Where its refusal lies in the refusals of the series.
    said: usize,
    /// For a line of the file for all the projects, where its refusal lies on the row of that
    /// file (`all_projects_errors`).
    all_projects_said: Option<usize>,
}

impl JudgeScratch {
    /// `set` passes its check in `ctx`: no longer a set no line mends, nor one said.
    fn mended(&mut self, set: usize, ctx: Ctx) {
        if let Some(at) = self.declared.iter().position(|held| *held == (set, ctx)) {
            self.declared.swap_remove(at);
        }
        if let Some(at) = self.said.iter().position(|held| *held == (set, ctx)) {
            self.said.swap_remove(at);
        }
    }

    /// Notes `set` for a judgment in `ctx`, once until it is judged.
    fn note(&mut self, set: usize, ctx: Ctx) {
        if self.noted.insert((set, ctx)) {
            self.pending.push((set, ctx));
        }
    }
}

/// The set `reference` with the values `posed` of its fields: the reference itself when it holds
/// them all already, nothing copied; otherwise one copy, kept in `copied`, with each written. None
/// when a value does not fit its field. The one choice between the reference and a copy, for one
/// value (`SettingsRegistry::outweighing`) and for several (`outweighing_together`).
fn posed_set<'s, 'v, I>(
    reference: &'s dyn crate::decl::SettingSetValue,
    posed: I,
    copied: &'s mut Option<Box<dyn crate::decl::SettingSetValue>>,
) -> Option<&'s dyn crate::decl::SettingSetValue>
where
    I: IntoIterator<Item = (FieldIndex, &'v SettingValue)>,
    I::IntoIter: Clone,
{
    let posed = posed.into_iter();
    if posed
        .clone()
        .all(|(field, value)| reference.read(field) == *value)
    {
        return Some(reference);
    }
    let mut copy = reference.clone_set();
    for (field, value) in posed {
        copy.write(field, value).ok()?;
    }
    Some(&**copied.insert(copy))
}

/// A setting whose set declares what outweighs what: its declaration, its set, the rule.
type Ruled<'r> = (
    &'r crate::registry::SettingInfo,
    &'r crate::registry::SetState,
    crate::decl::SetOutweighs,
);

/// What the other settings of the set of the setting `info` do to it, read on `set` (the
/// reference of its set, or a copy with values posed): the setting whose value outweighs it, and
/// those whose value it outweighs, by `rule`. A pair the declaration does not admit (two scopes, a
/// setting per key) is set aside; no list when nothing is outweighed.
fn outweighing_on(
    info: &crate::registry::SettingInfo,
    state: &crate::registry::SetState,
    rule: crate::decl::SetOutweighs,
    set: &dyn crate::decl::SettingSetValue,
) -> Outweighing {
    // Each other field of the set, with its key.
    let fields = state
        .keys
        .iter()
        .enumerate()
        .filter_map(|(at, other)| Some((FieldIndex(u16::try_from(at).ok()?), (*other)?)));
    let admitted =
        |field: FieldIndex, by: FieldIndex| crate::decl::outweighs_admitted(state.decl, field, by);
    let by = rule(set, info.field)
        .filter(|&by| admitted(info.field, by))
        .and_then(|field| {
            let other = state.keys.get(field.index()).copied().flatten()?;
            Some((other, set.read(field)))
        });
    Outweighing {
        by,
        over: fields
            .filter(|&(field, _)| {
                // The declaration first, a comparison of two scopes: the rule, which reads the
                // set, only for a pair it admits.
                field != info.field
                    && admitted(field, info.field)
                    && rule(set, field) == Some(info.field)
            })
            .map(|(field, other)| (other, set.read(field)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, ModuleName};
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::source::{ParsedSettingsFile, prepare_source};
    use crate::test_support::{freeze, frozen_sets};
    use crate::{
        FactView, SettingList, SettingSetValue, Settings, SettingsBatch, SettingsBuilder,
        SettingsEntry, VersionOut,
    };

    /// A pace per world, imposed by an authority, that every source of a world may give.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "walk.settings", version = 1, default)]
    #[settings(domain = "walk", group = none)]
    struct WalkSettings {
        /// The pace.
        #[reflect(range(0..=64), unit = "none")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
                  sources = "project, user, scene, session", writer = player, simulation)]
        rate: u32,
    }

    /// Pins of each user profile: a list its file may give.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "pin.settings", version = 1, default)]
    #[settings(domain = "pin", group = none)]
    struct PinSettings {
        /// The pins.
        #[reflect(range(0..=9), unit = "none")]
        #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
                  scope = user, sources = "user", writer = player)]
        pins: SettingList<u32>,
    }

    /// A first set of two fields a session writes.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "mark.first", version = 1, default)]
    #[settings(domain = "mark", group = none)]
    struct MarkFirstSettings {
        /// A near count.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        near: u32,

        /// A far count.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        far: u32,
    }

    /// A second set of two fields a session writes.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "mark.second", version = 1, default)]
    #[settings(domain = "mark", group = "second")]
    struct MarkSecondSettings {
        /// A wide count.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        wide: u32,

        /// A deep count.
        #[reflect(range(0..=100), unit = "count(items)")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author)]
        deep: u32,
    }

    /// Two values that must differ, the high one read when the host starts: for the check of a
    /// value a stronger source masks while its resolved value waits for a reload.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "ap.settings", version = 1, default)]
    #[settings(domain = "ap", group = none, check = apart_valid)]
    struct ApartSettings {
        /// The low value.
        #[reflect(range(0..=64), unit = "none")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = player)]
        low: u32,
        /// The high value, read when the host starts.
        #[reflect(range(0..=64), unit = "none")]
        #[setting(default = 2, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = player,
                  takes_effect = reload(host, reason = "read when the host starts"))]
        high: u32,
    }

    /// The check of the pair: its two values differ.
    fn apart_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
        match (
            set.read(ApartSettings::LOW.field).as_unsigned(),
            set.read(ApartSettings::HIGH.field).as_unsigned(),
        ) {
            (Some(low), Some(high)) if low == high => Err(CombinationError {
                settings: &["ap.low", "ap.high"],
                reason: "the two values differ",
            }),
            _ => Ok(()),
        }
    }

    /// A value and the least value that acts in its place, the least one a rule on the value:
    /// for what a write says of the pair once the rule is resolved again.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "fl.settings", version = 1, default)]
    #[settings(domain = "fl", group = none, outweighs = floor_outweighs)]
    struct FloorRuleSettings {
        /// The value asked.
        #[reflect(range(0..=64), unit = "none")]
        #[setting(default = 8, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = player)]
        wanted: u32,
        /// The least value that acts: 5 under a value asked of 5, none (0) from 5 up.
        #[reflect(range(0..=64), unit = "none")]
        #[setting(default = derived(floor_of_wanted, reads = ["fl.wanted"]),
                  origin = "reasoning: a test", sources = "project, session", writer = player)]
        least: u32,
    }

    /// The least value of `fl.wanted`.
    const FLOOR_OF_WANTED: u64 = 5;

    /// `fl.least` acts in place of a `fl.wanted` under it.
    fn floor_outweighs(set: &dyn SettingSetValue, field: FieldIndex) -> Option<FieldIndex> {
        let (wanted, least) = (
            FloorRuleSettings::WANTED.field,
            FloorRuleSettings::LEAST.field,
        );
        let whole = |field| set.read(field).as_unsigned();
        (field == wanted && whole(wanted)? < whole(least)?).then_some(least)
    }

    /// 5 under a value asked of 5, 0 from 5 up.
    fn floor_of_wanted(view: &FactView<'_>) -> SettingValue {
        let wanted = view
            .setting("fl.wanted")
            .and_then(SettingValue::as_unsigned)
            .unwrap_or_default();
        SettingValue::Unsigned(if wanted < FLOOR_OF_WANTED {
            FLOOR_OF_WANTED
        } else {
            0
        })
    }

    #[test]
    fn the_list_of_the_sets_a_pass_marks_never_grows() {
        // Room for every set from the freeze: a pass that writes every field of every set,
        // more fields than sets, marks each set once, never grows the list, and the next
        // opening clears it.
        let mut registry = frozen_sets(
            HostKind::Game,
            &[
                ("mark", MarkFirstSettings::DECL),
                ("mark", MarkSecondSettings::DECL),
            ],
        );
        assert!(registry.pass.marked_sets.capacity() >= registry.sets.len());
        let room = registry.pass.marked_sets.capacity();
        let mut out = VersionOut::new();
        registry.open_pass(Nanos(1), false, &mut out);
        let names = ["mark.wide", "mark.near", "mark.deep", "mark.far"];
        for (invocation, name) in (1..).zip(names) {
            let outcome =
                registry.apply_entry(invocation, write(name, Source::Session, 5), &mut out);
            assert!(
                matches!(outcome, ReplyOutcome::Written(Ok(_))),
                "{name}: {outcome:?}"
            );
        }
        assert!(
            registry.close_pass(&mut out).is_some(),
            "the pass changed values"
        );
        assert_eq!(registry.pass.marked_sets.capacity(), room);
        // The two sets written, each once, in the order of their ranks; the own settings of
        // the registry, not written, are not marked.
        let written: Vec<usize> = (0..registry.sets.len())
            .filter(|&rank| {
                registry.sets.get(rank).is_some_and(|state| {
                    core::ptr::eq(state.decl, MarkFirstSettings::DECL)
                        || core::ptr::eq(state.decl, MarkSecondSettings::DECL)
                })
            })
            .collect();
        assert_eq!(written.len(), 2);
        assert_eq!(registry.pass.marked_sets, written);
        assert!(
            registry
                .sets
                .iter()
                .enumerate()
                .all(|(rank, state)| state.changed.is_clear() != written.contains(&rank))
        );
        registry.open_pass(Nanos(2), false, &mut out);
        assert!(registry.pass.marked_sets.is_empty());
        assert!(registry.sets.iter().all(|state| state.changed.is_clear()));
        let _ = registry.close_pass(&mut out);
    }

    #[test]
    fn a_user_profile_born_with_its_file_keeps_its_lists_refused_for_the_cap() {
        // The file of a profile born with it gives a list one item past the cap of every list:
        // refused, its setting is kept, as a swap of the same file keeps it, for the next write
        // of the file to copy the list back.
        let mut registry = frozen_sets(HostKind::Game, &[("pin", PinSettings::DECL)]);
        let id = crate::test_support::user_profile("player");
        let items = (0..=registry.own.max_list_items)
            .map(|_| SettingValue::Unsigned(1))
            .collect();
        // The list, a million items long, is moved into the file, never copied.
        let parsed = crate::test_support::file_with_owned_values(
            registry.decl_index(),
            crate::test_support::file_origin(
                FileLayer::UserProfile(id),
                "user:profiles/player.json",
            ),
            [("pin.pins", SettingValue::List(items))],
        );
        registry.user_born(
            id,
            Some(prepare_source(&crate::SourceSnapshot::default(), parsed)),
        );
        let Lookup::Found { key, .. } = registry.decl_index().lookup("pin.pins") else {
            panic!("the pins are declared");
        };
        assert_eq!(registry.refused_lists_of(Some(id)), [key]);
    }

    /// A file of `layer` that gives the pace `value`.
    fn file(registry_index: &crate::DeclIndex, layer: FileLayer, value: u64) -> ParsedSettingsFile {
        crate::test_support::file_with_values(
            registry_index,
            crate::test_support::file_origin(layer, "walk.toml"),
            &[("walk.rate", SettingValue::Unsigned(value))],
        )
    }

    /// A write of `source` of the pace, `name` naming where.
    fn write(name: &str, source: Source, value: u64) -> SettingsEntry {
        crate::test_support::named_write(
            source,
            name,
            EntryValue::Value(SettingValue::Unsigned(value)),
        )
    }

    #[test]
    fn the_walk_of_the_resolution_follows_the_table_of_places() {
        // A pace in every place a world may hold one, a different value in each: the walk
        // goes through them in the order of `Place`, strongest first. If the walk or the table
        // changed alone, the places read would be out of order.
        let mut start = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        if let Err(error) = start.add_set(ModuleName("walk"), WalkSettings::DECL) {
            panic!("the set is declared: {error}");
        }
        let index = start.decl_index().clone();
        start.add_source_file(file(&index, FileLayer::Project, 2));
        let mut registry = freeze(start);
        let track = TrackId::MAIN;
        let main = t3dd_base::test_support::name_key("main");
        let scene = prepare_source(
            &crate::SourceSnapshot::default(),
            file(&index, FileLayer::Scene(track), 3),
        );
        registry.track_born(track, Some(main), Some(scene));
        let mut batch = SettingsBatch::new();
        let mut out = VersionOut::new();
        for (at, entry) in (1..).zip([
            write("walk.rate", Source::User, 4),
            write("walk.rate", Source::Session, 5),
            write("walk.rate@main", Source::Session, 6),
        ]) {
            batch.push(at, entry);
        }
        registry.apply_batch(&mut batch, &mut out);
        let Lookup::Found { key, .. } = registry.decl_index().lookup("walk.rate") else {
            panic!("the pace is declared");
        };
        let mut values = ImposedValues::new(TrackId::from_raw(1));
        values.push(key, SettingValue::Unsigned(7));
        if let Err(error) = registry.impose(track, &values, TickIndex(0)) {
            panic!("imposed: {error}");
        }
        registry.apply_batch(&mut batch, &mut out);
        let Some(ctx) = registry.track_ctx(track) else {
            panic!("the world");
        };
        let mut places = Vec::new();
        registry.visit_candidates(key, ctx, &mut |position, _| {
            places.push(place_of(position));
            false
        });
        assert_eq!(
            places,
            [
                Place::Imposed,
                Place::SessionAimed,
                Place::Session,
                Place::User,
                Place::Scene,
                Place::Project,
                Place::Default
            ]
        );
        assert!(places.is_sorted(), "{places:?}");
    }

    /// What a value written does to its pair is read with the derived default it moves: a
    /// value asked of 2 brings the least value, a rule on it, from 0 to 5, which acts in its
    /// place. Fault posed: the least value read at its running 0, nothing said.
    #[test]
    fn a_pair_is_read_with_the_derived_default_the_value_moves() {
        let registry = frozen_sets(HostKind::Game, &[("fl", FloorRuleSettings::DECL)]);
        let named = |name: &str| match registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => key,
            _ => panic!("{name} is declared"),
        };
        let (wanted, least) = (named("fl.wanted"), named("fl.least"));
        let two = SettingValue::Unsigned(2);
        let by = Some((least, SettingValue::Unsigned(5)));
        assert_eq!(registry.outweighing(wanted, Ctx::Common, &two).by, by);
        let together = registry.outweighing_together(Ctx::Common, &[(wanted, &two)]);
        assert_eq!(together.first().and_then(|one| one.by.clone()), by);
        // At its default, 8, nothing acts in its place.
        let eight = SettingValue::Unsigned(8);
        assert_eq!(registry.outweighing(wanted, Ctx::Common, &eight).by, None);
    }

    /// What `auto` would give on other facts, for the plan of a dry run, reads the settings its
    /// rule reads, as the resolution does: `cx.half` is half of `cx.top`, 20 by default. Fault
    /// posed: the rule read the facts alone, its setting absent, and gave 0.
    #[test]
    fn an_auto_on_other_facts_reads_the_settings_of_its_rule() {
        let registry = frozen_sets(
            HostKind::Game,
            &[("cx", crate::test_support::ChainSettings::DECL)],
        );
        let Lookup::Found { key: half, .. } = registry.decl_index().lookup("cx.half") else {
            panic!("cx.half is declared");
        };
        let Lookup::Found { key: top, .. } = registry.decl_index().lookup("cx.top") else {
            panic!("cx.top is declared");
        };
        let facts = crate::FactSet::new();
        assert_eq!(
            registry.auto_on_facts(half, &facts),
            Some(SettingValue::Unsigned(10))
        );
        assert_eq!(registry.auto_on_facts(top, &facts), None);
    }

    /// Values a file would write together, `ap.low` in force and `ap.high` masked by the
    /// session, whose 3 waits for a reload (2 runs): the check sees the high value resolved, 3,
    /// as the series reads it, and admits a low value of 2. Fault posed: the masked value left
    /// out, the check read the running 2, equal to the low one, and refused.
    #[cfg(feature = "author-files")]
    #[test]
    fn a_masked_value_tried_is_checked_at_its_resolved_value() {
        let mut registry = frozen_sets(HostKind::Game, &[("ap", ApartSettings::DECL)]);
        let named = |name: &str| match registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => key,
            _ => panic!("{name} is declared"),
        };
        let (low, high) = (named("ap.low"), named("ap.high"));
        let mut batch = SettingsBatch::new();
        let mut out = VersionOut::new();
        batch.push(1, write("ap.high", Source::Session, 3));
        registry.apply_batch(&mut batch, &mut out);
        assert_eq!(
            registry.running(high, Address::Common),
            Some(&SettingValue::Unsigned(2)),
            "the high value waits for its reload"
        );
        let posed = registry.posed_in(Source::Project, None);
        let mut entries = vec![
            (low, EntryValue::Value(SettingValue::Unsigned(2))),
            (high, EntryValue::Value(SettingValue::Unsigned(7))),
        ];
        assert_eq!(registry.check_for_file(posed, &mut entries), Ok(()));
    }

    /// Values a file would write together, `cx.top` lowered and `cx.half` given back to its
    /// rule (`auto`), checked before the file is written: the `auto` tried is computed on the
    /// other value tried (2, half of 4), and `cx.low`, which reads it, after it, in the order
    /// of the dependencies; the check sees 2 under 4 and admits them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    /// `001-socle-du-moteur-et-reglages/224-reglages-decision-046-lessai-a-blanc-recalcule-les-defauts-derives.md`). Fault posed: the `auto` tried computed on the running `cx.top` (10, half
    /// of 20) → `cx.low` at 10, not under 4, refused.
    #[cfg(feature = "author-files")]
    #[test]
    fn an_auto_tried_with_the_value_it_reads_is_computed_on_it() {
        let mut registry = frozen_sets(
            HostKind::Game,
            &[("cx", crate::test_support::ChainSettings::DECL)],
        );
        let named = |name: &str| match registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => key,
            _ => panic!("{name} is declared"),
        };
        let (top, half) = (named("cx.top"), named("cx.half"));
        let posed = registry.posed_in(Source::Project, None);
        let mut entries = vec![
            (top, EntryValue::Value(SettingValue::Unsigned(4))),
            (half, EntryValue::Auto),
        ];
        assert_eq!(registry.check_for_file(posed, &mut entries), Ok(()));
        // The same with `cx.top` at 0: the chain is 0, not under 0, refused.
        let mut entries = vec![
            (top, EntryValue::Value(SettingValue::Unsigned(0))),
            (half, EntryValue::Auto),
        ];
        assert!(registry.check_for_file(posed, &mut entries).is_err());
    }
}
