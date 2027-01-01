//! `#[derive(Settings)]` and `#[derive(SettingChoice)]`: a setting is declared once, as a
//! field of a structure, with its default, its sources, its writer and its scope; the
//! structure is what the systems read.
//!
//! The derivation writes what a person would write by hand with the types of `t3dd_settings`
//! (as `t3dd_settings` declares its own settings, `setting.*`): a static `SettingSetDecl`, one
//! `SettingDecl` per field, the `Default` of the set, one `SettingRef` per field, and the
//! `SettingSetValue` of the set, a `match` on the rank of each field. `t3dd_settings`
//! re-exports both derivations: a crate that declares settings names `t3dd_settings`, and
//! `t3dd_reflect` for the reflection every set derives.
//!
//! ```text
//! /// Shadow map settings of the `shadow` module.
//! #[derive(Clone, Settings, Reflect)]
//! #[reflect(name = "shadow.settings", version = 1, default)]
//! #[settings(domain = "shadow", group = "shadow_budget", check = shadow_settings_valid)]
//! pub struct ShadowSettings {
//!     /// Cascades of the directional light, per world.
//!     #[reflect(range(1..=8), unit = "count(cascades)")]
//!     #[setting(default = 4, machine = none,
//!               origin = "reasoning: a visual choice, not a capacity",
//!               scope = track, sources = "project, platform, scene, user, session",
//!               writer = player)]
//!     pub cascades: u8,
//! }
//! ```
//!
//! # What it writes
//!
//! | Item | What it is |
//! |------|------------|
//! | `ShadowSettings::DECL` | the `&'static SettingSetDecl` a module gives the registry, one static: its address is the identity of the set |
//! | `ShadowSettings::CASCADES` | a `SettingRef` per field, its name in capitals: a setting named without its text |
//! | `ShadowSettings::CASCADES_NAME` | the name of a field, a `&'static str` (`"shadow.cascades"`; the template with its `*` for a setting per key): what a reader of the name takes — another crate, a test, the `reads` of a derived default — so that it is written once |
//! | `ShadowSettings::CASCADES_DEFAULT` | the default of a field, of its type (of its item for a setting per key), when it is one value a constant holds: literals, paths, operators, casts, indexing, a field, a tuple, an array, a constructor whose name starts with a capital (`Some(4)`); none for a call of a function or a macro, a default by host or a derived one, nor for a default that holds an operator when the field is no number nor boolean (`Vec3::Y * 9.81`: the operators of a vector are no constant functions); the `Default` of the set reads it, so the default is written once |
//! | `ShadowSettings::CASCADES_RANGE` | the bounds of `range(…)`, both included, a `RangeInclusive` of the field's type (of its item for an optional value, a list or a setting per key), for every number type of the language; a bound is a number or the path of a constant, the two forms the reflection reads (it refuses an expression such as `1 << 30`: name it by a constant); an integer bound of a float is written as a float, a named bound is cast to the type, which the reflection has checked it fits; a written bound the type does not hold (`-1` for a `u32`, `300` for a `u8`) gives no constant, so that the refusal of the reflection is said. None for a field of another type: a `Rate` has no declared range (the reflection refuses one) and no `_RANGE`, its bounds live in the check of its set |
//! | `ShadowSettings::SPLITS_LENGTH` | the bounds of `length(…)` of a text (its bytes) or a list (its items), both included, a `RangeInclusive<u32>`: a whole number or the path of a constant `u32` |
//! | `ShadowSettings::DECL_TEXTS` | one `SettingTexts` per field, in their order: the expressions of its default, of its `range(…)` and of its `length(…)`, as written, for a check that reads which constant a declaration names (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`, points 15 and 16); `SettingSetValue::texts` gives them |
//! | `ShadowSettings::DECL_FACT_LIMITS` | one `FactLimit` per field that declares `fact_limit(…)`, in their order; `SettingSetValue::fact_limits` gives them |
//! | `impl Default` | the defaults, each written once, there: the reflection takes it by `#[reflect(default)]`; a host of development's values for `by_host` |
//! | `impl SettingSetValue` | read, write and swap by rank; `read_keyed` and `write_keyed` for the settings per key |
//!
//! The set derives `Clone` (a published copy is a clone) and `Reflect` (the bounds, the unit
//! and the description of each setting are those of the reflection, one syntax for the
//! commands and the settings). It does not derive `Default`: the derivation writes it.
//!
//! # The attributes
//!
//! On the structure, `#[settings(…)]`:
//!
//! | Key | Meaning |
//! |-----|---------|
//! | `domain = "shadow"` | the domain of its settings, required: a setting is named `domain.field`; a domain of several segments (`shadow.cascade`) names a nested part |
//! | `group = "name"` or `group = none` | the group of render levels of its settings, unless one says its own; required when a field does not say one; a name of one segment, no dot |
//! | `check = function` | a pure check of a combination of fields, `fn(&dyn SettingSetValue) -> Result<(), CombinationError>` |
//! | `outweighs = function` | which field outweighs the value of another, `fn(&dyn SettingSetValue, FieldIndex) -> Option<FieldIndex>`: a floor that lifts it, a ceiling that lowers it; a write says it (`setting.masked`, `setting.outweighs`) |
//!
//! On each field, `#[setting(…)]` (every field of the set is a setting):
//!
//! | Key | Meaning |
//! |-----|---------|
//! | `default = <expression>` | a fixed default, with `machine = none` |
//! | `default = by_host(development = …, shipped = …)` | one value for a shipped game, one for every other host (development, headless), with `machine = none`; names `t3dd_base::HostProfile` |
//! | `default = derived(rule, reads = [fact_names::OS, Set::FIELD_NAME, "family.*"])` | a pure rule on the facts and on other settings, `fn(&FactView) -> SettingValue`; a read is the path of the constant that holds a name (a fact of `t3dd_settings::fact_names`, the `<FIELD>_NAME` of a set), so that the name is written once, or a name written (`"family.*"`, a name nothing declares as a constant); the name a constant holds is checked at compile time like a written one, a family excepted, which is written; the `Default` of the set holds the rule's value on a machine that tells nothing, or the `Default` of the field's type when the rule gives a value of another kind (the type implements `Default`); a family, its `*` last, reads every fact and setting whose name starts with what comes before it and a dot, so `frame.family.*` reads each key of `frame.family.*.budget_permille`; a read with a `*` elsewhere (`frame.family.*.budget_permille`) is refused at compile time, as a name outside the grammar |
//! | `machine = none` | the right value does not depend on the machine (DEC-105) |
//! | `origin = "<kind>: <text>"` | `measure`, `trillion3d`, `standard`, `fact`, `reasoning` or `to_measure`, required |
//! | `sources = "project, platform, scene, user, session"` | the sources that may give a value, one at least, required; none, and refused, for a setting fixed by the build (`takes_effect = build(…)`), which no file sets. `all_projects` (the file for all the projects of the person, shown « Global ») is added without being written to a setting that admits `project`, and to the settings `editor.*`, `controls.look.*`, `controls.look_light.*` and `controls.look_compact.*`; never to a setting `simulation`, `setting.*` or `dev.*`, which refuse it written; any other may write it |
//! | `writer = player` or `writer = author` | who may change it in a shipped game, required |
//! | `scope = global`, `track`, `output` or `user` | one value for what; `global` when not said |
//! | `simulation` | the value changes the result of the simulation: `scope = track` (DEC-136) |
//! | `admin` | the setting grants scopes, lifts a confirmation, decides where such values come from, chooses a program the engine runs or a file it writes out of the sight of the gate: a command writes it only with the scope `admin`, or once a person confirms it; `scope = global` and `group = none` |
//! | `takes_effect = next_boundary`, `reload(<target>, reason = "…")` or `build(value = …, reason = "…")` | when a new value applies; a target is `resource("name")` (one segment, no dot), `scene`, `module` or `host`; `next_boundary` when not said |
//! | `group = "name"` or `group = none` | its own group of render levels; one segment, no dot |
//! | `selects = group("name")` or `selects = free("name")` | the setting is the selector of a group of profiles, or of a free profile; one segment, no dot |
//! | `keys = "set_of_keys"` | the set of keys of a setting per key (a field `KeyedSetting<T>`, one scalar per key: never a text nor a container, so that a write of a key after the freeze allocates nothing), named `domain.field.*` unless `name` places its key elsewhere; one segment, no dot |
//! | `name = "frame.family.*.budget_permille"` | for a setting per key only: its full name, which places its key: it starts with the domain, holds one `*`, a whole segment, and ends with the name of the field once its `*` is taken out; without it, the key goes at the end |
//! | `rebuilds = ["pipelines", …]` | what a change makes the consumers redo; each one segment, no dot |
//! | `since = "…"`, `renamed_from = ["domain.former"]`, `deprecated(replaced_by = "…", removed_in = "…")` | its history; a former name holds one `*`, a whole segment, wherever it is (`domain.former.*`), for a setting per key, and only for one; a replacement may be either |
//! | `only_in = all`, `development` or `test` | in which outputs it exists; `all` when not said (DEC-144) |
//! | `fact_limit(min = "fact", max = "fact")` | one side at least: a fact of the machine, a number, narrows the bounds of the setting on a device, as `[limits]` of a platform file does; a write past it is refused, a value read past it is brought to it |
//!
//! On the reflection of a field, `#[reflect(range(a..=b))]` bounds a number and
//! `#[reflect(unit = "…")]` gives its unit; `rename` changes the name of the setting with the
//! name of the field.
//!
//! On a closed choice, `#[derive(SettingChoice, Reflect)]` on an enumeration of variants
//! without fields: a value is the rank of a variant, named in `snake_case` by the reflection.
//!
//! # Refused
//!
//! At the expansion, each refusal naming the setting and the rule: a field without
//! description, default, origin, sources (but one fixed by the build) or writer; a setting
//! fixed by the build that declares sources; a fixed default without `machine = none`
//! (DEC-105); the source `scene` without `scope = track`, or with `scope = user`; `simulation`
//! without `scope = track` (DEC-136); a setting `debug.*` marked `simulation` (DEC-144); `admin`
//! on a setting that is not of `scope = global`, or in a named group (its own or its set's); a
//! setting `editor.*` with the sources `project`, `platform` or `scene`
//! (`setting.source_not_allowed`); the source `all_projects` written on a setting `simulation`,
//! `setting.*` or `dev.*`; a reload or a build without its reason; a type with
//! interior mutability (`Cell`, `RefCell`, an atomic, a lock…) held in the value itself, not
//! behind a pointer (`Box`, `Arc`): the compiler only tells the first apart, so a type written
//! by hand must not hide one there; `Option<Option<T>>`,
//! `Option<SettingList<T>>`, a container in a list or per key, a text per key; a setting per
//! key without its `keys`, or `keys` on another field; a `name` on a setting without key, or
//! one that holds no `*`, more than one, or a `*` inside a segment, that does not start with
//! the domain or does not end with the field once its `*` is taken out; a former name of a
//! setting per key without one `*` that holds a whole segment, or with a segment `*` on another
//! setting; a replacement of a setting per key with more than one `*`, or a `*` inside a
//! segment; a limit by a fact without a side, with a side given twice, of a family of
//! facts, on a setting per key or on one fixed by the build; `#[reflect(skip)]` or a second default in `#[reflect(default …)]`; two constants of
//! the set of one name (a field `decl`, or a field `flag_default` beside a field `flag` whose
//! default has its constant); a set without domain, without group, generic or not a structure
//! with named fields.
//!
//! At compile time, by constants: a type outside the closed list (`SettingType`, whose
//! refusal says what to write: a structure of settings nested in a set is refused so, a group
//! of settings of its own being a set apart, gathered with the others in an ordinary
//! structure); a number without `range` or without `unit` in its reflection; a name outside
//! the grammar of the names of the engine (a name of one segment checked whole: a dot in it is
//! refused). The registry checks the rest at its freeze: the length of a name, its uniqueness,
//! the kind of a field behind an alias of its type.
//!
//! The texts of the refusals are proven by the tests of this crate (`src/expand/tests.rs`),
//! on the expansion: this crate may not depend on `t3dd_settings`, even for its tests, since
//! `t3dd_settings` depends on it.

mod attrs;
mod choice;
mod expand;

use proc_macro::TokenStream;

/// Derives the declaration of a set of settings: a static `SettingSetDecl`, the `Default` of
/// the set, one `SettingRef` per field and `t3dd_settings::SettingSetValue`. The attributes
/// are those of the documentation of this crate.
#[proc_macro_derive(Settings, attributes(settings, setting))]
pub fn derive_settings(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    expand::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `t3dd_settings::SettingType` for a closed choice: an enumeration of variants
/// without fields, a value of which is the rank of its variant. `#[setting_choice(table)]`
/// also writes its table, `ALL` and `rank`; `#[setting_choice(table, read)]`, `from_rank` too;
/// the word `byte` adds `byte`, and `from_byte` with `read`; the word `wide` adds `wide_word`,
/// the rank as a number of 64 bits, and `from_wide_word` with `read`; with the word `crate`, the
/// table stays inside the crate of the type. The table is the one `t3dd_base::define_choice_table!`
/// writes, with the same words.
#[proc_macro_derive(SettingChoice, attributes(setting_choice))]
pub fn derive_setting_choice(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    choice::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
