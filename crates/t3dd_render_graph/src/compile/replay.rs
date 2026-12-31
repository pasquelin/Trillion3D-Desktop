//! The strict replay of a compiled form (§3.14): its passes played in order against the model of
//! the strictest APIs, Direct3D 12 and Vulkan, independently of how its cuts were made. Each
//! hazard between two uses of a resource must be covered by a cut of stages posed between them,
//! a change of layout counted as a write; each use of a texture under an API that keeps layouts
//! must find its range in its layout; each resource that leaves the graph must leave in the
//! layout of its use outside, the writes before made visible to it; each first occupant of a
//! range of the arena must carry its cut of alias; two transients that share bytes never live at
//! once. `render_graph.graph.check` plays it on the form in place; the tests
//! play it on every form they compile.
//!
//! An image may skip passes (§3.13): the form is played with every pass, then without those each
//! reason to skip takes away, then without those of every reason together; each time after an image
//! that ran every pass, and after one that skipped the same.

use t3dd_base::NameKey;
use t3dd_gpu::{AccessMask, Layout, StageMask};

use crate::compile::cuts::{
    FormCut, LastUses, LayoutMap, after_last_uses, aliased, entering_access, has_layouts,
    last_uses, origin_levels,
};
use crate::compile::form::CompiledRenderGraph;
use crate::compile::graph::{Interval, ResourceRole};
use crate::compile::memory::meet;
use crate::compile::skips::rewrites;
use crate::compile::{rank, to_index};
use crate::declare::{UseAccess, UseKind};

/// What the strict replay found wrong in a form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplayFinding {
    /// A hazard on `resource` before `pass` that no cut of stages covers.
    MissingCut {
        /// The pass that waits.
        pass: NameKey,
        /// The resource.
        resource: NameKey,
    },
    /// A texture used by `pass` in another layout than the one it needs.
    WrongLayout {
        /// The pass.
        pass: NameKey,
        /// The texture.
        resource: NameKey,
    },
    /// A resource that leaves the graph in another layout than its use outside needs, or
    /// without the cut that makes the writes before visible to it.
    WrongLeave {
        /// The resource.
        resource: NameKey,
    },
    /// A first occupant of a range of the arena without its cut of alias.
    AliasWithoutCut {
        /// The resource.
        resource: NameKey,
    },
    /// Two transients that share bytes live at once.
    OverlapInTime {
        /// The one.
        one: NameKey,
        /// The other.
        other: NameKey,
    },
}

/// Fixed (structure): the moments of one pass in the replay: its entry cuts, its uses, its exit
/// cuts; the moment 0 is the image before.
const MOMENTS: u64 = 3;
/// Fixed (structure): the moment of the uses of a pass among its three.
const USES_MOMENT: u64 = 2;

/// A cut of stages posed between two moments.
#[derive(Clone, Copy, Debug)]
struct Posed {
    /// The moment it is posed at.
    at: u64,
    before: StageMask,
    after: StageMask,
    before_access: AccessMask,
    after_access: AccessMask,
}

/// A use met in the replay.
#[derive(Clone, Copy, Debug)]
struct Met {
    /// The moment of its uses: after the entry cuts of its pass, before its exit cuts.
    at: u64,
    interval: Interval,
    access: UseAccess,
}

/// How each resource enters the image, as the strict model sees it, `last` the last uses the image
/// before made of each.
fn entering(form: &CompiledRenderGraph, resource: u32, last: &[LastUses]) -> Option<UseAccess> {
    let entry = form.resource(resource)?;
    let access = entering_access(entry.role, entry.enter, entry.leave)?;
    Some(after_last_uses(access, entry.role, resource, last))
}

/// Whether a cut of stages covers the hazard from `earlier` to `later`.
fn covers(cut: &Posed, earlier: &UseAccess, later: &UseAccess) -> bool {
    let stages = cut.before.contains(earlier.stages) && cut.after.contains(later.stages);
    if !earlier.writes {
        // A write after a read needs only the order of execution.
        return stages;
    }
    stages
        && cut.before_access.contains(earlier.accesses)
        && cut.after_access.contains(later.accesses)
}

/// Whether the change of layout of `interval` posed at the moment `at` waits for the uses `met`
/// before it, back to the last write that covers the range: a cut of `posed` made between each
/// and it, whose stages before hold the stages of the use, and its accesses those of a write.
fn rewrite_waits(posed: &[Posed], met: &[Met], interval: Interval, at: u64) -> bool {
    for earlier in met
        .iter()
        .rev()
        .filter(|earlier| earlier.at < at && earlier.interval.overlaps(interval))
    {
        let waited = earlier.access.stages.is_empty()
            || posed.iter().any(|cut| {
                cut.at > earlier.at
                    && cut.at <= at
                    && cut.before.contains(earlier.access.stages)
                    && (!earlier.access.writes
                        || cut.before_access.contains(earlier.access.accesses))
            });
        if !waited {
            return false;
        }
        if earlier.access.writes && earlier.interval.covers(interval) {
            break;
        }
    }
    true
}

/// Pushes `finding` on `findings` when it is not there yet.
fn note(findings: &mut Vec<ReplayFinding>, finding: ReplayFinding) {
    if !findings.contains(&finding) {
        findings.push(finding);
    }
}

/// A change of layout played: a write of the card itself, that what follows waits for.
#[derive(Clone, Copy, Debug)]
struct Relaid {
    /// The moment it is posed at.
    at: u64,
    interval: Interval,
    /// The stages its own cuts of stages let go on after it.
    after: StageMask,
}

/// The state of the replay the cuts change: the cuts of stages posed, the layouts of each
/// texture, whether each transient met its cut of alias.
struct Replayed {
    posed: Vec<Posed>,
    maps: Vec<Option<LayoutMap>>,
    aliased: Vec<bool>,
    /// The uses met, by resource.
    met: Vec<Vec<Met>>,
    /// The changes of layout played, by resource.
    relaid: Vec<Vec<Relaid>>,
    /// A scratch list for the parts a change of layout takes.
    taken: Vec<(Interval, Layout)>,
}

impl Replayed {
    /// Applies `cuts` of the pass `pass` of `form`, posed at the moment `at`: a change of layout
    /// must wait for the uses before it, as a write.
    fn apply(
        &mut self,
        form: &CompiledRenderGraph,
        cuts: &[FormCut],
        at: u64,
        pass: NameKey,
        findings: &mut Vec<ReplayFinding>,
    ) {
        // A cut of alias orders everything before everything after; a change no cut of stages goes
        // with has nothing before it, and orders nothing narrower.
        let narrowed = cuts.iter().all(|cut| !matches!(cut, FormCut::Alias { .. }));
        let after = cuts
            .iter()
            .filter(|_| narrowed)
            .filter_map(|cut| match cut {
                FormCut::Stages { after, .. } => Some(*after),
                _ => None,
            })
            .reduce(StageMask::with)
            .unwrap_or(StageMask::ALL);
        for cut in cuts {
            match *cut {
                FormCut::Stages {
                    before,
                    after,
                    before_access,
                    after_access,
                } => self.posed.push(Posed {
                    at,
                    before,
                    after,
                    before_access,
                    after_access,
                }),
                FormCut::Layout {
                    resource,
                    range,
                    from,
                    to,
                } => {
                    let index = to_index(resource);
                    let interval = Interval::of(Some(range));
                    let resource = form
                        .resource(resource)
                        .map_or(crate::UNKNOWN_NAME, |entry| entry.name);
                    let met = self.met.get(index).map_or(&[][..], Vec::as_slice);
                    if !rewrite_waits(&self.posed, met, interval, at) {
                        note(findings, ReplayFinding::MissingCut { pass, resource });
                    }
                    if let Some(list) = self.relaid.get_mut(index) {
                        list.push(Relaid {
                            at,
                            interval,
                            after,
                        });
                    }
                    if let Some(Some(map)) = self.maps.get_mut(index) {
                        // The card refuses a change that leaves from a layout the texture is not in;
                        // one that throws the content away leaves from any.
                        if from != Layout::Undefined
                            && map.within(interval).any(|(_, layout)| layout != from)
                        {
                            note(findings, ReplayFinding::WrongLayout { pass, resource });
                        }
                        map.set(interval, to, &mut self.taken);
                    }
                }
                FormCut::Alias { after, .. } => {
                    if let Some(slot) = self.aliased.get_mut(to_index(after)) {
                        *slot = true;
                    }
                }
                FormCut::Discard { .. } => {}
            }
        }
    }
}

/// The passes an image of `form` skips together, one list by position per reason to skip (§3.13):
/// the group of each optional pass, each pass that keeps its output, what the producer of each
/// import takes away with it.
fn reasons(form: &CompiledRenderGraph) -> Vec<Vec<bool>> {
    let passes = form.passes.len();
    let mut reasons = Vec::new();
    for (position, pass) in form.passes.iter().enumerate() {
        if pass.flags.optional {
            let mut skipped = vec![false; passes];
            for &member in form.group_at(position) {
                if let Some(slot) = skipped.get_mut(to_index(member)) {
                    *slot = true;
                }
            }
            reasons.push(skipped);
        }
        if pass.flags.keeps_output {
            reasons.push((0..passes).map(|other| other == position).collect());
        }
    }
    for (index, entry) in form.resources.iter().enumerate() {
        let import = rank(index);
        let current = entry.origin.current().is_some();
        if !current && entry.version().is_none() {
            continue;
        }
        let mut absent = vec![false; form.resources.len()];
        let mut skipped = vec![false; passes];
        for (position, slot) in skipped.iter_mut().enumerate() {
            let uses = form.uses_at(position);
            *slot = uses.iter().any(|used| {
                let named = used.resource == import
                    && (current || used.access.writes || used.kind == UseKind::CopyFrom);
                let read = used.access.reads
                    && absent
                        .get(to_index(used.resource))
                        .copied()
                        .unwrap_or(false);
                named || read
            });
            for used in uses.iter().filter(|used| used.access.writes) {
                if let Some(entry) = form.resource(used.resource)
                    && entry.role == ResourceRole::Transient
                    && let Some(gone) = absent.get_mut(to_index(used.resource))
                {
                    let kept = !rewrites(&used.access, used.interval, &entry.origin);
                    *gone = *slot || *gone && kept;
                }
            }
        }
        reasons.push(skipped);
    }
    reasons
}

/// Adds to `skipped` the passes of `form` whose every reader is skipped, and that write nothing
/// leaving the graph.
fn skip_unread(form: &CompiledRenderGraph, skipped: &mut [bool]) {
    for (position, pass) in form.passes.iter().enumerate().rev() {
        let consumers = form.consumers_at(position);
        let unread = !pass.writes_root
            && !consumers.is_empty()
            && consumers
                .iter()
                .all(|&consumer| skipped.get(to_index(consumer)).copied().unwrap_or(false));
        if let Some(slot) = skipped.get_mut(position) {
            *slot |= unread;
        }
    }
}

/// The passes an image of `form` skips for `reasons`, by position.
fn skipped_for<'r>(
    form: &CompiledRenderGraph,
    reasons: impl Iterator<Item = &'r Vec<bool>>,
) -> Vec<bool> {
    let mut skipped = vec![false; form.passes.len()];
    for reason in reasons {
        for (slot, more) in skipped.iter_mut().zip(reason) {
            *slot |= more;
        }
    }
    skip_unread(form, &mut skipped);
    skipped
}

/// Plays `form` against the strict model, every pass run, then the passes each reason to skip takes
/// away left out, then those of every reason: what it found wrong, empty for a right form.
pub fn replay(form: &CompiledRenderGraph) -> Vec<ReplayFinding> {
    let mut findings = Vec::new();
    let reasons = reasons(form);
    play_skipping(form, &skipped_for(form, [].iter()), &mut findings);
    for reason in &reasons {
        let alone = core::iter::once(reason);
        play_skipping(form, &skipped_for(form, alone), &mut findings);
    }
    if reasons.len() > 1 {
        play_skipping(form, &skipped_for(form, reasons.iter()), &mut findings);
    }
    overlaps_in_time(form, &mut findings);
    findings
}

/// Plays `form` for every set of its reasons to skip, `most` of them at most: two to that power.
#[cfg(test)]
pub(crate) fn replay_every_skip(form: &CompiledRenderGraph, most: usize) -> Vec<ReplayFinding> {
    let mut findings = Vec::new();
    let mut reasons = reasons(form);
    reasons.truncate(most);
    for set in 0..1usize << reasons.len() {
        let chosen = reasons.iter().enumerate();
        let chosen = chosen.filter(|(at, _)| set & (1 << at) != 0);
        let skipped = skipped_for(form, chosen.map(|(_, reason)| reason));
        play_skipping(form, &skipped, &mut findings);
    }
    findings
}

/// Plays an image of `form` that skips the passes `skipped`, by position, after an image that ran
/// them all, then after one that skipped the same.
fn play_skipping(form: &CompiledRenderGraph, skipped: &[bool], findings: &mut Vec<ReplayFinding>) {
    let none = vec![false; skipped.len()];
    play(form, skipped, &none, findings);
    if skipped.contains(&true) {
        play(form, skipped, skipped, findings);
    }
}

/// Plays one image of `form` that skips the passes `skipped`, after one that skipped `before`.
fn play(
    form: &CompiledRenderGraph,
    skipped: &[bool],
    before: &[bool],
    findings: &mut Vec<ReplayFinding>,
) {
    let runs = |skipped: &[bool], position: usize| !skipped.get(position).copied().unwrap_or(false);
    let layouts = has_layouts(form.api);
    let needs_alias = aliased(form.resources.iter().map(|entry| entry.placed), form.scope);
    let mut state = Replayed {
        posed: Vec::new(),
        maps: Vec::with_capacity(form.resources.len()),
        aliased: vec![false; form.resources.len()],
        met: Vec::with_capacity(form.resources.len()),
        relaid: vec![Vec::new(); form.resources.len()],
        taken: Vec::new(),
    };
    let last = last_uses(
        form.resources.len(),
        (0..form.passes.len())
            .filter(|&position| runs(before, position))
            .map(|position| {
                let uses = form.uses_at(position).iter();
                uses.map(|used| (used.resource, used.interval, &used.access, true))
            }),
        |resource| {
            form.resource(resource)
                .map_or((1, 1), |entry| origin_levels(&entry.origin))
        },
    );
    for (resource, entry) in form.resources.iter().enumerate() {
        let access = entering(form, rank(resource), &last);
        state.met.push(
            access
                .map(|access| Met {
                    at: 0,
                    interval: Interval::WHOLE,
                    access,
                })
                .into_iter()
                .collect(),
        );
        state
            .maps
            .push((layouts && entry.origin.is_texture()).then(|| {
                LayoutMap::new(
                    access.map_or(Layout::Undefined, |access| access.layout),
                    origin_levels(&entry.origin),
                )
            }));
    }
    let mut end = 0;
    let running = form.passes.iter().enumerate();
    for (position, pass) in running.filter(|(position, _)| runs(skipped, *position)) {
        let entry_at = u64::try_from(position)
            .unwrap_or(u64::MAX)
            .saturating_mul(MOMENTS)
            .saturating_add(USES_MOMENT);
        state.apply(
            form,
            form.entry_at(position),
            entry_at.saturating_sub(1),
            pass.name,
            findings,
        );
        for used in form.uses_at(position) {
            let index = to_index(used.resource);
            let resource = form.resource(used.resource);
            let name = resource.map_or(crate::UNKNOWN_NAME, |entry| entry.name);
            if needs_alias.get(index).copied().unwrap_or(false)
                && !state.aliased.get(index).copied().unwrap_or(false)
            {
                note(findings, ReplayFinding::AliasWithoutCut { resource: name });
            }
            // The hazards: back to the last write covering the range, every read since.
            let met = state.met.get(index).map_or(&[][..], Vec::as_slice);
            let relaid = state.relaid.get(index).map_or(&[][..], Vec::as_slice);
            if !covered(&state.posed, met, used.interval, &used.access, entry_at)
                || !waits_for_layouts(
                    &state.posed,
                    (met, relaid),
                    used.interval,
                    &used.access,
                    entry_at,
                )
            {
                note(
                    findings,
                    ReplayFinding::MissingCut {
                        pass: pass.name,
                        resource: name,
                    },
                );
            }
            if let Some(Some(map)) = state.maps.get(index)
                && map
                    .within(used.interval)
                    .any(|(_, layout)| layout != used.access.layout)
            {
                note(
                    findings,
                    ReplayFinding::WrongLayout {
                        pass: pass.name,
                        resource: name,
                    },
                );
            }
        }
        for used in form.uses_at(position) {
            if let Some(list) = state.met.get_mut(to_index(used.resource)) {
                list.push(Met {
                    at: entry_at,
                    interval: used.interval,
                    access: used.access,
                });
            }
        }
        state.apply(
            form,
            form.exit_at(position),
            entry_at.saturating_add(1),
            pass.name,
            findings,
        );
        end = entry_at.saturating_add(MOMENTS);
    }
    // What outlives the image, as its use outside or the next image meets it once this one ended.
    for (resource, entry) in form.resources.iter().enumerate() {
        let Some(leave) = entry.leave else {
            continue;
        };
        let leave = leave.access();
        // What the image before wrote, its own leave made visible: only the uses of this one count.
        let met = state.met.get(resource).map_or(&[][..], Vec::as_slice);
        let met = met
            .iter()
            .position(|earlier| earlier.at > 0)
            .and_then(|first| met.get(first..))
            .unwrap_or_default();
        let relaid = state.relaid.get(resource).map_or(&[][..], Vec::as_slice);
        let in_place = state
            .maps
            .get(resource)
            .and_then(Option::as_ref)
            .is_none_or(|map| {
                map.within(Interval::WHOLE)
                    .all(|(_, layout)| layout == leave.layout)
            });
        let whole = Interval::WHOLE;
        let seen = !entry.exits
            || covered(&state.posed, met, whole, &leave, end)
                && waits_for_layouts(&state.posed, (met, relaid), whole, &leave, end);
        if !met.is_empty() && (!in_place || !seen) {
            note(
                findings,
                ReplayFinding::WrongLeave {
                    resource: entry.name,
                },
            );
        }
    }
}

/// Notes the transients of `form` that share bytes and live at once.
fn overlaps_in_time(form: &CompiledRenderGraph, findings: &mut Vec<ReplayFinding>) {
    for (one, first) in form.resources.iter().enumerate() {
        for second in form.resources.iter().skip(one + 1) {
            if let (Some(a), Some(b), Some(life_a), Some(life_b)) =
                (first.placed, second.placed, first.life, second.life)
                && a.overlaps(b)
                && meet(life_a, life_b)
            {
                findings.push(ReplayFinding::OverlapInTime {
                    one: first.name,
                    other: second.name,
                });
            }
        }
    }
}

/// Whether `later`, a use at the moment `at` on `interval`, waits for the changes of layout
/// `relaid` before it, back to the last write of `met` that covers the range, which waited for
/// them: the cuts of the change let its stages go on after it, or a cut posed between them takes
/// over from those.
fn waits_for_layouts(
    posed: &[Posed],
    (met, relaid): (&[Met], &[Relaid]),
    interval: Interval,
    later: &UseAccess,
    at: u64,
) -> bool {
    let rewritten = met
        .iter()
        .filter(|earlier| {
            earlier.at < at && earlier.access.writes && earlier.interval.covers(interval)
        })
        .map(|earlier| earlier.at)
        .max()
        .unwrap_or(0);
    later.stages.is_empty()
        || relaid
            .iter()
            .filter(|change| {
                change.at < at && change.at > rewritten && change.interval.overlaps(interval)
            })
            .all(|change| {
                change.after.contains(later.stages)
                    || posed.iter().any(|cut| {
                        cut.at > change.at
                            && cut.at < at
                            && cut.before.intersects(change.after)
                            && cut.after.contains(later.stages)
                    })
            })
}

/// Whether every hazard of `later`, a use at the moment `at` on `interval`, with the uses `met`
/// before it is covered by a cut of `posed` made between them: back to the last write that
/// covers the range, every read since.
fn covered(posed: &[Posed], met: &[Met], interval: Interval, later: &UseAccess, at: u64) -> bool {
    for earlier in met
        .iter()
        .rev()
        .filter(|earlier| earlier.at < at && earlier.interval.overlaps(interval))
    {
        let hazard = earlier.access.writes || later.writes;
        let stages = !earlier.access.stages.is_empty() && !later.stages.is_empty();
        if hazard
            && stages
            && !posed.iter().any(|cut| {
                cut.at > earlier.at && cut.at < at && covers(cut, &earlier.access, later)
            })
        {
            return false;
        }
        if earlier.access.writes && earlier.interval.covers(interval) {
            break;
        }
    }
    true
}
