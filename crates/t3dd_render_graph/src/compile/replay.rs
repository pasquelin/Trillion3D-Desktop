//! The strict replay of a compiled form (§3.14): its passes played in order against the model of
//! the strictest APIs, Direct3D 12 and Vulkan, independently of how its cuts were made. Each
//! hazard between two uses of a resource must be covered by a cut of stages posed between them,
//! a change of layout counted as a write; each use of a texture under an API that keeps layouts
//! must find its range in its layout; each resource that leaves the graph must leave in the
//! layout of its use outside, the writes before made visible to it; each first occupant of a
//! range of the arena must carry its cut of alias; two transients that share bytes never live at
//! once. `render_graph.graph.check` plays it on the form in place; the tests
//! play it on every form they compile.

use t3dd_base::NameKey;
use t3dd_gpu::{AccessMask, Layout, StageMask};

use crate::compile::cuts::{
    FormCut, LayoutMap, after_reads_left, aliased, entering_access, has_layouts, origin_levels,
    reads_left,
};
use crate::compile::form::CompiledRenderGraph;
use crate::compile::graph::Interval;
use crate::compile::memory::meet;
use crate::compile::{rank, to_index};
use crate::declare::UseAccess;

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

/// How each resource enters the image, as the strict model sees it, `left` the stages of the image
/// before that read it last.
fn entering(form: &CompiledRenderGraph, resource: u32, left: &[StageMask]) -> Option<UseAccess> {
    let entry = form.resource(resource)?;
    let access = entering_access(entry.role, entry.enter, entry.leave)?;
    Some(after_reads_left(access, entry.role, resource, left))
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

/// The state of the replay the cuts change: the cuts of stages posed, the layouts of each
/// texture, whether each transient met its cut of alias.
struct Replayed {
    posed: Vec<Posed>,
    maps: Vec<Option<LayoutMap>>,
    aliased: Vec<bool>,
    /// The uses met, by resource.
    met: Vec<Vec<Met>>,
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
                    to,
                    ..
                } => {
                    let index = to_index(resource);
                    let interval = Interval::of(Some(range));
                    let met = self.met.get(index).map_or(&[][..], Vec::as_slice);
                    if !rewrite_waits(&self.posed, met, interval, at) {
                        let resource = form
                            .resource(resource)
                            .map_or(crate::UNKNOWN_NAME, |entry| entry.name);
                        note(findings, ReplayFinding::MissingCut { pass, resource });
                    }
                    if let Some(Some(map)) = self.maps.get_mut(index) {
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

/// Plays `form` against the strict model: what it found wrong, empty for a right form.
pub fn replay(form: &CompiledRenderGraph) -> Vec<ReplayFinding> {
    let mut findings = Vec::new();
    let layouts = has_layouts(form.api);
    let needs_alias = aliased(form.resources.iter().map(|entry| entry.placed), form.scope);
    let mut state = Replayed {
        posed: Vec::new(),
        maps: Vec::with_capacity(form.resources.len()),
        aliased: vec![false; form.resources.len()],
        met: Vec::with_capacity(form.resources.len()),
        taken: Vec::new(),
    };
    let left = reads_left(
        form.resources.len(),
        (0..form.passes.len()).map(|position| {
            let uses = form.uses_at(position).iter();
            uses.map(|used| (used.resource, used.interval, &used.access))
        }),
        |resource| {
            form.resource(resource)
                .map_or((1, 1), |entry| origin_levels(&entry.origin))
        },
    );
    for (resource, entry) in form.resources.iter().enumerate() {
        let access = entering(form, rank(resource), &left);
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
    for (position, pass) in form.passes.iter().enumerate() {
        let entry_at = u64::try_from(position)
            .unwrap_or(u64::MAX)
            .saturating_mul(MOMENTS)
            .saturating_add(USES_MOMENT);
        state.apply(
            form,
            form.entry_at(position),
            entry_at.saturating_sub(1),
            pass.name,
            &mut findings,
        );
        for used in form.uses_at(position) {
            let index = to_index(used.resource);
            let resource = form.resource(used.resource);
            let name = resource.map_or(crate::UNKNOWN_NAME, |entry| entry.name);
            if needs_alias.get(index).copied().unwrap_or(false)
                && !state.aliased.get(index).copied().unwrap_or(false)
            {
                note(
                    &mut findings,
                    ReplayFinding::AliasWithoutCut { resource: name },
                );
            }
            // The hazards: back to the last write covering the range, every read since.
            let met = state.met.get(index).map_or(&[][..], Vec::as_slice);
            if !covered(&state.posed, met, used.interval, &used.access, entry_at) {
                note(
                    &mut findings,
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
                    &mut findings,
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
            &mut findings,
        );
        end = entry_at.saturating_add(MOMENTS);
    }
    // What leaves the graph, as its use outside meets it once the image ended.
    for (resource, entry) in form.resources.iter().enumerate() {
        let Some(leave) = entry.leave.filter(|_| entry.exits) else {
            continue;
        };
        let leave = leave.access();
        let met = state.met.get(resource).map_or(&[][..], Vec::as_slice);
        let touched = met.iter().any(|earlier| earlier.at > 0);
        let in_place = state
            .maps
            .get(resource)
            .and_then(Option::as_ref)
            .is_none_or(|map| {
                map.within(Interval::WHOLE)
                    .all(|(_, layout)| layout == leave.layout)
            });
        if touched && (!in_place || !covered(&state.posed, met, Interval::WHOLE, &leave, end)) {
            note(
                &mut findings,
                ReplayFinding::WrongLeave {
                    resource: entry.name,
                },
            );
        }
    }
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
    findings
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
