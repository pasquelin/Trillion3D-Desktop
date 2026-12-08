//! The run of a test body on a thread of its own under a bound of time, for the commons of the
//! lots (`l3_common`, `l4_common`, and `l5_common/bound.rs` by its path), each of which gives its
//! own bound: the one of `t3dd_base::test_support`.

pub use t3dd_base::test_support::within_limit;
