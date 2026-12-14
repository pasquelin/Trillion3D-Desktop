//! The four logical queues of a device, said alike by the layer, which folds them on its native
//! queues, and by the boundaries, which judge the declared accesses of a submission by them.

/// A logical queue.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QueueRole {
    /// Graphics, compute and copies.
    Main,
    /// Asynchronous compute.
    Compute,
    /// Transfers.
    Copy,
    /// Compute in the background, at low priority.
    Background,
}

t3dd_base::define_choice_table!(QueueRole {
    Main,
    Compute,
    Copy,
    Background
} read byte);

crate::tape_word!(pub QueueRole, read pub);

impl QueueRole {
    /// Fixed (structure): the logical queues of the model.
    pub const COUNT: usize = QueueRole::ALL.len();

    /// The text form, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Compute => "compute",
            Self::Copy => "copy",
            Self::Background => "background",
        }
    }
}
