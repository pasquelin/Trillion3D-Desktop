//! A camera held by hand: where a view is seen from, written by who asked the view and read by the
//! head of each image
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.20). It is no entity: it waits for no step, and the world shown has nothing of it. The writer
//! and the images never wait for each other.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{pair_of_word, word_of_pair};
use t3dd_collections::{FixedRecord, RingRead, RingReader, SequencedRing};
use t3dd_math::{AXES, PAIR_PARTS, QUAT_PARTS};

use crate::error::RenderError;
use crate::view::camera::CameraPlace;
use crate::view::desc::ViewOutputId;
use crate::view::table::{RenderViews, ViewBoard};

/// Fixed (structure): the places kept: a head reads the newest one while the next ones are written.
const PLACES_KEPT: NonZeroUsize = NonZeroUsize::MIN.saturating_add(3);

/// Fixed (format): the numbers of a position, in two parts.
const POSITION_NUMBERS: usize = 2 * AXES;
/// Fixed (format): the numbers of a place: its position, then its rotation.
const PLACE_NUMBERS: usize = POSITION_NUMBERS + QUAT_PARTS;

impl FixedRecord for CameraPlace {
    const WORDS: usize = PLACE_NUMBERS / PAIR_PARTS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut numbers = [0.0_f32; PLACE_NUMBERS];
        let parts = self
            .position_high
            .iter()
            .chain(&self.position_low)
            .chain(&self.rotation);
        for (number, part) in numbers.iter_mut().zip(parts) {
            *number = *part;
        }
        for (word, pair) in out.iter_mut().zip(numbers.as_chunks::<PAIR_PARTS>().0) {
            *word = word_of_pair(pair.map(f32::to_bits));
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let number =
            |rank: usize| f32::from_bits(pair_of_word(words[rank / PAIR_PARTS])[rank % PAIR_PARTS]);
        Self {
            position_high: core::array::from_fn(number),
            position_low: core::array::from_fn(|axis| number(AXES + axis)),
            rotation: core::array::from_fn(|part| number(POSITION_NUMBERS + part)),
        }
    }
}

/// The camera of a view, in the hand of who asked it (`RenderViews::hold_camera`).
#[derive(Debug)]
pub struct HeldCamera {
    view: ViewOutputId,
    ring: SequencedRing<CameraPlace>,
    /// The place written last.
    last: Option<CameraPlace>,
    board: Arc<ViewBoard>,
}

impl HeldCamera {
    pub(crate) fn new(view: ViewOutputId, board: Arc<ViewBoard>) -> Self {
        Self {
            view,
            ring: SequencedRing::new(PLACES_KEPT),
            last: None,
            board,
        }
    }

    /// What the heads read.
    pub(crate) fn reader(&self) -> RingReader<CameraPlace> {
        self.ring.reader()
    }

    /// The view it is the camera of.
    pub fn view(&self) -> ViewOutputId {
        self.view
    }

    /// Whether its view is one of `views`: those of a render started again are others.
    pub(crate) fn is_of(&self, views: &RenderViews) -> bool {
        Arc::ptr_eq(&self.board, views.board())
    }

    /// Puts the camera at `place`: the next image is seen from there, and is asked. The same place
    /// again asks nothing. Whether it moved. No lock, no allocation, no wait.
    pub fn place(&mut self, place: CameraPlace) -> bool {
        if self.last == Some(place) {
            return false;
        }
        self.last = Some(place);
        let _ = self.ring.push(place);
        self.board.ask_image();
        true
    }
}

/// The newest place of `held`; `None` before the first, or when the writer went around the ring
/// during the reading: it asks another image.
pub(crate) fn newest(held: &RingReader<CameraPlace>) -> Option<CameraPlace> {
    match held.get(held.newest()) {
        RingRead::Record(place) => Some(place),
        RingRead::NotYet | RingRead::Overwritten => None,
    }
}

impl RenderViews {
    /// Takes the camera of `view` in hand: it is seen from where the hand puts it, in place of the
    /// camera it had, and from the origin until then. A hand taken before moves nothing any more.
    ///
    /// # Errors
    ///
    /// `render.unknown_view`.
    pub fn hold_camera(&self, view: ViewOutputId) -> Result<HeldCamera, RenderError> {
        let camera = HeldCamera::new(view, Arc::clone(self.board()));
        self.board()
            .with(|table| table.hold(view, camera.reader()))?;
        self.ask();
        Ok(camera)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_math::{Quat, Vec3, WorldPosition};

    use super::*;

    /// A place comes back from its words to the bit, far from the origin and turned. Fault to see
    /// failing: the halves of a word exchanged.
    #[test]
    fn a_place_comes_back_from_its_words() {
        let place = CameraPlace::new(
            WorldPosition::from_array([1.0e7 + 0.123, -2.5, 3.0]),
            Quat::from_axis_angle(Vec3::Y, 0.7),
        );
        let mut words = CameraPlace::EMPTY_WORDS;
        place.to_words(&mut words);
        assert_eq!(CameraPlace::from_words(&words), place);
    }
}
