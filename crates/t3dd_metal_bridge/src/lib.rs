//! The boundary between the engine and Metal: the one place where the engine calls the
//! graphics API of the Apple systems and their presentation layer.
//!
//! Work package P2. Design: `docs/design/gpu.md` (§10 and its appendix, the audit of each
//! native call; §14, lots `metal-pont-L1` and `metal-pont-L2`).
//!
//! A boundary crate wraps a library that is not Rust and offers a safe interface over it; no
//! logic of the engine lives here, and the crate uses no crate of the engine. Its one user is
//! the Metal backend of the engine, `t3dd_gpu_metal`, which stays in safe Rust.
//!
//! What the crate holds, and how it is held:
//!
//! - it owns every native object it creates; none leaves it, the caller only handles slots
//!   (rank, generation and device tag), and releasing a slot is the only way to free one;
//! - an object is given back to the system only once every queue has passed the value at
//!   which it may have been seen, and once no batch being encoded may still name it (the
//!   epochs and the retire counter);
//! - a readback slot is read only through a borrow that its writer's completion allows;
//! - a submission consumes its batch: a batch is submitted once, on the device it was opened
//!   on.
//!
//! Every public function is safe. Each precondition of a native call is held by a type, by
//! ownership, or by a check of this crate, as the audit of the design writes it; what the
//! audit says is not held, or not verified, is written as such on the function.
//!
//! The code exists only on the Apple systems that have Metal; on every other system the
//! crate is empty.
