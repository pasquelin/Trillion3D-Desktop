//! The rules of the sizes a device opens with, on the profile of a simulated adapter.

use super::*;
use crate::model::identity::ApiFamily;
use crate::reference::{ALL_LINKS, simulated_profile};

/// The profile of a simulated adapter of Vulkan's column.
fn profile() -> CapabilityProfile {
    simulated_profile(ApiFamily::Vulkan, ALL_LINKS)
}

/// The sizes of `options` on `profile`, each value inside its range.
fn sizes_of(options: &ObjectOptions, profile: &CapabilityProfile) -> ObjectSizes {
    options
        .sizes(profile)
        .unwrap_or_else(|error| panic!("every value is inside its range: {error}"))
}

#[test]
fn dedicated_min_follows_its_share_of_a_block() {
    let profile = profile();
    let mut options = ObjectOptions::default();
    let sizes = sizes_of(&options, &profile);
    // Empty: the block × the share ÷ 1 000.
    let share =
        |sizes: &ObjectSizes, permille: u32| sizes.block_bytes * u64::from(permille) / PERMILLE;
    assert_eq!(
        sizes.dedicated_min_bytes,
        share(&sizes, DEDICATED_PERMILLE_DEFAULT)
    );
    // The share changed, the threshold follows.
    let permille = DEDICATED_PERMILLE_DEFAULT * 3 / 2;
    options.heap.dedicated_min_permille = permille;
    let sizes = sizes_of(&options, &profile);
    assert_eq!(sizes.dedicated_min_bytes, share(&sizes, permille));
    assert_ne!(
        sizes.dedicated_min_bytes,
        share(&sizes, DEDICATED_PERMILLE_DEFAULT)
    );
    // A value set wins over the rule.
    let set = DEDICATED_MIN_LOWEST * 3;
    options.heap.dedicated_min_bytes = Some(set);
    assert_eq!(sizes_of(&options, &profile).dedicated_min_bytes, set);
}

#[test]
fn a_set_size_out_of_its_range_is_refused() {
    let profile = profile();
    let lowest = *GpuRetireSettings::CAPACITY_RANGE.start();
    let highest = *GpuRetireSettings::CAPACITY_RANGE.end();
    for value in [lowest - 1, highest + 1] {
        let mut options = ObjectOptions::default();
        options.retire.capacity = value;
        // Refused with its key and its range, never brought back.
        assert_eq!(
            options.sizes(&profile),
            Err(GpuError::SettingOutOfRange {
                key: crate::GpuRetireSettings::CAPACITY_NAME,
                value: u64::from(value),
                lowest: u64::from(lowest),
                highest: u64::from(highest),
            })
        );
    }
    // A value of a rule set out of its range is refused as well.
    let mut options = ObjectOptions::default();
    options.heap.block_bytes = Some(*GpuHeapSettings::BLOCK_BYTES_RANGE.end() + 1);
    assert!(matches!(
        options.sizes(&profile),
        Err(GpuError::SettingOutOfRange {
            key: crate::GpuHeapSettings::BLOCK_BYTES_NAME,
            ..
        })
    ));
    // Inside, a value set is kept as it is.
    let mut options = ObjectOptions::default();
    options.retire.capacity = lowest + 1;
    assert_eq!(sizes_of(&options, &profile).retire_capacity, lowest + 1);
}

#[test]
fn the_limit_of_the_card_wins_and_is_said() {
    let mut profile = profile();
    // A card that holds fewer cases than the lowest bound of each setting.
    let lowest = *GpuTableSettings::RESOURCE_SLOTS_RANGE.start();
    let sampler_lowest = *GpuTableSettings::SAMPLER_SLOTS_RANGE.start();
    profile.limits.resource_slots = lowest / 2;
    profile.limits.sampler_slots = sampler_lowest / 2;
    // By the rule: the limit, under the lowest bound.
    let mut options = ObjectOptions::default();
    let sizes = sizes_of(&options, &profile);
    assert_eq!(sizes.resource_slots, lowest / 2);
    assert_eq!(sizes.sampler_slots, sampler_lowest / 2);
    assert_eq!(
        sizes.card_limited.sampler_slots,
        Some(sampler_lowest),
        "the rule brought inside its bounds, then the limit, said"
    );
    // Set above the limit: the limit, and what was asked said.
    let asked = lowest * 4;
    options.table.resource_slots = Some(asked);
    let sizes = sizes_of(&options, &profile);
    assert_eq!(sizes.resource_slots, lowest / 2);
    assert_eq!(sizes.card_limited.resource_slots, Some(asked));
    // Under the limit: kept, nothing said.
    profile.limits.resource_slots = asked * 2;
    let sizes = sizes_of(&options, &profile);
    assert_eq!(sizes.resource_slots, asked);
    assert_eq!(sizes.card_limited.resource_slots, None);
}

/// The table of samplers left to its rule takes the smaller of what the card holds and of its
/// ceiling; set by its own setting, it passes the ceiling. Faults to be seen: the limit of the card
/// alone, a table of half a million cases on some; the ceiling put on a size that is set.
#[test]
fn the_rule_of_the_sampler_table_stays_under_its_ceiling() {
    let mut profile = profile();
    let mut options = ObjectOptions::default();
    let ceiling = options.table.sampler_slots_ceiling;
    let slots = |options: &ObjectOptions, profile: &CapabilityProfile| {
        let sizes = sizes_of(options, profile);
        assert_eq!(
            sizes.card_limited.sampler_slots, None,
            "nothing brought down"
        );
        sizes.sampler_slots
    };
    profile.limits.sampler_slots = ceiling / 2;
    assert_eq!(slots(&options, &profile), ceiling / 2);
    profile.limits.sampler_slots = 500_000;
    assert_eq!(slots(&options, &profile), ceiling);
    options.table.sampler_slots_ceiling = ceiling * 2;
    assert_eq!(slots(&options, &profile), ceiling * 2);
    options.table.sampler_slots = Some(ceiling * 4);
    assert_eq!(slots(&options, &profile), ceiling * 4);
}

/// Fixed (test): a budget no rule of the sizes falls on a bound or on a power of two with: six
/// gibibytes and one byte.
const ODD_BUDGET_BYTES: u64 = (6 << 30) + 1;
/// Fixed (test): the bytes of one descriptor of a card that says them.
const DESCRIPTOR_BYTES: u32 = 64;

#[test]
fn the_default_rule_of_the_slots_is_not_a_limit_of_the_card() {
    let mut profile = profile();
    profile.memory.budget_bytes = ODD_BUDGET_BYTES;
    profile.limits.descriptor_bytes = DESCRIPTOR_BYTES;
    let options = ObjectOptions::default();
    let share = ODD_BUDGET_BYTES / PERMILLE * u64::from(options.table.memory_permille)
        / u64::from(DESCRIPTOR_BYTES);
    // A card that holds fewer cases than the share of the budget, more than the lowest bound.
    let limit = t3dd_base::saturated_u32_of(share / 2);
    assert!(limit > *GpuTableSettings::RESOURCE_SLOTS_RANGE.start());
    profile.limits.resource_slots = limit;
    let sizes = sizes_of(&options, &profile);
    // The rule takes the smaller, the limit: nothing asked was brought down.
    assert_eq!(sizes.resource_slots, limit);
    assert_eq!(sizes.card_limited, CardLimited::default());
}

#[test]
fn the_rules_of_the_sizes_read_the_profile() {
    let mut profile = profile();
    let options = ObjectOptions::default();
    // A budget on which no rule falls on a bound or on a power of two: a rule wrong by its
    // rounding or by its bounds shows.
    profile.memory.budget_bytes = ODD_BUDGET_BYTES;
    let budget = ODD_BUDGET_BYTES;
    let strictly_inside = |value: u64, lowest: u64, highest: u64| lowest < value && value < highest;
    // The resource table: the smaller of the limit and the share of the budget, within its
    // bounds.
    profile.limits.descriptor_bytes = DESCRIPTOR_BYTES;
    profile.limits.resource_slots = u32::MAX;
    let share =
        budget / PERMILLE * u64::from(options.table.memory_permille) / u64::from(DESCRIPTOR_BYTES);
    let bounds = GpuTableSettings::RESOURCE_SLOTS_RANGE;
    assert!(strictly_inside(
        share,
        u64::from(*bounds.start()),
        u64::from(*bounds.end())
    ));
    let sizes = sizes_of(&options, &profile);
    assert_eq!(u64::from(sizes.resource_slots), share);
    // A buffer, a texture: as many as the cases of the resource table.
    assert_eq!(sizes.max_buffers, sizes.resource_slots);
    assert_eq!(sizes.max_textures, sizes.resource_slots);
    // The block: the budget ÷ the blocks per budget, rounded down to a power of two.
    let share = budget / u64::from(options.heap.blocks_per_budget);
    let block = GpuHeapSettings::BLOCK_BYTES_RANGE;
    assert!(!share.is_power_of_two());
    let power = 1 << share.ilog2();
    assert!(strictly_inside(power, *block.start(), *block.end()));
    assert_eq!(sizes.block_bytes, power);
    // The first block of a kind: its setting, under the largest.
    assert_eq!(
        sizes.first_block_bytes,
        options.heap.first_block_bytes.min(power)
    );
    // The region of the upload ring: the share of the budget ÷ the images in flight, under its
    // ceiling.
    let per_image = budget / PERMILLE * u64::from(options.upload.memory_permille)
        / u64::from(options.flight.images_in_flight_capacity);
    let upload = GpuUploadSettings::BYTES_PER_IMAGE_RANGE;
    assert!(strictly_inside(per_image, *upload.start(), *upload.end()));
    let mut unbound = options.clone();
    unbound.upload.bytes_per_image_ceiling = *upload.end();
    assert_eq!(
        sizes_of(&unbound, &profile).upload_bytes_per_image,
        per_image
    );
    assert_eq!(
        sizes.upload_bytes_per_image,
        per_image.min(options.upload.bytes_per_image_ceiling)
    );
    // The heaps: the budget ÷ the largest block, and the smaller blocks each kind begins with.
    let heaps = GpuHandleSettings::MAX_HEAPS_RANGE;
    let doublings = (sizes.block_bytes / sizes.first_block_bytes).ilog2();
    let rule = budget / sizes.block_bytes
        + u64::from(doublings) * t3dd_base::saturated_u64(MemoryKind::ALL.len());
    assert!(strictly_inside(
        rule,
        u64::from(*heaps.start()),
        u64::from(*heaps.end())
    ));
    assert_eq!(u64::from(sizes.max_heaps), rule);
    // The threshold of an allocation of its own: its share of the block.
    assert_eq!(
        sizes.dedicated_min_bytes,
        sizes.block_bytes * u64::from(options.heap.dedicated_min_permille) / PERMILLE
    );
    // A value set is kept as it is, the rule left aside.
    let mut options = options;
    let set = *block.start() + 1;
    options.heap.block_bytes = Some(set);
    let sizes = sizes_of(&options, &profile);
    assert_eq!(sizes.block_bytes, set);
    // Every block of that size, the first one too.
    assert_eq!(sizes.first_block_bytes, set);
}

/// Fixed (test): what a simple scene keeps in the blocks of its card, and in textures of its own.
const SCENE_BYTES: u64 = 96 << 20;
/// Fixed (test): the budget of a large card, eighty gibibytes.
const LARGE_BUDGET_BYTES: u64 = 80 << 30;
/// Fixed (test): the most the engine reserves for a simple scene before its content, whatever
/// the card: the bound of issue 178.
const RESERVED_MOST: u64 = 128 << 20;

/// What a card opens with for a simple scene does not follow its budget: the ring and the first
/// block hold in a fixed bound. Faults seen failing: each ceiling left out of its rule, the ring
/// of nine hundred mebibytes; the first block of the size of the largest.
#[test]
fn a_large_card_reserves_no_more_for_a_simple_scene() {
    let mut profile = profile();
    let options = ObjectOptions::default();
    let reserved = |sizes: &ObjectSizes| {
        let regions = sizes.images_in_flight + sizes.upload_background_regions;
        sizes.upload_bytes_per_image * u64::from(regions) + sizes.first_block_bytes
    };
    profile.memory.budget_bytes = LARGE_BUDGET_BYTES;
    let large = sizes_of(&options, &profile);
    assert!(reserved(&large) <= RESERVED_MOST, "{}", reserved(&large));
    // The largest block holds the scene more than once, and never takes a gibibyte.
    assert!(SCENE_BYTES < large.block_bytes);
    assert_eq!(large.block_bytes, options.heap.block_bytes_ceiling);
    profile.memory.budget_bytes = LARGE_BUDGET_BYTES / 4;
    assert_eq!(reserved(&sizes_of(&options, &profile)), reserved(&large));
}

#[test]
fn the_checks_of_the_sets_refuse_what_they_name() {
    let step = NEUTRAL_BUFFER_STEP;
    let neutral = |bytes| {
        neutral_buffer_valid(&GpuBindSettings {
            neutral_buffer_bytes: bytes,
        })
    };
    assert!(neutral(step * 2).is_ok());
    assert!(neutral(step * 2 + 1).is_err());
    let thresholds = |warning_permille, critical_permille| {
        thresholds_ordered(&GpuMemorySettings {
            warning_permille,
            critical_permille,
            ..GpuMemorySettings::default()
        })
    };
    let lowest = *GpuMemorySettings::WARNING_PERMILLE_RANGE.start();
    assert!(thresholds(lowest, lowest).is_ok());
    assert!(thresholds(lowest, lowest + 1).is_ok());
    assert!(thresholds(lowest + 1, lowest).is_err());
}

#[test]
fn the_chunks_of_the_table_are_checked_against_their_range() {
    let with = |table_chunk_slots| ObjectOptions {
        objects: GpuHandleSettings {
            table_chunk_slots,
            ..GpuHandleSettings::default()
        },
        ..ObjectOptions::default()
    };
    assert_eq!(
        ObjectOptions::default()
            .table_chunk_slots()
            .map(NonZeroUsize::get),
        Ok(1_024)
    );
    assert_eq!(
        with(TABLE_CHUNK_SLOTS_HIGHEST)
            .table_chunk_slots()
            .map(NonZeroUsize::get),
        Ok(1_048_576)
    );
    assert!(matches!(
        with(TABLE_CHUNK_SLOTS_LOWEST - 1).table_chunk_slots(),
        Err(GpuError::SettingOutOfRange { value: 63, .. })
    ));
}
