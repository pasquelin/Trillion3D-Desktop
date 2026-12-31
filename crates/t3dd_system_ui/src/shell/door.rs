//! What closes from any thread a box of the system that holds its own, a menu, an alert or a box of
//! files: the one open now, and the one asked to close before it opened, which then never shows.

use std::collections::VecDeque;
use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;

/// Fixed (structure): how many boxes closed before they opened are remembered. Two at most wait at once
/// for one thread, a menu of the right click and that of the application; the oldest are long gone.
const CLOSED_KEPT: usize = 8;

/// What closes the box open, from any thread, without waiting for it.
type Closes = Box<dyn Fn() + Send>;

#[derive(Default)]
struct Held {
    open: Option<(u64, Closes)>,
    /// The requests closed while they were not the one open, the last ones: several may wait to open, and
    /// threads close them in any order.
    closed: VecDeque<u64>,
}

/// The box open now, shared by the thread that opens it and by those that close it.
#[derive(Default)]
pub(crate) struct ModalDoor(Mutex<Held>);

impl ModalDoor {
    /// Closes the box of `request` if it is the one open; else it does not open any more.
    pub(crate) fn close(&self, request: u64) {
        let mut held = self.0.locked();
        match &held.open {
            Some((open, closes)) if *open == request => closes(),
            _ => {
                if held.closed.len() == CLOSED_KEPT {
                    held.closed.pop_front();
                }
                held.closed.push_back(request);
            }
        }
    }

    /// The box of `request` is about to open, and `closes` closes it from now on: whether it may,
    /// nobody having closed it meanwhile.
    pub(super) fn opens(&self, request: u64, closes: Closes) -> bool {
        let mut held = self.0.locked();
        if held.closed.contains(&request) {
            return false;
        }
        held.open = Some((request, closes));
        true
    }

    /// The box open is closed: nothing closes it any more.
    pub(super) fn shut(&self) {
        self.0.locked().open = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// The door, what closes a menu, and how many times it was called.
    fn door() -> (ModalDoor, Arc<AtomicU32>, impl Fn() -> Closes) {
        let count = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&count);
        let closes = move || -> Closes {
            let counted = Arc::clone(&counted);
            Box::new(move || {
                counted.fetch_add(1, Ordering::Relaxed);
            })
        };
        (ModalDoor::default(), count, closes)
    }

    #[test]
    fn the_menu_open_alone_is_closed() {
        let (door, count, closes) = door();
        assert!(door.opens(2, closes()));
        door.close(1);
        assert_eq!(count.load(Ordering::Relaxed), 0, "another menu");
        door.close(2);
        assert_eq!(count.load(Ordering::Relaxed), 1);
        door.shut();
        door.close(2);
        assert_eq!(count.load(Ordering::Relaxed), 1, "closed already");
    }

    /// A command closes a menu between the turn that takes it and the call that shows it: shown all the
    /// same, nothing would close it any more. Fault seen failing: the highest one alone remembered.
    #[test]
    fn a_menu_closed_before_it_opens_never_shows() {
        let (door, count, closes) = door();
        door.close(1);
        assert!(!door.opens(1, closes()));
        assert!(door.opens(2, closes()), "the next one opens");
        door.shut();
        door.close(4);
        door.close(3);
        assert!(!door.opens(3, closes()), "each of them is remembered");
        assert!(!door.opens(4, closes()), "a late closing of the one before");
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }
}
