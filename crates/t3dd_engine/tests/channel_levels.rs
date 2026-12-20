//! The levels of the channels of the journal, put in force by name
//! (`t3dd_engine::settings::foundation::apply_channel_levels`). The channels of a process are frozen
//! once: the binary holds one test.

use t3dd_base::test_support::Outcome;
use t3dd_base::{HostKind, HostProfile, ModuleName};
use t3dd_engine::settings::FACADE_MODULE;
use t3dd_engine::settings::foundation::{
    JOURNAL_CHANNELS, JournalSettings, apply_channel_levels, journal_level_keys,
};

use t3dd_journal::{ChannelDeclaration, JournalLevel};
use t3dd_settings::SettingsBuilder;

/// A channel of a module at `level`.
fn channel(name: &'static str, level: JournalLevel) -> ChannelDeclaration {
    ChannelDeclaration {
        name,
        module: ModuleName(name),
        level,
        origin: Some("LEVEL_OF_THE_TEST"),
    }
}

/// The channels frozen in an order, by a first host of the process, and their keys declared in
/// another, by a second host, at other levels: each channel takes the level of the key of its own
/// name, and the one without a key keeps its level (fault planted: each channel given the level of
/// the key of its rank).
#[test]
fn each_channel_takes_the_level_of_its_name_whatever_the_order_of_the_keys() -> Outcome {
    use JournalLevel::{Debug, Error, Info, Warning};
    let frozen = ["first", "second", "alone", "third"];
    t3dd_journal::freeze_channels(&frozen.map(|name| channel(name, Debug)))?;
    let profile = HostProfile::Development;
    let keys = journal_level_keys(
        profile,
        &[
            channel("third", Info),
            channel("first", Error),
            channel("second", Warning),
        ],
    );
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
    builder.declare_keys(JOURNAL_CHANNELS, &keys);
    builder.add_set(FACADE_MODULE, JournalSettings::DECL)?;
    let (registry, _) = builder.freeze()?;
    apply_channel_levels(&registry);
    let levels: Vec<_> = t3dd_journal::channels()
        .iter()
        .map(|channel| (channel.name(), channel.level()))
        .collect();
    assert_eq!(
        levels,
        [
            ("first", Error),
            ("second", Warning),
            ("alone", Debug),
            ("third", Info)
        ]
    );
    Ok(())
}
