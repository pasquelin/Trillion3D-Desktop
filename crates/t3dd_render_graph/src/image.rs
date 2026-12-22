//! What an image does (§3.13): the stamp of each pass, the version of each resource, then the
//! decision, pass by pass, to record, to take its kept tape back, or to skip it. One loop over
//! the flat tables of the form, then a second one backwards; nothing allocated: every table is
//! reserved when the form is installed (`ImagePlan::new`), off the image.
//!
//! - **Skip, forward**: a pass that keeps its output, whose stamp and read versions did not change
//!   since it last ran; an optional pass switched off for the image, with its group; a pass that
//!   writes an import whose producer is gone, its kept tapes never taken back. A pass that reads
//!   one reads the neutral object of its kind, the loss in its encoding.
//! - **Skip, for a current import** (R5.2): an optional pass whose code says it is not due, with its
//!   group; a pass that touches an empty cell, and what reads the transients it would have
//!   written.
//! - **Skip, backwards**: a pass that writes nothing leaving the graph and whose every consumer is
//!   skipped. An unchanged view kept submits none of its passes: neither the one that writes its
//!   image nor what serves only it.
//! - **Take the kept tape back**: what the commands of the pass name is unchanged since its case was
//!   recorded, a kept tape at its place. New content in what it reads is no reason to record: the
//!   same commands read it (§3.13, point 3).
//! - **Record**: the rest; the unit enters the plan of the recording.
//!
//! Two words per pass say it: its **encoding** (its stamp, the size of the image, the object of each
//! current import it touches, the losses of its imports) decides between recording and taking back;
//! its **input** (its encoding, then the versions of what it reads) decides whether its output
//! is still good, and is the version of what it writes.

use core::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::mix::mix_into as mix;

use crate::compile::CompiledRenderGraph;
use crate::compile::cuts::has_layouts;
use crate::compile::form::{FormPass, FormUse};
use crate::compile::graph::ResourceRole;
use crate::current::{CurrentReading, CurrentTextures};
use crate::declare::{ImportedBuffer, ImportedTexture, ResourceOrigin, UseKind};
use crate::record::{ImageFacts, Stamp};
use crate::version::LOST;

/// Fixed (structure): the bits of a unit and of the count of units in the low half of the word
/// of a unit of the plan, below the position of its pass in the high half.
const UNIT_BITS: u32 = u16::BITS;
/// Fixed (structure): the mask of a unit or of a count in that half.
const UNIT_MASK: u32 = u16::MAX as u32;

/// Fixed (format): the steps of a loss of an import and of its return.
const LOSS_STEPS: u32 = 2;

/// What the image does with one pass.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PassDecision {
    /// It records its commands.
    Record,
    /// It takes back its tape kept from the last image it ran.
    Reuse,
    /// It is not submitted, and why.
    Skip(SkipReason),
}

/// Why a pass is not submitted.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SkipReason {
    /// It keeps its output and nothing it reads changed.
    Unchanged,
    /// Optional, switched off for the image, or in the group of one.
    Optional,
    /// Every pass that reads what it writes is skipped.
    Unread,
    /// It writes an import whose producer is gone, or copies from one: nothing of the producer
    /// is left to write, nor to copy.
    ImportLost,
    /// Optional, its code says it has nothing to do at this image, or in the group of one.
    NotDue,
    /// It touches a current import whose owner published no texture, or reads what a pass
    /// skipped for it would have written.
    ImportAbsent,
}

/// Fixed (structure): the kinds of decisions.
const DECISION_KINDS: usize = 8;

/// Fixed (format): the decisions, each at the rank of its byte less one: the byte 0 says none.
const BY_BYTE: [PassDecision; DECISION_KINDS] = [
    PassDecision::Record,
    PassDecision::Reuse,
    PassDecision::Skip(SkipReason::Unchanged),
    PassDecision::Skip(SkipReason::Optional),
    PassDecision::Skip(SkipReason::Unread),
    PassDecision::Skip(SkipReason::ImportLost),
    PassDecision::Skip(SkipReason::NotDue),
    PassDecision::Skip(SkipReason::ImportAbsent),
];

impl PassDecision {
    /// Fixed (format): the byte of no decision yet, before the first image.
    pub(crate) const NONE_BYTE: u8 = 0;

    /// Its byte, as an atomic keeps it: its rank in `BY_BYTE` plus one, never `NONE_BYTE`.
    pub(crate) fn byte(self) -> u8 {
        BY_BYTE
            .iter()
            .position(|decision| *decision == self)
            .and_then(|rank| u8::try_from(rank).ok())
            .map_or(Self::NONE_BYTE, |rank| rank.saturating_add(1))
    }

    /// The decision of `byte`; `None` for `NONE_BYTE`.
    pub(crate) fn of_byte(byte: u8) -> Option<Self> {
        BY_BYTE.get(usize::from(byte.checked_sub(1)?)).copied()
    }

    /// Its name, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Record => "recorded",
            Self::Reuse => "kept",
            Self::Skip(SkipReason::Unchanged) => "skipped_unchanged",
            Self::Skip(SkipReason::Optional) => "skipped_optional",
            Self::Skip(SkipReason::Unread) => "skipped_unread",
            Self::Skip(SkipReason::ImportLost) => "skipped_import_lost",
            Self::Skip(SkipReason::NotDue) => "skipped_not_due",
            Self::Skip(SkipReason::ImportAbsent) => "skipped_import_absent",
        }
    }
}

/// The counts of one image (§3.15).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ImageCounts {
    /// Passes recorded.
    pub recorded: u32,
    /// Passes whose kept tape was taken back.
    pub kept: u32,
    /// Passes skipped.
    pub skipped: u32,
    /// Those of them skipped for a current import without a texture: never said by an event.
    pub absent: u32,
    /// Passes whose stamp is the default one, `Stamp::ALWAYS`.
    pub without_stamp: u32,
    /// Imports whose producer is gone, read through the neutral texture.
    pub imports_lost: u32,
}

/// What the image reads besides the form: the switches of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlanSwitches {
    /// `render_graph.skip_unchanged`.
    pub skip_unchanged: bool,
    /// `render_graph.kept.enabled`.
    pub kept: bool,
    /// `render_graph.record.split`: whether a long pass is cut into units.
    pub split: bool,
}

/// The tables of the image of one form, reserved when it is installed: the image only writes
/// them.
#[derive(Debug)]
pub struct ImagePlan {
    /// The decision of each pass, by position.
    decisions: Vec<PassDecision>,
    /// What the commands of each pass depend on at this image besides its case: its stamp, the
    /// size of the image, the objects of its current imports, the losses of its imports.
    encodings: Vec<u64>,
    /// The mix of the encoding and the read versions of each pass at this image.
    inputs: Vec<u64>,
    /// The same, at the last image the pass ran, recorded or taken back; `None` before: what
    /// skips a pass that keeps its output.
    last_inputs: Vec<Option<u64>>,
    /// The encoding, and the units it was cut into, at the last image each case of each pass
    /// ran, by the place of its first unit: a kept tape is taken back only when it was recorded
    /// with the encoding of this image.
    last_by_case: Vec<Option<(u64, u32)>>,
    /// The version of each resource at this image.
    versions: Vec<u64>,
    /// How many times the producer of each import was lost then came back: odd while it is gone.
    /// Counted, not only flagged: a tape recorded before a loss is not taken back after it.
    losses: Vec<u32>,
    /// Whether an import was ever lost: the losses are not looked at before.
    loss_seen: bool,
    /// What this image read of each current import, by resource; empty for a form without one.
    current: Vec<CurrentReading>,
    /// Whether each resource is a transient whose writer was skipped for an empty cell at this
    /// image: what reads it is skipped too. Empty for a form without a current import.
    absent: Vec<bool>,
    /// The stamp each pass gave at this image: only the tape of a stamp of its own is kept.
    stamps: Vec<u64>,
    /// The units to record at this image, in the order of submission: the plan of the
    /// recording, each packed by `unit_word`.
    units: Vec<u64>,
    /// The units of each pass at the last image it ran.
    last_units: Vec<u32>,
    counts: ImageCounts,
}

impl ImagePlan {
    /// The tables of the images of `form`, reserved now: off the image.
    pub fn new(form: &CompiledRenderGraph) -> Self {
        let passes = form.passes.len();
        let current = form
            .resources
            .iter()
            .any(|resource| resource.origin.current().is_some());
        let currents = if current { form.resources.len() } else { 0 };
        Self {
            current: vec![CurrentReading::EMPTY; currents],
            absent: vec![false; currents],
            decisions: vec![PassDecision::Record; passes],
            encodings: vec![0; passes],
            inputs: vec![0; passes],
            last_inputs: vec![None; passes],
            last_by_case: vec![None; usize::try_from(form.kept_places()).unwrap_or(0)],
            versions: vec![0; form.resources.len()],
            losses: vec![0; form.resources.len()],
            loss_seen: false,
            stamps: vec![Stamp::ALWAYS.0; passes],
            units: Vec::with_capacity(
                form.passes
                    .iter()
                    .map(|pass| usize::try_from(pass.max_units).unwrap_or(1))
                    .sum(),
            ),
            last_units: vec![1; passes],
            counts: ImageCounts::default(),
        }
    }

    /// The decision of the pass at `position` at the last image planned.
    pub fn decision(&self, position: usize) -> Option<PassDecision> {
        self.decisions.get(position).copied()
    }

    /// The positions of the passes to record at the last image planned, in the order of
    /// submission.
    pub fn units(&self) -> &[u64] {
        &self.units
    }

    /// The counts of the last image planned.
    pub fn counts(&self) -> ImageCounts {
        self.counts
    }

    /// The case the pass `pass` takes at the image `facts`: the number of the image modulo its
    /// cycle, each object of a varying import or a history taking its own turn in it, plus the
    /// cycle times its turn of region, the region of the image the device gave it: the case of
    /// a transient of an arena per image in flight, whose object no image before on the same
    /// region still uses.
    pub(crate) fn case_of(pass: &FormPass, facts: &ImageFacts) -> u32 {
        let cycle = pass.cycle.max(1);
        let within = u32::try_from(facts.image % u64::from(cycle)).unwrap_or(0);
        within.saturating_add(cycle.saturating_mul(facts.region % pass.turns()))
    }

    /// The place of the kept tape of the unit `unit` of the pass at `position` for the image
    /// `facts`.
    pub fn kept_place(
        form: &CompiledRenderGraph,
        position: usize,
        facts: &ImageFacts,
        unit: u32,
    ) -> Option<u32> {
        let pass = form.pass_at(position)?;
        Some(
            pass.kept_place
                .saturating_add(Self::case_of(pass, facts).saturating_mul(pass.max_units))
                .saturating_add(unit.min(pass.max_units.saturating_sub(1))),
        )
    }

    /// The word of the unit `unit` of `units` of the pass at `position`.
    pub(crate) const fn unit_word(position: u32, unit: u32, units: u32) -> u64 {
        t3dd_base::word_of_halves(
            ((unit & UNIT_MASK) << UNIT_BITS) | (units & UNIT_MASK),
            position,
        )
    }

    /// The position, the unit and the units of a word of `unit_word`.
    pub(crate) const fn unit_of(word: u64) -> (u32, u32, u32) {
        let low = t3dd_base::low_half(word);
        (
            t3dd_base::high_half(word),
            (low >> UNIT_BITS) & UNIT_MASK,
            low & UNIT_MASK,
        )
    }

    /// Whether the resource of rank `resource` is an import whose producer is gone at the last
    /// image planned: read through the neutral texture (§3.6).
    pub(crate) fn lost(&self, resource: u32) -> bool {
        !self.losses_of(resource).is_multiple_of(LOSS_STEPS)
    }

    /// The losses and the returns of the producer of the resource of rank `resource`.
    fn losses_of(&self, resource: u32) -> u32 {
        self.losses
            .get(usize::try_from(resource).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(0)
    }

    /// What the commands of a pass of stamp `stamp` and of uses `uses` depend on at the image
    /// `facts`, its case apart (each case keeps its own tape): the stamp, new at each image for
    /// `Stamp::ALWAYS`; the size of the image, that its code reads; the object, the size and the
    /// format of each current import it touches, never its publication, which says its content;
    /// the losses of its imports, read through the neutral object while they last. The other
    /// objects are those of the form, fixed per case.
    fn encoding_of(&self, stamp: Stamp, facts: &ImageFacts, uses: &[FormUse]) -> u64 {
        let own = if stamp == Stamp::ALWAYS {
            mix(stamp.0, facts.image)
        } else {
            stamp.0
        };
        let mut encoding = mix(own, t3dd_base::word_of_pair(facts.extent));
        if self.loss_seen {
            for used in uses {
                let losses = self.losses_of(used.resource);
                if losses > 0 {
                    encoding = mix(encoding, t3dd_base::word_of_halves(losses, used.resource));
                }
            }
        }
        if !self.current.is_empty() {
            for current in uses
                .iter()
                .filter_map(|used| self.current(used.resource).texture)
            {
                encoding = mix(encoding, current.texture.raw().to_word());
                encoding = mix(encoding, t3dd_base::word_of_pair(current.extent));
                encoding = mix(encoding, u64::from(current.format.byte()));
            }
        }
        encoding
    }

    /// Whether the pass at `position` takes, at this image, the first entry of a current texture:
    /// its kept tape leaves from the declared layout, not from the undefined one.
    fn takes_a_first_entry(&self, form: &CompiledRenderGraph, position: usize) -> bool {
        !self.current.is_empty()
            && form.uses_at(position).iter().any(|used| {
                self.current(used.resource).first
                    && self.first_running(form, used.resource)
                        == Some(t3dd_base::saturated_u32(position))
            })
    }

    /// What the last image planned read of the current import `resource`.
    pub(crate) fn current(&self, resource: u32) -> CurrentReading {
        self.current
            .get(usize::try_from(resource).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(CurrentReading::EMPTY)
    }

    /// The first pass of `form` the last image planned runs that touches the resource `resource`:
    /// the one that takes the first entry of its texture.
    pub(crate) fn first_running(&self, form: &CompiledRenderGraph, resource: u32) -> Option<u32> {
        (0..form.passes.len())
            .find(|&position| {
                !matches!(self.decision(position), Some(PassDecision::Skip(_)) | None)
                    && form
                        .uses_at(position)
                        .iter()
                        .any(|used| used.resource == resource)
            })
            .map(t3dd_base::saturated_u32)
    }

    /// Whether a pass of `uses` touches a current import without a texture, or reads a transient
    /// whose writer was skipped for one. What it writes is then absent, or present again.
    fn note_absent(&mut self, form: &CompiledRenderGraph, uses: &[FormUse]) -> bool {
        if self.current.is_empty() {
            return false;
        }
        let at = |resource: u32| usize::try_from(resource).unwrap_or(usize::MAX);
        let absent = uses.iter().any(|used| {
            let empty = form
                .resource(used.resource)
                .is_some_and(|resource| resource.origin.current().is_some())
                && self.current(used.resource).texture.is_none();
            empty
                || (used.access.reads
                    && self.absent.get(at(used.resource)).copied().unwrap_or(false))
        });
        for used in uses.iter().filter(|used| used.access.writes) {
            let transient = form
                .resource(used.resource)
                .is_some_and(|resource| resource.role == ResourceRole::Transient);
            if let Some(slot) = self.absent.get_mut(at(used.resource)) {
                *slot = absent && transient;
            }
        }
        absent
    }

    /// The units of the pass at `position` at the last image planned.
    pub(crate) fn units_of(&self, position: usize) -> u32 {
        self.last_units.get(position).copied().unwrap_or(1)
    }

    /// Forgets the inputs and the encodings of the pass at `position` of `form`, every case of it:
    /// it records at the next image (a fault, a tape the card refused to keep).
    pub(crate) fn forget(&mut self, form: &CompiledRenderGraph, position: usize) {
        if let Some(slot) = self.last_inputs.get_mut(position) {
            *slot = None;
        }
        if let Some(pass) = form.pass_at(position) {
            for case in 0..pass.kept_places.max(1) {
                let first = case
                    .saturating_mul(pass.max_units)
                    .saturating_add(pass.kept_place);
                if let Some(slot) = self
                    .last_by_case
                    .get_mut(usize::try_from(first).unwrap_or(usize::MAX))
                {
                    *slot = None;
                }
            }
        }
    }

    /// Forgets the inputs and the encodings of every pass: the last image planned never left the
    /// graph, so that what it recorded, took back or skipped as unchanged proves nothing.
    pub(crate) fn forget_all(&mut self) {
        self.last_inputs.fill(None);
        self.last_by_case.fill(None);
    }

    /// The stamp the pass at `position` gave at the last image planned.
    pub(crate) fn stamp(&self, position: usize) -> u64 {
        self.stamps
            .get(position)
            .copied()
            .unwrap_or(Stamp::ALWAYS.0)
    }

    /// Whether the pass at `position` gave a stamp of its own at the last image: its tape is
    /// worth keeping.
    pub(crate) fn stamped(&self, position: usize) -> bool {
        self.stamp(position) != Stamp::ALWAYS.0
    }

    /// Plans the image `facts` of `form`: the stamps, the versions, then the decisions, two
    /// passes over the flat tables; nothing allocated. Each current import is read here, once for
    /// the whole image. `switched_off` says, by position, the optional passes switched off.
    /// `take_kept` takes the kept tape of a place for the image and says whether one was there: a
    /// pass of the same encoding whose tape is taken is taken back, one whose tape is gone records.
    /// A pass that records takes the tapes left at the places of its case too: they are given up,
    /// their places free for the new ones.
    pub fn plan(
        &mut self,
        form: &CompiledRenderGraph,
        facts: &ImageFacts,
        switches: PlanSwitches,
        switched_off: &[AtomicBool],
        take_kept: &mut dyn FnMut(u32) -> bool,
        unit_counts: &[u32],
    ) {
        self.counts = ImageCounts::default();
        self.units.clear();
        self.absent.fill(false);
        let layouts = has_layouts(form.api);
        // The versions of what enters the graph.
        for (index, resource) in form.resources.iter().enumerate() {
            if let Some(cell) = resource.origin.current()
                && let Some(slot) = self.current.get_mut(index)
            {
                *slot = CurrentReading::of(cell, layouts);
            }
            let read = resource.version().map(crate::version::VersionCell::read);
            let lost = read == Some(LOST);
            if lost {
                self.counts.imports_lost += 1;
            }
            let version = read.unwrap_or_else(|| match &resource.origin {
                // A varying import, the layer of the image before of a history: new at each
                // image.
                ResourceOrigin::ImportedTexture(ImportedTexture::Varying(_))
                | ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(_))
                | ResourceOrigin::HistoryPrevious(..) => mix(facts.image, u64::MAX),
                // A current import: its count of publications.
                ResourceOrigin::ImportedTexture(ImportedTexture::Current(_)) => self
                    .current
                    .get(index)
                    .map_or(0, |reading| reading.publication),
                // A fixed import whose version was read above; what the graph makes.
                ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { .. })
                | ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { .. })
                | ResourceOrigin::Texture(_)
                | ResourceOrigin::Buffer(_)
                | ResourceOrigin::HistoryCurrent(..) => 0,
            });
            if let Some(slot) = self.versions.get_mut(index) {
                *slot = version;
            }
            if let Some(losses) = self.losses.get_mut(index)
                && lost == losses.is_multiple_of(LOSS_STEPS)
            {
                *losses = losses.wrapping_add(1);
                self.loss_seen = true;
            }
        }
        // Forward: stamps, inputs, versions of what each pass writes, the first skips.
        for (position, pass) in form.passes.iter().enumerate() {
            let stamp = pass.record.stamp(facts);
            if let Some(slot) = self.stamps.get_mut(position) {
                *slot = stamp.0;
            }
            self.counts.without_stamp += u32::from(stamp == Stamp::ALWAYS);
            let uses = form.uses_at(position);
            // The loss of an import is in the encoding of every pass that touches it, read or
            // written: no kept tape is taken back across it. A write to it, or a copy from it,
            // skips the pass: nothing of the producer is left to write, nor to copy. Nothing to
            // look for when no import is lost, the usual case.
            let writes_lost = self.counts.imports_lost > 0
                && uses.iter().any(|used| {
                    self.lost(used.resource)
                        && (used.access.writes || used.kind == UseKind::CopyFrom)
                });
            let encoding = self.encoding_of(stamp, facts, uses);
            if let Some(slot) = self.encodings.get_mut(position) {
                *slot = encoding;
            }
            let mut input = encoding;
            for used in uses.iter().filter(|used| used.access.reads) {
                let version = self
                    .versions
                    .get(usize::try_from(used.resource).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or(0);
                input = mix(input, version);
            }
            // A current import written and published again lost what its writer wrote: its writer
            // runs again, as its readers do.
            for used in uses.iter().filter(|used| used.access.writes) {
                if let Some(reading) = usize::try_from(used.resource)
                    .ok()
                    .and_then(|resource| self.current.get(resource))
                {
                    input = mix(input, reading.publication);
                }
            }
            for used in uses.iter().filter(|used| used.access.writes) {
                if let Some(slot) = self
                    .versions
                    .get_mut(usize::try_from(used.resource).unwrap_or(usize::MAX))
                {
                    *slot = mix(input, u64::from(used.resource));
                }
            }
            if let Some(slot) = self.inputs.get_mut(position) {
                *slot = input;
            }
            let unchanged = self.last_inputs.get(position).copied().flatten() == Some(input);
            let absent = self.note_absent(form, uses);
            let decision = if writes_lost {
                PassDecision::Skip(SkipReason::ImportLost)
            } else if absent {
                PassDecision::Skip(SkipReason::ImportAbsent)
            } else if switches.skip_unchanged && pass.flags.keeps_output && unchanged {
                PassDecision::Skip(SkipReason::Unchanged)
            } else {
                PassDecision::Record
            };
            if let Some(slot) = self.decisions.get_mut(position) {
                *slot = decision;
            }
        }
        for (position, pass) in form.passes.iter().enumerate() {
            let off = switched_off
                .get(position)
                .is_some_and(|off| off.load(Ordering::Relaxed));
            let skipped = if off {
                Some(SkipReason::Optional)
            } else if pass.flags.optional {
                let readings = self.current.get(pass.resources.clone()).unwrap_or(&[]);
                let due = pass.record.due(facts, &CurrentTextures::of(readings));
                (!due).then_some(SkipReason::NotDue)
            } else {
                None
            };
            if let Some(reason) = skipped {
                for &member in form.group_at(position) {
                    if let Some(slot) = self
                        .decisions
                        .get_mut(usize::try_from(member).unwrap_or(usize::MAX))
                    {
                        *slot = PassDecision::Skip(reason);
                    }
                }
            }
        }
        // Backwards: a pass that writes nothing leaving the graph, whose every consumer is
        // skipped, is skipped too.
        for position in (0..form.passes.len()).rev() {
            let Some(pass) = form.pass_at(position) else {
                continue;
            };
            let consumers = form.consumers_at(position);
            let unread = !pass.writes_root
                && !consumers.is_empty()
                && consumers.iter().all(|&consumer| {
                    matches!(
                        self.decisions
                            .get(usize::try_from(consumer).unwrap_or(usize::MAX)),
                        Some(PassDecision::Skip(_))
                    )
                });
            if unread
                && let Some(slot) = self.decisions.get_mut(position)
                && *slot == PassDecision::Record
            {
                *slot = PassDecision::Skip(SkipReason::Unread);
            }
        }
        // The decisions that remain: take back the kept tape, or record.
        for (position, pass) in form.passes.iter().enumerate() {
            let Some(decision) = self.decisions.get(position).copied() else {
                continue;
            };
            if let PassDecision::Skip(reason) = decision {
                self.counts.skipped += 1;
                self.counts.absent += u32::from(reason == SkipReason::ImportAbsent);
                continue;
            }
            let input = self.inputs.get(position).copied().unwrap_or(0);
            let units = unit_counts.get(position).copied().unwrap_or(1).max(1);
            let encoding = self.encodings.get(position).copied().unwrap_or(0);
            // What the kept tapes of this case were recorded with: the same encoding, cut the same.
            let case = Self::kept_place(form, position, facts, 0)
                .and_then(|place| usize::try_from(place).ok());
            let unchanged = case.and_then(|case| self.last_by_case.get(case).copied().flatten())
                == Some((encoding, units));
            let kept = switches.kept
                && unchanged
                && !self.takes_a_first_entry(form, position)
                && (0..units).all(|unit| {
                    Self::kept_place(form, position, facts, unit).is_some_and(&mut *take_kept)
                });
            let next = if kept {
                self.counts.kept += 1;
                PassDecision::Reuse
            } else {
                self.counts.recorded += 1;
                // The tapes of an older encoding give their places to the new ones: left there,
                // they would come back for the new encoding at the next image.
                for unit in 0..pass.max_units {
                    if let Some(place) = Self::kept_place(form, position, facts, unit) {
                        take_kept(place);
                    }
                }
                let at = t3dd_base::saturated_u32(position);
                self.units
                    .extend((0..units).map(|unit| Self::unit_word(at, unit, units)));
                PassDecision::Record
            };
            if let Some(slot) = self.last_units.get_mut(position) {
                *slot = units;
            }
            if let Some(slot) = self.decisions.get_mut(position) {
                *slot = next;
            }
            if let Some(slot) = self.last_inputs.get_mut(position) {
                *slot = Some(input);
            }
            if let Some(slot) = case.and_then(|case| self.last_by_case.get_mut(case)) {
                *slot = Some((encoding, units));
            }
        }
    }
}
