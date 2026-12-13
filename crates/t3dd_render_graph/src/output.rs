//! An output of the graph (§3.5, §3.9, §3.17, §4): what its owner gives as it opens it — its
//! name, the gate of the image of its device, its images in flight, its extent, the guard band of
//! the reprojection, its views — and the nodes of its owner placed around the graph of its image.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::NameKey;
use t3dd_gpu::{EXTENT_AXES, ImageAccess};
use t3dd_tasks::NodeSpec;

/// Fixed (math): a thousand, the unit of the fractions in thousandths.
const PERMILLE: u64 = 1_000;
/// Fixed (math): the sides of an image a guard band enlarges: one on each side of each axis.
const SIDES: u64 = 2;

/// Packs an extent in one word, width high.
pub(crate) fn pack(extent: [u32; EXTENT_AXES]) -> u64 {
    (u64::from(extent[0]) << u32::BITS) | u64::from(extent[1])
}

/// The extent `pack` wrote.
pub(crate) fn unpack(word: u64) -> [u32; EXTENT_AXES] {
    [
        u32::try_from(word >> u32::BITS).unwrap_or(u32::MAX),
        u32::try_from(word & u64::from(u32::MAX)).unwrap_or(u32::MAX),
    ]
}

/// The extent of an output: one atomic word, written by its owner at any time, read by the plan
/// of each image.
#[derive(Clone, Debug, Default)]
pub struct OutputExtent(Arc<AtomicU64>);

impl OutputExtent {
    /// An extent of `extent`.
    pub fn new(extent: [u32; EXTENT_AXES]) -> Self {
        Self(Arc::new(AtomicU64::new(pack(extent))))
    }

    /// Writes the extent: read at the next image.
    pub fn write(&self, extent: [u32; EXTENT_AXES]) {
        self.0.store(pack(extent), Ordering::Release);
    }

    /// The extent last written.
    pub fn read(&self) -> [u32; EXTENT_AXES] {
        unpack(self.0.load(Ordering::Acquire))
    }
}

/// The extent rendered for a surface of `extent`: enlarged by `guard_band_permille` of its side
/// on each side of each axis when the reprojection is on (§3.9, `presentation.md` §3.11 point 4).
pub fn rendered_extent(extent: [u32; EXTENT_AXES], guard_band_permille: u32) -> [u32; EXTENT_AXES] {
    extent.map(|side| {
        let band = (u64::from(side) * u64::from(guard_band_permille)).div_ceil(PERMILLE);
        u32::try_from(u64::from(side) + SIDES * band).unwrap_or(u32::MAX)
    })
}

/// The capacity a form is compiled at for a rendered extent of `extent`: enlarged by
/// `headroom_permille` (`render_graph.extent.headroom_permille`), so that an extent that grows a
/// little does not compile again (§3.9).
pub fn capacity_for(extent: [u32; EXTENT_AXES], headroom_permille: u32) -> [u32; EXTENT_AXES] {
    extent.map(|side| {
        let grown = u64::from(side) * (PERMILLE + u64::from(headroom_permille));
        u32::try_from(grown.div_ceil(PERMILLE))
            .unwrap_or(u32::MAX)
            .max(1)
    })
}

/// Whether an extent fits the capacity of a form: under it, nothing is compiled again.
pub fn fits(extent: [u32; EXTENT_AXES], capacity: [u32; EXTENT_AXES]) -> bool {
    extent[0] <= capacity[0] && extent[1] <= capacity[1]
}

/// What the owner of an output gives as it opens it (§4).
#[derive(Clone, Debug)]
pub struct OutputDesc {
    /// Its name.
    pub name: NameKey,
    /// The gate of the image of its device: never the device itself.
    pub access: ImageAccess,
    /// Its images in flight.
    pub images_in_flight: u32,
    /// Its extent, read at each image through `OutputExtent`.
    pub extent: [u32; EXTENT_AXES],
    /// `present.reprojection.guard_band_permille` when the reprojection is on, else 0.
    pub guard_band_permille: u32,
    /// One, or the views of a headset (T-XR-1).
    pub views: u32,
}

/// The nodes of the owner of an output, placed in the graph of each of its images: its head
/// first, its node of the lock just before the submission, its notice after the taking back
/// (§3.5). Made again at each form, the nodes of a graph being owned by it
/// (`render-graph.md` amendment 1 point 9).
pub trait OutputHooks: Send + Sync {
    /// The head: the nodes before the plan, the settings of the stage applied first.
    fn head(&self) -> Vec<NodeSpec>;
    /// The node of the lock of the camera, just before the submission.
    fn before_submit(&self) -> Option<NodeSpec>;
    /// The nodes after the taking back: the notice « image submitted ».
    fn after_submit(&self) -> Vec<NodeSpec>;
}
