//! The checks of the measured program that the rules of the command read (`#[path]`): written
//! once.

/// The drift: the largest gap of an instant to the floor of the fraction, in ns.
pub const LARGEST_GAP_TO_THE_FLOOR: &str = "largest_gap_to_the_floor_of_the_fraction_ns";
/// The drift: the instants one nanosecond before image k + 1 not read as image k.
pub const INDEX_BEFORE_THE_NEXT_NOT_K: &str = "index_at_instant_k_plus_1_less_1_ns_not_k";
/// The timecode: the round trips around each change of minute.
pub const AROUND_EACH_CHANGE_OF_MINUTE: &str = "around_each_change_of_minute";
/// The timecode: the round trips around each change of day.
pub const AROUND_EACH_CHANGE_OF_DAY: &str = "around_each_change_of_day";
/// The timecode: the last image of a day is right.
pub const LAST_IMAGE_OF_A_DAY_RIGHT: &str = "last_image_of_a_day_right";
/// The timecode: the first images of a day that are wrong.
pub const FIRST_IMAGES_OF_A_DAY_WRONG: &str = "first_images_of_a_day_wrong";
