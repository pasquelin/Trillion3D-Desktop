//! The dedicated threads of the tests, written once for the tests of the crate and for the tests
//! beside it, each of which brings this file in: their spec, and bodies that wait for a fact,
//! within the bound of a wait of the tests. The names come from the module that brings it in.

use std::sync::mpsc;

use super::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, until,
};

/// The body of a dedicated thread of the tests.
pub type Body = Box<dyn FnOnce(&DedicatedContext) + Send>;

/// The spec of a dedicated thread of the tests named `name`: a thread of service, which sleeps.
pub fn spec(name: &'static str) -> DedicatedSpec {
    DedicatedSpec {
        name,
        role: DedicatedRole::Service,
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    }
}

/// A body that returns once asked to stop, or past the bound of a wait of the tests.
pub fn until_asked() -> Body {
    Box::new(|context| {
        let _ = until(|| context.should_stop());
    })
}

/// A body that returns only once `release` is dropped, asked to stop or not.
pub fn until_released() -> (mpsc::Sender<()>, Body) {
    let (release, released) = mpsc::channel::<()>();
    let body: Body = Box::new(move |_context| {
        let _ = released.recv();
    });
    (release, body)
}

/// Whether `thread` ended within the bound of a wait of the tests.
pub fn ended(thread: &DedicatedThread) -> bool {
    until(|| thread.is_finished())
}
