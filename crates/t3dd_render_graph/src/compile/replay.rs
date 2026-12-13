//! The strict replay of a compiled form (§3.14): its passes played in order against the model of
//! the strictest APIs, Direct3D 12 and Vulkan, independently of how its cuts were made. Each
//! hazard between two uses of a resource must be covered by a cut of stages posed between them;
//! each use of a texture under an API that keeps layouts must find its range in its layout; each
//! first occupant of a range of the arena must carry its cut of alias; two transients that share
//! bytes never live at once. `render_graph.graph.check` plays it on the form in place; the tests
//! play it on every form they compile.

use t3dd_base::NameKey;
use t3dd_gpu::{AccessMask, Layout, StageMask};

use crate::compile::cuts::{FormCut, LayoutMap, entering_access, has_layouts, origin_levels};
use crate::compile::form::CompiledRenderGraph;
use crate::compile::graph::{Interval, ResourceRole};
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

/// How each resource enters the image, as the strict model sees it.
fn entering(form: &CompiledRenderGraph, resource: u32) -> Option<UseAccess> {
    let entry = form.resource(resource)?;
    entering_access(entry.role, entry.enter, entry.leave)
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

/// The state of the replay the cuts change: the cuts of stages posed, the layouts of each
/// texture, whether each transient met its cut of alias.
struct Replayed {
    posed: Vec<Posed>,
    maps: Vec<Option<LayoutMap>>,
    aliased: Vec<bool>,
    /// A scratch list for the parts a change of layout takes.
    taken: Vec<(Interval, Layout)>,
}

impl Replayed {
    /// Applies `cuts`, posed at the moment `at`.
    fn apply(&mut self, cuts: &[FormCut], at: u64) {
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
                    if let Some(Some(map)) = self.maps.get_mut(to_index(resource)) {
                        map.set(Interval::of(Some(range)), to, &mut self.taken);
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
    // The uses met, by resource.
    let mut met: Vec<Vec<Met>> = Vec::with_capacity(form.resources.len());
    let mut state = Replayed {
        posed: Vec::new(),
        maps: Vec::with_capacity(form.resources.len()),
        aliased: vec![false; form.resources.len()],
        taken: Vec::new(),
    };
    for (resource, entry) in form.resources.iter().enumerate() {
        let access = entering(form, rank(resource));
        met.push(
            access
                .map(|access| Met {
                    at: 0,
                    interval: Interval::WHOLE,
                    access,
                })
                .into_iter()
                .collect(),
        );
        state.maps.push(
            (layouts && entry.origin.is_texture())
                .then(|| LayoutMap::new(access.map_or(Layout::Undefined, |access| access.layout))),
        );
    }
    for (position, pass) in form.passes.iter().enumerate() {
        let entry_at = u64::try_from(position)
            .unwrap_or(u64::MAX)
            .saturating_mul(MOMENTS)
            .saturating_add(USES_MOMENT);
        state.apply(form.entry_at(position), entry_at.saturating_sub(1));
        for used in form.uses_at(position) {
            let index = to_index(used.resource);
            let resource = form.resource(used.resource);
            let name = resource.map_or(crate::UNKNOWN_NAME, |entry| entry.name);
            let placed_transient = resource.is_some_and(|entry| {
                entry.role == ResourceRole::Transient && entry.placed.is_some()
            });
            if placed_transient
                && !state.aliased.get(index).copied().unwrap_or(false)
                && !findings.contains(&ReplayFinding::AliasWithoutCut { resource: name })
            {
                findings.push(ReplayFinding::AliasWithoutCut { resource: name });
            }
            // The hazards: back to the last write covering the range, every read since.
            for earlier in met
                .get(index)
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .rev()
                .filter(|earlier| earlier.at < entry_at && earlier.interval.overlaps(used.interval))
            {
                let hazard = earlier.access.writes || used.access.writes;
                let stages = !earlier.access.stages.is_empty() && !used.access.stages.is_empty();
                if hazard && stages {
                    let covered = state.posed.iter().any(|cut| {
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
            let (mips, layers) = resource.map_or((1, 1), |entry| origin_levels(&entry.origin));
            let real = Interval {
                mips: [0, mips],
                layers: [0, layers],
            };
            if let Some(Some(map)) = state.maps.get(index)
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
            if let Some(list) = met.get_mut(to_index(used.resource)) {
                list.push(Met {
                    at: entry_at,
                    interval: used.interval,
                    access: used.access,
                });
            }
        }
        state.apply(form.exit_at(position), entry_at.saturating_add(1));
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
