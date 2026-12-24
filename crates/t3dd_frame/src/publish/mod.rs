//! Publication by step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9): the lanes of a frame slot, the 64-byte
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
//! - **The channels of the modules**: a system of the phase `publish` writes a channel through
//!   `ChannelOut`, one case per block of its query and a head case, reserved at its plan; node 10
//!   hands the cases over to the slot without a copy, in two families of lanes per channel, and
//!   moves the cursor of the channels, which `PublishSince` reads.

mod channel;
mod channel_out;
mod channel_reserve;
mod consumer;
mod join_room;
mod lanes;
mod node;
mod pieces;
mod record;
mod registry;
mod saturation;
mod sets;
mod settings_copy;
mod since;

pub use channel::{ChannelRank, PublishChannel, SlotChannels, StepLanes};
pub(crate) use channel_out::ChannelHost;
pub use channel_out::{ChannelFill, ChannelOut, ChannelRemovals, ChannelValue};
pub use consumer::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, FeedReport,
    KeptSlots, SlotConsumer, SlotFeed, TakenSlot, TakenSlots, TakenStep,
};
pub(crate) use consumer::{FeedEntry, FeedSource, NotTaken, Package, Taking};
pub(crate) use join_room::{
    PublicationRoom, RoomPool, fit_from, give_room_back, hold_in, lend_pool, take_back_pool,
    trim_pool,
};
#[cfg(test)]
pub(crate) use lanes::LaneReserve;
pub(crate) use lanes::TrimShare;
pub(crate) use lanes::{FAMILIES, FamilyShape, KeptLanes, Reserved, TrimBytes};
pub(crate) use lanes::{FreeTask, GoneLanes, WindowBytes};
pub use lanes::{Lanes, PublishedStep, PublishedSteps, SegmentEnds, SlotPublication};
pub(crate) use node::{Publication, PublishCursor, PublishFeed, PublishReserves, say_cases_short};
pub use record::{
    TRANSFORM_RECORD_ALIGN, TRANSFORM_RECORD_BYTES, TransformRecord, flags, split_position,
};
pub use registry::ChannelRegistry;
pub(crate) use registry::type_mismatch_of_rank;
pub use saturation::copy_saturation_threads;
pub use sets::{CpuInterpolated, DISPLAY_SET_TYPES, LatePresented};
pub use settings_copy::{CopyRefused, SettingsExtraction, SlotSettings};
pub use since::PublishSince;

/// The codes of the domain `frame` that the publication of the steps gives.
pub mod codes {
    t3dd_base::error_codes! {
        /// A graph of steps is compiled with fewer cases of publication than the places of the
        /// participants of its scheduler: its publication runs in fewer parts. Information,
        /// said once in the journal.
        pub PUBLISH_CASES_SHORT = "frame.publish_cases_short";
        /// A world without the placement or the display sets: its graph of steps holds no
        /// publication. Information, said once in the journal at the assembly.
        pub PUBLISH_ABSENT = "frame.publish_absent";
        /// A world that publishes holds no copy of `frame.publish`, a fault of its
        /// construction: its first step fails, never published under a value made up.
        pub PUBLISH_SETTINGS_MISSING = "frame.publish_settings_missing";
        /// Every rank of the registry of the channels is taken (`frame.channels.max`), or a
        /// consumer wants more channels than `frame.consumers.max_channels`, or a channel its
        /// reserve has no room for: the declaration, or the inscription, is refused.
        pub CHANNELS_FULL = "frame.channels_full";
        /// A channel declared again under its name with another type, or the lanes a consumer
        /// gives for a channel not of the type it is declared with.
        pub CHANNEL_TYPE_MISMATCH = "frame.channel_type_mismatch";
        /// A consumer of another key already takes the same family of lanes on a track it
        /// follows, or the same channel: its inscription is refused, the key that holds the
        /// taking named.
        pub CONSUMER_CONFLICT = "frame.consumer_conflict";
        /// The stage holds `frame.consumers.max_per_stage` consumers already, or every place of a
        /// consumer is held: the inscription is refused.
        pub CONSUMERS_FULL = "frame.consumers_full";
        /// A system writes a channel (`ChannelOut`, `PublishSince`) in a graph without the
        /// publication of its world or without the board of the outputs
        /// (`StepTemplate::with_channels`): it rests, and never runs. Information, said once per
        /// graph in the journal; built without any host (outside the template of a step), once per
        /// building of a system, a repeat after a second building of the same system noted and
        /// not treated (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 24 (c)).
        pub CHANNEL_OUT_IDLE = "frame.channel_out_idle";
    }
}
