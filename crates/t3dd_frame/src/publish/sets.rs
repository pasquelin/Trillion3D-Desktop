//! The two display sets the output treats apart (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.12): switches of the
//! world, one bit per row, flipped without moving an entity. A system flips them by a write; an
//! agent or a terminal by the commands of the world (`component.enable`, `component.disable`),
//! and reads them by `entity.list`. Flipping one marks its row at the version of the node, and a
//! flip that changes nothing marks nothing: a row that flips is published at its step, even at
//! rest, with the flag of its entry or its exit.

use t3dd_ecs::{Component, ComponentSet, component_set};

/// The switch of the entities the output presents late, from the last input (the camera, the
/// character the player drives, what the player holds): their last state published goes to the
/// presentation of the game at the start of each image. `predicted`, as the placement it goes with:
/// a system of the simulation gives it at the birth of an entity.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_reflect::Reflect, Component)]
#[reflect(name = "frame.late_presented", version = 1, default)]
#[component(toggle, predicted, tracking = "rows")]
pub struct LatePresented;

/// The switch of the entities the processor interpolates (`CpuInterpolation`): the camera, the
/// listener and the sources of the sound, the anchors of the interface, what the cursor may
/// point at. `predicted`, as `LatePresented`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_reflect::Reflect, Component)]
#[reflect(name = "frame.cpu_interpolated", version = 1, default)]
#[component(toggle, predicted, tracking = "rows")]
pub struct CpuInterpolated;

/// The types of the module `frame` a world declares to have display sets.
pub static DISPLAY_SET_TYPES: ComponentSet = component_set!(frame: LatePresented, CpuInterpolated);
