//! The objects Metal gives to be released later (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/007-gpu-soumission-fil-de-veille-attent.md` §3.11; P181 of the audit).
//!
//! By the rules of memory of Objective-C, the caller owns only what a method of the families
//! `alloc`, `new`, `copy`, `mutableCopy` and `init` gives; any other object may be put in the
//! thread's pool of objects to release later, and on a thread Cocoa did not make, without a pool,
//! such objects pile up. Metal gives its command buffers of Metal 3 and every encoder that way.
//!
//! **One pool per call of a function of the boundary** ([`per_call`]), never one per native call:
//! a call (opening a batch, a submission, a presentation, the opening of a device, the list of
//! the adapters) runs on one thread from its start to its end, so one pool around it covers every
//! encoder and command buffer it makes. The commands of a batch (F16) take one pool only where a
//! command makes an encoder, so at most one per pass and nothing per command, until the encoding
//! of a block (F16 `encode(block)`) takes one per block (§3.11). Every object the boundary keeps
//! comes back as a `Retained` from `objc2` before the pool closes: nothing given to be released
//! later lives past the call. A batch moves between threads between two calls, so no pool can
//! span it.
//!
//! **What it costs**: one push and one pop of the thread's pool per call, or per pass made by a
//! command, two calls to the runtime of Objective-C; no allocation once the thread's first page is
//! made ([`prime_page`], called by the priming of each worker, `crate::prime_this_thread`). That
//! the runtime keeps that page once its pool is popped is read in its open source code (`objc4`,
//! `runtime/NSObject.mm`), not a contract.

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::NSObject;

/// Runs `call`, one call of a function of the boundary, inside its own pool of objects to release
/// later (P181): what Metal gives that way during the call is released when it returns.
#[inline]
pub(crate) fn per_call<R>(call: impl FnOnce() -> R) -> R {
    autoreleasepool(|_| call())
}

/// Makes the first page of the calling thread's pool of objects to release later, which the
/// runtime allocates at the first object put in a pool: one object goes through a pool that is
/// popped at once. Off the image, once per thread.
pub(crate) fn prime_page() {
    // The pointer is let go at once, never read: the object is released when the pool closes.
    per_call(|| {
        let _ = Retained::autorelease_ptr(NSObject::new());
    });
}
