//! What the facade hands over for the service point of a track (`docs/design/frame.md` §3.8):
//! the conductor only reads whether something waits — a few atomic loads — and, if so,
//! launches the track's service lot with what the facade lends it.

use core::any::Any;

use t3dd_base::TrackId;

/// What waits for the service point of a track: a set of reasons, read by the conductor at
/// each cycle where the track is home.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ServiceDemand(u32);

impl ServiceDemand {
    /// Nothing waits.
    pub const NONE: Self = Self(0);
    /// A module to start, stop or install, or a set of its settings changed.
    pub const MODULES: Self = Self(1);
    /// Caches to trim: the number of the trim moved, or memory is short.
    pub const TRIM: Self = Self(1 << 1);
    /// A graph compiled for the track waits to be bound.
    pub const GRAPHS: Self = Self(1 << 2);
    /// The ring of slots or the history asks to be resized.
    pub const RESIZE: Self = Self(1 << 3);
    /// New facts, or entries for the settings service, wait.
    pub const FACTS: Self = Self(1 << 4);
    /// The scene has work for the track.
    pub const SCENE: Self = Self(1 << 5);

    /// Whether nothing waits.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Both sets of reasons.
    #[inline]
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every reason of `other` is in this set.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// What the facade lends a service lot: its track, why it runs, and the facade's own load
/// (the running modules to serve, the facts and entries of the settings service, the graphs
/// to bind, the identities reserved for the tracks being born), which only the nodes of the
/// service lot read. Given back on the lot's return.
pub struct ServiceBundle {
    /// The track served.
    pub track: TrackId,
    /// Why the lot runs.
    pub demand: ServiceDemand,
    /// The facade's load: its modules live in a crate above this one, so the lot carries
    /// them without naming their type.
    pub load: Option<Box<dyn Any + Send>>,
}

impl core::fmt::Debug for ServiceBundle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServiceBundle")
            .field("track", &self.track)
            .field("demand", &self.demand)
            .field("load", &self.load.is_some())
            .finish()
    }
}

/// The facade's side of the service point.
pub trait ServiceSource {
    /// What waits for the service point of `track`: a few atomic loads.
    fn pending(&self, track: TrackId) -> ServiceDemand;
    /// What the service lot of `track` carries for `demand`: the modules move out.
    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle;
    /// What the lot lent comes back.
    fn give_back(&mut self, bundle: ServiceBundle);
}

/// A facade with nothing to serve: a host without modules, the tests.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct NoServices;

impl ServiceSource for NoServices {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle {
            track,
            demand,
            load: None,
        }
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}
