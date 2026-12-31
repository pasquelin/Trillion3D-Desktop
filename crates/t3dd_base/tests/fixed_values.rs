//! The public constants of the crate keep their values: the lengths of the text forms and of
//! the encoded values are formats other crates and files rely on, and the units are read by
//! every crate of the engine.

use t3dd_base::{
    ASSET_ID_TEXT_BYTES, COLOR_SPACE_TEXT_BYTES, DECIMAL_64_BYTES, ENCODED_ARGS_SLOTS,
    ENCODED_ARGS_WORDS, EXTENSION_API_RANGE_TEXT_BYTES, EXTENSION_API_VERSION_TEXT_BYTES,
    FIELD_PATH_BYTES, GIB, KIB, MESSAGE_ARGS_SLOTS, MIB, MS_PER_SECOND, NAME_KEY_MAX_BYTES,
    NAME_MAX_BYTES, NS_PER_MS, NS_PER_SECOND, NS_PER_US, PERMILLE, RATE_TEXT_BYTES,
    RAW_HANDLE_TEXT_BYTES, Rate, SESSION_SEED_TEXT_BYTES, STABLE_ID_TEXT_BYTES,
    TIMECODE_TEXT_BYTES, UTC_TIME_TEXT_BYTES,
};

#[test]
fn units_are_the_common_ones() {
    assert_eq!(NS_PER_US, 1_000);
    assert_eq!(NS_PER_MS, 1_000_000);
    assert_eq!(NS_PER_SECOND, 1_000_000_000);
    assert_eq!(MS_PER_SECOND, 1_000);
    assert_eq!(NS_PER_MS * MS_PER_SECOND, NS_PER_SECOND);
    assert_eq!(PERMILLE, 1_000);
    assert_eq!(KIB, 1_024);
    assert_eq!(MIB, 1_048_576);
    assert_eq!(GIB, 1_073_741_824);
    assert_eq!(Rate::WHOLE_MAX, 1_000_000_000);
}

#[test]
fn text_and_encoding_lengths_keep_their_values() {
    let lengths = [
        (ASSET_ID_TEXT_BYTES, 32),
        (COLOR_SPACE_TEXT_BYTES, 37),
        (DECIMAL_64_BYTES, 20),
        (ENCODED_ARGS_SLOTS, 12),
        (ENCODED_ARGS_WORDS, 13),
        (EXTENSION_API_RANGE_TEXT_BYTES, 24),
        (EXTENSION_API_VERSION_TEXT_BYTES, 11),
        (FIELD_PATH_BYTES, 31),
        (MESSAGE_ARGS_SLOTS, 6),
        (NAME_KEY_MAX_BYTES, 31),
        (NAME_MAX_BYTES, 64),
        (RATE_TEXT_BYTES, 21),
        (RAW_HANDLE_TEXT_BYTES, 21),
        (SESSION_SEED_TEXT_BYTES, 16),
        (STABLE_ID_TEXT_BYTES, 33),
        (TIMECODE_TEXT_BYTES, 17),
        (UTC_TIME_TEXT_BYTES, 30),
    ];
    for (at, (length, expected)) in lengths.into_iter().enumerate() {
        assert_eq!(length, expected, "length {at}");
    }
}
