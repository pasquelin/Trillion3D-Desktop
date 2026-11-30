//! Publication by step (`docs/design/frame.md` §3.9): the lanes of a frame slot, the 64-byte
//! record of a transform, the typed channels of the modules, and the copy, at extraction, of
//! the sets of settings the preparation of the render reads.
//!
//! - **What a step publishes**: one record of 64 bytes per entity whose global placement, or
//!   whose membership of a display set, changed in the step; nothing for an entity at rest.
//!   The records of a block of the world go in a case of its own, the cases become the lanes of
//!   the slot in the order of the blocks: the same order at each run, whatever the workers.
//! - **Two families of lanes**: every entity changed (what the graphics card reads), and the
//!   entities of the display sets (what the processor reads), so that the processor's cost
//!   follows those sets and never the world.
//! - **Both kinds of memory**: a lane is a buffer the slot owns. Where the processor and the
//!   graphics card share their memory, the buffers are those the card sees (the graphics
//!   layer allocates them) and nothing is copied; where the card has its own, the lanes are
//!   copied once per step, never per image, by the preparation of the render. Nothing here
//!   supposes either.
//! - **Settings at extraction**: the sets the preparation of the render declares are copied
//!   into the slot when their version advanced, and only then.

mod channel;
mod lanes;
mod node;
mod record;
mod saturation;
mod sets;
mod settings_copy;

pub use channel::{ChannelDecls, ChannelsFull, PublishChannel, SlotChannels};
pub use lanes::{Lanes, PublishedStep, PublishedSteps, SegmentEnds, SlotPublication};
pub(crate) use node::{Publication, PublishFeed, say_cases_short};
pub use record::{
    TRANSFORM_RECORD_ALIGN, TRANSFORM_RECORD_BYTES, TransformRecord, flags, split_position,
};
pub use saturation::copy_saturation_threads;
pub use sets::{CpuInterpolated, DISPLAY_SET_TYPES, LatePresented};
pub use settings_copy::{CopyRefused, SettingsExtraction, SlotSettings};

/// The codes of the domain `frame` that the publication of the steps gives.
pub mod codes {
    t3dd_base::error_code!(
        /// A graph of steps is compiled with fewer cases of publication than the places of the
        /// participants of its scheduler: its publication runs in fewer parts. Information,
        /// said once in the journal.
        pub PUBLISH_CASES_SHORT = "frame.publish_cases_short"
    );
    t3dd_base::error_code!(
        /// A world without the placement or the display sets: its graph of steps holds no
        /// publication. Information, said once in the journal at the assembly.
        pub PUBLISH_ABSENT = "frame.publish_absent"
    );
    t3dd_base::error_code!(
        /// A world that publishes holds no copy of `frame.publish`, a fault of its
        /// construction: its first step fails, never published under a value made up.
        pub PUBLISH_SETTINGS_MISSING = "frame.publish_settings_missing"
    );
}
