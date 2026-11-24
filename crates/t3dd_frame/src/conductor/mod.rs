//! The conductor: its cycle, its waiters and their precision, the handle that wakes it,
//! the completion port and its end-of-run hooks, the lots it launches and their
//! back-pressure, the track hook, the lockstep cycle, the output stages and their load,
//! and the mode driven by a host, which never waits.
//!
//! Written by the lot frame-L2.
