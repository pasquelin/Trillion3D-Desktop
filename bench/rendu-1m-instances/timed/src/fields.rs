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
/// The setting: `render.cull.backface_cone`.
pub const CONE: &str = "backface_cone";
/// The setting: `render.cull.small_meshlets`.
pub const SIZE_TEST: &str = "small_meshlets";
/// The setting: what is drawn before the measure, from the first whole image, in milliseconds.
pub const WARMUP_MS: &str = "warmup_ms";
/// The setting: how long the images are counted, in milliseconds.
pub const MEASURE_MS: &str = "measure_ms";
/// The setting: the most the whole scene is waited for, in milliseconds.
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";
/// The setting: the folder of the project the engine opens.
pub const PROJECT: &str = "project";

/// The field: from the start of the module to the first image that holds the whole scene, in
/// milliseconds.
pub const WHOLE_AFTER_MS: &str = "whole_after_ms";
/// The field: the images counted.
pub const IMAGES: &str = "images";
/// The field: the images a second, over the whole measure.
pub const FPS_MEAN: &str = "fps_mean";
/// The field: the images a second of the longest hundredth of the intervals, by their mean.
pub const FPS_LOW: &str = "fps_low_1_percent";
/// The field: the interval between two images, in nanoseconds: the median and the 99th centile.
pub const INTERVAL_NS: &str = "interval_ns";
/// The field: the standard deviation of that interval, in nanoseconds.
pub const DEVIATION_NS: &str = "interval_deviation_ns";
/// The field: the processor time of an image, its plan, its recording and its gathering together,
/// in nanoseconds: the median and the 99th centile.
pub const CPU_NS: &str = "cpu_ns";
/// The field: the images whose processor time was read: the last ones the graph keeps.
pub const CPU_IMAGES: &str = "cpu_images";
/// The field: the counts of the last image of each view.
pub const COUNTS: &str = "counts";
/// The field of a figure: its median.
pub const MEDIAN: &str = "median";
/// The field of a figure: its 99th centile.
pub const P99: &str = "p99";
