//! What an image does (§3.13): the stamp of each pass, the version of each resource, then the
//! decision, pass by pass, to record, to take its kept tape back, or to skip it. One loop over
//! the flat tables of the form, then a second one backwards; nothing allocated: every table is
//! reserved when the form is installed (`ImagePlan::new`), off the image.
//!
//! - **Skip, forward**: a pass that keeps its output, whose stamp and read versions did not change
//!   since it last ran; an optional pass switched off for the image, with its group.
//! - **Skip, backwards**: a pass that writes nothing leaving the graph and whose every consumer is
//!   skipped. An unchanged view kept submits none of its passes: neither the one that writes its
//!   image nor what serves only it.
//! - **Take the kept tape back**: the stamp and the read versions unchanged, a kept tape at its
//!   place.
//! - **Record**: the rest; the unit enters the plan of the recording.

use crate::compile::CompiledRenderGraph;
use crate::declare::{ImportedBuffer, ImportedTexture, ResourceOrigin};
use crate::record::{ImageFacts, Stamp};
use crate::version::LOST;

/// Fixed (structure): the bits of a unit and of the count of units in the word of a unit of the
/// plan, below the position of its pass.
const UNIT_BITS: u32 = u16::BITS;
/// Fixed (structure): the mask of a unit or of a count in that word.
const UNIT_MASK: u64 = u16::MAX as u64;

/// Fixed (math): the odd constant of the golden ratio over 2^64, the step of the mixer.
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;
/// Fixed (math): the first multiplier of the finalizer of SplitMix64.
const MIX_ONE: u64 = 0xbf58_476d_1ce4_e5b9;
/// Fixed (math): the second multiplier of the finalizer of SplitMix64.
const MIX_TWO: u64 = 0x94d0_49bb_1331_11eb;
/// Fixed (math): the shifts of the finalizer of SplitMix64.
const SHIFTS: [u32; 3] = [30, 27, 31];

/// Mixes `value` into `state`: SplitMix64's finalizer over their sum, 64 bits, a few
/// nanoseconds. Equal inputs give equal outputs; a changed input changes the output.
pub(crate) const fn mix(state: u64, value: u64) -> u64 {
    let mut mixed = state.wrapping_add(value).wrapping_add(GOLDEN);
    mixed = (mixed ^ (mixed >> SHIFTS[0])).wrapping_mul(MIX_ONE);
    mixed = (mixed ^ (mixed >> SHIFTS[1])).wrapping_mul(MIX_TWO);
    mixed ^ (mixed >> SHIFTS[2])
}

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
}

impl PassDecision {
    /// Its name, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Record => "recorded",
            Self::Reuse => "kept",
            Self::Skip(SkipReason::Unchanged) => "skipped_unchanged",
            Self::Skip(SkipReason::Optional) => "skipped_optional",
            Self::Skip(SkipReason::Unread) => "skipped_unread",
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
    /// Passes whose stamp is the default one, `Stamp::ALWAYS`.
    pub without_stamp: u32,
    /// Imports whose producer is gone, read through the neutral texture.
    pub imports_lost: u32,
}

/// What the image reads besides the form: the switches of the passes and of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlanSwitches {
    /// `render_graph.skip_unchanged`.
    pub skip_unchanged: bool,
    /// `render_graph.kept.enabled`.
    pub kept: bool,
}

/// The tables of the image of one form, reserved when it is installed: the image only writes
/// them.
#[derive(Debug)]
pub struct ImagePlan {
    /// The decision of each pass, by position.
    decisions: Vec<PassDecision>,
    /// The mix of the stamp and the read versions of each pass at this image.
    inputs: Vec<u64>,
    /// The same, at the last image the pass ran, recorded or taken back; `None` before.
    last_inputs: Vec<Option<u64>>,
    /// The version of each resource at this image.
    versions: Vec<u64>,
    /// The optional passes switched off, by position.
    switched_off: Vec<bool>,
    /// Whether each pass gave a stamp of its own at this image: only such a tape is kept.
    stamped: Vec<bool>,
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
        Self {
            decisions: vec![PassDecision::Record; passes],
            inputs: vec![0; passes],
            last_inputs: vec![None; passes],
            versions: vec![0; form.resources.len()],
            switched_off: vec![false; passes],
            stamped: vec![false; passes],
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

    /// Switches the optional pass at `position` on or off for the images that follow
    /// (`render_graph.pass.enable`, `render_graph.pass.disable`).
    pub fn switch(&mut self, position: usize, off: bool) {
        if let Some(slot) = self.switched_off.get_mut(position) {
            *slot = off;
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

    /// The case a pass of `places` places of kept tapes takes at the image `facts`: the case of
    /// the image in flight, or the layer of the histories; one place, the first.
    pub fn case_of(places: u32, facts: &ImageFacts) -> u32 {
        if places > 1 {
            facts.case.max(facts.layer) % places
        } else {
            0
        }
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
                .saturating_add(
                    Self::case_of(pass.kept_places, facts).saturating_mul(pass.max_units),
                )
                .saturating_add(unit.min(pass.max_units.saturating_sub(1))),
        )
    }

    /// The word of the unit `unit` of `units` of the pass at `position`.
    pub(crate) const fn unit_word(position: u32, unit: u32, units: u32) -> u64 {
        ((position as u64) << u32::BITS)
            | ((unit as u64 & UNIT_MASK) << UNIT_BITS)
            | (units as u64 & UNIT_MASK)
    }

    /// The position, the unit and the units of a word of `unit_word`.
    pub(crate) const fn unit_of(word: u64) -> (u32, u32, u32) {
        // Each part masked to its width: they fit.
        (
            (word >> u32::BITS) as u32,
            ((word >> UNIT_BITS) & UNIT_MASK) as u32,
            (word & UNIT_MASK) as u32,
        )
    }

    /// The units of the pass at `position` at the last image planned.
    pub(crate) fn units_of(&self, position: usize) -> u32 {
        self.last_units.get(position).copied().unwrap_or(1)
    }

    /// Forgets the inputs of the pass at `position`: it records at the next image (a fault, a
    /// tape the card refused to keep).
    pub(crate) fn forget(&mut self, position: usize) {
        if let Some(slot) = self.last_inputs.get_mut(position) {
            *slot = None;
        }
    }

    /// Whether the pass at `position` gave a stamp of its own at the last image: its tape is
    /// worth keeping.
    pub(crate) fn stamped(&self, position: usize) -> bool {
        self.stamped.get(position).copied().unwrap_or(false)
    }

    /// Plans the image `facts` of `form`: the stamps, the versions, then the decisions, two
    /// passes over the flat tables; nothing allocated. `take_kept` takes the kept tape of a place
    /// for the image and says whether one was there: an unchanged pass whose tape is taken is
    /// taken back, one whose tape is gone records.
    pub fn plan(
        &mut self,
        form: &CompiledRenderGraph,
        facts: &ImageFacts,
        switches: PlanSwitches,
        take_kept: &mut dyn FnMut(u32) -> bool,
        unit_counts: &[u32],
    ) {
        self.counts = ImageCounts::default();
        self.units.clear();
        // The versions of what enters the graph.
        for (index, resource) in form.resources.iter().enumerate() {
            let version = match &resource.origin {
                ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { version, .. })
                | ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { version, .. }) => {
                    let read = version.read();
                    if read == LOST {
                        self.counts.imports_lost += 1;
                    }
                    read
                }
                // A varying import, the layer of the image before of a history: new at each
                // image.
                ResourceOrigin::ImportedTexture(ImportedTexture::Varying(_))
                | ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(_))
                | ResourceOrigin::HistoryPrevious(..) => mix(facts.image, u64::MAX),
                ResourceOrigin::Texture(_)
                | ResourceOrigin::Buffer(_)
                | ResourceOrigin::HistoryCurrent(..) => 0,
            };
            if let Some(slot) = self.versions.get_mut(index) {
                *slot = version;
            }
        }
        // Forward: stamps, inputs, versions of what each pass writes, the first skips.
        for (position, pass) in form.passes.iter().enumerate() {
            let stamp = pass.record.stamp(facts);
            if let Some(slot) = self.stamped.get_mut(position) {
                *slot = stamp != Stamp::ALWAYS;
            }
            let mut input = if stamp == Stamp::ALWAYS {
                self.counts.without_stamp += 1;
                mix(stamp.0, facts.image)
            } else {
                stamp.0
            };
            let uses = form.uses_at(position);
            for used in uses.iter().filter(|used| used.access.reads) {
                let version = self
                    .versions
                    .get(usize::try_from(used.resource).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or(0);
                input = mix(input, version);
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
            let decision = if switches.skip_unchanged && pass.flags.keeps_output && unchanged {
                PassDecision::Skip(SkipReason::Unchanged)
            } else {
                PassDecision::Record
            };
            if let Some(slot) = self.decisions.get_mut(position) {
                *slot = decision;
            }
        }
        for position in 0..form.passes.len() {
            if self.switched_off.get(position).copied().unwrap_or(false) {
                for &member in form.group_at(position) {
                    if let Some(slot) = self
                        .decisions
                        .get_mut(usize::try_from(member).unwrap_or(usize::MAX))
                    {
                        *slot = PassDecision::Skip(SkipReason::Optional);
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
        for position in 0..form.passes.len() {
            let Some(decision) = self.decisions.get(position).copied() else {
                continue;
            };
            if let PassDecision::Skip(_) = decision {
                self.counts.skipped += 1;
                continue;
            }
            let input = self.inputs.get(position).copied().unwrap_or(0);
            let units = unit_counts.get(position).copied().unwrap_or(1).max(1);
            let same_units = self.last_units.get(position).copied() == Some(units);
            let unchanged =
                same_units && self.last_inputs.get(position).copied().flatten() == Some(input);
            let kept = switches.kept
                && unchanged
                && (0..units).all(|unit| {
                    Self::kept_place(form, position, facts, unit).is_some_and(&mut *take_kept)
                });
            let next = if kept {
                self.counts.kept += 1;
                PassDecision::Reuse
            } else {
                self.counts.recorded += 1;
                let at = t3dd_base::noise::saturated_u32(position);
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
        }
    }
}
