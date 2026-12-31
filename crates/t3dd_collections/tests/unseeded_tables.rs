//! The seeded tables made before the seed: counted, so that the host that puts the seed says
//! so once. One test, alone in its process: the seed and the count belong to the whole
//! process.

use t3dd_collections::{SeededMap, install_hash_seed, unseeded_tables};

#[test]
fn tables_made_before_the_seed_are_counted() {
    assert_eq!(unseeded_tables(), 0);
    let early: SeededMap<u32, u32> = SeededMap::default();
    assert_eq!(unseeded_tables(), 1);
    // The call that puts the seed is told so; the tables made after it are not counted.
    assert!(install_hash_seed(0x5eed));
    let late: SeededMap<u32, u32> = SeededMap::default();
    assert_eq!(unseeded_tables(), 1);
    // A second call finds the seed put: it changes nothing and is told so.
    assert!(!install_hash_seed(0xbad));
    assert_eq!(unseeded_tables(), 1);
    assert!(early.is_empty() && late.is_empty());
}
