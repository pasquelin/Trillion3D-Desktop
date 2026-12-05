//! The settings of the controls: they freeze in a registry of every host, their defaults are the
//! chart the controls drew with, and a value changed changes what is made from it.

use t3dd_base::{HostKind, HostProfile, KnownModule, ModuleName};
use t3dd_settings::SettingsBuilder;

use super::{LookValues, SETTING_SETS, TextValues};
use crate::canvas::rgb;
use crate::widgets::Look;

/// No module is known to the registries of these tests.
static DIRECTORY: &[KnownModule] = &[];

#[test]
fn the_sets_of_the_controls_freeze_on_every_host() {
    // The hosts the module declares (Cargo.toml: game, editor), and a tool.
    for host in [HostKind::Game, HostKind::Editor, HostKind::Tool] {
        for profile in HostProfile::ALL {
            let mut builder = SettingsBuilder::new(DIRECTORY, host, profile);
            for set in SETTING_SETS {
                if let Err(error) = builder.add_set(ModuleName("controls"), set) {
                    panic!("{error}");
                }
            }
            if let Err(error) = builder.freeze() {
                panic!("{} on {host:?}: {error}", profile.as_str());
            }
        }
    }
}

#[test]
fn the_defaults_are_the_chart() {
    let look = crate::widgets::test_kit::look(1.0);
    assert_eq!(look.panel, rgb(0x19, 0x1a, 0x1c));
    assert_eq!(look.accent, rgb(0x34, 0x6e, 0xf2));
    assert_eq!(look.control, 28);
    assert_eq!(look.tooltip_delay, 1_000);
    assert_eq!(look.floating.shadow.0, [0, 0, 0, 140]);
    let text = TextValues::default();
    assert_eq!((text.size_body, text.scale), (13.0, 1.0));
    assert_eq!(text.mono_families(), crate::text::MONO_FALLBACKS);
    assert_eq!(
        text.han_families(),
        [
            "Hiragino Sans GB",
            "Noto Sans CJK SC",
            "Source Han Sans SC",
            "Microsoft YaHei"
        ]
    );
}

#[test]
fn the_lists_of_families_are_bounded() {
    use t3dd_reflect::Reflected;
    for (name, most) in [
        ("han_fallbacks", crate::text::HAN_FALLBACKS_MOST),
        ("mono_fallbacks", crate::text::MONO_FALLBACKS_MOST),
    ] {
        let field = TextValues::TYPE_DESC
            .fields
            .iter()
            .find(|field| field.name == name);
        let length = field
            .and_then(|field| field.length)
            .map(|length| length.max);
        assert_eq!(length, Some(most), "{name}");
    }
}

#[test]
fn a_value_changed_changes_the_look() {
    let values = LookValues {
        accent: 0x12_34_56,
        control: 32.0,
        ..LookValues::default()
    };
    let look = Look::chart(&values, &crate::widgets::SystemLook::default(), 2.0);
    assert_eq!((look.accent, look.control), (rgb(0x12, 0x34, 0x56), 64));
}
