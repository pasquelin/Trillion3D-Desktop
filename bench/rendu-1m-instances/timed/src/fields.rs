//! The words the bench's command and its measured program share: the settings of a launch and the
//! fields of its result, one file for both.

/// The setting: the instances of the scene.
pub const OBJECTS: &str = "objects";
/// The setting: the meshes the instances share.
pub const MESHES: &str = "meshes";
/// The setting: the views of the scene, on one output.
pub const VIEWS: &str = "views";
/// The setting: the width of the image, in pixels.
pub const WIDTH: &str = "width";
/// The setting: the height of the image, in pixels.
pub const HEIGHT: &str = "height";
/// The setting: what is drawn before the measure, from the first whole image, in milliseconds.
pub const WARMUP_MS: &str = "warmup_ms";
/// The setting: how long the images are counted, in milliseconds.
pub const MEASURE_MS: &str = "measure_ms";
/// The setting: the most the whole scene is waited for, in milliseconds.
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";

/// The field: the images a second, over the whole measure.
pub const FPS_MEAN: &str = "fps_mean";
/// The field: the images a second of the longest hundredth of the intervals, by their mean.
pub const FPS_LOW: &str = "fps_low_1_percent";
/// The field: the interval between two images, in nanoseconds: the median and the 99th centile.
pub const INTERVAL_NS: &str = "interval_ns";
/// The field: the processor time of an image, its plan, its recording and its gathering together,
/// in nanoseconds: the median and the 99th centile.
pub const CPU_NS: &str = "cpu_ns";
/// The field: the time of the card, of the whole image and by pass, in nanoseconds: the median and the
/// 99th centile of each, or why there is none.
pub const CARD: &str = "card";
/// The field of `CARD`: the whole image, its ranges on the main queue.
pub const CARD_NS: &str = "card_ns";
/// The field of `CARD`: each pass, by its name in the graph.
pub const CARD_PASSES: &str = "passes_ns";
/// The field of `CARD`: the images read, the last ones the history of the card keeps.
pub const CARD_IMAGES: &str = "images";
/// The field of `CARD`: why there is no time.
pub const CARD_WHY: &str = "card_why";
/// The field of a figure: its median.
pub const MEDIAN: &str = "median";
