//! The run of a test body on a thread of its own under the bound of a test
//! (`t3dd_base::test_support::within_limit`, which holds `TEST_RUN_LIMIT`), named `within` once
//! for every test program of the crate: the commons of the lots (`l3_common`, `l4_common`)
//! re-export it, and `l5_common/bound.rs` takes it by its path.

pub use t3dd_base::test_support::within_limit as within;
