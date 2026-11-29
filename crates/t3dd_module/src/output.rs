//! What `install` registers and what `stop` gives back (`docs/design/core.md` §3.7, §3.16
//! point 5): the host keeps, for each module, the record of what its installation wrote in its
//! `StartOutput`; after `stop`, what the record still holds the host removes itself, and says
//! so (`module.stop_left_over`, with the kind and the count).

use t3dd_base::TrackId;
use t3dd_ecs::{SystemDecl, World};

/// A resource a module placed in the world, and how to take it out again.
#[derive(Clone, Copy, Debug)]
pub struct HeldResource {
    /// Its name, for the journal and `module.stop_left_over`.
    pub name: &'static str,
    /// Takes it out of `world`: whether it was there.
    pub remove: fn(&mut World) -> bool,
}

/// What an installation registers: the systems it adds to the graphs of the steps, in the
/// order it declares them, and the resources it placed in the world.
#[derive(Clone, Debug, Default)]
pub struct StartOutput {
    systems: Vec<&'static SystemDecl>,
    resources: Vec<HeldResource>,
}

impl StartOutput {
    /// Nothing registered.
    pub fn new() -> Self {
        Self::default()
    }

    /// A system the module adds to the graphs of the steps, in the order of its declaration.
    pub fn system(&mut self, decl: &'static SystemDecl) {
        self.systems.push(decl);
    }

    /// A resource the module placed in the world, with the way to take it out.
    pub fn resource(&mut self, held: HeldResource) {
        self.resources.push(held);
    }

    /// The systems registered, in the order of their declaration.
    pub fn systems(&self) -> &[&'static SystemDecl] {
        &self.systems
    }

    /// The resources registered.
    pub fn resources(&self) -> &[HeldResource] {
        &self.resources
    }

    /// Whether nothing is registered.
    pub fn is_empty(&self) -> bool {
        self.systems.is_empty() && self.resources.is_empty()
    }

    /// Removes, after a `stop`, what the record still holds: each resource taken out of
    /// `world`, the systems forgotten. Gives back what was left, by kind.
    pub(crate) fn clear_left_over(&mut self, world: &mut World) -> LeftOver {
        let left = LeftOver {
            systems: self.systems.len(),
            resources: self.resources.len(),
        };
        for held in self.resources.drain(..) {
            (held.remove)(world);
        }
        self.systems.clear();
        left
    }
}

/// What a module left after its `stop`, by kind: what the host had to remove itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LeftOver {
    /// The systems left registered.
    pub systems: usize,
    /// The resources left in the world.
    pub resources: usize,
}

impl LeftOver {
    /// Whether the module left nothing.
    pub fn is_empty(&self) -> bool {
        self.systems == 0 && self.resources == 0
    }

    /// Both counts added.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self {
            systems: self.systems.saturating_add(other.systems),
            resources: self.resources.saturating_add(other.resources),
        }
    }

    /// The kinds left, each with its count, in a fixed order.
    pub fn kinds(&self) -> impl Iterator<Item = (&'static str, usize)> {
        [("systems", self.systems), ("resources", self.resources)]
            .into_iter()
            .filter(|(_, count)| *count > 0)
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

    /// Takes the module's systems off the record: the graphs of the steps are compiled again
    /// without them.
    pub fn remove_systems(&mut self) {
        self.record.systems.clear();
    }
}
