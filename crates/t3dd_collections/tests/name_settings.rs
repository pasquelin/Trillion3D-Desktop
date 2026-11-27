//! The name settings, applied as the facade does at the start of the host, and the seed of
//! the seeded tables. One test, alone in its process: the settings and the seed belong to
//! the whole process.

use t3dd_collections::{
    NameError, NameSettingsValues, apply_name_settings, find_name, hash_seed_installed,
    install_hash_seed, intern, name_status, name_text, rules, settings,
};

#[test]
fn settings_and_seed_apply_to_the_whole_process() -> Result<(), NameError> {
    // The seed first, as the facade's first step does: the table of names, created at the
    // first interning, takes it.
    assert!(!hash_seed_installed());
    install_hash_seed(0x5eed);
    assert!(hash_seed_installed());
    install_hash_seed(0xbad);
    assert!(hash_seed_installed());

    // The values arrive checked by the registry: none is brought back within its bounds. No
    // name interned yet, the shards asked are those a table created now would take.
    let above = NameSettingsValues {
        max_bytes: settings::NAME_MAX_BYTES_HIGHEST + 1,
        intern_shards: rules::INTERN_SHARDS_MAX + 1,
    };
    assert_eq!(apply_name_settings(&above), rules::INTERN_SHARDS_MAX + 1);

    let values = NameSettingsValues {
        max_bytes: 8,
        ..NameSettingsValues::with_rules(12)
    };
    assert_eq!(values.intern_shards, rules::intern_shards_rule(12));
    assert_eq!(values.intern_shards, 16);
    // No name interned yet: the shards asked take effect.
    assert_eq!(apply_name_settings(&values), 16);
    assert_eq!(name_status().shards, 16);

    let short = intern("eight_ok")?;
    assert_eq!(name_text(short), "eight_ok");
    assert_eq!(
        intern("nine_long"),
        Err(NameError::TooLong {
            bytes: 9,
            max_bytes: 8
        })
    );

    // The table exists now: another shard count waits for the next start of the host.
    let later = NameSettingsValues {
        max_bytes: 64,
        intern_shards: 2,
    };
    assert_eq!(apply_name_settings(&later), 16);
    assert_eq!(name_status().shards, 16);
    let longer = intern("nine_long")?;
    assert_eq!(find_name("nine_long"), Some(longer));

    // A lookup interns nothing.
    let before = name_status();
    assert_eq!(find_name("never_interned"), None);
    assert_eq!(name_status(), before);
    assert_eq!(before.names, 2);
    assert_eq!(
        before.text_bytes,
        ("eight_ok".len() + "nine_long".len()) as u64
    );

    // A longest name past the upper bound of its setting is put in force as given.
    let past = settings::NAME_MAX_BYTES_HIGHEST + 1;
    apply_name_settings(&NameSettingsValues {
        max_bytes: past,
        intern_shards: 16,
    });
    let longest = "a".repeat(past as usize);
    assert_eq!(name_text(intern(&longest)?), longest);
    assert_eq!(
        intern(&format!("{longest}a")),
        Err(NameError::TooLong {
            bytes: past as usize + 1,
            max_bytes: past
        })
    );
    Ok(())
}
