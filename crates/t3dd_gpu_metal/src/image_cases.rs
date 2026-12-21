//! The cases of the reserves of image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/006-gpu-bandes-de-commandes-enregistrer-e.md` §3.10; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 1 to 3):
//! for each native queue q, each region of image r and each part j up to the bound of the cases,
//! a cell of one place that holds the reserve of the part, a command pool of a worker of a frame.
//!
//! The cells are made at the opening for the bound, the reserves only for the first
//! `gpu.pools.image_cases` parts; the reserves a growth of the workers asks are made at the next
//! service point, off the image. A reserve is taken out of its cell by a guard and put back by its
//! end, a panic included: no lock, no wait, no allocation once the device is open.

use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crossbeam_queue::ArrayQueue;
use t3dd_gpu::{GpuError, GpuPoolSettings, GrowthRefusal};
use t3dd_metal_bridge as bridge;

use crate::device::refusal;
use crate::table::widen;

#[cfg(test)]
mod tests;

/// The refusal of a case found empty: a reserve already out, two images of one device at once.
const CASE_EMPTY: GpuError = GpuError::UsageMismatch {
    what: "a case of image held by another image of the device",
};

/// The cases of image of a device, and what the image that holds a region took.
#[derive(Debug)]
pub(crate) struct ImageCases {
    /// The cell of each case, at `(q × regions + r) × bound + j`.
    cells: Box<[ArrayQueue<bridge::FramePool>]>,
    /// The regions of image, `gpu.images_in_flight_capacity`.
    regions: usize,
    /// The bound of the cases of a queue and a region, B.
    bound: usize,
    /// The parts whose reserves are made, on every queue and every region.
    made: AtomicU32,
    /// The most parts an image asked, which the next service point makes.
    wanted: AtomicU32,
    /// The region of the image that took its reserves last.
    region: AtomicU32,
    /// The parts that image took.
    taken: AtomicU32,
    /// The parts a growth refused last wanted; 0: none refused since the last made.
    refused_wanted: AtomicU32,
    /// The native objects destroyed since the opening: a growth refused is tried again once one
    /// is, as a full table or an exhausted memory changes only so.
    destroyed: AtomicU64,
    /// `destroyed` when the growth was refused.
    refused_at: AtomicU64,
    /// For the tests: the next reserve a growth makes is refused, as by a full table.
    #[cfg(test)]
    pub(crate) refuse_next: core::sync::atomic::AtomicBool,
}

/// A reserve out of its case, put back when this goes, a panic included: its case is never left
/// empty. Neither `Clone` nor `Send`.
pub(crate) struct ImageCaseGuard<'a> {
    /// The case it goes back to.
    case: &'a ArrayQueue<bridge::FramePool>,
    /// The reserve, while out.
    pool: Option<bridge::FramePool>,
}

impl Deref for ImageCaseGuard<'_> {
    type Target = bridge::FramePool;

    fn deref(&self) -> &bridge::FramePool {
        // Present from the take to the drop.
        self.pool
            .as_ref()
            .unwrap_or_else(|| unreachable!("a guard holds its reserve until it goes"))
    }
}

impl DerefMut for ImageCaseGuard<'_> {
    fn deref_mut(&mut self) -> &mut bridge::FramePool {
        self.pool
            .as_mut()
            .unwrap_or_else(|| unreachable!("a guard holds its reserve until it goes"))
    }
}

impl Drop for ImageCaseGuard<'_> {
    /// Back to its case. The push is never refused: the place is the one the take freed, and only
    /// the guard fills it; were it refused, the reserve would go by its own end, which gives its
    /// parts to the guard of the boundary, never lost.
    fn drop(&mut self) {
        if let Some(pool) = self.pool.take() {
            let _ = self.case.push(pool);
        }
    }
}

impl ImageCases {
    /// The cells of `queues` native queues, `regions` regions and `bound` parts each, and the
    /// reserves of the first `made` parts, made on `device`. Off the image: it allocates.
    ///
    /// # Errors
    ///
    /// What the boundary refused of a reserve: a queue past the places of its pools.
    pub(crate) fn new(
        device: &bridge::BridgeDevice,
        queues: &[bridge::NativeQueue],
        regions: u32,
        bound: u32,
        made: u32,
    ) -> Result<Self, bridge::BridgeError> {
        let (regions, bound_cases) = (widen(regions), widen(bound));
        let count = queues
            .len()
            .saturating_mul(regions)
            .saturating_mul(bound_cases);
        let cases = Self {
            cells: (0..count).map(|_| ArrayQueue::new(1)).collect(),
            regions,
            bound: bound_cases,
            made: AtomicU32::new(0),
            wanted: AtomicU32::new(made.min(bound)),
            region: AtomicU32::new(0),
            taken: AtomicU32::new(0),
            refused_wanted: AtomicU32::new(0),
            destroyed: AtomicU64::new(0),
            refused_at: AtomicU64::new(0),
            #[cfg(test)]
            refuse_next: core::sync::atomic::AtomicBool::new(false),
        };
        cases.make_wanted(device, queues)?;
        Ok(cases)
    }

    /// The cell of the case of queue `queue`, region `region` and part `part`.
    fn cell(
        &self,
        queue: usize,
        region: usize,
        part: usize,
    ) -> Option<&ArrayQueue<bridge::FramePool>> {
        if region >= self.regions || part >= self.bound {
            return None;
        }
        let at = queue
            .checked_mul(self.regions)?
            .checked_add(region)?
            .checked_mul(self.bound)?
            .checked_add(part)?;
        self.cells.get(at)
    }

    /// The reserve of the case `(queue, region, part)`, out of its case until the guard goes.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a case found empty; `gpu.out_of_bounds` for a case past the
    /// cells.
    pub(crate) fn take(
        &self,
        queue: usize,
        region: usize,
        part: usize,
    ) -> Result<ImageCaseGuard<'_>, GpuError> {
        let case = self
            .cell(queue, region, part)
            .ok_or(GpuError::OutOfBounds {
                what: "a case of image past its cells",
            })?;
        let pool = case.pop().ok_or(CASE_EMPTY)?;
        Ok(ImageCaseGuard {
            case,
            pool: Some(pool),
        })
    }

    /// Takes the reserves of the image that holds `region` for its `parts` first parts, on every
    /// one of `queues` native queues of `device`, at the start of the image (§3.10): each kept
    /// when free and borrowed by nobody, exchanged otherwise for a free one of the spare
    /// reservoir, else of the background one. At most the parts made: a part past them is noted,
    /// made at the next service point. Keeps `region` and the parts taken, which it returns.
    ///
    /// Cost per case: a take and a push on a queue without a lock, and the read of the reserve by
    /// the boundary. No wait, no allocation.
    ///
    /// # Errors
    ///
    /// `gpu.pool_exhausted` (`reservoir: "spare"`) when no free reserve is left to exchange: the
    /// cases exchanged before stay so; `gpu.usage_mismatch` for a case found empty;
    /// `gpu.out_of_bounds` for a region outside the ring.
    pub(crate) fn reserve(
        &self,
        device: &bridge::BridgeDevice,
        queues: usize,
        region: u32,
        parts: u32,
    ) -> Result<u32, GpuError> {
        if widen(region) >= self.regions {
            return Err(GpuError::OutOfBounds {
                what: "a region of image outside the ring",
            });
        }
        let asked = parts.max(1).min(t3dd_base::saturated_u32(self.bound));
        // `Acquire`: the reserves the service point made and published are in their cases.
        let made = self.made.load(Ordering::Acquire);
        if asked > made {
            self.wanted.fetch_max(asked, Ordering::Relaxed);
        }
        let taken = asked.min(made);
        for queue in 0..queues {
            for part in 0..widen(taken) {
                let mut held = self.take(queue, widen(region), part)?;
                device
                    .reserve_frame_pools(core::slice::from_mut(&mut *held))
                    .map_err(|exhausted| GpuError::PoolExhausted {
                        reservoir: "spare",
                        size: t3dd_base::saturated_u32(exhausted.size),
                    })?;
            }
        }
        self.region.store(region, Ordering::Release);
        self.taken.store(taken, Ordering::Release);
        Ok(taken)
    }

    /// The region of the image and the parts it took.
    pub(crate) fn held(&self) -> (usize, u32) {
        (
            widen(self.region.load(Ordering::Acquire)),
            self.taken.load(Ordering::Acquire),
        )
    }

    /// Whether more parts are wanted than made: the next service point makes them.
    pub(crate) fn wants_more(&self) -> bool {
        self.wanted.load(Ordering::Relaxed) > self.made.load(Ordering::Relaxed)
    }

    /// Notes a native object of the device destroyed: a growth refused is tried again after it.
    pub(crate) fn note_destroyed(&self) {
        // Relaxed: compared by the service point alone, a count of no proof.
        self.destroyed.fetch_add(1, Ordering::Relaxed);
    }

    /// At the service point, by its one thread: makes the parts wanted and not made, unless the
    /// same growth was refused and no native object was destroyed since. A refusal keeps the parts
    /// made, notes what it wanted, and is returned once; a full table of the boundary says
    /// `places`, the places of a native queue for its pools (`gpu.pools.max_per_queue`).
    pub(crate) fn grow(
        &self,
        device: &bridge::BridgeDevice,
        queues: &[bridge::NativeQueue],
        places: u32,
    ) -> Option<GrowthRefusal> {
        if !self.wants_more() {
            return None;
        }
        let wanted = self.wanted.load(Ordering::Relaxed);
        let destroyed = self.destroyed.load(Ordering::Relaxed);
        let refused = self.refused_wanted.load(Ordering::Relaxed);
        if refused != 0 && wanted <= refused && destroyed == self.refused_at.load(Ordering::Relaxed)
        {
            return None;
        }
        match self.make_wanted(device, queues) {
            Ok(()) => {
                self.refused_wanted.store(0, Ordering::Relaxed);
                None
            }
            Err(error) => {
                self.refused_wanted.store(wanted, Ordering::Relaxed);
                self.refused_at.store(destroyed, Ordering::Relaxed);
                Some(GrowthRefusal {
                    wanted,
                    error: match error {
                        // The places of a queue for its pools, as at the opening.
                        bridge::BridgeError::TableFull => GpuError::TableFull {
                            table: "reserves of image",
                            capacity: places,
                            setting: GpuPoolSettings::MAX_PER_QUEUE_NAME,
                        },
                        other => refusal(other),
                    },
                })
            }
        }
    }

    /// Makes the reserves of the parts wanted and not made, part by part on every queue and every
    /// region, into their empty cells, then publishes the parts made (`Release`). Off the image,
    /// by the one thread of the service point: no image looks at a part not made yet, so a cell
    /// filled here is never read before its part is published. A cell already filled by a growth
    /// cut short keeps its reserve.
    ///
    /// # Errors
    ///
    /// What the boundary refused of a reserve: the parts made before stay published.
    pub(crate) fn make_wanted(
        &self,
        device: &bridge::BridgeDevice,
        queues: &[bridge::NativeQueue],
    ) -> Result<(), bridge::BridgeError> {
        let wanted = self.wanted.load(Ordering::Relaxed);
        let mut made = self.made.load(Ordering::Relaxed);
        while made < wanted {
            for (rank, queue) in queues.iter().enumerate() {
                for region in 0..self.regions {
                    let Some(case) = self.cell(rank, region, widen(made)) else {
                        continue;
                    };
                    #[cfg(test)]
                    if self.refuse_next.swap(false, Ordering::Relaxed) {
                        return Err(bridge::BridgeError::TableFull);
                    }
                    if case.is_empty() {
                        // Its one place is empty: the push never fails.
                        let _ = case.push(device.create_frame_pool(*queue)?);
                    }
                }
            }
            made += 1;
            self.made.store(made, Ordering::Release);
        }
        Ok(())
    }
}
