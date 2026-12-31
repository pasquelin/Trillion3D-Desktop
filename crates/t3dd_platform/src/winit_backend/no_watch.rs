//! The systems whose loop says all the engine reads of its windows: nothing more to hear.

use std::sync::Arc;

use super::{ProxyWaker, Windows};
use crate::backend::PlatformEvent;

/// What the loop does not say of the windows: nothing here.
pub(super) struct SystemWatch;

impl SystemWatch {
    pub(super) fn new(_waker: Arc<ProxyWaker>) -> Self {
        Self
    }

    pub(super) fn follow(&mut self, _windows: &Windows) {}

    pub(super) fn stacked(&mut self, _windows: &Windows, _front: bool) {}

    pub(super) fn next(
        &mut self,
        _windows: &mut Windows,
        _front: bool,
        _follows: impl Fn() -> bool,
    ) -> Option<PlatformEvent<'static>> {
        None
    }
}
