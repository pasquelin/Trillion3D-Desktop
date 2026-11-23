//! The refusals of `#[derive(Settings)]` and `#[derive(SettingChoice)]` at compile time
//! (docs/design/reglages.md §14, lot L2): each an example of documentation that must not
//! compile, in a module named after its test. Read only by the tests of the documentation
//! (`cfg(doctest)`). They live here, and not in `t3dd_settings_macros`, because they need the
//! registry, which that crate may not depend on: the registry depends on it.
//!
//! A refusal of the expansion has no error code, so an example that does not compile proves
//! its refusal only beside a twin that compiles: `derived_set_compiles` holds, for each
//! example, the same set with its one defect removed. The texts of the refusals are proven
//! by the tests of `t3dd_settings_macros`.

/// The sets that derive, as a crate that declares settings writes them: the twins of the
/// examples refused below.
///
/// ```
/// use t3dd_settings::{SettingSetValue, Settings};
///
/// /// The settings of a demo module.
/// #[derive(Clone, Settings, t3dd_reflect::Reflect)]
/// #[reflect(name = "demo.settings", default)]
/// #[settings(domain = "demo", group = none)]
/// struct DemoSettings {
///     /// Cascades of the directional light, per world.
///     #[reflect(range(1..=8), unit = "count(cascades)")]
///     #[setting(default = 4, machine = none, origin = "reasoning: a visual choice",
///               scope = track, sources = "project, scene, session", writer = player)]
///     cascades: u8,
///     /// Workers.
///     #[reflect(range(1..=64), unit = "count(workers)")]
///     #[setting(default = 8, machine = none, origin = "reasoning: a test", sources = "project",
///               writer = author)]
///     workers: u32,
///     /// Fog.
///     #[setting(default = false, machine = none, origin = "reasoning: off", scope = track,
///               sources = "project, scene", writer = author, simulation,
///               takes_effect = reload(module, reason = "the fog is made at start"))]
///     fog: bool,
///     /// Subtitles.
///     #[setting(default = true, machine = none, origin = "reasoning: on", scope = user,
///               sources = "user", writer = player)]
///     subtitles: bool,
///     /// The rate of the refresh, or none for every image.
///     #[reflect(unit = "Hz")]
///     #[setting(default = None, machine = none, origin = "reasoning: every image",
///               sources = "project", writer = author)]
///     refresh: Option<t3dd_base::Rate>,
/// }
///
/// /// The settings of the drawing of debugging.
/// #[derive(Clone, Settings, t3dd_reflect::Reflect)]
/// #[reflect(name = "debug.settings", default)]
/// #[settings(domain = "debug.draw", group = none)]
/// struct DrawSettings {
///     /// Draw the colliders.
///     #[setting(default = false, machine = none, origin = "reasoning: off", scope = track,
///               sources = "session", writer = author, only_in = development)]
///     colliders: bool,
/// }
///
/// /// The settings of the editor.
/// #[derive(Clone, Settings, t3dd_reflect::Reflect)]
/// #[reflect(name = "editor.settings", default)]
/// #[settings(domain = "editor", group = none)]
/// struct EditorSettings {
///     /// The panels docked to the left.
///     #[setting(default = true, machine = none, origin = "reasoning: a layout",
///               scope = user, sources = "user, session", writer = player,
///               only_in = development)]
///     dock_left: bool,
/// }
///
/// /// A closed choice.
/// #[derive(Clone, Copy, t3dd_settings::SettingChoice)]
/// enum Mode {
///     Off,
///     Level,
/// }
///
/// assert_eq!(DemoSettings::DECL.settings[0].name, "demo.cascades");
/// assert_eq!(DemoSettings::default().cascades, 4);
/// assert_eq!(DemoSettings::default().decl().domain, "demo");
/// assert_eq!(DrawSettings::DECL.settings[0].name, "debug.draw.colliders");
/// assert_eq!(EditorSettings::DECL.settings[0].name, "editor.dock_left");
/// assert!(matches!(
///     t3dd_settings::SettingType::to_value(&Mode::Level),
///     t3dd_settings::SettingValue::Choice(1)
/// ));
/// ```
mod derived_set_compiles {}

mod fixed_default_without_machine_none_refused {
    //! A fixed default that does not say it does not depend on the machine (DEC-105):
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Workers.
    //!     #[reflect(range(1..=64), unit = "count(workers)")]
    //!     #[setting(default = 8, origin = "reasoning: a guess", sources = "project",
    //!               writer = author)]
    //!     workers: u32,
    //! }
    //! ```
}

mod scene_source_without_track_scope_refused {
    //! The source `scene` on a setting that is not per world:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Fog.
    //!     #[setting(default = false, machine = none, origin = "reasoning: off",
    //!               sources = "project, scene", writer = author)]
    //!     fog: bool,
    //! }
    //! ```
}

mod user_scope_with_scene_source_refused {
    //! The source `scene` on a setting per user profile:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Subtitles.
    //!     #[setting(default = true, machine = none, origin = "reasoning: on", scope = user,
    //!               sources = "user, scene", writer = player)]
    //!     subtitles: bool,
    //! }
    //! ```
}

mod simulation_without_track_scope_refused {
    //! A setting of the simulation that is not per world (DEC-136):
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Gravity on.
    //!     #[setting(default = true, machine = none, origin = "reasoning: a rule",
    //!               sources = "project", writer = author, simulation)]
    //!     gravity: bool,
    //! }
    //! ```
}

mod debug_setting_cannot_be_simulation {
    //! A setting of debugging marked `simulation` (DEC-144):
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "debug.settings", default)]
    //! #[settings(domain = "debug.draw", group = none)]
    //! struct DrawSettings {
    //!     /// Draw the colliders.
    //!     #[setting(default = false, machine = none, origin = "reasoning: off", scope = track,
    //!               sources = "session", writer = author, simulation, only_in = development)]
    //!     colliders: bool,
    //! }
    //! ```
}

mod editor_settings_refuse_project_source {
    //! A setting of the editor in the versioned project (`setting.source_not_allowed`):
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "editor.settings", default)]
    //! #[settings(domain = "editor", group = none)]
    //! struct EditorSettings {
    //!     /// The panels docked to the left.
    //!     #[setting(default = true, machine = none, origin = "reasoning: a layout",
    //!               scope = user, sources = "project, user", writer = player,
    //!               only_in = development)]
    //!     dock_left: bool,
    //! }
    //! ```
}

mod interior_mutability_refused {
    //! A type whose value changes behind a shared reference. No such type has the reflection
    //! nor `SettingType` either, so this example has no twin: the derivation names the type
    //! first, and the test `interior_mutability_refused` of `t3dd_settings_macros` proves it.
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// A counter.
    //!     #[setting(default = core::cell::Cell::new(0), machine = none,
    //!               origin = "reasoning: zero", sources = "project", writer = author)]
    //!     counter: core::cell::Cell<u32>,
    //! }
    //! ```
}

mod reload_without_reason_refused {
    //! A reload that does not say why:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Fog.
    //!     #[setting(default = false, machine = none, origin = "reasoning: off",
    //!               sources = "project", writer = author, takes_effect = reload(module))]
    //!     fog: bool,
    //! }
    //! ```
}

mod setting_without_writer_refused {
    //! A setting that does not say who may change it:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Fog.
    //!     #[setting(default = false, machine = none, origin = "reasoning: off",
    //!               sources = "project")]
    //!     fog: bool,
    //! }
    //! ```
}

mod setting_without_description_refused {
    //! A setting without its description:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     #[setting(default = false, machine = none, origin = "reasoning: off",
    //!               sources = "project", writer = author)]
    //!     fog: bool,
    //! }
    //! ```
}

mod number_without_bounds_refused {
    //! A number without its bounds, refused at compile time:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Workers.
    //!     #[reflect(unit = "count(workers)")]
    //!     #[setting(default = 8, machine = none, origin = "reasoning: a test",
    //!               sources = "project", writer = author)]
    //!     workers: u32,
    //! }
    //! ```
}

mod number_without_unit_refused {
    //! A number without its unit, refused at compile time:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Workers.
    //!     #[reflect(range(1..=64))]
    //!     #[setting(default = 8, machine = none, origin = "reasoning: a test",
    //!               sources = "project", writer = author)]
    //!     workers: u32,
    //! }
    //! ```
}

mod type_outside_the_list_refused {
    //! A type outside the closed list of the types of a setting:
    //!
    //! ```compile_fail,E0277
    //! #[derive(Clone, Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.pair")]
    //! struct Pair {
    //!     first: bool,
    //! }
    //!
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// A pair.
    //!     #[setting(default = Pair::default(), machine = none, origin = "reasoning: a test",
    //!               sources = "project", writer = author)]
    //!     pair: Pair,
    //! }
    //! ```
}

mod domain_outside_the_grammar_refused {
    //! A domain outside the grammar of names, refused at compile time:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "Demo", group = none)]
    //! struct DemoSettings {
    //!     /// Fog.
    //!     #[setting(default = false, machine = none, origin = "reasoning: off",
    //!               sources = "project", writer = author)]
    //!     fog: bool,
    //! }
    //! ```
}

mod rate_without_unit_refused {
    //! A rate without its unit, refused at compile time:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// The rate of the refresh, or none for every image.
    //!     #[setting(default = None, machine = none, origin = "reasoning: every image",
    //!               sources = "project", writer = author)]
    //!     refresh: Option<t3dd_base::Rate>,
    //! }
    //! ```
}

mod choice_with_fields_refused {
    //! A closed choice whose variant holds a field. A variant with a field would not make a
    //! value either, so this example's twin is `Mode` of `derived_set_compiles`, and the test
    //! `choice_shapes_refused` of `t3dd_settings_macros` proves the refusal:
    //!
    //! ```compile_fail
    //! #[derive(Clone, Copy, t3dd_settings::SettingChoice)]
    //! enum Mode {
    //!     Off,
    //!     Level(u8),
    //! }
    //! ```
}
