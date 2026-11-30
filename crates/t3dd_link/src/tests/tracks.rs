//! A source of the link holds no place in the windows of duplicates of a track: its origin never
//! sends an action again, so that the link marks the end of no source on any track. A program
//! that fears to send a call twice has the key of request.

use t3dd_command::CallOrigin;

#[test]
fn a_link_source_never_holds_a_window_of_duplicates() {
    // The day the origin of the link may send again, its sources hold places in the windows of
    // the tracks, and the link marks their end when it forgets them.
    assert!(!CallOrigin::Link.may_resend());
}
