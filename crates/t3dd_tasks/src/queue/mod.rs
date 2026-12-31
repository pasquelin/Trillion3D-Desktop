//! The queues of the scheduler (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md §3.5, §3.6): the four bands of
//! priority shared by every queue, the reference of a task that fits in one atomic word,
//! the fixed queue of each participant that others steal from, the masks that tell an
//! empty band without walking the queues, and the global queues of each band. Nothing here
//! grows once made, nothing takes a lock, nothing is `unsafe`.

mod band;
mod global;
mod mask;
mod steal;
mod task_ref;

pub use band::Band;
pub(crate) use global::{GlobalQueues, Shelf};
pub(crate) use mask::{ParticipantMask, Within};
pub(crate) use steal::{StealQueue, Stolen};
pub(crate) use task_ref::{
    HALF_WORD, NODE_BITS, SLOT_BITS, START_SHIFT, TOKEN_GENERATION_MASK, TOKEN_PLACE_MASK, TaskRef,
    Token,
};
