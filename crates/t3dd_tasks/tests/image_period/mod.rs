//! The period of an image the tests give the scheduler, written once for the files that
//! give one.

use t3dd_base::{NS_PER_SECOND, NanoDuration};

/// The images of a second of the tests.
const IMAGES_PER_SECOND: u64 = 120;

/// The period of an image at the rate of the tests.
pub const IMAGE_PERIOD: NanoDuration = NanoDuration(NS_PER_SECOND / IMAGES_PER_SECOND);
