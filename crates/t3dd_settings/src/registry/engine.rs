//! The settings task: one writer at a time, by ownership, without a lock. It applies a batch
//! of entries in order, resolves only what changed, and gives back one version of the changed
//! values (`docs/design/reglages.md` §3.8, §3.10). No allocation for a scalar write in a
//! steady state: the work list, the buffers and the outputs keep their capacity.

use core::cmp::Reverse;

use t3dd_base::{NameKey, Nanos, TickIndex, TrackId};
use t3dd_reflect::{Admitted, Reflect, ReflectError, check_bounds, resolve};

use crate::address::{Address, UserProfileId, split_address};
use crate::codes;
use crate::decl::{
    DefaultRule, FieldIndex, ReloadTarget, Scope, Selects, Source, TakesEffect, Writer,
};
use crate::fact::{FactSet, FactValue, known_fact, name_matches};
use crate::index::{Lookup, SettingKey};
use crate::registry::NS_PER_MS;
use crate::registry::kind::{KindRefusal, Shape};
use crate::registry::publish::{PublishTarget, PublishedCopies, SettingsVersion, TrackDelta};
use crate::registry::types::{
    Cause, ClearOutcome, ClearRequest, ClearWhat, FactsOutcome, Note, Position, ReadRequest,
    Refusal, ReplyOutcome, SettingChanged, SettingTarget, SettingsBatch, SettingsEntry,
    SettingsReply, SwapOutcome, VersionOut, WriteOutcome, WriteRequest, WriteStatus,
};
use crate::registry::{
    CandidateRef, Context, ContextName, Ctx, ImposedValues, Limit, Pending, Resolved,
    SettingsError, SettingsRegistry, Substitute, WaitingFact, beyond, copies_for, put_at, read_at,
    running_of, same_place, sorted_get, write_at,
};
use crate::source::{
    ConditionTest, EntryValue, FileError, FileLayer, PreparedSource, SourceEntry, SourceSnapshot,
    ValueOrigin,
};
use crate::value::SettingValue;

/// The pass of settings of one service batch (`docs/design/reglages.md`, amendment 16, point
/// 2): opened at its first entry (node S1, or the first command of settings at node S2),
/// closed at the end of node S2, one version at most for the whole pass. Each entry is
/// answered at once; the number a write announces is that of the pass, reserved at its first
/// change and kept even when the pass ends without a version (a number skipped, never given
/// twice).
#[derive(Debug, Default)]
pub(crate) struct Pass {
    /// Whether a pass is open.
    open: bool,
    /// The instant the pass was opened at: the facts that mature, the waits.
    now: Nanos,
    /// Whether `setting.changed` has a subscriber: the events are made only then.
    subscribed: bool,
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
}

/// A value that began or ended to wait for the reload of its target: `setting.pending.changed`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Wait {
    /// The setting.
    pub(crate) key: SettingKey,
    /// The world, output or profile that waits; `None` for the common value.
    pub(crate) place: Option<PublishTarget>,
    /// Whether the wait begins (`false`: it ends).
    pub(crate) begins: bool,
    /// The moment the value waits for.
    pub(crate) target: ReloadTarget,
    /// The call that made it begin or end: 0 for none (a value an authority imposed or
    /// released, a context removed), never the call of a later entry.
    pub(crate) invocation: u64,
}

/// Whether a value at `position` follows its rule, so the facts of the platform: its derived
/// default, or `"auto"` from a source the person does not write (the project, a platform
/// file). What the person or the session chose is theirs, never posed for them.
fn follows_rule(position: Position) -> bool {
    match position {
        Position::Default { derived } => derived,
        Position::Direct { auto, source, .. } => {
            auto && !matches!(source, Source::User | Source::Session)
        }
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
    Keeps,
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
        (Some(_), Some(_)) => WaitAfter::Keeps,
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
        self.open_pass(batch.now, batch.subscribed, out);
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

    /// Opens the pass of a service batch, at `now`, `subscribed` when `setting.changed` has a
    /// subscriber: the answers of the former pass go to be freed, the changed bits of the sets
    /// are cleared, the facts whose wait is over apply, and so do the values imposed or
    /// released since. Nothing when a pass is open already.
    pub fn open_pass(&mut self, now: Nanos, subscribed: bool, out: &mut VersionOut) {
        if self.pass.open {
            return;
        }
        out.clear();
        for state in &mut self.sets {
            state.changed.clear();
        }
        self.pass.open = true;
        self.pass.now = now;
        self.pass.subscribed = subscribed;
        self.pass.number = None;
        self.pass.born.clear();
        // The profiles posed and not taken by the former pass are not carried over; the waits
        // are, until the service takes them (an end said by a context removed outside a pass).
        self.pass.users_posed.clear();
        self.mature_facts(now, subscribed, out);
        self.drain(Cause::Imposed, 0, subscribed, out);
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
                        release(SettingValue::Text(name), out);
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
                    release(SettingValue::Text(name), out);
                }
                ReplyOutcome::Read(read)
            }
        };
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
            for event in &mut out.events {
                event.version = number;
            }
        }
        self.pass.open = false;
        self.pass.number = None;
        self.pass.born.clear();
        version
    }

    /// Moves into `into` the user profiles whose own source the registry posed itself since
    /// the last call: their files are to be written.
    pub(crate) fn take_users_posed(&mut self, into: &mut Vec<UserProfileId>) {
        into.append(&mut self.pass.users_posed);
    }

    /// Moves into `into` the values that began (`true`) or ended (`false`) to wait for the
    /// reload of their target since the last call; a reload that applies them says it apart.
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
        let (name, _) = text.split_once('@')?;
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
        let name = text.split_once('@').map_or(text, |(name, _)| name);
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
    /// profile a selector names, its bounds through the reflection, and, for a direct write,
    /// the limits of the device and the check of the set (`docs/design/reglages.md` §3.8).
    /// Leaves the value in the canonical form of its kind.
    ///
    /// The value is swapped into the reference, checked there, and swapped back: a text or a
    /// list moves, nothing is copied nor freed. A setting per key and a color space, which
    /// hold no heap, are written and read back instead.
    pub(crate) fn check_value(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        value: &mut SettingValue,
        direct: bool,
    ) -> Result<(), Refusal> {
        let plan = self.check_plan(key, value, direct)?;
        let check = self.sets.get(plan.set).and_then(|state| state.decl.check);
        self.catch_up_copy(ctx);
        let reference = self
            .reference_mut(plan.set, ctx)
            .ok_or(Refusal::WrongType {
                expected: plan.kind,
            })?;
        let (checked, former) = check_on_reference(reference, &plan, value, (direct, check));
        if let Some(former) = former
            && !former.is_scalar()
        {
            self.leaving.push(former);
        }
        checked
    }

    /// The same check as `check_value` for a direct write, on a copy of the reference: the
    /// registry is left as it is (a dry run planned outside the settings task).
    fn check_value_on_copy(
        &self,
        key: SettingKey,
        ctx: Ctx,
        value: &mut SettingValue,
    ) -> Result<(), Refusal> {
        let plan = self.check_plan(key, value, true)?;
        let check = self.sets.get(plan.set).and_then(|state| state.decl.check);
        let mut copy = self
            .reference(plan.set, ctx)
            .ok_or(Refusal::WrongType {
                expected: plan.kind,
            })?
            .clone_set();
        // The copy of a context, as `check_value` reads it: with the common values the pass
        // listed since the context caught up; nothing when it is up to date.
        let scope = match ctx {
            Ctx::Track(_) => Some(Scope::Track),
            Ctx::Output(_) => Some(Scope::Output),
            Ctx::User(_) => Some(Scope::User),
            Ctx::Common => None,
        };
        let since = self
            .context(ctx)
            .filter(|context| context.references.iter().any(|(held, _)| *held == plan.set))
            .and_then(|context| self.touched.get(context.caught..))
            .filter(|since| !since.is_empty());
        if let (Some(scope), Some(since)) = (scope, since) {
            let mut leaving = Vec::new();
            let mut copies = [(plan.set, copy)];
            catch_up(
                &mut copies,
                scope,
                (since, &self.settings, &self.pending, &self.common),
                &mut leaving,
            );
            let [(_, caught)] = copies;
            copy = caught;
        }
        check_on_reference(&mut *copy, &plan, value, (true, check)).0
    }

    /// Judges the sets a source poses on the structure it will give (`docs/design/reglages.md`
    /// §3.8, step 7; amendment 19, points 35 and 38). The source stands at `place.position` in
    /// `place.ctx`; its `lines`, in the order they were written, are posed together there, in
    /// the place of what that position holds now: a field it posed and no longer poses takes
    /// the value of the next source (`place.replaces`). For each set with a check where one
    /// of its lines gives its value, the check runs once on the set as it will be; while it
    /// refuses, the last line written that gives its value leaves, and the check runs again.
    /// A line a stronger source masks gives nothing, and the others are judged without it.
    ///
    /// Gives the rank of each line refused in `refused`. Nothing in the registry changes: the
    /// reference of the set holds the values judged, then takes its own back. The cost: for
    /// each set with a check that the source poses, one resolution per field the source poses
    /// or posed, one call of the check, and one resolution and one call more per line
    /// refused; nothing where no line falls in a set with a check. Its lists are kept from
    /// one judgment to the next: once they have grown, a judgment allocates nothing but the
    /// copy of a text or a list it resolves, freed off the frame.
    pub(crate) fn judge_sets(
        &mut self,
        place: JudgedPlace,
        lines: &dyn JudgedLines,
        refused: &mut Vec<usize>,
    ) {
        if !self.checks_sets {
            return;
        }
        let mut scratch = core::mem::take(&mut self.judging);
        scratch.dropped.clear();
        scratch.dropped.resize(lines.count(), false);
        // The sets with a check that a line falls in, each once, in their order: one walk of
        // the lines, whatever the count of sets.
        scratch.sets.clear();
        scratch.sets.extend((0..lines.count()).filter_map(|at| {
            let set = self.info(lines.line(at)?.key)?.set;
            self.sets.get(set)?.decl.check.is_some().then_some(set)
        }));
        scratch.sets.sort_unstable();
        scratch.sets.dedup();
        for rank in 0..scratch.sets.len() {
            let Some(set) = scratch.sets.get(rank).copied() else {
                continue;
            };
            let Some(check) = self.sets.get(set).and_then(|state| state.decl.check) else {
                continue;
            };
            self.judge_keyed_lines(set, lines, &mut scratch.dropped, refused);
            self.judge_one_set((set, check), place, lines, &mut scratch, refused);
        }
        self.judging = scratch;
    }

    /// The lines of settings per key of `set`, each checked alone in place, as a write of
    /// one key is (`check_set_of`): a key of a map is no field the others combine with.
    fn judge_keyed_lines(
        &mut self,
        set: usize,
        lines: &dyn JudgedLines,
        dropped: &mut [bool],
        refused: &mut Vec<usize>,
    ) {
        for at in 0..lines.count() {
            let Some(line) = lines.line(at) else {
                continue;
            };
            let keyed = self
                .info(line.key)
                .is_some_and(|info| info.set == set && info.key_slot.is_some());
            let EntryValue::Value(value) = line.value else {
                continue;
            };
            if !keyed || !line.removable {
                continue;
            }
            let mut value = value.clone();
            let checked = self.check_set_of(line.key, &mut value);
            if !value.is_scalar() {
                self.leaving.push(value);
            }
            if checked.is_err()
                && let Some(gone) = dropped.get_mut(at)
            {
                *gone = true;
                refused.push(at);
            }
        }
    }

    /// The judgment of one set with a check, `check`, on the structure the lines give.
    fn judge_one_set(
        &mut self,
        (set, check): (usize, crate::decl::SetCheck),
        place: JudgedPlace,
        lines: &dyn JudgedLines,
        scratch: &mut JudgeScratch,
        refused: &mut Vec<usize>,
    ) {
        if place.ctx != Ctx::Common {
            self.catch_up_copy(place.ctx);
        }
        let JudgeScratch { dropped, held, .. } = scratch;
        held.clear();
        let fields = self.sets.get(set).map_or(0, |state| state.keys.len());
        // Each field held in the reference for the judgment, with the value it held, and the
        // line that gives it its value, if one does.
        for field in 0..fields {
            let Some(key) = self
                .sets
                .get(set)
                .and_then(|state| state.keys.get(field))
                .copied()
                .flatten()
            else {
                continue;
            };
            if self.info(key).is_none_or(|info| info.key_slot.is_some()) {
                continue;
            }
            let line = last_line(lines, dropped, key);
            let ctx = self.ctx_for(key, place.ctx);
            let posed_here = place.replaces
                && self
                    .resolved_at(key, ctx)
                    .is_some_and(|held| same_place(held.position, place.position));
            if line.is_none() && !posed_here {
                continue;
            }
            let (mut value, from) = self.judged_value(key, ctx, place, lines, line);
            if self.hold_in_reference(set, place.ctx, key, &mut value) {
                held.push((key, value, from));
            } else {
                self.release_value(value);
            }
        }
        loop {
            let passes = self
                .reference(set, place.ctx)
                .is_none_or(|reference| check(reference).is_ok());
            if passes {
                break;
            }
            // The last line written that gives its value, which the judgment may take out.
            let Some((rank, at)) = held
                .iter()
                .enumerate()
                .filter_map(|(rank, (_, _, from))| from.map(|at| (rank, at)))
                .filter(|&(_, at)| lines.line(at).is_some_and(|line| line.removable))
                .max_by_key(|&(_, at)| at)
            else {
                break;
            };
            if let Some(gone) = dropped.get_mut(at) {
                *gone = true;
            }
            refused.push(at);
            let Some(key) = held.get(rank).map(|(key, _, _)| *key) else {
                break;
            };
            let ctx = self.ctx_for(key, place.ctx);
            let line = last_line(lines, dropped, key);
            let (mut value, from) = self.judged_value(key, ctx, place, lines, line);
            // The value judged before leaves; the reference holds the new one.
            self.swap_in_reference(set, place.ctx, key, &mut value);
            self.release_value(value);
            if let Some(entry) = held.get_mut(rank) {
                entry.2 = from;
            }
        }
        // The reference takes its own values back, in the reverse order.
        while let Some((key, mut value, _)) = held.pop() {
            self.swap_in_reference(set, place.ctx, key, &mut value);
            self.release_value(value);
        }
    }

    /// The value `key` takes in `ctx` with the source judged in place, its line `line` (a
    /// rank of `lines`) or none; and the rank of the line, when the value is its own.
    fn judged_value(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        place: JudgedPlace,
        lines: &dyn JudgedLines,
        line: Option<usize>,
    ) -> (SettingValue, Option<usize>) {
        let judged = line.and_then(|at| lines.line(at));
        let substitute = Substitute {
            position: place.position,
            entry: judged.map(|line| (line.value, line.origin)),
        };
        let mut leaving = core::mem::take(&mut self.leaving);
        let resolved = self.resolve_with(key, ctx, Some(substitute), &mut leaving);
        self.leaving = leaving;
        let own = same_place(resolved.position, place.position);
        (resolved.value, line.filter(|_| own))
    }

    /// A value done with: one that holds the heap leaves to be freed off the frame.
    fn release_value(&mut self, value: SettingValue) {
        if !value.is_scalar() {
            self.leaving.push(value);
        }
    }

    /// Puts `value` in the field of `key` of the reference of `set` for `ctx`, the former
    /// value left in `value`: whether it went in.
    fn hold_in_reference(
        &mut self,
        set: usize,
        ctx: Ctx,
        key: SettingKey,
        value: &mut SettingValue,
    ) -> bool {
        let Some(field) = self.info(key).map(|info| info.field) else {
            return false;
        };
        self.reference_mut(set, ctx)
            .is_some_and(|reference| reference.swap(field, value).is_ok())
    }

    /// The same, for a field held already: a value of its kind goes back by construction.
    fn swap_in_reference(
        &mut self,
        set: usize,
        ctx: Ctx,
        key: SettingKey,
        value: &mut SettingValue,
    ) {
        let swapped = self.hold_in_reference(set, ctx, key, value);
        debug_assert!(swapped, "a field held takes a value of its kind back");
    }

    /// The check of the set of `key` on `value`, against the running common values, the
    /// other fields as they are (`docs/design/reglages.md` §3.8, step 7): what an entry of a
    /// file and a value of a profile pass, as a direct write and the command line do. Nothing
    /// when the set has no check. The value is swapped into the reference and back: a text or
    /// a list moves, nothing is copied.
    pub(crate) fn check_set_of(
        &mut self,
        key: SettingKey,
        value: &mut SettingValue,
    ) -> Result<(), Refusal> {
        let Some(set) = self.info(key).map(|info| info.set) else {
            return Ok(());
        };
        let Some(check) = self.sets.get(set).and_then(|state| state.decl.check) else {
            return Ok(());
        };
        let plan = self.check_plan(key, value, false)?;
        let reference = self
            .reference_mut(plan.set, Ctx::Common)
            .ok_or(Refusal::WrongType {
                expected: plan.kind,
            })?;
        let (checked, former) = check_on_reference(reference, &plan, value, (true, Some(check)));
        if let Some(former) = former
            && !former.is_scalar()
        {
            self.leaving.push(former);
        }
        checked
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
            && beyond(value, limit)
        {
            return Err(Refusal::BeyondDeviceLimit {
                min: limit.min.clone(),
                max: limit.max.clone(),
                platform: limit.platform,
                at: limit.at,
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
            release(value, out);
        }
        if let SettingTarget::Name(name) = target {
            release(SettingValue::Text(name), out);
        }
        written
    }

    /// The verdict of a write and what it would read back, with nothing posed and no number
    /// taken: what a dry run answers (`docs/design/reglages.md` §3.8, amendment 16, point 7).
    /// The same admission, the same checks and the same resolution as the write itself; the
    /// check of the set runs on a copy of its reference, which this call makes and frees.
    pub fn try_write(&self, request: &WriteRequest) -> Result<WriteOutcome, Refusal> {
        let (key, ctx, set) = self.admit_write(&request.target, &request.value, request.source)?;
        let mut value = request.value.clone();
        if let EntryValue::Value(value) = &mut value {
            self.check_value_on_copy(key, ctx, value)?;
        }
        let mut released = Vec::new();
        Ok(self.tried((key, ctx, set), request.source, &value, &mut released))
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
            ClearWhat::Prefix(prefix) => (0..self.settings.len())
                .filter_map(crate::registry::key_at)
                .filter(|key| self.name(*key).starts_with(&**prefix))
                .map(|key| self.entries_everywhere(key, request.source))
                .sum(),
            ClearWhat::All => (0..self.settings.len())
                .filter_map(crate::registry::key_at)
                .map(|key| self.entries_everywhere(key, request.source))
                .sum(),
        };
        Ok(ClearOutcome { removed })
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

    /// What a write of `value` (checked already) would read back, nothing posed: resolved once
    /// with the value at its position, against the value in place.
    fn tried(
        &self,
        (key, ctx, set): (SettingKey, Ctx, usize),
        source: Source,
        value: &EntryValue,
        released: &mut Vec<SettingValue>,
    ) -> WriteOutcome {
        let written = Position::direct(source, ctx != Ctx::Common);
        let at = match written {
            Position::Direct {
                source,
                addressed,
                platform,
                ..
            } => Position::Direct {
                source,
                addressed,
                platform,
                auto: matches!(value, EntryValue::Auto),
            },
            other => other,
        };
        let after = self.resolve_tried(key, ctx, (at, value), released);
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
                WaitAfter::Keeps => Some(held.map(|held| (held.target, held.running.clone()))),
                WaitAfter::Begins(target) => now.map(|now| Some((target, now.value.clone()))),
            }
        } else {
            None
        };
        let mut outcome = self.outcome((key, ctx, set), written, changed, after, source);
        if let Some(waits) = waits {
            let (pending, running) = waits.unzip();
            outcome.pending = pending;
            if let Some(former) = core::mem::replace(&mut outcome.running, running) {
                released.push(former);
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
        (position, value): (Position, &EntryValue),
        released: &mut Vec<SettingValue>,
    ) -> Resolved {
        let rank = position_rank(position);
        let tried = match value {
            EntryValue::Value(value) => CandidateRef::Value(value, ValueOrigin::Code),
            EntryValue::Auto => CandidateRef::Auto(ValueOrigin::Code),
        };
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
            let here = position_rank(at);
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
            Some(limit) => crate::registry::clamp_to_limit(value, limit),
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
        if let EntryValue::Value(value) = value {
            self.check_value(key, ctx, value, true)?;
        }
        if dry_run {
            // Tried, never written: the same resolution as `try_write`, the check of the set
            // made in place.
            return Ok(self.tried((key, ctx, set), source, value, &mut out.released_values));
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
        release_entry(former, out);
        self.mark_for(key, ctx);
        self.drain(Cause::Write, invocation, subscribed, out);
        let after = self.resolved_at(key, ctx).cloned().unwrap_or_else(|| {
            Resolved::new(SettingValue::Empty, Position::Default { derived: false })
        });
        debug_assert!(
            before.is_none_or(|before| after.changes.wrapping_sub(before) <= 1),
            "a key resolved more than once by one drain"
        );
        let changed = before != Some(after.changes);
        Ok(self.outcome((key, ctx, set), written, changed, after, source))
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
        let wins = match (after.position, written) {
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
        };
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
        Ok(ClearOutcome { removed })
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
        match (source, ctx) {
            (Source::Session, Ctx::Common) => {
                self.session.get(key.index()).is_some_and(Option::is_some)
            }
            (Source::User, Ctx::Common) => self.user.get(key.index()).is_some_and(Option::is_some),
            (Source::Session, _) => self
                .context(ctx)
                .is_some_and(|context| sorted_get(&context.session, key).is_some()),
            (Source::User, Ctx::User(_)) => self
                .context(ctx)
                .is_some_and(|context| sorted_get(&context.own.values, key).is_some()),
            _ => false,
        }
    }

    /// The entries of `key` in `source`, common and aimed at a context.
    fn entries_everywhere(&self, key: SettingKey, source: Source) -> u32 {
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        let count = core::iter::once(Ctx::Common)
            .chain(self.contexts_of_scope(scope))
            .filter(|ctx| self.has_entry(key, *ctx, source))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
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
        let (layer, shape_changed, moved) =
            (prepared.layer, prepared.shape_changed, prepared.moved);
        let mut snapshot = core::mem::take(&mut prepared.snapshot);
        let mut errors = core::mem::take(&mut prepared.errors);
        let shape = prepared.shape.take();
        let read_errors = errors.len();
        self.validate_snapshot(layer, &mut snapshot, &mut errors);
        let mut posed = 0_u32;
        let count = u32::try_from(prepared.changed.len()).unwrap_or(u32::MAX);
        // What depends on the shape of the files is rebuilt only when that shape changed, or
        // when a file of platform or of profiles comes in.
        let mut reshape = shape_changed;
        let ctx = match layer {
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
                // Posed, what an import says: each entry whose value changes the session (one
                // it did not hold, or held with another value), counted in the same pass.
                for (key, entry) in snapshot.values.drain(..) {
                    if let Some(slot) = self.session.get_mut(key.index()) {
                        if slot.as_ref().is_none_or(|held| held.value != entry.value) {
                            posed = posed.saturating_add(1);
                        }
                        release_entry(slot.replace(entry), out);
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
                    return SwapOutcome {
                        changed: 0,
                        posed,
                        errors,
                        read_errors,
                    };
                };
                if let Some(context) = self.context_mut(ctx) {
                    let former = core::mem::replace(&mut context.own, snapshot);
                    out.released_sources.push(former);
                }
                ctx
            }
        };
        // A platform file swapped in, compiled or not: its conditions and limits apply.
        if shape.is_none() && matches!(layer, FileLayer::Platform(_)) {
            self.apply_platforms(true);
        }
        match shape {
            // Compiled off the frame: swapped in, the former one handed back.
            Some(mut compiled) => {
                core::mem::swap(&mut self.book, &mut compiled.book);
                for platform in &mut self.platforms {
                    platform.rank = compiled.rank_of(platform.name);
                }
                out.notes.append(&mut compiled.notes);
                self.apply_platforms(true);
                // Each profile judged in the book swapped in, on the structure it gives where
                // it is chosen: a value refused leaves, and everything is resolved again.
                if self.judge_profiles(&mut out.notes) {
                    reshape = true;
                }
                if reshape {
                    self.mark_all();
                }
                out.released_shapes.push(compiled);
            }
            // The shape changed and the reader did not compile it: the task never compiles
            // (it would free what it rebuilds). The values apply; the profiles and the order
            // of the platforms stay as they were, and the swap says why.
            None if reshape || moved => {
                errors.push(FileError {
                    code: codes::SHAPE_NOT_COMPILED,
                    at: Default::default(),
                    message: Box::from(SHAPE_NOT_COMPILED_MESSAGE),
                    key: None,
                });
            }
            None => {}
        }
        for &key in &prepared.changed {
            self.mark_for(key, ctx);
        }
        out.released_prepared.push(prepared);
        self.drain(Cause::File, invocation, subscribed, out);
        SwapOutcome {
            changed: count,
            posed,
            errors,
            read_errors,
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
        let source = match layer {
            FileLayer::Project | FileLayer::EngineProfiles | FileLayer::ProjectProfiles => {
                Source::Project
            }
            FileLayer::Platform(_) => Source::Platform,
            FileLayer::User | FileLayer::UserProfile(_) => Source::User,
            FileLayer::Scene(_) => Source::Scene,
            FileLayer::Session => Source::Session,
        };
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
            let place = match entry.origin {
                ValueOrigin::File(place) => place,
                _ => Default::default(),
            };
            let scope = self.info(key).map(|info| info.decl.scope);
            let refusal = match only {
                Some((wanted, code)) if scope != Some(wanted) => Some(code),
                _ => self.check_entry(key, source, &mut snapshot.values[at].1.value),
            };
            match refusal {
                Some(code) => errors.push(FileError {
                    code,
                    at: place,
                    message: Box::from(self.name(key)),
                    key: Some(key),
                }),
                None => {
                    snapshot.values.swap(kept, at);
                    kept += 1;
                }
            }
        }
        for (_, entry) in snapshot.values.drain(kept..) {
            if let EntryValue::Value(value) = entry.value
                && !value.is_scalar()
            {
                self.leaving.push(value);
            }
        }
        // The lines that pass alone are judged together, on the structure they will give.
        if let Some(place) = self.judged_place(layer, snapshot) {
            self.judge_snapshot(place, snapshot, errors);
        }
    }

    /// Where the lines of a file of `layer` will stand once swapped in, when its sets are to
    /// be judged: none for a file of profiles (they are judged as profiles), for the file of
    /// a world or a user profile not live (judged when it is born), or for a platform that
    /// does not apply (its lines give nothing).
    fn judged_place(&self, layer: FileLayer, snapshot: &SourceSnapshot) -> Option<JudgedPlace> {
        if !self.judges() {
            return None;
        }
        match layer {
            FileLayer::Project => Some(JudgedPlace::common(Source::Project, true)),
            FileLayer::User => Some(JudgedPlace::common(Source::User, true)),
            // An import adds to the session: what it does not pose stays.
            FileLayer::Session => Some(JudgedPlace::common(Source::Session, false)),
            FileLayer::Platform(name) => {
                let at = self
                    .platforms
                    .binary_search_by(|held| held.name.as_str().cmp(name.as_str()))
                    .ok()?;
                let state = self.platforms.get(at)?;
                let holds = snapshot.conditions.iter().all(|condition| {
                    condition_holds(&self.facts, &condition.fact, &condition.test)
                });
                state
                    .rank
                    .filter(|_| holds && self.applying.contains(&at))
                    .map(JudgedPlace::platform)
            }
            FileLayer::Scene(track) => Some(JudgedPlace {
                position: Position::direct(Source::Scene, false),
                ctx: self.track_ctx(track)?,
                replaces: true,
            }),
            FileLayer::UserProfile(id) => Some(JudgedPlace {
                position: Position::direct(Source::User, true),
                ctx: self.context_of(Address::User(id))?,
                replaces: true,
            }),
            FileLayer::EngineProfiles | FileLayer::ProjectProfiles => None,
        }
    }

    /// Whether the sets are judged: from the freeze on, when a set has a check.
    pub(crate) fn judges(&self) -> bool {
        self.checks_sets && self.sets.iter().any(|state| state.decl.check.is_some())
    }

    /// Judges the lines of `snapshot` standing at `place`, and takes out those refused, each
    /// an error at its place in `errors`, the others in their order: whether one left.
    pub(crate) fn judge_snapshot(
        &mut self,
        place: JudgedPlace,
        snapshot: &mut SourceSnapshot,
        errors: &mut Vec<FileError>,
    ) -> bool {
        if !snapshot
            .values
            .iter()
            .any(|(key, _)| self.in_checked_set(*key))
        {
            return false;
        }
        let mut refused = core::mem::take(&mut self.judging.refused);
        refused.clear();
        self.judge_sets(place, &SnapshotLines(&snapshot.values), &mut refused);
        refused.sort_unstable();
        refused.dedup();
        for &at in refused.iter().rev() {
            if at < snapshot.values.len() {
                let (key, entry) = snapshot.values.remove(at);
                self.refuse_judged(key, entry, errors);
            }
        }
        let any = !refused.is_empty();
        self.judging.refused = refused;
        any
    }

    /// Judges the lines of a store by setting (the session, the player's file) standing at
    /// `place`, in the order they were written, and takes out those refused: whether one left.
    pub(crate) fn judge_store(
        &mut self,
        place: JudgedPlace,
        store: &mut [Option<SourceEntry>],
        errors: &mut Vec<FileError>,
    ) -> bool {
        let checked = store.iter().enumerate().any(|(at, entry)| {
            entry.is_some()
                && crate::registry::key_at(at).is_some_and(|key| self.in_checked_set(key))
        });
        if !checked {
            return false;
        }
        let mut order = core::mem::take(&mut self.judging.order);
        order.clear();
        order.extend((0..store.len()).filter(|&at| store.get(at).is_some_and(Option::is_some)));
        // Unstable, with the index as the tie-break: the same order, and no buffer allocated.
        order.sort_unstable_by_key(|&at| {
            let written = store
                .get(at)
                .and_then(Option::as_ref)
                .map(|entry| written_at(entry.origin));
            (written, at)
        });
        let mut refused = core::mem::take(&mut self.judging.refused);
        refused.clear();
        self.judge_sets(
            place,
            &StoreLines {
                store,
                order: &order,
            },
            &mut refused,
        );
        for &line in &refused {
            let Some(at) = order.get(line).copied() else {
                continue;
            };
            if let (Some(key), Some(entry)) = (
                crate::registry::key_at(at),
                store.get_mut(at).and_then(Option::take),
            ) {
                self.refuse_judged(key, entry, errors);
            }
        }
        let any = !refused.is_empty();
        self.judging.refused = refused;
        self.judging.order = order;
        any
    }

    /// Whether `key` is a field of a set with a check.
    pub(crate) fn in_checked_set(&self, key: SettingKey) -> bool {
        self.info(key)
            .and_then(|info| self.sets.get(info.set))
            .is_some_and(|state| state.decl.check.is_some())
    }

    /// The error of a line refused by the judgment of its set, at its place; its value leaves
    /// to be freed off the frame.
    fn refuse_judged(&mut self, key: SettingKey, entry: SourceEntry, errors: &mut Vec<FileError>) {
        let at = match entry.origin {
            ValueOrigin::File(at) => at,
            _ => Default::default(),
        };
        errors.push(FileError {
            code: codes::INVALID_COMBINATION,
            at,
            message: Box::from(self.name(key)),
            key: Some(key),
        });
        if let EntryValue::Value(value) = entry.value
            && !value.is_scalar()
        {
            self.leaving.push(value);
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
            EntryValue::Value(value) => match self.check_value(key, Ctx::Common, value, false) {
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
    /// those that apply; with `mark`, marks the settings whose platform values or limits may
    /// have changed. Its lists are kept from one call to the next: nothing is freed.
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
                let merged = Limit {
                    min: limit.min.clone(),
                    max: limit.max.clone(),
                    platform: platform.rank.unwrap_or_default(),
                    at: limit.at,
                };
                match limits.binary_search_by_key(&limit.key, |(key, _)| *key) {
                    Ok(found) => narrow(&mut limits[found].1, merged),
                    Err(found) => limits.insert(found, (limit.key, merged)),
                }
            }
        }
        if limits != self.limits {
            // Limits that differ only by their place in the file are taken for their place,
            // and resolve nothing again.
            let same_bounds = limits.len() == self.limits.len()
                && limits.iter().zip(&self.limits).all(|((a, x), (b, y))| {
                    a == b && x.min == y.min && x.max == y.max && x.platform == y.platform
                });
            core::mem::swap(&mut self.limits, &mut limits);
            if mark && !same_bounds {
                for (key, _) in &limits {
                    self.mark_everywhere(*key);
                }
                for at in 0..self.limits.len() {
                    let key = self.limits[at].0;
                    self.mark_everywhere(key);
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
        let settle = u64::from(self.own.fact_settle_ms).saturating_mul(NS_PER_MS);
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
                out.released_values.push(SettingValue::Text(gone.name));
                out.released_fact_values.push(gone.value);
            }
            let current = self.facts.get(&name);
            if *current == value {
                out.released_values.push(SettingValue::Text(name));
                out.released_fact_values.push(value);
                continue;
            }
            let gives_back = known.is_some_and(|fact| fact.means.gives_back(current, &value));
            if gives_back && settle > 0 {
                self.waiting_facts.push(WaitingFact {
                    name,
                    value,
                    due: t3dd_base::Nanos(now.0.saturating_add(settle)),
                });
                outcome.waiting += 1;
            } else {
                self.mark_fact_readers(&name);
                let (former, name) = self.facts.replace_owned(name, value);
                if let Some(former) = former {
                    out.released_fact_values.push(former);
                }
                if let Some(name) = name {
                    out.released_values.push(SettingValue::Text(name));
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
                out.released_values.push(SettingValue::Text(name));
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
                    begins: false,
                    target: pending.target,
                    invocation,
                });
                self.touch(pending.key, pending.ctx);
                release(pending.running, out);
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

    /// Resolves again every setting on the work list, in the order of the dependencies, and
    /// marks what each change reaches.
    pub(crate) fn drain(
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
                release(fresh.value, out);
                continue;
            }
            let previous = core::mem::replace(&mut held.value, fresh.value);
            if value_changed {
                held.changes = held.changes.wrapping_add(1);
            }
            let previous_position = held.position;
            held.position = fresh.position;
            held.clamped = fresh.clamped;
            let newly_out_of_bounds = fresh.derived_clamped && !held.derived_clamped;
            held.derived_clamped = fresh.derived_clamped;
            if newly_out_of_bounds {
                let name = self.name(key);
                t3dd_journal::journal!(
                    error,
                    "setting",
                    "the rule of {} gave a value out of its bounds",
                    name
                );
                out.notes.push(Note {
                    code: codes::warnings::DERIVED_OUT_OF_BOUNDS,
                    key: Some(key),
                    message: Box::from(name),
                });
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
            if value_changed {
                self.settle_running(key, ctx, (previous, invocation), out);
            } else {
                release(previous, out);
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
        (previous, invocation): (SettingValue, u64),
        out: &mut VersionOut,
    ) {
        let Some(after) = self.resolved_at(key, ctx) else {
            release(previous, out);
            return;
        };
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
                    begins: false,
                    target: pending.target,
                    invocation,
                });
                release(pending.running, out);
                release(previous, out);
                if decided == WaitAfter::Ends {
                    self.touch(key, ctx);
                }
            }
            (WaitAfter::Begins(target), _) => {
                let place = self.target_of(ctx);
                self.pass.waits.push(Wait {
                    key,
                    place,
                    begins: true,
                    target,
                    invocation,
                });
                self.pending.push(Pending {
                    key,
                    ctx,
                    running: previous,
                    target,
                });
            }
            (WaitAfter::Keeps, _) => release(previous, out),
            (WaitAfter::Runs | WaitAfter::Ends | WaitAfter::Back, _) => {
                release(previous, out);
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
        let derived_now = matches!(
            position,
            Some(Position::Default { derived: true } | Position::Direct { auto: true, .. })
        );
        if derived_now {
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
            debug_assert!(written.is_ok(), "a running value fits its field");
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
            if let Some(held) = self.resolved_at_mut(key, ctx) {
                held.listed = None;
            }
            self.publish_one(key, ctx, (number, entry), &mut deltas, out);
        }
        touched.clear();
        self.touched = touched;
        let capacity = crate::registry::delta_capacity(&self.own);
        for delta in &mut deltas {
            delta.finish();
            if delta.len() > capacity {
                t3dd_journal::journal!(
                    info,
                    "setting",
                    "a version held {} fields for one target, past setting.delta_capacity",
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
    /// target it reaches, but a context born in the pass after it was touched.
    fn publish_one(
        &mut self,
        key: SettingKey,
        ctx: Ctx,
        (number, entry): (u64, usize),
        deltas: &mut Vec<TrackDelta>,
        out: &mut VersionOut,
    ) {
        let Some(info) = self.info(key) else {
            return;
        };
        let (set, field, key_slot, scope) = (info.set, info.field, info.key_slot, info.decl.scope);
        let Some(value) = self.running_at(key, ctx).cloned() else {
            return;
        };
        let Some(state) = self.sets.get(set) else {
            return;
        };
        let (decl, scoped) = (state.decl, state.scoped);
        match ctx {
            Ctx::Common => {
                if let Some(state) = self.sets.get_mut(set) {
                    if state.changed.is_clear() {
                        out.changed_sets.push(set);
                    }
                    state.changed.mark(field);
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
                        if copies {
                            self.copy_common(make(at), (set, field, key_slot), &value, entry);
                        }
                        self.push_delta(
                            make(at),
                            (set, decl, field, key_slot),
                            value.clone(),
                            number,
                            (deltas, &mut out.released_values),
                        );
                    }
                }
                release(value, out);
            }
            _ if self.born_after(ctx, entry) => release(value, out),
            _ => self.push_delta(
                ctx,
                (set, decl, field, key_slot),
                value,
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
            debug_assert!(written.is_ok(), "a running value fits its field");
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
        value: SettingValue,
        number: u64,
        (deltas, released): (&mut Vec<TrackDelta>, &mut Vec<SettingValue>),
    ) {
        let capacity = crate::registry::delta_capacity(&self.own);
        let Some((held, target)) = self
            .context(ctx)
            .map(|context| (context.delta, context.target()))
        else {
            // A context gone: the value it would have taken leaves to be freed off the frame.
            if !value.is_scalar() {
                released.push(value);
            }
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
            Some(delta) => delta.push(set, decl, (field, key_slot), value),
            None if !value.is_scalar() => released.push(value),
            None => {}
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
        let mut own = SourceSnapshot::default();
        if let Some(prepared) = scene {
            let mut snapshot = prepared.snapshot;
            let mut errors = prepared.errors;
            self.validate_snapshot(FileLayer::Scene(track), &mut snapshot, &mut errors);
            own = snapshot;
        }
        self.born(ContextName::Track(track, name), Scope::Track, own)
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
        let mut own = SourceSnapshot::default();
        if let Some(prepared) = file {
            let mut snapshot = prepared.snapshot;
            let mut errors = prepared.errors;
            self.validate_snapshot(FileLayer::UserProfile(id), &mut snapshot, &mut errors);
            own = snapshot;
        }
        self.born(ContextName::User(id), Scope::User, own)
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
    /// its copies.
    fn born(&mut self, name: ContextName, scope: Scope, own: SourceSnapshot) -> PublishedCopies {
        let Some(rank) = crate::registry::scope_rank(scope) else {
            return PublishedCopies::default();
        };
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
            imposed: Vec::new(),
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
        // Its own file judged in it, on the structure it gives; a line refused leaves, and the
        // context is resolved again without it.
        let position = match scope {
            Scope::Track => Some(Position::direct(Source::Scene, false)),
            Scope::User => Some(Position::direct(Source::User, true)),
            _ => None,
        };
        if let (Some(position), true) = (position, self.judges()) {
            let place = JudgedPlace {
                position,
                ctx,
                replaces: true,
            };
            let mut own = self
                .context_mut(ctx)
                .map(|context| core::mem::take(&mut context.own))
                .unwrap_or_default();
            let mut errors = Vec::new();
            let refused = self.judge_snapshot(place, &mut own, &mut errors);
            if let Some(context) = self.context_mut(ctx) {
                context.own = own;
            }
            for error in &errors {
                t3dd_journal::journal!(
                    warn,
                    "setting",
                    "{} of the file of a new context is refused by the check of its set (line {}, column {})",
                    &*error.message,
                    error.at.line,
                    error.at.column
                );
            }
            if refused {
                self.resolve_born(ctx, rank);
            }
        }
        copies_for(self, ctx)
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
                debug_assert!(written.is_ok(), "a resolved value fits its field");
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
                    begins: false,
                    target: pending.target,
                    invocation: 0,
                });
            }
            kept
        });
        for pending in &mut self.pending {
            pending.ctx = shift(pending.ctx);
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
        let former = core::mem::replace(&mut context.imposed, imposed);
        context.authority = Some(values.authority);
        context.apply_at = Some(tick);
        let keys: Vec<SettingKey> = former
            .iter()
            .map(|(key, _)| *key)
            .chain(values.iter().map(|(key, _)| key))
            .collect();
        for key in keys {
            self.mark(key, ctx);
        }
        self.dirty = true;
        Ok(())
    }

    /// The world `track` leaves its pair: its own sources decide again.
    pub fn release_imposed(&mut self, track: TrackId) {
        let Some(ctx) = self.track_ctx(track) else {
            return;
        };
        let Some(context) = self.context_mut(ctx) else {
            return;
        };
        let former = core::mem::take(&mut context.imposed);
        context.authority = None;
        context.apply_at = None;
        for (key, _) in former {
            self.mark(key, ctx);
        }
        self.dirty = true;
    }
}

/// Why a file that changed its shape left the profiles and the platforms as they were.
const SHAPE_NOT_COMPILED_MESSAGE: &str =
    "the shape of the file was not compiled by the task that reads the files";

/// The facts of accessibility of the platform, the starting values of a user profile.
const PLATFORM_FACTS: &str = "platform.a11y.";

/// What a check of a value needs of its setting, read once from what the registry knows.
struct ValuePlan {
    kind: crate::registry::kind::SettingKind,
    leaf: &'static t3dd_reflect::FieldDesc,
    set: usize,
    field: FieldIndex,
    key_slot: Option<u32>,
    path: t3dd_base::FieldPath,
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
            debug_assert!(written.is_ok(), "a running value fits its field");
        }
    }
}

/// Checks `value` on `reference` as it would be after the write: its bounds through the
/// reflection and, for a direct write, the check of the set. The value goes in and comes back
/// in the canonical form of its kind (`120` for a rate is `120/1`); for a setting per key, the
/// former value of the key is written back and given, for the caller to release.
fn check_on_reference(
    reference: &mut dyn crate::decl::SettingSetValue,
    plan: &ValuePlan,
    value: &mut SettingValue,
    (direct, check): (bool, Option<SetCheckFn>),
) -> (Result<(), Refusal>, Option<SettingValue>) {
    let (kind, leaf) = (plan.kind, plan.leaf);
    let wrong = Refusal::WrongType { expected: kind };
    let checked = |reference: &dyn crate::decl::SettingSetValue| {
        let reflected: &dyn Reflect = reference;
        let bounded =
            resolve(reflected, &plan.path).and_then(|leaf_value| check_bounds(leaf, leaf_value));
        match (bounded, direct, check) {
            (Ok(()), true, Some(check)) => {
                check(reference).map_err(|error| Refusal::InvalidCombination { error })
            }
            (Ok(()), _, _) => Ok(()),
            (Err(error), _, _) => Err(bounds_refusal(error, kind, leaf)),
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
    // checked, and the former written back; the value is left as it came.
    let former = read_at(&*reference, plan.field, plan.key_slot);
    if write_at(&mut *reference, plan.field, plan.key_slot, value).is_err() {
        return (Err(wrong), Some(former));
    }
    let combined = checked(&*reference);
    if write_at(&mut *reference, plan.field, plan.key_slot, &former).is_err() {
        return (Err(wrong), Some(former));
    }
    (combined, Some(former))
}

/// Fixed (structure): the profiles a change of a selector touches at most: the former and the
/// new profile of a group (a free profile, once).
const CHOSEN_PROFILES: usize = 2;

/// The rank of a position in the order the resolution walks them, from the strongest: where
/// a tried entry of the session or of the user takes its place.
fn position_rank(position: Position) -> u8 {
    /// The positions, from the strongest: the rank of each is its place in the walk.
    #[derive(Clone, Copy)]
    enum Rank {
        Imposed,
        SessionAddressed,
        Session,
        SessionProfile,
        UserAddressed,
        User,
        UserProfile,
        Weaker,
    }
    (match position {
        Position::Imposed { .. } => Rank::Imposed,
        Position::Direct {
            source: Source::Session,
            addressed: true,
            ..
        } => Rank::SessionAddressed,
        Position::Direct {
            source: Source::Session,
            addressed: false,
            ..
        } => Rank::Session,
        Position::Profile {
            source: Source::Session,
            ..
        } => Rank::SessionProfile,
        Position::Direct {
            source: Source::User,
            addressed: true,
            ..
        } => Rank::UserAddressed,
        Position::Direct {
            source: Source::User,
            addressed: false,
            ..
        } => Rank::User,
        Position::Profile {
            source: Source::User,
            ..
        } => Rank::UserProfile,
        _ => Rank::Weaker,
    }) as u8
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
        DefaultRule::Derived { reads, .. } => {
            reads.iter().any(|read| read.starts_with(PLATFORM_FACTS))
        }
        _ => false,
    }
}

/// A value that leaves the registry: a text or a list goes to be freed off the frame.
fn release(value: SettingValue, out: &mut VersionOut) {
    if !value.is_scalar() {
        out.released_values.push(value);
    }
}

/// An entry that leaves a source: its text or list goes to be freed off the frame.
fn release_entry(entry: Option<SourceEntry>, out: &mut VersionOut) {
    if let Some(SourceEntry {
        value: EntryValue::Value(value),
        ..
    }) = entry
    {
        release(value, out);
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

/// Narrows `held` by `other`: the greater of the least values, the smaller of the greatest;
/// the platform and the line of the tightest bound are kept.
fn narrow(held: &mut Limit, other: Limit) {
    if let Some(min) = other.min
        && held.min.as_ref().is_none_or(|current| {
            min.compare_number(current)
                .is_some_and(core::cmp::Ordering::is_gt)
        })
    {
        held.min = Some(min);
        held.platform = other.platform;
        held.at = other.at;
    }
    if let Some(max) = other.max
        && held.max.as_ref().is_none_or(|current| {
            max.compare_number(current)
                .is_some_and(core::cmp::Ordering::is_lt)
        })
    {
        held.max = Some(max);
        held.platform = other.platform;
        held.at = other.at;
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
        ReflectError::PatternMismatch
        | ReflectError::PatternUnsupported
        | ReflectError::PatternTooComplex => Refusal::OutOfRange {
            admitted: leaf.pattern.map_or(Admitted::Nothing, Admitted::Pattern),
        },
        _ => Refusal::WrongType { expected: kind },
    }
}

/// Where a source judged stands (`SettingsRegistry::judge_sets`): its position, the context
/// of its file, and whether its lines replace all it held there (a file read again) or come
/// in addition (an import into the session).
#[derive(Clone, Copy, Debug)]
pub(crate) struct JudgedPlace {
    /// The position of its entries.
    pub(crate) position: Position,
    /// The context of its file: the common one, a world, a user profile.
    pub(crate) ctx: Ctx,
    /// Whether a field it no longer poses takes the value of the next source.
    pub(crate) replaces: bool,
}

impl JudgedPlace {
    /// A direct source in the common context.
    pub(crate) const fn common(source: Source, replaces: bool) -> Self {
        Self {
            position: Position::direct(source, false),
            ctx: Ctx::Common,
            replaces,
        }
    }

    /// The file of the platform of rank `rank` in the order of the project.
    pub(crate) const fn platform(rank: u16) -> Self {
        Self {
            position: Position::Direct {
                source: Source::Platform,
                addressed: false,
                platform: rank,
                auto: false,
            },
            ctx: Ctx::Common,
            replaces: true,
        }
    }
}

/// One line of a source judged: its setting, its value, where it was written, and whether
/// the judgment may take it out (a value a profile inherits is judged with its own profile; a
/// value of the command line is checked as an argument).
#[derive(Clone, Copy, Debug)]
pub(crate) struct JudgedLine<'a> {
    /// The setting.
    pub(crate) key: SettingKey,
    /// Its value, or `auto`.
    pub(crate) value: &'a EntryValue,
    /// Where it was written.
    pub(crate) origin: ValueOrigin,
    /// Whether the judgment may take it out.
    pub(crate) removable: bool,
}

/// The lines of a source judged, in the order they were written: read in place, nothing
/// copied.
pub(crate) trait JudgedLines {
    /// The count of lines.
    fn count(&self) -> usize;
    /// The line of rank `at`.
    fn line(&self, at: usize) -> Option<JudgedLine<'_>>;
}

/// The lines of a snapshot, in the order of its file.
struct SnapshotLines<'a>(&'a [(SettingKey, SourceEntry)]);

impl JudgedLines for SnapshotLines<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn line(&self, at: usize) -> Option<JudgedLine<'_>> {
        self.0.get(at).map(|(key, entry)| judged_line(*key, entry))
    }
}

/// The lines of a store by setting, in the order `order` gives: the indexes of its entries,
/// as they were written.
struct StoreLines<'a> {
    store: &'a [Option<SourceEntry>],
    order: &'a [usize],
}

impl JudgedLines for StoreLines<'_> {
    fn count(&self) -> usize {
        self.order.len()
    }

    fn line(&self, at: usize) -> Option<JudgedLine<'_>> {
        let index = *self.order.get(at)?;
        let entry = self.store.get(index)?.as_ref()?;
        Some(judged_line(crate::registry::key_at(index)?, entry))
    }
}

/// The lists of a judgment, kept by the registry from one to the next: once grown, a
/// judgment allocates none.
#[derive(Default)]
pub(crate) struct JudgeScratch {
    /// The order of the lines of a store or a profile, by the place they were written.
    pub(crate) order: Vec<usize>,
    /// The ranks of the lines refused.
    pub(crate) refused: Vec<usize>,
    /// The sets with a check the lines fall in.
    sets: Vec<usize>,
    /// Each line taken out, by rank.
    dropped: Vec<bool>,
    /// The fields held in a reference for the judgment: the setting, the value the field
    /// held, the line that gives its value.
    held: Vec<(SettingKey, SettingValue, Option<usize>)>,
}

/// The rank of the last line of `key` in `lines` not taken out.
fn last_line(lines: &dyn JudgedLines, dropped: &[bool], key: SettingKey) -> Option<usize> {
    (0..lines.count()).rev().find(|&at| {
        lines.line(at).is_some_and(|line| line.key == key)
            && !dropped.get(at).copied().unwrap_or(false)
    })
}

/// The line of `entry` for `key`, for a judgment: a value of the command line stays, checked
/// as an argument.
fn judged_line(key: SettingKey, entry: &SourceEntry) -> JudgedLine<'_> {
    JudgedLine {
        key,
        value: &entry.value,
        origin: entry.origin,
        removable: !matches!(entry.origin, ValueOrigin::Argument(_)),
    }
}

/// Where a line was written, to order the lines of a source: a line of no file first.
pub(crate) fn written_at(origin: ValueOrigin) -> (u32, u32) {
    match origin {
        ValueOrigin::File(at) => (at.line, at.column),
        _ => (0, 0),
    }
}
