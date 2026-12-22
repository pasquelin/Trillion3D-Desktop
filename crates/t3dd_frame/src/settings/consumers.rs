//! The settings of the consumers of the slots and of the channels of the modules
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 55 point 9): how many consumers a stage holds, how many
//! channels one takes, how many requests of inscription wait on the board, the margin of the
//! reserve of a consumer, the records of the channel presented late, and the ranks of the
//! channels. Each is reserved off the image, at the moment it takes effect.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// Setting bound (frame.consumers.max_channels): the most channels one consumer takes, the
/// room of the ranks a consumer says it wants, kept in place (`ChannelRanks`).
pub const CONSUMER_CHANNELS_MOST: u32 = 64;

/// The settings `frame.consumers.*`: the consumers of the slots of each output stage.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.consumer_settings", version = 1, default)]
#[settings(domain = "frame.consumers", group = none)]
pub struct FrameConsumerSettings {
    /// The consumers of the slots one output stage holds: the list is reserved in the input of
    /// the stage when the stage is added, never grown while it runs. Past it, an inscription is
    /// refused (`frame.consumers_full`).
    #[reflect(range(1..=64), unit = "count(consumers)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: the consumers known up to the interface (the render, the lights, the sound, the interface), doubled; the list of a stage is walked at each image, 64 calls at most (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 55 point 9)",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("output_consumers"), reason = "the list of the consumers of a stage is reserved when the stage is added"))]
    pub max_per_stage: u32,

    /// The channels one consumer takes: the ranks it wants are reserved with it, off the image.
    #[reflect(range(1..=CONSUMER_CHANNELS_MOST), unit = "count(channels)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: the render wants two channels, the others a few; the bound holds the copy of the ends of the steps of each channel taken per slot (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 55 point 9)",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("output_consumers"), reason = "the ranks a consumer wants are read when it is inscribed"))]
    pub max_channels: u32,

    /// The requests of inscription of a consumer in flight on the board: deposited and whose
    /// answer the module has not read yet. Past it, the consumer comes back whole to its module,
    /// which asks again at its next point of service. Not in effect yet: the board keeps the
    /// declared value.
    #[reflect(range(1..=256), unit = "count(requests)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: the same rule as frame.output.stage_requests_max: a module that starts inscribes a consumer per stage it serves, a handful at once, doubled for the margin; a request past the bound comes back, never lost (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 55 point 9)",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "not in effect yet: the board keeps the declared value, its queue reserved when it is made"))]
    pub requests_max: u32,

    /// The images of packages a reserve holds past the images in flight its consumer says, and the
    /// step a short reserve grows by (one image at least, even at 0). Cut at its inscription, as
    /// at each growth, by `frame.consumers.reserve_growth_max_images`.
    #[reflect(range(0..=8), unit = "count(images)")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: one image more than the images the graphics card holds in flight; eight more would mean a card so far behind that the latency says it first (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 55 point 9)",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("output_consumers"), reason = "read when a consumer is inscribed, and when a short reserve grows at the next point of service of its stage, off the image"))]
    pub reserve_margin_images: u32,

    /// The images a reserve grows by at most past the images in flight its consumer said, the
    /// margin included: the margin of its inscription is cut by it too. Past them, a slot is lent
    /// and only counted, said once, and the reserve grows no more, so that the vectors a consumer
    /// holds stay bounded (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 55 point 14 (b)). Its highest value, 64, is also the
    /// most images in flight a consumer may make its reserve for: past it, the inscription is
    /// refused (`frame.consumers_full`).
    #[reflect(range(1..=64), unit = "count(images)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a card four images behind what its consumer said is late enough that the latency says it first (C-7); a reserve that grew more would hold vectors without bound for a consumer that never gives them back (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 56)",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("output_consumers"), reason = "read when a short reserve grows, at the next point of service of its stage, and when a consumer is inscribed"))]
    pub reserve_growth_max_images: u32,

    /// its weapon, the camera, and a margin. Overflowed, it grows before the next image, never past
    /// its highest value: there, what overflows is refused and counted.
    /// its weapon, the camera, and a margin.
    #[reflect(range(0..=65536), unit = "count(records)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: the entities presented late are few (the player, its weapon, the camera) and a margin; 65 536 records are 4 MiB per stage (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 55 point 9)",
              scope = output, sources = "project", writer = author,
              takes_effect = reload(resource("output_consumers"), reason = "the channel is reserved when the stage is added, and grows at the next point of service once overflowed"))]
    pub late_reserve: u32,
}

/// The settings `frame.channels.*`: the typed channels the modules publish beside the
/// transforms.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.channel_settings", version = 1, default)]
#[settings(domain = "frame.channels", group = none)]
pub struct FrameChannelSettings {
    /// The ranks of the registry of the channels: its table is reserved with the board of the
    /// outputs, read without a lock. Past it, a declaration is refused (`frame.channels_full`).
    /// Not in effect yet: the board keeps the declared value.
    #[reflect(range(1..=1024), unit = "count(channels)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: each module of render, lights, animation, sound or interface declares a few channels, two for the render; 64 leave more than ten modules of four channels and a margin; the bound holds in the rank of a channel and bounds its table, a few tens of bytes per rank (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md amendment 55 point 9)",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "not in effect yet: the board keeps the declared value, its registry reserved when it is made"))]
    pub max: u32,
}
