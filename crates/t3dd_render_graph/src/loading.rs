//! The part the module takes in the window of loading of the host (`render-graph.md` amendment 2,
//! `core.md` amendment 90 point 5 (a)).
//!
//! - **The shapes it hands `shader`** through the depot `render.shape_pipelines`
//!   (`t3dd_gpu::SHAPE_PIPELINES_DEPOT`), which neither module depends on the other for: each
//!   compiled form that comes into place, with the list of the pipelines it declares, under an
//!   owner of its own (`ShapePipelines`), and each form let go (`ShapeReleased`). The outputs note
//!   them as they happen (`ShapeLedger`, two calls of `graphs.rs`); the point of service posts them
//!   in their order. Without a taker, nothing is made nor posted (D16). A value the depot gives
//!   back, full, is kept at the head of the list and posted again at the next point of service,
//!   which the taker asks when it makes room. A taker started late or again receives every form in
//!   place again, in the order of the outputs.
//! - **Its hold**: a window open, the module says it done once no output compiles nor waits to,
//!   and every value it owes is posted; an interrupted compilation is started again once per
//!   output and window, so that no output holds a window for ever; a refused one counts as ended.
//!
//! Off the image: every value is made at the point of service or at the end of a compilation.

use core::any::Any;
use std::collections::VecDeque;

use t3dd_gpu::{DeviceId, PipelineId, ShapePipelines, ShapeReleased};
use t3dd_module::{DepotFull, LoadingDepot, LoadingHold, LoadingPhase, LoadingWatch};

use crate::graphs::RenderGraphs;

/// Fixed (structure): the eight bits of head of the owner of a shape this module posts, so that the
/// owners of `shader` (shapes, assets, outputs) never meet between modules
/// (`render-graph.md` amendment 2 point 3 (a)).
pub(crate) const OWNER_PREFIX_RENDER_GRAPH: u64 = 0x01;
/// Fixed (format): the bits of the owner under its prefix.
const OWNER_BITS: u32 = 56;
/// Fixed (format): the bits of the number of the form, under the place of its output.
const FORM_BITS: u32 = 36;
/// Fixed (format): the mask of the number of the form.
const FORM_MASK: u64 = (1 << FORM_BITS) - 1;
/// Fixed (format): the mask of the place of the output, above the number of the form.
const SLOT_MASK: u64 = (1 << (OWNER_BITS - FORM_BITS)) - 1;

/// The owner of the form numbered `form` of the output at `slot`: the prefix of the module, the
/// place of the output, the number of the form, never used again for the life of the module.
fn owner_of(slot: usize, form: u64) -> u64 {
    let slot = u64::try_from(slot).unwrap_or(u64::MAX) & SLOT_MASK;
    (OWNER_PREFIX_RENDER_GRAPH << OWNER_BITS) | (slot << FORM_BITS) | (form & FORM_MASK)
}

/// A value owed to the depot, boxed only as it is posted.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Owed {
    /// A form came into place.
    Placed(ShapePipelines),
    /// A form was let go.
    Released(ShapeReleased),
}

impl Owed {
    /// The value as the depot carries it.
    fn boxed(self) -> Box<dyn Any + Send> {
        match self {
            Self::Placed(placed) => Box::new(placed),
            Self::Released(released) => Box::new(released),
        }
    }
}

/// The form in place of an output, as the depot was told it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct LiveShape {
    owner: u64,
    device: DeviceId,
}

/// What the outputs note of their forms for the depot, and the window as the point of service
/// last read it: kept by `RenderGraphs`.
#[derive(Debug, Default)]
pub(crate) struct ShapeLedger {
    /// The form in place of each output, by its place.
    live: Vec<Option<LiveShape>>,
    /// The number the next form takes.
    next_form: u64,
    /// The values owed to the depot, in their order.
    owed: VecDeque<Owed>,
    /// Whether a taker takes: the values are made only then.
    taken: bool,
    /// The window open, as the point of service last read it.
    window: Option<u64>,
    /// The places of the outputs whose interrupted compilation was started again in that window.
    restarted: Vec<usize>,
}

impl ShapeLedger {
    /// The form of the output at `slot`, on the device `group`, came into place: its pipelines
    /// `pipelines` owed to the depot under an owner of its own, then the form it replaced let go,
    /// so that the taker never sees a pipeline both forms ask without an owner.
    pub(crate) fn placed(
        &mut self,
        slot: usize,
        group: u32,
        pipelines: impl Iterator<Item = PipelineId>,
    ) {
        let owner = owner_of(slot, self.next_form);
        self.next_form = self.next_form.wrapping_add(1);
        let device = DeviceId(group);
        if self.live.len() <= slot {
            self.live.resize(slot + 1, None);
        }
        let Some(place) = self.live.get_mut(slot) else {
            return;
        };
        let replaced = place.replace(LiveShape { owner, device });
        if self.taken {
            self.owed.push_back(Owed::Placed(ShapePipelines {
                device,
                owner,
                pipelines: pipelines.collect(),
            }));
            if let Some(replaced) = replaced {
                self.owe_release(replaced);
            }
        }
    }

    /// The form in place of the output at `slot` is let go, its output closed: owed to the depot.
    pub(crate) fn released(&mut self, slot: usize) {
        if let Some(live) = self.live.get_mut(slot).and_then(Option::take)
            && self.taken
        {
            self.owe_release(live);
        }
    }

    /// Owes the release of `live`.
    fn owe_release(&mut self, live: LiveShape) {
        self.owed.push_back(Owed::Released(ShapeReleased {
            device: live.device,
            owner: live.owner,
        }));
    }

    /// Whether the interrupted compilation of the output at `slot` starts again of itself: during a
    /// window open, once per output and window (`render-graph.md` amendment 2 point 4), so that
    /// the output never holds the window for ever, nor compiles without end what panics.
    pub(crate) fn restarts(&mut self, slot: usize) -> bool {
        if self.window.is_none() || self.restarted.contains(&slot) {
            return false;
        }
        self.restarted.push(slot);
        true
    }

    /// Notes the window `window` read at the point of service: a new one forgets the outputs
    /// started again in the one before.
    fn read_window(&mut self, window: Option<u64>) {
        if window != self.window {
            self.restarted.clear();
            self.window = window;
        }
    }

    /// The places of the outputs a form is in place on, in their order.
    fn live_places(&self) -> impl Iterator<Item = usize> + '_ {
        self.live
            .iter()
            .enumerate()
            .filter_map(|(slot, live)| live.map(|_| slot))
    }

    /// Owes again every form in place, in the order of the outputs, for a taker that starts:
    /// `listed` holds the pipelines of the form in place of each output, by its place.
    fn owe_every_live(&mut self, listed: Vec<(usize, Box<[PipelineId]>)>) {
        self.owed.clear();
        for (slot, pipelines) in listed {
            let Some(Some(live)) = self.live.get(slot).copied() else {
                continue;
            };
            self.owed.push_back(Owed::Placed(ShapePipelines {
                device: live.device,
                owner: live.owner,
                pipelines,
            }));
        }
    }

    /// Owes the release of every form in place: the module stops.
    fn owe_every_release(&mut self) {
        let live: Vec<LiveShape> = self.live.iter_mut().filter_map(Option::take).collect();
        for live in live {
            self.owe_release(live);
        }
    }
}

/// What the module reads and says of the window of loading and its depot: the host's, by its
/// handles; a test's.
pub(crate) trait LoadingSide: Send {
    /// Where the window is.
    fn phase(&self) -> LoadingPhase;
    /// Says the window `epoch` done.
    fn done(&self, epoch: u64);
    /// Says how many outputs the window still waits for.
    fn set_pending(&self, pending: u32);
    /// The number of the life of the taker of the depot, 0 without one.
    fn taker_life(&self) -> u64;
    /// Posts `value` in the depot; the value given back when it is full.
    ///
    /// # Errors
    ///
    /// The value, given back.
    fn post(&self, value: Box<dyn Any + Send>) -> Result<(), DepotFull>;
}

/// The handles of the host: the hold, the watch, the posting side of the depot.
pub(crate) struct HostSide {
    pub(crate) hold: LoadingHold,
    pub(crate) watch: LoadingWatch,
    pub(crate) depot: LoadingDepot,
}

impl LoadingSide for HostSide {
    fn phase(&self) -> LoadingPhase {
        self.watch.phase()
    }

    fn done(&self, epoch: u64) {
        self.hold.done(epoch);
    }

    fn set_pending(&self, pending: u32) {
        self.hold.set_pending(pending);
    }

    fn taker_life(&self) -> u64 {
        self.depot.taker_life()
    }

    fn post(&self, value: Box<dyn Any + Send>) -> Result<(), DepotFull> {
        self.depot.post(value)
    }
}

/// The part of the module in the window of loading, at its point of service.
pub(crate) struct GraphLoading {
    side: Box<dyn LoadingSide>,
    /// The value the depot gave back, full: posted first at the next point of service.
    given_back: Option<Box<dyn Any + Send>>,
    /// The life of the taker as last read: a change owes every form in place again.
    taker_life: u64,
    /// The last window the module said done.
    said: u64,
}

impl GraphLoading {
    /// The part of the module, on `side`.
    pub(crate) fn new(side: Box<dyn LoadingSide>) -> Self {
        Self {
            side,
            given_back: None,
            taker_life: 0,
            said: 0,
        }
    }

    /// Before the outputs of `graphs` are served: the window read, so that an interrupted
    /// compilation starts again; the taker read, a new one owed every form in place, none
    /// dropping what is owed. A few loads when nothing changed.
    pub(crate) fn before(&mut self, graphs: &mut RenderGraphs) {
        let window = match self.side.phase() {
            LoadingPhase::Open { epoch } => Some(epoch),
            LoadingPhase::Closed { .. } => None,
        };
        graphs.shapes.read_window(window);
        let life = self.side.taker_life();
        graphs.shapes.taken = life != 0;
        if life == self.taker_life {
            return;
        }
        self.taker_life = life;
        // What was owed to the life before is owed no more: a new taker is owed every form.
        self.given_back = None;
        if life == 0 {
            graphs.shapes.owed.clear();
            return;
        }
        let listed = graphs
            .shapes
            .live_places()
            .filter_map(|slot| Some((slot, graphs.pipelines_in_place(slot)?)))
            .collect();
        graphs.shapes.owe_every_live(listed);
    }

    /// After the outputs of `graphs` are served: what is owed posted in its order, until the depot
    /// is full; then, the window open, the outputs that still compile or wait said, and the window
    /// said done once none does and nothing is owed.
    pub(crate) fn after(&mut self, graphs: &mut RenderGraphs) {
        let compiling = graphs.compiling();
        let ledger = &mut graphs.shapes;
        self.post_owed(ledger);
        let Some(epoch) = ledger.window else {
            return;
        };
        self.side.set_pending(compiling);
        if compiling == 0
            && ledger.owed.is_empty()
            && self.given_back.is_none()
            && self.said != epoch
        {
            self.said = epoch;
            self.side.done(epoch);
        }
    }

    /// Posts what is owed, in its order; a value given back stays at the head, posted again at the
    /// next point of service, which the taker asks as it makes room.
    fn post_owed(&mut self, ledger: &mut ShapeLedger) {
        if !ledger.taken {
            return;
        }
        while let Some(value) = self
            .given_back
            .take()
            .or_else(|| ledger.owed.pop_front().map(Owed::boxed))
        {
            if let Err(DepotFull(value)) = self.side.post(value) {
                self.given_back = Some(value);
                return;
            }
        }
    }

    /// The module stops: the release of every form in place posted, as far as the depot holds
    /// them; what it cannot hold is let go with the module.
    pub(crate) fn stop(&mut self, ledger: &mut ShapeLedger) {
        if self.side.taker_life() == 0 {
            return;
        }
        ledger.taken = true;
        ledger.owe_every_release();
        self.post_owed(ledger);
    }
}

#[cfg(test)]
#[path = "loading_tests.rs"]
mod tests;
