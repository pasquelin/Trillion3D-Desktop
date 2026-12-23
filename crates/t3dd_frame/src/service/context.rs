//! The context of a service of the main track lent without a board of the outputs, written once
//! for the tests (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 60): a host of modules served outside of a
//! conductor, a loop without a track, a test without an image. Behind the two barriers of the
//! rule of the test aids (docs/regles/07-conventions-rust.md): no shipped build holds it, the
//! shipped code builds its context with the track it serves and the board of its conductor.

use t3dd_base::TrackId;
use t3dd_ecs::World;

use super::ServiceContext;

impl<'a> ServiceContext<'a> {
    /// The main track and its `world`, without a board of the outputs: the module asks no image.
    #[must_use]
    pub fn main(world: &'a mut World) -> Self {
        Self {
            track: TrackId::MAIN,
            world,
            output: None,
        }
    }
}
