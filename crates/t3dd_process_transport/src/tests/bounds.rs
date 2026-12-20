//! The bounds of the settings, written once (`001-socle-du-moteur-et-reglages/amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md`, point 14).

use crate::{
    CALL_WAIT_MS_LEAST, CALL_WAIT_MS_MOST, ERROR_TAIL_BYTES_LEAST, ERROR_TAIL_BYTES_MOST,
    EVENT_LINE_BYTES_LEAST, EVENT_LINE_BYTES_MOST, LONGEST_CALL_WAIT, QUEUE_CAPACITY_LEAST,
    QUEUE_CAPACITY_MOST, STOPPED_LOOK_MS_LEAST, STOPPED_LOOK_MS_MOST,
};

#[test]
fn the_bounds_are_written_once() {
    assert_eq!(
        u128::from(CALL_WAIT_MS_MOST),
        LONGEST_CALL_WAIT.as_millis(),
        "the upper bound of the deadline is the longest wait of any call"
    );
    const {
        assert!(CALL_WAIT_MS_LEAST < CALL_WAIT_MS_MOST);
        assert!(QUEUE_CAPACITY_LEAST < QUEUE_CAPACITY_MOST);
        assert!(ERROR_TAIL_BYTES_LEAST < ERROR_TAIL_BYTES_MOST);
        assert!(EVENT_LINE_BYTES_LEAST < EVENT_LINE_BYTES_MOST);
        assert!(STOPPED_LOOK_MS_LEAST < STOPPED_LOOK_MS_MOST);
    }
}
