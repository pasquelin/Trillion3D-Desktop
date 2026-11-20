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

    // Values outside the bounds of the settings are brought within them.
    let above = NameSettingsValues {
        max_bytes: u32::MAX,
        intern_shards: 1000,
    };
    assert_eq!(apply_name_settings(&above), rules::INTERN_SHARDS_MAX);
    // The longest name is brought to the upper bound. The length is checked before the
    // table is created: the shard count below still takes effect.
    let highest = settings::NAME_MAX_BYTES_HIGHEST;
    assert_eq!(
        intern(&"a".repeat(highest as usize + 1)),
        Err(NameError::TooLong {
            bytes: highest as usize + 1,
            max_bytes: highest
        })
    );
    let below = NameSettingsValues {
        max_bytes: 0,
        intern_shards: 0,
    };
    assert_eq!(apply_name_settings(&below), rules::INTERN_SHARDS_MIN);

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

    // A longest name of zero bytes is brought to one byte.
    apply_name_settings(&NameSettingsValues {
        max_bytes: 0,
        intern_shards: 16,
    });
    assert!(intern("a").is_ok());
    assert_eq!(
        intern("ab"),
        Err(NameError::TooLong {
            bytes: 2,
            max_bytes: 1
        })
    );
    Ok(())
}
