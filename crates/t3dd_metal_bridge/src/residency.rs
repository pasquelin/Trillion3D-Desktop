//! The residency set of a device and the service point that alone changes it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7, §3.8, §3.12; P27, P29, P82 of the audit; the mark P175 of the
//! `unsafe` of structure).
//!
//! **One** residency set per device holds the heaps and the resources of their own allocation;
//! it is set on every queue once, at the opening. Its methods are not safe between threads
//! (A13): it is owned by the [`ServicePoint`], which one thread holds and which changes it only
//! in its own calls (`&mut self`). The service point is also the one caller that gives objects
//! back. A resource of its own allocation leaves in two steps: [`ServicePoint::release`] takes its
//! allocation out of the set; the next [`ServicePoint::service`] commits the set, once for every
//! change since the last one; a release after that commit gives the object back (P82). The set
//! never names an allocation given back, committed or not.
//!
//! **A service point let go** (P183): what it holds (the residency set, the
//! way back of the heaps let go and the heaps still in it, the heaps it is giving back) goes back
//! to its device by a bounded queue without a lock of one place; the next service point, taken by
//! [`BridgeDevice::take_service_point`], finishes their release. At the destruction of the device
//! (F3), what came back is given back if the one wait of the destruction was reached, else kept
//! until the end of the process and counted. One rule for P182 and P183.

use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crossbeam_queue::{ArrayQueue, SegQueue};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLDevice, MTLResidencySet, MTLResidencySetDescriptor};

use crate::device::{BridgeDevice, DeviceId, ObjectKind};
use crate::epoch::{Epochs, ServiceBusy, ServiceReport};
use crate::memory::{self, HeapCreator, NativeObject, NewHeap, ReturnedHeap};
use crate::surface::SurfaceEnd;
use crate::table::{NativeSlot, NativeTable, NotYet, ReleaseRefusal, ReleaseStep};
use crate::{BridgeError, keep_forever};

/// The residency set of a device (P175).
#[derive(Debug)]
pub(crate) struct ResidencyKeeper(pub(crate) Retained<ProtocolObject<dyn MTLResidencySet>>);

// SAFETY: P175 — "the methods of a residency set are not safe between threads" (A13, read): the
// set moves once, from the opening to the thread of the service point, and is changed only by the
// service point, through `&mut self`, so by one thread at a time; it is never shared by
// reference, so no `Sync`. The queues it is set on hold their own count of it.
unsafe impl Send for ResidencyKeeper {}

impl ResidencyKeeper {
    /// The residency set of `device`, empty. The error Metal gives on a refusal is to be released
    /// later: the pool of the opening takes it (P181).
    pub(crate) fn new(device: &ProtocolObject<dyn MTLDevice>) -> Result<Self, BridgeError> {
        let descriptor = MTLResidencySetDescriptor::new();
        device
            .newResidencySetWithDescriptor_error(&descriptor)
            .map(Self)
            .map_err(|_| BridgeError::NativeRefused)
    }
}

/// The service point of a device: it advances the epochs, makes resident what was created,
/// frees the readback slots given up, and gives back what was retired. One thread holds it;
/// `Send`, not `Sync`. Let go, what it holds goes back to its device (P183).
#[derive(Debug)]
pub struct ServicePoint {
    /// What it holds; `None` only inside its `Drop`, which gives it back to its device.
    core: Option<ServiceCore>,
    /// The way back of what it holds to its device.
    home: Arc<ServiceHome>,
}

/// What a service point holds, which outlives it (P183).
#[derive(Debug)]
pub(crate) struct ServiceCore {
    device: DeviceId,
    residency: ResidencyKeeper,
    /// The commits of the residency set made by the service points.
    commits: u64,
    /// Whether an allocation left the set since its last commit.
    removed: bool,
    /// The heaps their placers let go, as they come back (P182).
    heaps_back: Receiver<ReturnedHeap>,
    /// The heaps received from the way back so far, every one announced before
    /// ([`ServiceHome::announce_heap`]).
    heaps_received: usize,
    /// The heaps back, until they are given back; room for every heap of the device, reserved at
    /// the opening.
    returning: Vec<Returning>,
}

/// Fixed (structure): the device is open; what comes back waits for the next service point.
const HOME_OPEN: u8 = 0;

/// Fixed (structure): the device was destroyed once the GPU reached every value: what comes back
/// is given back.
const HOME_CLOSED_DONE: u8 = 1;

/// Fixed (structure): the device was destroyed while the GPU worked: what comes back is kept until
/// the end of the process, and counted.
const HOME_CLOSED_KEPT: u8 = 2;

/// Fixed (structure): the bit of the heaps announced on their way back set once the way back is
/// kept by the destruction of the device while the GPU worked; the bits below count the heaps.
const WAY_BACK_KEPT: usize = 1 << (usize::BITS - 1);

/// Fixed (structure): the places of the way back of a service point: one, a device having one
/// service point at a time.
const SERVICE_POINTS: usize = 1;

/// Fixed (structure): the places for the end of a surface the service point found not reached
/// yet, and puts back: one, the oldest, which the next ones wait behind.
const ENDS_WAITING: usize = 1;

/// Fixed (structure): the places for the inscription of a texture of a layer the service point
/// could not give back yet, and puts back: one, the oldest, which the next ones wait behind.
const INSCRIPTIONS_WAITING: usize = 1;

/// What a device shares with its service point and with its surfaces (P183, P194): the way back
/// of what a service point let go holds, a bounded queue without a lock of one place; the ends of
/// the surfaces whose images a batch may still name; the epochs of the device; and the verdict of
/// the destruction of the device. Its count is the shared ownership of the core of the device:
/// the device and each live surface hold one (one increment and one decrement per surface), and
/// the last holder lets it go without waiting for anything.
#[derive(Debug)]
pub(crate) struct ServiceHome {
    core: ArrayQueue<ServiceCore>,
    /// The ends of the surfaces of Metal 4 let go while the device lives (P180, P194): each
    /// leaves the queues once the epochs reach the epoch of its end. Pushed by the end of a
    /// surface, off the image (a push may allocate a segment); popped by the service point and
    /// by the destruction of the device, without an allocation.
    ends: SegQueue<SurfaceEnd>,
    /// The oldest end the service point found not reached, put back for its next call.
    waiting: ArrayQueue<SurfaceEnd>,
    /// The inscriptions of the textures of layers their surfaces retired while the device lives
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 16 (b)): each is given back by the service point
    /// once the epoch of its retirement is reached. Pushed by a surface on the path `compose`,
    /// off the steady state (a push may allocate a segment); popped by the service point, without
    /// an allocation.
    inscriptions: SegQueue<NativeSlot>,
    /// The oldest inscription the service point found not reached, put back for its next call.
    inscription_waiting: ArrayQueue<NativeSlot>,
    /// The epochs of the device: the epoch of the end of a surface, and the epoch reached.
    epochs: Arc<Epochs>,
    /// [`HOME_OPEN`], then the verdict of the destruction of the device. `SeqCst`, with the push
    /// and the pop of the queues: a service point let go, or the end of a surface, pushes then
    /// reads it; the destruction writes it then pops; whichever pops what came back settles it by
    /// the verdict, so that it is settled once.
    closed: AtomicU8,
    /// The heaps their placers announced on the way back of the heaps, and [`WAY_BACK_KEPT`] once
    /// the way back is kept: one count, so that each heap kept is counted once, by the
    /// destruction or by its placer.
    heaps_announced: AtomicUsize,
}

impl ServiceHome {
    pub(crate) fn new(epochs: Arc<Epochs>) -> Arc<Self> {
        Arc::new(Self {
            core: ArrayQueue::new(SERVICE_POINTS),
            ends: SegQueue::new(),
            waiting: ArrayQueue::new(ENDS_WAITING),
            inscriptions: SegQueue::new(),
            inscription_waiting: ArrayQueue::new(INSCRIPTIONS_WAITING),
            epochs,
            closed: AtomicU8::new(HOME_OPEN),
            heaps_announced: AtomicUsize::new(0),
        })
    }

    /// The end of a surface of Metal 4 (P180, P194), on the thread that lets it go, never
    /// waiting. The device open: the end waits for the epoch read now, which every batch that may
    /// still name an image of the surface was opened in or before, and the service point that
    /// sees it reached takes the residency set of the layer out of the queues. The device
    /// destroyed once the GPU reached every value: out of the queues at once. Destroyed while the
    /// GPU worked: kept until the end of the process, and counted.
    pub(crate) fn end_surface(&self, end: SurfaceEnd) {
        match self.closed.load(Ordering::SeqCst) {
            HOME_OPEN => {
                let end = end.at(self.epochs.current());
                self.ends.push(end);
                let verdict = self.closed.load(Ordering::SeqCst);
                if verdict != HOME_OPEN {
                    // The destruction may have emptied the queue before this push: settled here.
                    crate::device::count_kept(self.settle_ends(verdict));
                }
            }
            verdict => crate::device::count_kept(Self::settle_end(end, verdict)),
        }
    }

    /// The ends of surfaces whose epoch is reached leave the queues, at a service point, the oldest
    /// first; the first not reached is put back, and the ones after it wait behind it.
    ///
    /// Cost when no surface ended: one atomic read and two pops of empty queues; no allocation.
    fn serve_ends(&self) {
        let reached = self.epochs.reached();
        while let Some(end) = self.waiting.pop().or_else(|| self.ends.pop()) {
            if !end.reached(reached) {
                // The one place was just emptied, or was empty: the service point alone pushes it.
                if let Err(end) = self.waiting.push(end) {
                    crate::device::count_kept(end.keep());
                }
                return;
            }
            end.leave();
        }
    }

    /// An inscription of a texture of a layer its surface retired (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` amendment
    /// 16 line 16 (b)), on the thread of the surface, never waiting: the device open, the service
    /// point gives it back once the epoch of its retirement is reached; the device destroyed,
    /// nothing is left to give back (the table went with the device, or keeps its objects).
    pub(crate) fn retire_inscription(&self, slot: NativeSlot) {
        if self.is_open() {
            self.inscriptions.push(slot);
        }
    }

    /// The inscriptions retired whose epoch is reached are given back, at a service point, the
    /// oldest first; the first not given back yet is put back, and the ones after it wait behind
    /// it. One its caller gave back already (a stale slot) is passed.
    ///
    /// Cost when no inscription was retired: two pops of empty queues; no allocation.
    fn serve_inscriptions(&self, table: &NativeTable<NativeObject>) {
        while let Some(slot) = self
            .inscription_waiting
            .pop()
            .or_else(|| self.inscriptions.pop())
        {
            // One step: the object holds no case and no allocation of the residency set, and its
            // last count falls here, at the service point.
            match table.release(slot, &|_| true, &mut |_, object| drop(object)) {
                Ok(_) | Err(ReleaseRefusal::Refused(_)) => {}
                Err(ReleaseRefusal::NotYet(_)) => {
                    // The one place was just emptied, or was empty: the service point alone
                    // pushes it.
                    if let Err(slot) = self.inscription_waiting.push(slot) {
                        self.inscriptions.push(slot);
                    }
                    return;
                }
            }
        }
    }

    /// The ends of surfaces not settled yet, for the tests.
    #[cfg(test)]
    pub(crate) fn ends_waiting(&self) -> usize {
        self.waiting.len() + self.ends.len()
    }

    /// Settles every end of a surface waiting, by the verdict of the destruction of the device.
    /// The objects kept.
    fn settle_ends(&self, verdict: u8) -> usize {
        let mut kept = 0;
        while let Some(end) = self.waiting.pop().or_else(|| self.ends.pop()) {
            kept += Self::settle_end(end, verdict);
        }
        kept
    }

    /// Settles the end of a surface once its device is destroyed: out of the queues if the GPU
    /// reached every value, else kept until the end of the process. The objects kept.
    fn settle_end(end: SurfaceEnd, verdict: u8) -> usize {
        if verdict == HOME_CLOSED_DONE {
            end.leave();
            0
        } else {
            end.keep()
        }
    }

    /// Whether the device is open: its destruction has not begun. One atomic read.
    pub(crate) fn is_open(&self) -> bool {
        self.closed.load(Ordering::SeqCst) == HOME_OPEN
    }

    /// Whether the device was destroyed once the GPU reached every value (F3): what comes back
    /// after its destruction is given back. One atomic read.
    pub(crate) fn closed_done(&self) -> bool {
        self.closed.load(Ordering::SeqCst) == HOME_CLOSED_DONE
    }

    /// What a service point let go held, for the next service point of the device: `None` while
    /// a service point holds it.
    pub(crate) fn take(self: &Arc<Self>) -> Option<ServicePoint> {
        self.core.pop().map(|core| ServicePoint {
            core: Some(core),
            home: Arc::clone(self),
        })
    }

    /// The destruction of the device (F3): its verdict is written, then what came back is given
    /// back (`done`) or kept until the end of the process. The objects kept.
    pub(crate) fn close(&self, done: bool) -> usize {
        let verdict = if done {
            HOME_CLOSED_DONE
        } else {
            HOME_CLOSED_KEPT
        };
        self.closed.store(verdict, Ordering::SeqCst);
        let kept = self.core.pop().map_or(0, |core| self.settle(core, verdict));
        kept + self.settle_ends(verdict)
    }

    /// Settles what a service point held once its device is destroyed: given back if the GPU
    /// reached every value, else kept until the end of the process. The objects kept.
    fn settle(&self, core: ServiceCore, verdict: u8) -> usize {
        if verdict == HOME_CLOSED_DONE {
            drop(core);
            0
        } else {
            core.keep(self)
        }
    }

    /// A heap its placer let go is announced on the way back of the heaps before it is sent
    /// (P182): `true`, the way back is open and the heap is sent; `false`, the way back was kept
    /// by the destruction of the device while the GPU worked, and the placer keeps its heap until
    /// the end of the process and counts it. One atomic addition, when a placer is let go.
    pub(crate) fn announce_heap(&self) -> bool {
        self.heaps_announced.fetch_add(1, Ordering::Relaxed) & WAY_BACK_KEPT == 0
    }

    /// A heap announced and not sent leaves the heaps announced, unless the way back was kept
    /// since, whose count holds it: `true`, its placer counts it. One compare-and-swap, on a path
    /// the places of the way back make impossible.
    pub(crate) fn withdraw_heap(&self) -> bool {
        self.heaps_announced
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |announced| {
                (announced & WAY_BACK_KEPT == 0).then(|| announced - 1)
            })
            .is_ok()
    }
}

/// A heap back at the service point (P182), and whether it left the residency set: given back
/// once the commit that leaves it out is made.
#[derive(Debug)]
struct Returning {
    heap: ReturnedHeap,
    left_the_set: bool,
}

impl ServicePoint {
    pub(crate) fn new(
        device: DeviceId,
        residency: ResidencyKeeper,
        heaps_back: Receiver<ReturnedHeap>,
        heaps: usize,
        home: Arc<ServiceHome>,
    ) -> Self {
        Self {
            core: Some(ServiceCore {
                device,
                residency,
                commits: 0,
                removed: false,
                heaps_back,
                heaps_received: 0,
                returning: Vec::with_capacity(heaps),
            }),
            home,
        }
    }

    /// What it holds: refused only inside its own `Drop`, which no call reaches.
    fn core(&mut self) -> Result<&mut ServiceCore, BridgeError> {
        self.core.as_mut().ok_or(BridgeError::NotLive)
    }

    /// The heaps let go by their placers and not given back yet, for the tests.
    #[cfg(test)]
    pub(crate) fn returning_heaps(&self) -> usize {
        self.core.as_ref().map_or(0, |core| core.returning.len())
    }

    /// The commits of the residency set made so far, for the tests.
    #[cfg(test)]
    pub(crate) fn commits(&self) -> u64 {
        self.core.as_ref().map_or(0, |core| core.commits)
    }

    /// Whether the residency set holds the allocation of the object of `slot`, for the tests.
    #[cfg(test)]
    pub(crate) fn holds(&self, device: &BridgeDevice, slot: NativeSlot) -> bool {
        self.core.as_ref().is_some_and(|core| {
            device.table().with_object(slot.rank(), |object| {
                object
                    .and_then(NativeObject::own_allocation)
                    .is_some_and(|allocation| core.residency.0.containsAllocation(allocation))
            })
        })
    }

    /// A weak reference to the residency set, for the tests that watch its life.
    #[cfg(test)]
    pub(crate) fn watch_set(&self) -> Option<objc2::rc::Weak<objc2::runtime::AnyObject>> {
        self.core.as_ref().map(|core| {
            let set: &objc2::runtime::AnyObject = (*core.residency.0).as_ref();
            objc2::rc::Weak::new(set)
        })
    }

    /// One service point (§3.12 point 3, §3.13 transition 5): advances the epochs, frees the
    /// readback slots given up whose writer is done, takes the heaps let go (P182), puts into the
    /// residency set the resources of their own allocation published since the last call,
    /// then commits the set once, if anything entered or left it since its last commit; then
    /// says those resources may be named, and writes the cases of the views that waited for them
    /// (P180).
    ///
    /// Cost: the epochs' service (a read per queue of its event), one read per readback slot,
    /// and per resource published one message to the set, plus one commit if anything changed;
    /// one swap for the waiting cases, and per waiting case two or three atomic reads and one
    /// write, and for a case that still waits, one compare-and-swap and two writes to put it back
    /// on the stack; one `try_recv` of the heaps back, and one pass over the heaps being given
    /// back.
    pub fn service(&mut self, device: &BridgeDevice) -> Result<ServiceReport, ServiceError> {
        let report = self
            .core()
            .map_err(ServiceError::Refused)?
            .service(device)?;
        // The ends of the surfaces whose epoch is reached now (P180, P194).
        self.home.serve_ends();
        // The textures of layers their surfaces retired, whose epoch is reached now.
        self.home.serve_inscriptions(device.table());
        // The pools on the way back, and the growth of the reservoirs (§3.10).
        device.pool_home().serve(device);
        Ok(report)
    }

    /// Tries to give back the object of `slot` (F11 `release`, P27): refused, with nothing
    /// freed, until the epoch of its retirement is closed and reached and no object names it.
    ///
    /// Two kinds go in two steps, the first made here and answered
    /// [`NotYet::StepPoint`]. A view: its case first holds the empty descriptor, and the epoch
    /// read just after that write is noted; the view goes once `K` reached that epoch (§3.12
    /// point 6). A resource of its own allocation: its allocation leaves the residency set, and
    /// the next commit is noted; the resource goes at a release after the service point that
    /// made that commit, so that the set never names it once it is given back (P82). The commit
    /// is the service point's, one for every change: none is made here.
    pub fn release(
        &mut self,
        device: &BridgeDevice,
        slot: NativeSlot,
    ) -> Result<(), ReleaseRefusal> {
        self.core()
            .map_err(ReleaseRefusal::Refused)?
            .release(device, slot)
    }

    /// Makes a new heap resident (P172: the heap passes from its maker to the service point,
    /// then to its one placer): it enters the residency set, which is committed, and its
    /// [`HeapCreator`] is given. Refused, nothing changed, the heap given back to the caller with
    /// the refusal (a heap or a service point of another device: `gpu.wrong_device`), so that its
    /// anchor and its count go back to its own device, at once, by
    /// [`BridgeDevice::give_back_new_heap`].
    pub fn make_resident(
        &mut self,
        device: &BridgeDevice,
        heap: NewHeap,
    ) -> Result<HeapCreator, (BridgeError, NewHeap)> {
        match self.core() {
            Ok(core) => core.make_resident(device, heap),
            Err(error) => Err((error, heap)),
        }
    }

    /// Gives a heap back, once no resource is placed in it any more (P82): it leaves the
    /// residency set, then its last count falls; nothing goes to the way back of the heaps
    /// (P182). Refused, the heap given back to the caller, while a resource placed in it lives
    /// or its anchor's epoch is not reached.
    pub fn release_heap(
        &mut self,
        device: &BridgeDevice,
        heap: HeapCreator,
    ) -> Result<(), (ReleaseRefusal, HeapCreator)> {
        match self.core() {
            Ok(core) => core.release_heap(device, heap),
            Err(error) => Err((ReleaseRefusal::Refused(error), heap)),
        }
    }
}

impl Drop for ServicePoint {
    /// What it holds goes back to its device, for the next service point (P183): one push to the
    /// way back, without a lock nor an allocation. Once the device is destroyed, it is settled by
    /// the verdict of the destruction: given back if the GPU reached every value, else kept until
    /// the end of the process and counted.
    fn drop(&mut self) {
        let Some(core) = self.core.take() else {
            return;
        };
        if let Err(refused) = self.home.core.push(core) {
            // One service point at a time: the place is free. Kept, never given back under the
            // GPU.
            crate::device::count_kept(refused.keep(&self.home));
            return;
        }
        let verdict = self.home.closed.load(Ordering::SeqCst);
        if verdict != HOME_OPEN
            && let Some(core) = self.home.core.pop()
        {
            crate::device::count_kept(self.home.settle(core, verdict));
        }
    }
}

impl ServiceCore {
    /// Keeps until the end of the process what may still be read by the GPU (P4, P182): the
    /// residency set, the heaps back, and the way back of the heaps, never closed, with every heap
    /// in it or sent to it later: none is ever given back. The heaps announced and not received
    /// are counted here, once; a placer let go after this call keeps its heap itself, and counts
    /// it. The objects kept.
    ///
    /// Cost, at the destruction only: one atomic operation, and one allocation for the way back
    /// kept.
    fn keep(self, home: &ServiceHome) -> usize {
        keep_forever(&self.residency.0);
        for returning in &self.returning {
            keep_forever(&returning.heap.heap.0);
        }
        let announced = home
            .heaps_announced
            .fetch_or(WAY_BACK_KEPT, Ordering::Relaxed)
            & !WAY_BACK_KEPT;
        // Its receiver is never let go: a heap sent after this line stays in the way back.
        let _never_closed: &mut Receiver<ReturnedHeap> = Box::leak(Box::new(self.heaps_back));
        1 + self.returning.len() + announced.saturating_sub(self.heaps_received)
    }

    /// Takes the heaps their placers let go since the last call (P182): the anchor of each is
    /// retired, unless its release already went through (`release_heap`), whose heap needed no
    /// more than its last count. No allocation: room for every heap is reserved.
    fn take_returned_heaps(&mut self, device: &BridgeDevice) {
        let table = device.table();
        while let Ok(heap) = self.heaps_back.try_recv() {
            self.heaps_received += 1;
            match table.retire(heap.anchor) {
                Ok(()) | Err(BridgeError::AlreadyRetiring) => self.returning.push(Returning {
                    heap,
                    left_the_set: false,
                }),
                Err(_) => drop(heap),
            }
        }
    }

    /// The first step of the release of the heaps back (P182, P82): a heap whose anchor may go
    /// (nothing placed in it lives, its epoch is reached) leaves the residency set; it is given
    /// back after the commit that leaves it out.
    fn release_returned_heaps(&mut self, device: &BridgeDevice) {
        let table = device.table();
        let set = &self.residency.0;
        for returning in self.returning.iter_mut().filter(|heap| !heap.left_the_set) {
            let released = table.release(returning.heap.anchor, &|_| true, &mut |_, anchor| {
                drop(anchor);
            });
            if released == Ok(ReleaseStep::Freed) {
                set.removeAllocation(returning.heap.heap.allocation());
                returning.left_the_set = true;
                self.removed = true;
            }
        }
    }

    fn check(&self, device: &BridgeDevice) -> Result<(), BridgeError> {
        if device.id() == self.device {
            Ok(())
        } else {
            Err(BridgeError::WrongDevice)
        }
    }

    fn service(&mut self, device: &BridgeDevice) -> Result<ServiceReport, ServiceError> {
        self.check(device).map_err(ServiceError::Refused)?;
        let report = device
            .epochs()
            .service(device)
            .map_err(|ServiceBusy| ServiceError::Busy)?;
        device.readback_slots().reclaim(device);
        self.take_returned_heaps(device);
        let table = device.table();
        let set = &self.residency.0;
        let published = table.take_published();
        let added = !published.is_empty();
        if added {
            table.walk(published, &mut |rank| {
                // A resource retired before its first service point enters too: a view may still
                // hold it, and name it once ready. Its release in two steps takes it out; that
                // release waits for `K` to reach its retirement, so for a service point after
                // this one, which still finds it in its slot.
                table.with_object(rank, |object| {
                    if let Some(allocation) = object.and_then(NativeObject::own_allocation) {
                        set.addAllocation(allocation);
                    }
                });
            });
        }
        self.release_returned_heaps(device);
        if added || self.removed {
            self.commit_now();
        }
        // The heaps out of the committed set are given back (P82).
        let counts = device.object_counts();
        self.returning.retain(|heap| {
            if heap.left_the_set {
                counts.give(ObjectKind::Heap);
            }
            !heap.left_the_set
        });
        if added {
            // Only once the set is committed may a batch name what was added.
            table.walk(published, &mut |rank| table.mark_ready(rank));
        }
        // The cases of the views that waited for a resource resident now (P180).
        device.bind_table().serve_waiting(table);
        Ok(report)
    }

    fn release(&mut self, device: &BridgeDevice, slot: NativeSlot) -> Result<(), ReleaseRefusal> {
        self.check(device).map_err(ReleaseRefusal::Refused)?;
        // A slot of another device, whose rank may be past this table, before any read.
        if slot.device() != device.id().tag() {
            return Err(ReleaseRefusal::Refused(BridgeError::WrongDevice));
        }
        let table = device.table();
        let epochs = device.epochs();
        let bind = device.bind_table();
        let commits = self.commits;
        // The point of the second step: a commit for a resource in the set, an epoch for a
        // view. The service point alone takes objects out of the table: what it reads here is
        // still there for the release below, which refuses a stale slot first.
        let in_set = table.with_object(slot.rank(), |object| {
            object.and_then(NativeObject::own_allocation).is_some()
        });
        let reached = |point: u64| {
            if in_set {
                commits >= point
            } else {
                epochs.reached() >= point
            }
        };
        let counts = device.object_counts();
        let step = table.release(slot, &reached, &mut |_, object| {
            if let Some(kind) = object.as_deref().and_then(NativeObject::counted_kind) {
                counts.give(kind);
            }
            memory::give_back(object, bind);
        })?;
        match step {
            ReleaseStep::Freed => Ok(()),
            ReleaseStep::FirstStep => {
                let set = &self.residency.0;
                let point = table.with_object(slot.rank(), |object| {
                    match object.and_then(NativeObject::own_allocation) {
                        Some(allocation) => {
                            set.removeAllocation(allocation);
                            // Given back once the next commit, which leaves it out, is made.
                            Ok(commits + 1)
                        }
                        None => {
                            let written = object.map_or(Ok(()), |view| bind.write_null(view));
                            // The epoch read after the write of the empty descriptor: every
                            // batch submitted before the write opened its guard in this epoch
                            // or before.
                            written.map(|()| epochs.current())
                        }
                    }
                });
                if in_set {
                    self.removed = true;
                }
                table
                    .first_step_done(slot, point.map_err(ReleaseRefusal::Refused)?)
                    .map_err(ReleaseRefusal::Refused)?;
                Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
            }
        }
    }

    /// Commits the set now, at the service point or off it, and counts the commit, so that a
    /// resource waiting for the next commit is given back after this one, and what left the set
    /// before is committed with it.
    fn commit_now(&mut self) {
        self.residency.0.commit();
        self.commits += 1;
        self.removed = false;
    }

    fn make_resident(
        &mut self,
        device: &BridgeDevice,
        heap: NewHeap,
    ) -> Result<HeapCreator, (BridgeError, NewHeap)> {
        if let Err(error) = self.check(device) {
            return Err((error, heap));
        }
        if heap.anchor.device() != device.id().tag() {
            return Err((BridgeError::WrongDevice, heap));
        }
        self.residency.0.addAllocation(heap.heap.allocation());
        self.commit_now();
        Ok(HeapCreator {
            heap: heap.heap,
            anchor: heap.anchor,
            desc: heap.desc,
            made_bytes: heap.made_bytes,
            home: Some(heap.home),
            device_home: Arc::clone(device.service_home()),
        })
    }

    fn release_heap(
        &mut self,
        device: &BridgeDevice,
        mut heap: HeapCreator,
    ) -> Result<(), (ReleaseRefusal, HeapCreator)> {
        if let Err(error) = self.check(device) {
            return Err((ReleaseRefusal::Refused(error), heap));
        }
        let table = device.table();
        match table.retire(heap.anchor) {
            Ok(()) | Err(BridgeError::AlreadyRetiring) => {}
            Err(error) => return Err((ReleaseRefusal::Refused(error), heap)),
        }
        let reached = |_: u64| true;
        match table.release(heap.anchor, &reached, &mut |_, anchor| drop(anchor)) {
            Ok(ReleaseStep::Freed) => {
                self.residency.0.removeAllocation(heap.heap.allocation());
                self.commit_now();
                // Given back here: nothing goes to the way back, which keeps its places for the
                // heaps let go (P182).
                heap.disarm();
                drop(heap);
                device.object_counts().give(ObjectKind::Heap);
                Ok(())
            }
            // An anchor goes in one step: never a first one, said as one if it came.
            Ok(ReleaseStep::FirstStep) => Err((ReleaseRefusal::NotYet(NotYet::StepPoint), heap)),
            Err(refusal) => Err((refusal, heap)),
        }
    }
}

/// Why a service point did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceError {
    /// The device is not the service point's.
    Refused(BridgeError),
    /// Another caller is servicing the epochs.
    Busy,
}
