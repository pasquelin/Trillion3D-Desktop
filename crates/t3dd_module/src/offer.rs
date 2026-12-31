//! A value passed from a module required to the module that requires it: an offer
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7, §4). The module that offers declares it (`offers`), its
//! preparation makes it (`PrepareContext::offer`); the module that takes it declares it
//! (`takes`), its preparation takes it (`PrepareContext::take_offer`) and receives a lease.
//!
//! At each instant the value has one owner: the preparation that offers it, then its context,
//! then its place — held by the host from the outcome of that preparation —, then the lease,
//! then its place again. Dropping the lease puts the value back in its place, wherever the
//! lease is dropped: in a `stop`, in an abandon, in the unwinding of a panic, at the end of a
//! thread of the module. There is no call to give back, so none to forget. When the module
//! that offers stops, the host lets its place go: a lease still out puts its value back in the
//! orphan place, and both fall with the lease.
//!
//! The place is a queue of one, without a lock. Offering costs a box and an `Arc`, in a
//! preparation; taking, one pop; giving back, one push, the rise of a weak hold, one atomic
//! or, and a wake only when the word of demand was empty. Nothing on a step, nothing on a
//! service lot.

use core::any::Any;
use core::cell::Cell;
use core::marker::PhantomData;
use std::num::NonZeroUsize;
use std::sync::{Arc, Weak};

use t3dd_collections::BoundedQueue;

use crate::host::ModuleBoard;

/// The value of an offer, as it passes from owner to owner.
pub(crate) type OfferValue = Box<dyn Any + Send>;

/// Where the value of one offer of one life of a module rests while no lease holds it.
pub(crate) struct OfferPlace {
    /// The value, when it is home: a queue of one.
    value: BoundedQueue<OfferValue>,
    /// The board of the host, told when the value comes back: the host may be waiting for it.
    board: Weak<ModuleBoard>,
}

impl OfferPlace {
    /// A place holding `value`, telling `board` when it comes back.
    pub(crate) fn holding(value: OfferValue, board: Weak<ModuleBoard>) -> Arc<Self> {
        let place = Self {
            value: BoundedQueue::new(NonZeroUsize::MIN),
            board,
        };
        // A new queue of one place takes its one value.
        let _ = place.value.push(value);
        Arc::new(place)
    }

    /// Whether the value is home.
    pub(crate) fn is_home(&self) -> bool {
        !self.value.is_empty()
    }

    /// Takes the value out, as a lease named `name`: `None` when a lease already holds it.
    pub(crate) fn lease(self: &Arc<Self>, name: &'static str) -> Option<OfferLease> {
        let value = self.value.pop()?;
        Some(OfferLease {
            name,
            value,
            place: Arc::clone(self),
            not_shared: PhantomData,
        })
    }
}

/// The value of an offer, lent to the module that took it until the lease drops. `Send`, not
/// `Sync`, not `Clone`: one owner at a time. The module converts the value once
/// (`downcast_mut`) and keeps the reference; dropping the lease puts the value back.
pub struct OfferLease {
    name: &'static str,
    /// The value, moved back to its place by the drop.
    value: OfferValue,
    place: Arc<OfferPlace>,
    /// Takes `Sync` away, and nothing else.
    not_shared: PhantomData<Cell<()>>,
}

impl OfferLease {
    /// The name of the offer.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The value: convert it once (`downcast_mut`), and keep the reference.
    pub fn value_mut(&mut self) -> &mut (dyn Any + Send) {
        &mut *self.value
    }
}

impl Drop for OfferLease {
    fn drop(&mut self) {
        // A box of nothing takes its place in the lease: it allocates nothing.
        let value = core::mem::replace(&mut self.value, Box::new(()));
        // The place held nothing while the lease did: the push never fails.
        let _ = self.place.value.push(value);
        // The flag of work wakes the conductor only when the word of demand was empty; any bit
        // up already, the conductor has the lot that serves it coming.
        if let Some(board) = self.place.board.upgrade() {
            board.wake();
        }
    }
}

impl core::fmt::Debug for OfferLease {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OfferLease")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
