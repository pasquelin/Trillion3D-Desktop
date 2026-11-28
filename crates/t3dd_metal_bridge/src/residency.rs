//! The residency set of a device and the service point that alone changes it
//! (`docs/design/gpu.md` §3.7, §3.8, §3.12; P27, P29, P82 of the audit; the mark P175 of the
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

use std::sync::mpsc::Receiver;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLAllocation, MTLDevice, MTLResidencySet, MTLResidencySetDescriptor};

use crate::device::{BridgeDevice, DeviceId, ObjectKind};
use crate::epoch::{ServiceBusy, ServiceReport};
use crate::memory::{self, HeapCreator, NativeObject, NewHeap, ReturnedHeap};
use crate::table::{NativeSlot, NotYet, ReleaseRefusal, ReleaseStep};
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
/// `Send`, not `Sync`.
#[derive(Debug)]
pub struct ServicePoint {
    device: DeviceId,
    residency: ResidencyKeeper,
    /// The commits of the residency set made by the service points.
    commits: u64,
    /// Whether an allocation left the set since its last commit.
    removed: bool,
    /// The heaps their placers let go, as they come back (P182).
    heaps_back: Receiver<ReturnedHeap>,
    /// The heaps back, until they are given back; room for every heap of the device, reserved at
    /// the opening.
    returning: Vec<Returning>,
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
    ) -> Self {
        Self {
            device,
            residency,
            commits: 0,
            removed: false,
            heaps_back,
            returning: Vec::with_capacity(heaps),
        }
    }

    /// The heaps let go by their placers and not given back yet, for the tests.
    #[cfg(test)]
    pub(crate) fn returning_heaps(&self) -> usize {
        self.returning.len()
    }

    /// Takes the heaps their placers let go since the last call (P182): the anchor of each is
    /// retired, unless its release already went through (`release_heap`), whose heap needed no
    /// more than its last count. No allocation: room for every heap is reserved.
    fn take_returned_heaps(&mut self, device: &BridgeDevice) {
        let table = device.table();
        while let Ok(heap) = self.heaps_back.try_recv() {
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
            if released.is_ok() {
                set.removeAllocation(ProtocolObject::from_ref(&*returning.heap.heap.0));
                returning.left_the_set = true;
                self.removed = true;
            }
        }
    }

    /// The commits of the residency set made so far, for the tests.
    #[cfg(test)]
    pub(crate) fn commits(&self) -> u64 {
        self.commits
    }

    fn check(&self, device: &BridgeDevice) -> Result<(), BridgeError> {
        if device.id() == self.device {
            Ok(())
        } else {
            Err(BridgeError::WrongDevice)
        }
    }

    /// One service point (§3.12 point 3, §3.13 transition 5): advances the epochs, frees the
    /// readback slots given up whose writer is done, puts into the residency set the live
    /// resources of their own allocation published since the last call, then commits the set
    /// once, if anything entered or left it since its last commit; then says those resources
    /// may be named, and writes the cases of the views that waited for them (P180).
    ///
    /// Cost: the epochs' service (a read per queue of its event), one read per readback slot,
    /// and per resource published one message to the set, plus one commit if anything changed;
    /// one swap for the waiting cases, and per waiting case two or three atomic reads and one
    /// write.
    pub fn service(&mut self, device: &BridgeDevice) -> Result<ServiceReport, ServiceError> {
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
                // A resource retired before its first service point was never named by a batch:
                // it does not enter, and its release takes nothing out.
                if table.is_live(rank) {
                    table.with_object(rank, |object| {
                        if let Some(allocation) = object.and_then(NativeObject::own_allocation) {
                            set.addAllocation(allocation);
                        }
                    });
                }
            });
        }
        self.release_returned_heaps(device);
        if added || self.removed {
            self.residency.0.commit();
            self.commits += 1;
            self.removed = false;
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
        self.check(device).map_err(ReleaseRefusal::Refused)?;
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
            if let Some(kind) = object.as_deref().and_then(NativeObject::kind) {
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
                            let written = object
                                .and_then(NativeObject::case)
                                .map_or(Ok(()), |case| bind.write_null(case));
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

    /// Makes a new heap resident (P172: the heap passes from its maker to the service point,
    /// then to its one placer): it enters the residency set, which is committed, and its
    /// [`HeapCreator`] is given.
    pub fn make_resident(
        &mut self,
        device: &BridgeDevice,
        heap: NewHeap,
    ) -> Result<HeapCreator, BridgeError> {
        self.check(device)?;
        if heap.anchor_device() != device.id().tag() {
            return Err(BridgeError::WrongDevice);
        }
        let allocation: &ProtocolObject<dyn MTLAllocation> =
            ProtocolObject::from_ref(&*heap.heap.0);
        self.residency.0.addAllocation(allocation);
        self.residency.0.commit();
        Ok(HeapCreator {
            heap: heap.heap,
            anchor: heap.anchor,
            desc: heap.desc,
            home: heap.home,
        })
    }

    /// Gives a heap back, once no resource is placed in it any more (P82): it leaves the
    /// residency set, then its last count falls. Refused, the heap given back to the caller,
    /// while a resource placed in it lives or its anchor's epoch is not reached.
    pub fn release_heap(
        &mut self,
        device: &BridgeDevice,
        heap: HeapCreator,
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
            Ok(_) => {
                let allocation: &ProtocolObject<dyn MTLAllocation> =
                    ProtocolObject::from_ref(&*heap.heap.0);
                self.residency.0.removeAllocation(allocation);
                self.residency.0.commit();
                drop(heap);
                device.object_counts().give(ObjectKind::Heap);
                Ok(())
            }
            Err(refusal) => Err((refusal, heap)),
        }
    }
}

impl Drop for ServicePoint {
    /// The heaps back and not given back yet may still be read by the GPU: they are kept until
    /// the end of the process (P4, P182).
    fn drop(&mut self) {
        for returning in &self.returning {
            keep_forever(&returning.heap.heap.0);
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

impl NewHeap {
    fn anchor_device(&self) -> crate::device::DeviceTag {
        self.anchor.device()
    }
}
