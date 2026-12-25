//! What `render.stats.read` takes and gives.

use crate::scene::at;
use crate::state::{ImageStats, RenderModule};

/// Fixed (format): why no time of the card is given.
const NO_CARD_TIME: &str = "the times of the graphics card are not joined to these images yet; under Metal 4, gpu.timing.get gives them by pass";

/// The arguments of `render.stats.read`.
#[t3dd_command::command_args]
#[reflect(name = "render.stats_read_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatsReadArgs {
    /// The last entries to give, the newest first, as many as `render.stats.history_ms` keeps; the
    /// last one alone when absent.
    #[reflect(range(1..=65_536))]
    pub images: Option<u32>,
}

/// What the images of an output did.
#[t3dd_command::command_result]
#[reflect(name = "render.stats_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatsEntry {
    /// The output, by its identifier in the graph of rendering.
    pub output: String,
    /// The number of the image, among those of the output.
    pub image: u64,
    /// The images this entry counts, up to that one: one, unless some followed one another before
    /// the module was served.
    pub images: u64,
    /// The instances added, changed or removed that these images recorded, every scene together:
    /// each once, by the first image that does, even one lost after.
    pub changes_applied: u64,
    /// The bytes these images sent to the graphics card for the scenes.
    pub sent_bytes: u64,
    /// The passes recorded, those of the other modules included.
    pub passes_recorded: u64,
    /// The passes whose commands of an image before were taken again.
    pub passes_kept: u64,
    /// The passes left out: nothing they show had changed.
    pub passes_skipped: u64,
    /// The images lost, those lost just after these ones too: they showed nothing new.
    pub images_lost: u64,
}

impl StatsEntry {
    fn of(stats: &ImageStats) -> Self {
        Self {
            output: stats.output.to_text(),
            image: stats.image,
            images: stats.did.images,
            changes_applied: stats.did.changes,
            sent_bytes: stats.did.sent_bytes,
            passes_recorded: stats.did.recorded,
            passes_kept: stats.did.kept,
            passes_skipped: stats.did.skipped,
            images_lost: stats.did.lost,
        }
    }
}

/// What the last images did.
#[t3dd_command::command_result]
#[reflect(name = "render.stats_read_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatsReadResult {
    /// The images of the outputs, the newest first.
    pub images: Vec<StatsEntry>,
    /// The times of the graphics card per pass, in nanoseconds; empty: `gpu.timing.get` gives
    /// them, not joined to these images yet.
    pub card_ns: Vec<u64>,
    /// Why there are none.
    pub card_why: String,
}

/// The last images, as many as `args` asks.
pub(crate) fn read(render: &RenderModule, args: &StatsReadArgs) -> StatsReadResult {
    StatsReadResult {
        images: render
            .image_stats()
            .take(args.images.map_or(1, at))
            .map(StatsEntry::of)
            .collect(),
        card_ns: Vec::new(),
        card_why: NO_CARD_TIME.to_owned(),
    }
}
