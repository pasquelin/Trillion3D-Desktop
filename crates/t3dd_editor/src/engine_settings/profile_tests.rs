//! What the line of a value says gives it when a profile does: the profile, by its selector, never
//! the source its selector is chosen in.

use t3dd_collections::NameId;
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::interned;
use t3dd_settings::{SettingValue, Settings, Source};

use super::{EngineSettings, Given};
use crate::engine_host::EngineHostLink;
use crate::test_kit::host_turn;

/// A level of quality, a free choice, and a value the profiles of both give: no set the editor
/// links declares a selector yet.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "test_tier.settings", version = 1, default)]
#[settings(domain = "test_tier", group = none)]
struct TierSettings {
    /// The level of quality chosen.
    #[setting(default = interned("low"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, selects = group("test_tier"))]
    level: NameId,

    /// The free choice.
    #[setting(default = false, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, selects = free("test_extra"))]
    extra: bool,

    /// The value the profiles give.
    #[reflect(range(1..=100), unit = "count(items)")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, group = "test_tier")]
    count: u32,
}

/// The project of the test: each profile gives the value a number of its own.
const PROFILES: &str = "format = \"t3dd.settings.v1\"\n\
     [profiles.test_tier.low]\n\"test_tier.count\" = 3\n\
     [profiles.test_tier.mid]\n\"test_tier.count\" = 5\n\
     [profiles.test_tier.high]\n\"test_tier.count\" = 9\n\
     [profiles.test_extra.test_extra]\n\"test_tier.count\" = 20\n";

/// The sets of the host of the test: those the editor passes, and the one of the test.
static SETS: std::sync::LazyLock<Vec<&'static t3dd_settings::SettingSetDecl>> =
    std::sync::LazyLock::new(|| {
        let passed = crate::engine_host::passed_sets().iter().copied();
        passed.chain([TierSettings::DECL]).collect()
    });

/// What `window` says gives the value of the test once it reads `count`, every event told before
/// read: the position, and whether the line is « modified ».
fn given_at(window: &mut EngineSettings, link: &mut EngineHostLink, count: u64) -> (Given, bool) {
    let Some(key) = window.key(TierSettings::COUNT_NAME) else {
        panic!("the value has a line");
    };
    assert!(
        window.serve_until(link, |settings| {
            settings.value(key) == Some(&SettingValue::Unsigned(count)) && !settings.waits()
        }),
        "the line reads {count}"
    );
    window.fence();
    assert!(window.serve_until(link, |settings| !settings.waits()));
    match window.given(key) {
        Some(given) => (given.clone(), window.changed(key)),
        None => panic!("the value has a line"),
    }
}

/// A value a profile gives is said to come from that profile while another caller chooses it, from
/// whichever source: a level chosen in the session, in the project, or by its default, and a free
/// choice. Fault caught: the event says the source of the selector alone, and the line said « This
/// project », « Trial », or its default, not modified.
#[test]
fn a_value_of_a_profile_is_never_said_to_be_of_the_source_of_its_selector() {
    let mut turn = host_turn();
    let folder = turn.alone_on(Some(PROFILES));
    let (mut link, served) = match folder.start_with(&SETS, &[]) {
        Ok(joined) => joined,
        Err(why) => panic!("the host starts: {why}"),
    };
    let mut agent = match link.beside() {
        Ok(agent) => agent,
        Err(why) => panic!("a source of calls: {why}"),
    };
    let mut window = EngineSettings::of_host(served.follows);
    window.read_schema_now(&mut link);
    let by = |selector: &str, source: Source| {
        let position = format!("profile chosen by {selector} in the {}", source.as_str());
        (Given::of(&position), true)
    };
    let (level, extra) = (TierSettings::LEVEL_NAME, TierSettings::EXTRA_NAME);
    assert_eq!(
        given_at(&mut window, &mut link, 3),
        by(level, Source::Declared),
        "read at the opening"
    );
    let set = |name: &str, value: &str| serde_json::json!({ "name": name, "value": value });
    let clear = serde_json::json!({ "names": [level] });
    for (command, args, count, given) in [
        (
            "setting.set",
            set(level, "high"),
            9,
            by(level, Source::Session),
        ),
        ("setting.clear", clear, 3, by(level, Source::Declared)),
        (
            "setting.project.set",
            set(level, "mid"),
            5,
            by(level, Source::Project),
        ),
        // Another profile of the same selector: the value moves, its position does not.
        (
            "setting.project.set",
            set(level, "high"),
            9,
            by(level, Source::Project),
        ),
        (
            "setting.set",
            set(extra, "true"),
            20,
            by(extra, Source::Session),
        ),
    ] {
        let _ticket = agent.call(command, &args.to_string());
        assert_eq!(
            given_at(&mut window, &mut link, count),
            given,
            "{command} {args}"
        );
    }
    drop(agent);
    link.stop();
}
