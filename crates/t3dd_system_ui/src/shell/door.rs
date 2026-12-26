//! What closes from any thread a box of the system that holds its own, a menu, an alert or a box of
//! files: the one open now, and the one asked to close before it opened, which then never shows.

use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;

/// What closes the box open, from any thread, without waiting for it.
type Closes = Box<dyn Fn() + Send>;

#[derive(Default)]
struct Held {
    open: Option<(u64, Closes)>,
    /// The highest request closed while it was not the one open: two threads may close two of them in
    /// the other order. The numbers only grow in the life of a module, nor is this kept longer.
    closed: Option<u64>,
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
            _ => held.closed = held.closed.max(Some(request)),
        }
    }

    /// The box of `request` is about to open, and `closes` closes it from now on: whether it may,
    /// nobody having closed it meanwhile.
    pub(super) fn opens(&self, request: u64, closes: Closes) -> bool {
        let mut held = self.0.locked();
        if held.closed == Some(request) {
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
    /// same, nothing would close it any more.
    #[test]
    fn a_menu_closed_before_it_opens_never_shows() {
        let (door, count, closes) = door();
        door.close(1);
        assert!(!door.opens(1, closes()));
        assert!(door.opens(2, closes()), "the next one opens");
        door.shut();
        door.close(4);
        door.close(3);
        assert!(!door.opens(4, closes()), "a late closing of the one before");
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }
}
