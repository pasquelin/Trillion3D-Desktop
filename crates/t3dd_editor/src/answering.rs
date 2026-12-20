//! A thread that answers the loop once: the one way the editor starts one, so that the loop always
//! learns its end, an answer or a panic that gave none.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Wakes the loop with `wake` as it is dropped: at the end of the body of a thread, a panic
/// included.
struct WakeAtEnd<W: FnMut()>(W);

impl<W: FnMut()> Drop for WakeAtEnd<W> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Starts the thread `name`, which answers once with what `work` gives, then wakes the loop with
/// `wake`; a panic of `work` wakes it too, and its end is then read ([`answer_of`]). The thread is
/// never joined: its answer is the last thing it does but the wake.
pub(crate) fn start<T: Send + 'static>(
    name: &str,
    wake: impl FnMut() + Send + 'static,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<Receiver<T>> {
    let (answer, answered) = channel();
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            // Woken after the way of the answer is let go (dropped in the reverse order of their
            // making), so that the loop reads the end of a thread that panicked.
            let _woken = WakeAtEnd(wake);
            let answer = answer;
            let _ = answer.send(work());
        })?;
    Ok(answered)
}

/// What came of a thread that answers on `answered`: its answer; `Err` when it ended without one
/// (a panic), the way gone; none while it works.
pub(crate) fn answer_of<T>(answered: &Receiver<T>) -> Option<Result<T, ()>> {
    match answered.try_recv() {
        Ok(answer) => Some(Ok(answer)),
        Err(TryRecvError::Disconnected) => Some(Err(())),
        Err(TryRecvError::Empty) => None,
    }
}

/// What came of the thread waited for in `slot` ([`answer_of`]), with what `slot` holds besides:
/// `slot` then emptied, an end without an answer too, so that the next thread can be started.
pub(crate) fn taken<T, U>(slot: &mut Option<(Receiver<T>, U)>) -> Option<(Result<T, ()>, U)> {
    let answer = answer_of(&slot.as_ref()?.0)?;
    slot.take().map(|(_, held)| (answer, held))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thread that panics before its answer, as the reader of a project or the maker of a world
    /// may, wakes the loop once its way is gone: its end is read at that wake, and the slot is
    /// free for the next. Faults caught: no wake on a panic, or a wake before the way is let go,
    /// and a slot held for ever.
    #[test]
    fn a_thread_that_panics_before_its_answer_wakes_the_loop_with_its_end() {
        let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
        let (woken, wakes) = channel();
        let wake = move || {
            let _ = woken.send(());
        };
        let started = start("answering-test", wake, || -> u32 {
            panic!("the thread of the test panics before its answer");
        });
        let Ok(answered) = started else {
            panic!("the thread of the test starts");
        };
        let mut slot = Some((answered, "the launch"));
        assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
        assert_eq!(taken(&mut slot), Some((Err(()), "the launch")));
        assert!(slot.is_none(), "the next ask finds the slot free");
    }

    /// A thread at work leaves its slot held; its answer, once given, is there at the wake and
    /// empties the slot. Fault caught: a wake before the answer, never read.
    #[test]
    fn an_answer_is_read_at_the_wake_of_its_thread() {
        let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
        let (woken, wakes) = channel();
        let (go, gone) = channel::<()>();
        let wake = move || {
            let _ = woken.send(());
        };
        let started = start("answering-test", wake, move || {
            let _ = gone.recv();
            7_u32
        });
        let Ok(answered) = started else {
            panic!("the thread of the test starts");
        };
        let mut slot = Some((answered, ()));
        assert_eq!(taken(&mut slot), None, "a thread at work");
        assert!(slot.is_some());
        assert!(go.send(()).is_ok());
        assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
        assert_eq!(taken(&mut slot), Some((Ok(7), ())));
        assert!(slot.is_none());
    }
}
