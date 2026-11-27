//! The residency set of a device and the service point that alone changes it
//! (`docs/design/gpu.md` §3.7, §3.8, §3.12; P27, P29, P82 of the audit; the mark P175 of the
//! `unsafe` of structure).
//!
//! **One** residency set per device holds the heaps and the resources of their own allocation;
//! it is set on every queue once, at the opening. Its methods are not safe between threads
//! (A13): it is owned by the [`ServicePoint`], which one thread holds and which changes it only
//! in its own calls (`&mut self`). The service point is also the one caller that gives objects
//! back: [`ServicePoint::release`] takes an object out of the residency set before its last count
//! falls.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLAllocation, MTLDevice, MTLResidencySet, MTLResidencySetDescriptor};

use crate::BridgeError;
use crate::device::{BridgeDevice, DeviceId};
use crate::epoch::{ServiceBusy, ServiceReport};
use crate::memory::{self, HeapCreator, NativeObject, NewHeap};
use crate::table::{NativeSlot, NotYet, ReleaseRefusal, ReleaseStep};

/// The residency set of a device (P175).
#[derive(Debug)]
pub(crate) struct ResidencyKeeper(pub(crate) Retained<ProtocolObject<dyn MTLResidencySet>>);

// SAFETY: P175 — "the methods of a residency set are not safe between threads" (A13, read): the
// set moves once, from the opening to the thread of the service point, and is changed only by the
// service point, through `&mut self`, so by one thread at a time; it is never shared by
// reference, so no `Sync`. The queues it is set on hold their own count of it.
unsafe impl Send for ResidencyKeeper {}

impl ResidencyKeeper {
    /// The residency set of `device`, empty.
    pub(crate) fn new(device: &ProtocolObject<dyn MTLDevice>) -> Result<Self, BridgeError> {
        let descriptor = MTLResidencySetDescriptor::new();
        // The error Metal gives on a refusal is to be released later: its own pool.
        objc2::rc::autoreleasepool(|_| {
            device
                .newResidencySetWithDescriptor_error(&descriptor)
                .map(Self)
                .map_err(|_| BridgeError::NativeRefused)
        })
    }
}

/// The service point of a device: it advances the epochs, makes resident what was created,
/// frees the readback slots given up, and gives back what was retired. One thread holds it;
/// `Send`, not `Sync`.
#[derive(Debug)]
pub struct ServicePoint {
    device: DeviceId,
    residency: ResidencyKeeper,
}

impl ServicePoint {
    pub(crate) fn new(device: DeviceId, residency: ResidencyKeeper) -> Self {
        Self { device, residency }
    }

    fn check(&self, device: &BridgeDevice) -> Result<(), BridgeError> {
        if device.id() == self.device {
            Ok(())
        } else {
            Err(BridgeError::WrongDevice)
        }
    }

    /// One service point (§3.12 point 3, §3.13 transition 5): advances the epochs, frees the
    /// readback slots given up whose writer is done, and puts into the residency set the
    /// resources of their own allocation published since the last call, then commits it.
    ///
    /// Cost: the epochs' service (a read per queue of its event), one read per readback slot,
    /// and per resource published one message to the set, plus one commit if any.
    pub fn service(&mut self, device: &BridgeDevice) -> Result<ServiceReport, ServiceError> {
        self.check(device).map_err(ServiceError::Refused)?;
        let report = device
            .epochs()
            .service(device)
            .map_err(ServiceError::Busy)?;
        device.readback_slots().reclaim(device);
        let table = device.table();
        let set = &self.residency.0;
        let published = table.take_published();
        if !published.is_empty() {
            table.walk(published, &mut |rank| {
                table.with_object(rank, |object| {
                    if let Some(allocation) = object.and_then(NativeObject::own_allocation) {
                        set.addAllocation(allocation);
                    }
                });
            });
            set.commit();
            // Only once the set is committed may a batch name what was added.
            table.walk(published, &mut |rank| table.mark_ready(rank));
        }
        Ok(report)
    }

    /// Tries to give back the object of `slot` (F11 `release`, P27): refused, with nothing
    /// freed, until the epoch of its retirement is closed and reached and no object names it. A
    /// view goes in two steps: its case first holds the empty descriptor, written here, and the
    /// epoch read just after that write is noted; the view goes once `K` reached that epoch
    /// (§3.12 point 6). An object of its own allocation leaves the residency set before its last
    /// count falls, here.
    pub fn release(
        &mut self,
        device: &BridgeDevice,
        slot: NativeSlot,
    ) -> Result<(), ReleaseRefusal> {
        self.check(device).map_err(ReleaseRefusal::Refused)?;
        let table = device.table();
        let epochs = device.epochs();
        let bind = device.bind_table();
        let set = &self.residency.0;
        let mut removed = false;
        let reached = |point: u64| epochs.reached() >= point;
        let step = table.release(slot, &reached, &mut |_, object| {
            if let Some(allocation) = object.as_deref().and_then(NativeObject::own_allocation) {
                set.removeAllocation(allocation);
                removed = true;
            }
            memory::give_back(object, bind);
        });
        if removed {
            set.commit();
        }
        match step? {
            ReleaseStep::Freed => Ok(()),
            ReleaseStep::WriteNull => {
                if let Some(case) =
                    table.with_object(slot.rank(), |object| object.and_then(NativeObject::case))
                {
                    bind.write_null(case);
                }
                // The epoch read after the write of the empty descriptor: every batch submitted
                // before the write opened its guard in this epoch or before.
                table
                    .null_written(slot, epochs.current())
                    .map_err(ReleaseRefusal::Refused)?;
                Err(ReleaseRefusal::NotYet(NotYet::NullPoint))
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
                Ok(())
            }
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
    Busy(ServiceBusy),
}

impl NewHeap {
    fn anchor_device(&self) -> crate::device::DeviceTag {
        self.anchor.device()
    }
}
