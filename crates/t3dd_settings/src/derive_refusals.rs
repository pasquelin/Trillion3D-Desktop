//! The refusals of `#[derive(Settings)]` and `#[derive(SettingChoice)]` at compile time
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/175-reglages-decoupage-en-lots.md §14, lot L2): each an example of documentation that must not
//! compile, in a module named after its test. Read only by the tests of the documentation
//! (`cfg(doctest)`). They live here, and not in `t3dd_settings_macros`, because they need the
//! registry, which that crate may not depend on: the registry depends on it.
//!
//! A refusal of the expansion has no error code, so an example that does not compile proves
//! its refusal only beside a twin that compiles: `derived_set_compiles` holds, in a module
//! named after each refused example, the same text with its one defect removed (for
//! `type_outside_the_list_refused`, a type of the closed list instead of `Pair`; for the
//! closed choice, a variant without field). Only `interior_mutability_refused` has no twin:
//! no type with interior mutability has the reflection, and the test
//! `interior_mutability_refused` of `t3dd_settings_macros` proves the refusal. The texts of the
//! refusals are proven by the tests of `t3dd_settings_macros`.

/// The twins of the examples refused below, each in a module named after it: the same
/// text, its one defect removed. They compile.
///
/// ```
/// mod fixed_default_without_machine_none_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Workers.
///         #[reflect(range(1..=64), unit = "count(workers)")]
///         #[setting(default = 8, machine = none, origin = "reasoning: a guess",
///                   sources = "project", writer = author)]
///         workers: u32,
///     }
/// }
///
/// mod build_setting_with_a_source_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// The editor of the files, compiled in or left out.
///         #[setting(default = true, machine = none, origin = "reasoning: a build",
///                   writer = author, takes_effect = build(value = true, reason = "compiled in"))]
///         editor: bool,
///     }
/// }
///
/// mod scene_source_without_track_scope_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Fog.
///         #[setting(default = false, machine = none, origin = "reasoning: off", scope = track,
///                   sources = "project, scene", writer = author)]
///         fog: bool,
///     }
/// }
///
/// mod user_scope_with_scene_source_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Subtitles.
///         #[setting(default = true, machine = none, origin = "reasoning: on", scope = user,
///                   sources = "user", writer = player)]
///         subtitles: bool,
///     }
/// }
///
/// mod simulation_without_track_scope_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Gravity on.
///         #[setting(default = true, machine = none, origin = "reasoning: a rule", scope = track,
///                   sources = "project", writer = author, simulation)]
///         gravity: bool,
///     }
/// }
///
/// mod debug_setting_cannot_be_simulation {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "debug.settings", default)]
///     #[settings(domain = "debug.draw", group = none)]
///     pub struct DrawSettings {
///         /// Draw the colliders.
///         #[setting(default = false, machine = none, origin = "reasoning: off", scope = track,
///                   sources = "session", writer = author, only_in = development)]
///         colliders: bool,
///     }
/// }
///
/// mod editor_settings_refuse_project_source {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "editor.settings", default)]
///     #[settings(domain = "editor", group = none)]
///     pub struct EditorSettings {
///         /// The panels docked to the left.
///         #[setting(default = true, machine = none, origin = "reasoning: a layout",
///                   scope = user, sources = "user", writer = player,
///                   only_in = development)]
///         dock_left: bool,
///     }
/// }
///
/// mod reload_without_reason_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Fog.
///         #[setting(default = false, machine = none, origin = "reasoning: off",
///                   sources = "project", writer = author,
///                   takes_effect = reload(module, reason = "the fog is made at start"))]
///         fog: bool,
///     }
/// }
///
/// mod setting_without_writer_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Fog.
///         #[setting(default = false, machine = none, origin = "reasoning: off",
///                   sources = "project", writer = author)]
///         fog: bool,
///     }
/// }
///
/// mod setting_without_description_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Fog.
///         #[setting(default = false, machine = none, origin = "reasoning: off",
///                   sources = "project", writer = author)]
///         fog: bool,
///     }
/// }
///
/// mod number_without_bounds_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Workers.
///         #[reflect(range(1..=64), unit = "count(workers)")]
///         #[setting(default = 8, machine = none, origin = "reasoning: a test",
///                   sources = "project", writer = author)]
///         workers: u32,
///     }
/// }
///
/// mod number_without_unit_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Workers.
///         #[reflect(range(1..=64), unit = "count(workers)")]
///         #[setting(default = 8, machine = none, origin = "reasoning: a test",
///                   sources = "project", writer = author)]
///         workers: u32,
///     }
/// }
///
/// mod type_outside_the_list_refused {
///     #[derive(Clone, Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.pair")]
///     pub struct Pair {
///         first: bool,
///     }
///
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// A pair.
///         #[setting(default = bool::default(), machine = none, origin = "reasoning: a test",
///                   sources = "project", writer = author)]
///         pair: bool,
///     }
/// }
///
/// mod domain_outside_the_grammar_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Fog.
///         #[setting(default = false, machine = none, origin = "reasoning: off",
///                   sources = "project", writer = author)]
///         fog: bool,
///     }
/// }
///
/// mod rate_without_unit_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// The rate of the refresh, or none for every image.
///         #[reflect(unit = "Hz")]
///         #[setting(default = None, machine = none, origin = "reasoning: every image",
///                   sources = "project", writer = author)]
///         refresh: Option<t3dd_base::Rate>,
///     }
/// }
///
/// mod group_with_a_dot_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = "demo_budget")]
///     pub struct DemoSettings {
///         /// Fog.
///         #[setting(default = false, machine = none, origin = "reasoning: off",
///                   sources = "project", writer = author)]
///         fog: bool,
///     }
/// }
///
/// mod all_projects_on_a_simulation_setting_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.settings", default)]
///     #[settings(domain = "demo", group = none)]
///     pub struct DemoSettings {
///         /// Gravity on.
///         #[setting(default = true, machine = none, origin = "reasoning: a rule", scope = track,
///                   sources = "project, session", writer = author, simulation)]
///         gravity: bool,
///     }
/// }
///
/// mod all_projects_on_a_registry_setting_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "setting.demo_settings", default)]
///     #[settings(domain = "setting", group = none)]
///     pub struct DemoSettings {
///         /// The longest list.
///         #[reflect(range(1..=64), unit = "count(items)")]
///         #[setting(default = 8, machine = none, origin = "reasoning: a test",
///                   sources = "project, session", writer = author)]
///         longest: u32,
///     }
/// }
///
/// mod all_projects_on_a_tooling_setting_refused {
///     #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
///     #[reflect(name = "dev.demo_settings", default)]
///     #[settings(domain = "dev", group = none)]
///     pub struct DemoSettings {
///         /// Check the values written in code.
///         #[setting(default = true, machine = none, origin = "reasoning: a test",
///                   sources = "project, session", writer = author)]
///         check: bool,
///     }
/// }
///
/// mod choice_with_fields_refused {
///     #[derive(Clone, Copy, t3dd_settings::SettingChoice)]
///     pub enum Mode {
///         Off,
///         Level,
///     }
/// }
///
/// assert_eq!(fixed_default_without_machine_none_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(scene_source_without_track_scope_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(user_scope_with_scene_source_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(simulation_without_track_scope_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(debug_setting_cannot_be_simulation::DrawSettings::DECL.settings.len(), 1);
/// assert_eq!(editor_settings_refuse_project_source::EditorSettings::DECL.settings.len(), 1);
/// assert_eq!(reload_without_reason_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(setting_without_writer_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(setting_without_description_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(number_without_bounds_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(number_without_unit_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(type_outside_the_list_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(domain_outside_the_grammar_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(rate_without_unit_refused::DemoSettings::DECL.settings.len(), 1);
/// assert_eq!(group_with_a_dot_refused::DemoSettings::DECL.settings.len(), 1);
/// // Without the source written, the rule of the derivation does not add it to them either: a
/// // setting of the simulation, of the registry or of the tooling never comes from the file for
/// // all the projects (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 7).
/// for decl in [
///     all_projects_on_a_simulation_setting_refused::DemoSettings::DECL,
///     all_projects_on_a_registry_setting_refused::DemoSettings::DECL,
///     all_projects_on_a_tooling_setting_refused::DemoSettings::DECL,
/// ] {
///     assert!(!decl.settings[0].sources.contains(t3dd_settings::Source::AllProjects));
///     assert!(decl.settings[0].sources.contains(t3dd_settings::Source::Project));
/// }
/// assert!(
///     !build_setting_with_a_source_refused::DemoSettings::DECL.settings[0]
///         .sources
///         .has_writable_source()
/// );
/// assert!(matches!(
///     t3dd_settings::SettingType::to_value(&choice_with_fields_refused::Mode::Level),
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

mod all_projects_on_a_simulation_setting_refused {
    //! The file for all the projects on a setting of the simulation: two people in one game
    //! would see two worlds (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 7):
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// Gravity on.
    //!     #[setting(default = true, machine = none, origin = "reasoning: a rule", scope = track,
    //!               sources = "all_projects, project, session", writer = author, simulation)]
    //!     gravity: bool,
    //! }
    //! ```
}

mod all_projects_on_a_registry_setting_refused {
    //! The file for all the projects on a setting of the registry itself, which says how the
    //! files are read:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "setting.demo_settings", default)]
    //! #[settings(domain = "setting", group = none)]
    //! struct DemoSettings {
    //!     /// The longest list.
    //!     #[reflect(range(1..=64), unit = "count(items)")]
    //!     #[setting(default = 8, machine = none, origin = "reasoning: a test",
    //!               sources = "all_projects, project, session", writer = author)]
    //!     longest: u32,
    //! }
    //! ```
}

mod all_projects_on_a_tooling_setting_refused {
    //! The file for all the projects on a setting of the tooling, whose hosts never read it:
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "dev.demo_settings", default)]
    //! #[settings(domain = "dev", group = none)]
    //! struct DemoSettings {
    //!     /// Check the values written in code.
    //!     #[setting(default = true, machine = none, origin = "reasoning: a test",
    //!               sources = "all_projects, project, session", writer = author)]
    //!     check: bool,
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

mod group_with_a_dot_refused {
    //! A group of render levels of two segments: a name of one segment is checked whole
    //! (`001-socle-du-moteur-et-reglages/186-reglages-decision-011-validation.md`, point 10), refused at compile time:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = "demo.budget")]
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
    //! A closed choice whose variant holds a field:
    //!
    //! ```compile_fail
    //! #[derive(Clone, Copy, t3dd_settings::SettingChoice)]
    //! enum Mode {
    //!     Off,
    //!     Level(u8),
    //! }
    //! ```
}

mod build_setting_with_a_source_refused {
    //! A setting fixed by the build that declares a source: no file sets it (§3.15, `191-reglages-decision-016-validation.md` point 23):
    //!
    //! ```compile_fail
    //! #[derive(Clone, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.settings", default)]
    //! #[settings(domain = "demo", group = none)]
    //! struct DemoSettings {
    //!     /// The editor of the files, compiled in or left out.
    //!     #[setting(default = true, machine = none, origin = "reasoning: a build",
    //!               sources = "project", writer = author,
    //!               takes_effect = build(value = true, reason = "compiled in"))]
    //!     editor: bool,
    //! }
    //! ```
}
