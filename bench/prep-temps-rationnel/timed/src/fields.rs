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

// The other names both sides write, each held by a constant of its own name in capitals.
pub const AGAINST: &str = "against";
pub const BOTH_WAYS_RIGHT: &str = "both_ways_right";
pub const CALLS: &str = "calls";
pub const CHECKPOINTS_SECONDS: &str = "checkpoints_seconds";
pub const CODES: &str = "codes";
pub const COST: &str = "cost";
pub const DAY_SECONDS: &str = "day_seconds";
pub const DAYS: &str = "days";
pub const DAYS_APART: &str = "days_apart";
pub const DEN: &str = "den";
pub const DRAWN_OVER_A_DAY: &str = "drawn_over_a_day";
pub const DRIFT: &str = "drift";
pub const DROPPED: &str = "dropped";
pub const EXAMPLES: &str = "examples";
pub const FAMILIES: &str = "families";
pub const FAMILY: &str = "family";
pub const FORM: &str = "form";
pub const FORMAT: &str = "format";
pub const FORMATS: &str = "formats";
pub const FORMS: &str = "forms";
pub const FRAME: &str = "frame";
pub const GROUPS: &str = "groups";
pub const IMAGES_LOST_OR_DOUBLED: &str = "images_lost_or_doubled";
pub const IMAGES_PER_DAY_EXPECTED: &str = "images_per_day_expected";
pub const IMAGES_PER_DAY_RIGHT: &str = "images_per_day_right";
pub const IN_A_ROW_FROM_0: &str = "in_a_row_from_0";
pub const INDEX_AT_INSTANT_K_NOT_K: &str = "index_at_instant_k_not_k";
pub const INSTANTS_NOT_THE_FLOOR: &str = "instants_not_the_floor";
pub const MINUTE_WINDOW: &str = "minute_window";
pub const NOMINAL: &str = "nominal";
pub const NS_PER_CALL: &str = "ns_per_call";
pub const NUM: &str = "num";
pub const PART: &str = "part";
pub const PLAYED: &str = "played";
pub const PUBLISHED_VALUES: &str = "published_values";
pub const RATE: &str = "rate";
pub const RATES: &str = "rates";
pub const RATIONAL: &str = "rational";
pub const REFERENCE_INTEGER: &str = "reference_integer";
pub const REFERENCE_RATIONAL: &str = "reference_rational";
pub const REFERENCE_RATIONAL_DEN1: &str = "reference_rational_den1";
pub const REFUSED_AS_SKIPPED: &str = "refused_as_skipped";
pub const ROUND_TRIPS_WRONG: &str = "round_trips_wrong";
pub const SAMPLES: &str = "samples";
pub const SEED: &str = "seed";
pub const SKIPPED_CODES: &str = "skipped_codes";
pub const START_INDEX: &str = "start_index";
pub const TICK_NS_PER_CALL: &str = "tick_ns_per_call";
pub const TIMECODE: &str = "timecode";
pub const VALUES: &str = "values";
pub const WARMUP_ROUNDS: &str = "warmup_rounds";
