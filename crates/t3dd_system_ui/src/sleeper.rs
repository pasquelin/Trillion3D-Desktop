//! A thread that waits for the desktop, and what wakes it from another one.

use core::sync::atomic::{Ordering, fence};
use core::task::Waker;

use arc_swap::ArcSwapOption;

/// What wakes a thread that sleeps on the answers of the desktop.
#[derive(Debug, Default)]
pub(crate) struct Sleeper {
    waker: ArcSwapOption<Waker>,
}

impl Sleeper {
    /// Wakes the thread, which then reads what was written before this call.
    pub(crate) fn wake(&self) {
        fence(Ordering::SeqCst);
        if let Some(waker) = self.waker.swap(None) {
            waker.wake_by_ref();
        }
    }

    /// What `work` ends with; none once `over`, which is read again after each [`Self::wake`].
    #[cfg(target_os = "linux")]
    pub(crate) async fn unless<T>(
        &self,
        over: impl Fn() -> bool,
        work: impl Future<Output = T>,
    ) -> Option<T> {
        use core::task::Poll;
        use std::sync::Arc;

        let mut work = core::pin::pin!(work);
        core::future::poll_fn(|context| {
            self.waker.store(Some(Arc::new(context.waker().clone())));
            fence(Ordering::SeqCst);
            if over() {
                return Poll::Ready(None);
            }
            work.as_mut().poll(context).map(Some)
        })
        .await
    }
}

/// What `work` ends with, polled on this thread, which sleeps meanwhile; none once `within` passed.
#[cfg(target_os = "linux")]
pub(crate) fn ended_within<T>(
    within: core::time::Duration,
    work: impl Future<Output = T>,
) -> Option<T> {
    use core::task::{Context, Poll};
    use std::sync::Arc;
    use std::task::Wake;
    use std::thread::{Thread, current, park_timeout};
    use std::time::Instant;

    /// Wakes the thread that polls.
    struct Unparks(Thread);

    impl Wake for Unparks {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(Unparks(current())));
    let mut context = Context::from_waker(&waker);
    let mut work = core::pin::pin!(work);
    let began = Instant::now();
    loop {
        if let Poll::Ready(ended) = work.as_mut().poll(&mut context) {
            return Some(ended);
        }
        // Woken before its time, it polls again.
        park_timeout(
            within
                .checked_sub(began.elapsed())
                .filter(|left| !left.is_zero())?,
        );
    }
}
