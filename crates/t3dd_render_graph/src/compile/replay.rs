//! The strict replay of a compiled form (§3.14): its passes played in order against the model of
//! the strictest APIs, Direct3D 12 and Vulkan, independently of how its cuts were made. Each
//! hazard between two uses of a resource must be covered by a cut of stages posed between them;
//! each use of a texture under an API that keeps layouts must find its range in its layout; each
//! first occupant of a range of the arena must carry its cut of alias; two transients that share
//! bytes never live at once. `render_graph.graph.check` plays it on the form in place; the tests
//! play it on every form they compile.

use t3dd_base::NameKey;
use t3dd_gpu::{AccessMask, Layout, StageMask};

use crate::compile::cuts::{FormCut, LayoutMap, has_layouts};
use crate::compile::form::CompiledRenderGraph;
use crate::compile::graph::{Interval, ResourceRole};
use crate::declare::{ResourceOrigin, Use, UseAccess};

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
    resource: u32,
    interval: Interval,
    access: UseAccess,
}

/// How each resource enters the image, as the strict model sees it.
fn entering(form: &CompiledRenderGraph, resource: u32) -> Option<UseAccess> {
    let entry = form.resource(resource)?;
    let access = match entry.role {
        ResourceRole::Imported => UseAccess {
            writes: true,
            ..entry.enter.access()
        },
        ResourceRole::HistoryPrevious => UseAccess {
            writes: true,
            ..entry.leave.unwrap_or(entry.enter).access()
        },
        ResourceRole::Kept | ResourceRole::HistoryCurrent => {
            entry.leave.unwrap_or(Use::Undefined).access()
        }
        ResourceRole::Transient => return None,
    };
    Some(access)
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

/// Plays `form` against the strict model: what it found wrong, empty for a right form.
pub fn replay(form: &CompiledRenderGraph) -> Vec<ReplayFinding> {
    let mut findings = Vec::new();
    let layouts = has_layouts(form.api);
    let mut posed: Vec<Posed> = Vec::new();
    let mut met: Vec<Met> = Vec::new();
    for (resource, _) in form.resources.iter().enumerate() {
        let resource = t3dd_base::noise::saturated_u32(resource);
        if let Some(access) = entering(form, resource) {
            met.push(Met {
                at: 0,
                resource,
                interval: Interval::WHOLE,
                access,
            });
        }
    }
    let mut maps: Vec<Option<LayoutMap>> = form
        .resources
        .iter()
        .enumerate()
        .map(|(resource, entry)| {
            let resource = t3dd_base::noise::saturated_u32(resource);
            (layouts && entry.origin.is_texture()).then(|| {
                LayoutMap::new(
                    entering(form, resource).map_or(Layout::Undefined, |access| access.layout),
                )
            })
        })
        .collect();
    let mut aliased: Vec<bool> = vec![false; form.resources.len()];
    for (position, pass) in form.passes.iter().enumerate() {
        let entry_at = u64::try_from(position)
            .unwrap_or(u64::MAX)
            .saturating_mul(MOMENTS)
            .saturating_add(USES_MOMENT);
        let apply = |cuts: &[FormCut],
                     at: u64,
                     posed: &mut Vec<Posed>,
                     maps: &mut Vec<Option<LayoutMap>>,
                     aliased: &mut Vec<bool>| {
            for cut in cuts {
                match *cut {
                    FormCut::Stages {
                        before,
                        after,
                        before_access,
                        after_access,
                    } => posed.push(Posed {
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
                        if let Some(Some(map)) =
                            maps.get_mut(usize::try_from(resource).unwrap_or(usize::MAX))
                        {
                            let interval = Interval {
                                mips: [range.first_mip, range.first_mip.saturating_add(range.mips)],
                                layers: [
                                    range.first_layer,
                                    range.first_layer.saturating_add(range.layers),
                                ],
                            };
                            map.set(interval, to);
                        }
                    }
                    FormCut::Alias { after, .. } => {
                        if let Some(slot) =
                            aliased.get_mut(usize::try_from(after).unwrap_or(usize::MAX))
                        {
                            *slot = true;
                        }
                    }
                    FormCut::Discard { .. } => {}
                }
            }
        };
        apply(
            form.entry_at(position),
            entry_at.saturating_sub(1),
            &mut posed,
            &mut maps,
            &mut aliased,
        );
        for used in form.uses_at(position) {
            let name = form
                .resource(used.resource)
                .map_or(crate::UNKNOWN_NAME, |entry| entry.name);
            let transient = form
                .resource(used.resource)
                .is_some_and(|entry| entry.role == ResourceRole::Transient);
            if transient
                && form
                    .resource(used.resource)
                    .and_then(|entry| entry.placed)
                    .is_some()
                && !aliased
                    .get(usize::try_from(used.resource).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or(false)
                && !findings.contains(&ReplayFinding::AliasWithoutCut { resource: name })
            {
                findings.push(ReplayFinding::AliasWithoutCut { resource: name });
            }
            // The hazards: back to the last write covering the range, every read since.
            for earlier in met.iter().rev().filter(|earlier| {
                earlier.resource == used.resource
                    && earlier.at < entry_at
                    && earlier.interval.overlaps(used.interval)
            }) {
                let hazard = earlier.access.writes || used.access.writes;
                let stages = !earlier.access.stages.is_empty() && !used.access.stages.is_empty();
                if hazard && stages {
                    let covered = posed.iter().any(|cut| {
                        cut.at > earlier.at
                            && cut.at < entry_at
                            && covers(cut, &earlier.access, &used.access)
                    });
                    if !covered {
                        let finding = ReplayFinding::MissingCut {
                            pass: pass.name,
                            resource: name,
                        };
                        if !findings.contains(&finding) {
                            findings.push(finding);
                        }
                    }
                }
                if earlier.access.writes && earlier.interval.covers(used.interval) {
                    break;
                }
            }
            // The levels and layers the texture has: past them, nothing is read.
            let real = real_levels(form, used.resource);
            if let Some(Some(map)) = maps.get(usize::try_from(used.resource).unwrap_or(usize::MAX))
                && let Some(touched) = used.interval.intersection(real)
                && map
                    .within(touched)
                    .any(|(_, layout)| layout != used.access.layout)
            {
                findings.push(ReplayFinding::WrongLayout {
                    pass: pass.name,
                    resource: name,
                });
            }
        }
        for used in form.uses_at(position) {
            met.push(Met {
                at: entry_at,
                resource: used.resource,
                interval: used.interval,
                access: used.access,
            });
        }
        apply(
            form.exit_at(position),
            entry_at.saturating_add(1),
            &mut posed,
            &mut maps,
            &mut aliased,
        );
    }
    for (one, first) in form.resources.iter().enumerate() {
        for second in form.resources.iter().skip(one + 1) {
            if let (Some(a), Some(b), Some(life_a), Some(life_b)) =
                (first.placed, second.placed, first.life, second.life)
                && a.overlaps(b)
                && life_a[0] <= life_b[1]
                && life_b[0] <= life_a[1]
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

/// Every level and layer of the texture `resource`, as one interval.
fn real_levels(form: &CompiledRenderGraph, resource: u32) -> Interval {
    let (mips, layers) = match form.resource(resource).map(|entry| &entry.origin) {
        Some(
            ResourceOrigin::Texture(desc)
            | ResourceOrigin::HistoryCurrent(desc, _)
            | ResourceOrigin::HistoryPrevious(desc, _),
        ) => (desc.mips.max(1), desc.layers.max(1)),
        _ => (1, 1),
    };
    Interval {
        mips: [0, mips],
        layers: [0, layers],
    }
}
