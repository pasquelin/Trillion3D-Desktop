//! What `install` registers and what `stop` gives back (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7, §3.16):
//! the host keeps, for each module, the record of what its installation wrote in its
//! `StartOutput`; after `stop`, what the record still holds the host removes itself, and says
//! so (`module.stop_left_over`, with the kind and the count). The systems of a module are not
//! in it: declared at `declare`, they leave the graphs with the module, and its flag of
//! presence keeps them from running once it stops.

use t3dd_base::TrackId;
use t3dd_ecs::{Resource, World};

/// A resource a module placed in the world, and how to take it out again.
#[derive(Clone, Copy, Debug)]
pub struct HeldResource {
    /// Its name, for the journal and `module.stop_left_over`.
    pub name: &'static str,
    /// Takes it out of `world`: whether it was there.
    pub remove: fn(&mut World) -> bool,
}

impl HeldResource {
    /// The resource of type `T` a module placed in the world under `name`, taken out by
    /// `World::remove_resource`: the one writing of the removal of a module's state
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Generic as the resources of the world are, by their
    /// type; made once per module, at its installation, never in a frame.
    pub fn of<T: Resource>(name: &'static str) -> Self {
        Self {
            name,
            remove: remove_resource_of::<T>,
        }
    }
}

/// Takes the resource of type `T` out of `world`: whether it was there.
fn remove_resource_of<T: Resource>(world: &mut World) -> bool {
    matches!(world.remove_resource::<T>(), Ok(Some(_)))
}

/// What an installation registers: the resources it placed in the world, and the capabilities
/// it withholds for this life.
#[derive(Clone, Debug, Default)]
pub struct StartOutput {
    resources: Vec<HeldResource>,
    withheld: Vec<&'static str>,
}

impl StartOutput {
    /// Nothing registered.
    pub fn new() -> Self {
        Self::default()
    }

    /// A resource the module placed in the world, with the way to take it out.
    pub fn resource(&mut self, held: HeldResource) {
        self.resources.push(held);
    }

    /// Withholds, for this life, a capability the module declared it gives
    /// (`ModuleDeclarations::capability`): the host does not announce it while this life runs.
    /// One the module did not declare fails the installation (`module.capability_unknown`).
    pub fn withhold_capability(&mut self, name: &'static str) {
        self.withheld.push(name);
    }

    /// The capabilities withheld for this life.
    pub fn withheld(&self) -> &[&'static str] {
        &self.withheld
    }

    /// The resources registered.
    pub fn resources(&self) -> &[HeldResource] {
        &self.resources
    }

    /// Whether nothing is registered.
    pub fn is_empty(&self) -> bool {
        self.resources.is_empty()
    }

    /// Removes, after a `stop`, what the record still holds: each resource taken out of
    /// `world`. Gives back what was left, by kind.
    pub(crate) fn clear_left_over(&mut self, world: &mut World) -> LeftOver {
        let left = LeftOver {
            resources: self.resources.len(),
            ..LeftOver::default()
        };
        for held in self.resources.drain(..) {
            (held.remove)(world);
        }
        left
    }
}

/// What a module left after its stop, by kind: what the host had to close itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LeftOver {
    /// The resources left in the world.
    pub resources: usize,
    /// The timers left armed, disarmed by the host.
    pub timers: usize,
    /// The threads still running past the time the module gives them to end (`stop_wait`)
    /// plus `module.thread_stop_grace_ms`, asked to stop by the module or by the host.
    pub threads_outlived_stop: usize,
}

impl LeftOver {
    /// Whether the module left nothing.
    pub fn is_empty(&self) -> bool {
        self.kinds().next().is_none()
    }

    /// The counts of both added, kind by kind.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self {
            resources: self.resources.saturating_add(other.resources),
            timers: self.timers.saturating_add(other.timers),
            threads_outlived_stop: self
                .threads_outlived_stop
                .saturating_add(other.threads_outlived_stop),
        }
    }

    /// The kinds left, each with its count, in a fixed order.
    pub fn kinds(&self) -> LeftKinds {
        LeftKinds {
            left: *self,
            kinds: LEFT_KINDS.iter(),
        }
    }
}

/// How a count of what a module left is read.
type CountOf = fn(&LeftOver) -> usize;

/// Fixed (structure): the kinds a module may leave, by name, in the order they are said.
const LEFT_KINDS: &[(&str, CountOf)] = &[
    ("resources", |left| left.resources),
    ("timer", |left| left.timers),
    ("thread_outlived_stop", |left| left.threads_outlived_stop),
];

/// The kinds a module left, each with its count, in a fixed order (`LeftOver::kinds`).
#[derive(Clone, Debug)]
pub struct LeftKinds {
    left: LeftOver,
    kinds: core::slice::Iter<'static, (&'static str, CountOf)>,
}

impl Iterator for LeftKinds {
    type Item = (&'static str, usize);

    fn next(&mut self) -> Option<Self::Item> {
        let left = &self.left;
        self.kinds
            .by_ref()
            .map(|&(name, count)| (name, count(left)))
            .find(|&(_, count)| count > 0)
    }
}

/// What a module's `stop` is lent: the world it was installed in, and the record of what its
/// installation registered, which it empties as it gives each thing back.
pub struct StopContext<'a> {
    track: TrackId,
    world: &'a mut World,
    record: &'a mut StartOutput,
}

impl<'a> StopContext<'a> {
    /// The stop of a module installed in the world `world` of `track`, whose installation
    /// registered `record`.
    pub(crate) fn new(track: TrackId, world: &'a mut World, record: &'a mut StartOutput) -> Self {
        Self {
            track,
            world,
            record,
        }
    }

    /// The track the module was installed in.
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// The world, out of a step.
    pub fn world(&mut self) -> &mut World {
        self.world
    }

    /// Takes the resource `name` out of the world and off the record: whether it was there.
    pub fn remove_resource(&mut self, name: &str) -> bool {
        let Some(at) = self
            .record
            .resources
            .iter()
            .position(|held| held.name == name)
        else {
            return false;
        };
        let held = self.record.resources.remove(at);
        (held.remove)(self.world)
    }
}
