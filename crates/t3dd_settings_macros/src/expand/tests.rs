//! The proofs of the derivation, on sets written for the test: what a declaration accepted
//! writes, where its default is written, and each refusal, whose text names the setting and
//! the rule. A refusal of the expansion is an error the compiler shows at its place; a
//! refusal at compile time is a check written in the code, whose text names the setting.
//! (The place of an error is not readable here: outside a compiler, the spans of
//! `proc-macro2` carry no position.)

use syn::{DeriveInput, parse_quote};

use super::derive;
use crate::choice;
use t3dd_macro_support::test_support::{compact, holds, written_by};

mod fact_limit;
mod key_in_name;

/// The text of the refusal of `input`; a failure when the derivation accepts it.
fn refused(input: &DeriveInput) -> Result<String, String> {
    match derive(input) {
        Ok(_) => Err(format!("`{}` was accepted", input.ident)),
        Err(error) => Ok(error
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
            .join("\n")),
    }
}

/// Each choice of `cases` refused by its derivation, with its refusal.
fn choices_refused(cases: &[(DeriveInput, &str)]) -> Result<(), String> {
    for (input, refusal) in cases {
        match choice::derive(input) {
            Ok(_) => return Err(format!("`{}` was accepted", input.ident)),
            Err(error) => holds(&error.to_string(), refusal)?,
        }
    }
    Ok(())
}

/// How many times `text` holds `part`, spaces aside.
fn count(text: &str, part: &str) -> usize {
    compact(text).matches(&compact(part)).count()
}

/// A set of one setting, its attribute `#[setting(…)]` given; `#[reflect(…)]` bounds it.
fn one_setting(setting: proc_macro2::TokenStream) -> DeriveInput {
    parse_quote! {
        #[settings(domain = "shadow", group = "shadow_budget")]
        struct ShadowSettings {
            /// Cascades of the directional light, per world.
            #[reflect(range(1..=8), unit = "count(cascades)")]
            #[setting(#setting)]
            cascades: u8,
        }
    }
}

#[test]
fn accepted_declaration_writes_its_parts() -> Result<(), String> {
    let input = one_setting(quote::quote! {
        default = 4, machine = none, origin = "reasoning: a visual choice, not a capacity",
        scope = track, sources = "project, platform, scene, user, session", writer = player,
        takes_effect = reload(resource("shadow_atlas"), reason = "the atlas is made at start"),
        rebuilds = ["gpu_memory"], since = "0.1", renamed_from = ["shadow.splits"],
        deprecated(replaced_by = "shadow.cascade_count", removed_in = "0.4")
    });
    let code = written_by(derive, &input)?;
    // Valid Rust, whole.
    syn::parse_str::<syn::File>(&code).map_err(|error| format!("{error}: {code}"))?;
    for part in [
        "static __T3DD_SETTINGS_DECL : :: t3dd_settings :: SettingSetDecl",
        "domain : \"shadow\"",
        "type_name : < ShadowSettings as :: t3dd_reflect :: Reflected > :: TYPE_DESC . stable_name",
        "group : :: t3dd_settings :: GroupName :: Named (\"shadow_budget\")",
        "name : \"shadow.cascades\"",
        "path : & [0u32]",
        "machine : :: t3dd_settings :: MachineRule :: None",
        "origin : :: t3dd_settings :: DefaultOrigin :: Reasoning (\"a visual choice, not a capacity\")",
        "sources : :: t3dd_settings :: SourceSet :: of (& [:: t3dd_settings :: Source :: \
         AllProjects , :: t3dd_settings :: Source :: Project , \
         :: t3dd_settings :: Source :: Platform , :: t3dd_settings :: Source :: Scene , \
         :: t3dd_settings :: Source :: User , :: t3dd_settings :: Source :: Session])",
        "writer : :: t3dd_settings :: Writer :: Player",
        "scope : :: t3dd_settings :: Scope :: Track",
        "simulation : false",
        "admin : false",
        "takes_effect : :: t3dd_settings :: TakesEffect :: Reload { target : :: t3dd_settings :: \
         ReloadTarget :: Resource (\"shadow_atlas\") , reason : \"the atlas is made at start\" }",
        "group : :: core :: option :: Option :: None",
        "rebuilds : & [\"gpu_memory\"]",
        "since : :: core :: option :: Option :: Some (\"0.1\")",
        "renamed_from : & [\"shadow.splits\"]",
        "deprecated : :: core :: option :: Option :: Some (:: t3dd_settings :: Deprecation { \
         replaced_by : \"shadow.cascade_count\" , removed_in : \"0.4\" })",
        "only_in : :: t3dd_settings :: OnlyIn :: All",
        "const DECL : & 'static :: t3dd_settings :: SettingSetDecl = & __T3DD_SETTINGS_DECL",
        "const CASCADES : :: t3dd_settings :: SettingRef = :: t3dd_settings :: SettingRef { set : \
         & __T3DD_SETTINGS_DECL , field : :: t3dd_settings :: FieldIndex (0u16) , }",
        "const CASCADES_NAME : & 'static str = \"shadow.cascades\" ;",
        "impl :: t3dd_settings :: SettingSetValue for ShadowSettings",
        "0u16 => :: t3dd_settings :: SettingType :: swap_value (& mut self . cascades , value)",
        "impl :: core :: default :: Default for ShadowSettings",
    ] {
        holds(&code, part)?;
    }
    // A set without a setting per key reads and writes no key: the trait's own answer.
    if count(&code, "fn read_keyed") != 0 {
        return Err(format!("a set without keys writes `read_keyed`: {code}"));
    }
    Ok(())
}

#[test]
fn constants_and_texts_of_defaults_and_bounds_are_written() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// Integers bounding a float, a default of operators.
            #[reflect(range(0..=4), unit = "ratio")]
            #[setting(default = 1.0 / 8.0, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            share: f32,
            /// A bound named by a path, a negative bound.
            #[reflect(range(-2..=t3dd_kit::MOST), unit = "none")]
            #[setting(default = Some(t3dd_kit::MOST), machine = none,
                      origin = "reasoning: a test", sources = "project", writer = author)]
            depth: Option<i32>,
            /// A default a constant may not hold, bounded by a length.
            #[reflect(length(1..=MOST_BYTES))]
            #[setting(default = String::from("kit"), machine = none,
                      origin = "reasoning: a test", sources = "project", writer = author)]
            label: String,
            /// A value of a type outside the language's numbers: no constant of its bounds.
            #[reflect(range(1..=8), unit = "none")]
            #[setting(default = Steps(2), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            steps: Steps,
            /// A rate: no range declared (the check of its set bounds it), no constant of its
            /// bounds.
            #[reflect(unit = "Hz")]
            #[setting(default = Rate::new(60, 1), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            rate: Rate,
            /// A list bounded by a length of two numbers.
            #[reflect(range(0..=9), length(0..=4), unit = "none")]
            #[setting(default = SettingList::of(&[1_u8]), machine = none,
                      origin = "reasoning: a test", sources = "project", writer = author)]
            marks: SettingList<u8>,
        }
    };
    let code = written_by(derive, &input)?;
    syn::parse_str::<syn::File>(&code).map_err(|error| format!("{error}: {code}"))?;
    for part in [
        "const MARKS_LENGTH : :: core :: ops :: RangeInclusive < u32 > = :: core :: ops :: \
         RangeInclusive :: new (0 , 4) ;",
        "const MARKS_RANGE : :: core :: ops :: RangeInclusive < u8 > = :: core :: ops :: \
         RangeInclusive :: new (0 , 9) ;",
        "const SHARE_DEFAULT : f32 = 1.0 / 8.0 ;",
        "const SHARE_RANGE : :: core :: ops :: RangeInclusive < f32 > = :: core :: ops :: \
         RangeInclusive :: new (0.0 , 4.0) ;",
        "const DEPTH_DEFAULT : Option < i32 > = Some (t3dd_kit :: MOST) ;",
        "const DEPTH_RANGE : :: core :: ops :: RangeInclusive < i32 > = :: core :: ops :: \
         RangeInclusive :: new (- 2 , (t3dd_kit :: MOST) as i32) ;",
        "const STEPS_DEFAULT : Steps = Steps (2) ;",
        "const LABEL_LENGTH : :: core :: ops :: RangeInclusive < u32 > = :: core :: ops :: \
         RangeInclusive :: new (1 , MOST_BYTES) ;",
        "default : & [\"1.0/8.0\"] , range : :: core :: option :: Option :: Some (:: \
         t3dd_settings :: BoundTexts { least : \"0\" , greatest : \"4\" })",
        "least : \"-2\" , greatest : \"t3dd_kit::MOST\"",
        "default : & [\"String::from(\\\"kit\\\")\"] , range : :: core :: option :: Option :: \
         None , length : :: core :: option :: Option :: Some (:: t3dd_settings :: BoundTexts { \
         least : \"1\" , greatest : \"MOST_BYTES\" })",
        "const DECL_TEXTS : & 'static [:: t3dd_settings :: SettingTexts] = & \
         __T3DD_SETTINGS_TEXTS ;",
        "static __T3DD_SETTINGS_TEXTS : [:: t3dd_settings :: SettingTexts ;",
        "fn texts (& self) -> & 'static [:: t3dd_settings :: SettingTexts] { Self :: DECL_TEXTS }",
        "label : String :: from (\"kit\")",
    ] {
        holds(&code, part)?;
    }
    for absent in [
        "LABEL_DEFAULT",
        "LABEL_RANGE",
        "STEPS_RANGE",
        "SHARE_LENGTH",
        "STEPS_LENGTH",
        "RATE_RANGE",
        "RATE_LENGTH",
        "RATE_DEFAULT",
    ] {
        if count(&code, absent) != 0 {
            return Err(format!("`{absent}` is written: {code}"));
        }
    }
    Ok(())
}

#[test]
fn a_bound_written_with_the_suffix_of_its_type_is_a_number() -> Result<(), String> {
    // `0u64`, `0.5f64`, `-4i64`: numbers, as the reflection reads them, written in the type of
    // their field
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 55 (c)).
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// An integer bound with its suffix.
            #[reflect(range(0u64..=8u64), unit = "none")]
            #[setting(default = 2, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            count: u32,
            /// A float bound with its suffix.
            #[reflect(range(0.5f64..=2.0f64), unit = "ratio")]
            #[setting(default = 1.0, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            scale: f32,
            /// A negative bound with its suffix.
            #[reflect(range(-4i64..=4i64), unit = "none")]
            #[setting(default = 0, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            lean: i32,
            /// A length with its suffix.
            #[reflect(length(0u64..=8u64))]
            #[setting(default = String::new(), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            label: String,
        }
    };
    let code = written_by(derive, &input)?;
    for part in [
        "const COUNT_RANGE : :: core :: ops :: RangeInclusive < u32 > = :: core :: ops :: \
         RangeInclusive :: new (0 , 8) ;",
        "const SCALE_RANGE : :: core :: ops :: RangeInclusive < f32 > = :: core :: ops :: \
         RangeInclusive :: new (0.5 , 2.0) ;",
        "const LEAN_RANGE : :: core :: ops :: RangeInclusive < i32 > = :: core :: ops :: \
         RangeInclusive :: new (- 4 , 4) ;",
        "const LABEL_LENGTH : :: core :: ops :: RangeInclusive < u32 > = :: core :: ops :: \
         RangeInclusive :: new (0 , 8) ;",
    ] {
        holds(&code, part)?;
    }
    Ok(())
}

#[test]
fn a_bound_without_a_suffix_is_written_as_it_is() -> Result<(), String> {
    // `_`, a base, a negative bound, a float: copied byte for byte, as before the bounds with a
    // suffix were read
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 55 (c)).
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// Bytes, with `_`.
            #[reflect(range(1_024..=1_048_576), unit = "bytes")]
            #[setting(default = 4_096, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            bytes: u32,
            /// A mask, in hexadecimal.
            #[reflect(range(0x0..=0xff), unit = "none")]
            #[setting(default = 0x0f, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            mask: u8,
            /// A negative bound with `_`.
            #[reflect(range(-1_000..=1_000), unit = "none")]
            #[setting(default = 0, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            lean: i32,
            /// A float with `_`.
            #[reflect(range(0.000_5..=1_000.0), unit = "ratio")]
            #[setting(default = 1.0, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            scale: f64,
            /// A length with `_`.
            #[reflect(length(0..=1_000))]
            #[setting(default = String::new(), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            label: String,
        }
    };
    let code = written_by(derive, &input)?;
    for part in [
        "RangeInclusive :: new (1_024 , 1_048_576) ;",
        "RangeInclusive :: new (0x0 , 0xff) ;",
        "RangeInclusive :: new (- 1_000 , 1_000) ;",
        "RangeInclusive :: new (0.000_5 , 1_000.0) ;",
        "const LABEL_LENGTH : :: core :: ops :: RangeInclusive < u32 > = :: core :: ops :: \
         RangeInclusive :: new (0 , 1_000) ;",
    ] {
        holds(&code, part)?;
    }
    Ok(())
}

#[test]
fn a_constant_is_written_only_where_it_computes() -> Result<(), String> {
    // An operator on a vector of the maths is no constant function: no constant of its
    // default, which the `Default` of the set computes; on a number, one. A written bound the
    // type does not hold gives no constant of its bounds, so that the reflection says the
    // refusal.
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A pull, an operator on a vector.
            #[reflect(range(-20.0..=20.0), unit = "none")]
            #[setting(default = Vec3::Y * 9.81, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            gravity: Vec3,
            /// The other way, a sign on a vector.
            #[reflect(range(-1.0..=1.0), unit = "none")]
            #[setting(default = -Vec3::Z, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            facing: Vec3,
            /// A count of an operator, and a negative bound an unsigned type does not hold.
            #[reflect(range(-1..=8), unit = "none")]
            #[setting(default = 2 * 2, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            count: u32,
            /// A flag of an operator, and a bound past the type.
            #[reflect(range(0..=300), unit = "none")]
            #[setting(default = 4, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            small: u8,
            /// A flag of an operator.
            #[setting(default = !false, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            flag: bool,
            /// The whole width of a byte, its least bound at the end of the type.
            #[reflect(range(-128..=127), unit = "none")]
            #[setting(default = 0, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            tilt: i8,
            /// An optional default of an operator.
            #[reflect(range(-8..=8), unit = "none")]
            #[setting(default = Some(-4), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            lean: Option<i16>,
        }
    };
    let code = written_by(derive, &input)?;
    for part in [
        "const COUNT_DEFAULT : u32 = 2 * 2 ;",
        "const FLAG_DEFAULT : bool = ! false ;",
        "const SMALL_DEFAULT : u8 = 4 ;",
        "const TILT_RANGE : :: core :: ops :: RangeInclusive < i8 > = :: core :: ops :: \
         RangeInclusive :: new (- 128 , 127) ;",
        "const LEAN_DEFAULT : Option < i16 > = Some (- 4) ;",
    ] {
        holds(&code, part)?;
    }
    for absent in [
        "GRAVITY_DEFAULT",
        "FACING_DEFAULT",
        "COUNT_RANGE",
        "SMALL_RANGE",
    ] {
        if count(&code, absent) != 0 {
            return Err(format!("`{absent}` is written: {code}"));
        }
    }
    Ok(())
}

#[test]
fn default_exists_once() -> Result<(), String> {
    // Each default is a value no other part of the expansion writes as code: it is found
    // once, in the constant of the default that the starting value reads (a fixed value), or
    // in the starting value (a value by host), which `Default` and the registry's
    // `new_default` call; and once as text, in the texts of the declaration.
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A fixed default.
            #[reflect(range(0..=99_999), unit = "none")]
            #[setting(default = 4321, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            fixed: u32,
            /// A default by host.
            #[reflect(range(0..=99_999), unit = "none")]
            #[setting(default = by_host(development = 7001, shipped = 7002), machine = none,
                      origin = "reasoning: a test", sources = "project", writer = author)]
            by_host: u32,
            /// A derived default.
            #[reflect(range(0..=99_999), unit = "none")]
            #[setting(default = derived(edge_rule, reads = ["memory.allowed_bytes"]),
                      origin = "fact: memory.allowed_bytes", sources = "project",
                      writer = author)]
            derived: u32,
            /// A default per key.
            #[reflect(range(0..=99_999), unit = "none")]
            #[setting(default = 6543, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author, keys = "kit_channels",
                      renamed_from = ["kit.former_level.*"])]
            level: KeyedSetting<u32>,
        }
    };
    let code = written_by(derive, &input)?;
    for value in ["4321", "7001", "7002", "6543"] {
        let as_text = format!("\"{value}\"");
        if count(&code, value) != 2 || count(&code, &as_text) != 1 {
            return Err(format!("the default `{value}` is not written once: {code}"));
        }
    }
    holds(&code, "const FIXED_DEFAULT : u32 = 4321 ;")?;
    holds(&code, "fixed : KitSettings :: FIXED_DEFAULT")?;
    holds(&code, "const LEVEL_DEFAULT : u32 = 6543 ;")?;
    // A default by host holds two values, a derived one a rule on the machine: neither has a
    // constant.
    for absent in ["BY_HOST_DEFAULT", "DERIVED_DEFAULT"] {
        if count(&code, absent) != 0 {
            return Err(format!("`{absent}` is written: {code}"));
        }
    }
    // The rule is named once, in the declaration; the starting value runs it from there.
    if count(&code, "edge_rule") != 1 {
        return Err(format!("the rule is not named once: {code}"));
    }
    // The declaration carries no second copy of a fixed or by-host default.
    holds(
        &code,
        "default : :: t3dd_settings :: DefaultRule :: Fixed ,",
    )?;
    holds(
        &code,
        "default : :: t3dd_settings :: DefaultRule :: ByHost ,",
    )?;
    holds(
        &code,
        "default : :: t3dd_settings :: DefaultRule :: Derived { rule : edge_rule , reads : & \
         [\"memory.allowed_bytes\"] }",
    )?;
    // The values by host follow the profile of the host; `Default` is a development host's.
    holds(
        &code,
        ":: core :: matches ! (context . profile , :: t3dd_base :: HostProfile :: ShippedGame)",
    )?;
    holds(&code, "if shipped { 7002 } else { 7001 }")?;
    holds(
        &code,
        "fn default () -> Self { __t3dd_settings_starting (false) }",
    )?;
    // A derived default starts as its rule on a machine that tells nothing.
    holds(&code, ":: t3dd_settings :: FactSet :: new ()")?;
    holds(
        &code,
        "machine : :: t3dd_settings :: MachineRule :: Unstated",
    )?;
    // The setting per key starts every key at its default, and is read and written by key.
    holds(
        &code,
        "level : :: t3dd_settings :: KeyedSetting :: new (KitSettings :: LEVEL_DEFAULT)",
    )?;
    holds(&code, "name : \"kit.level.*\"")?;
    holds(
        &code,
        "keys : :: core :: option :: Option :: Some (\"kit_channels\")",
    )?;
    holds(&code, "3u16 => self . level . read (key)")?;
    holds(&code, "3u16 => self . level . write (key , value)")?;
    // Its former name is a template too: each key replaces its `*`, checked aside.
    holds(&code, "renamed_from : & [\"kit.former_level.*\"]")?;
    holds(
        &code,
        ":: t3dd_reflect :: derive_support :: is_name_segment (\"former_level\")",
    )?;
    if count(&code, "is_name_segment (\"*\")") != 0 {
        return Err(format!(
            "the `*` of a template is checked as a name: {code}"
        ));
    }
    Ok(())
}

#[test]
fn a_read_named_by_its_constant_is_taken_and_checked() -> Result<(), String> {
    let input = one_setting(quote::quote! {
        default = derived(edge_rule, reads = [
            ::t3dd_settings::fact_names::CPU_LEVELS, "task.rule.*", GlowSettings::PASSES_NAME
        ]),
        origin = "fact: cpu.levels", sources = "project, platform, user, session",
        writer = player
    });
    let code = written_by(derive, &input)?;
    // The constants are read where the declaration lists its reads, never copied.
    holds(
        &code,
        "reads : & [:: t3dd_settings :: fact_names :: CPU_LEVELS , \"task.rule.*\" , \
         GlowSettings :: PASSES_NAME]",
    )?;
    // Each holds a name of a fact or a setting, checked at compile time.
    for path in [
        ":: t3dd_settings :: fact_names :: CPU_LEVELS",
        "GlowSettings :: PASSES_NAME",
    ] {
        holds(
            &code,
            &format!(
                ":: t3dd_reflect :: derive_support :: is_name_segment ({path}) || \
                 :: t3dd_reflect :: derive_support :: is_stable_name ({path})"
            ),
        )?;
    }
    // Something else than a name written or a path is refused at the attribute.
    let input = one_setting(quote::quote! {
        default = derived(edge_rule, reads = [4]),
        origin = "fact: cpu.levels", sources = "project, platform, user, session",
        writer = player
    });
    refused(&input)?;
    // A constant of the set itself is named by the set, never by `Self`, which the declaration
    // written outside its impl does not see.
    let input = one_setting(quote::quote! {
        default = derived(edge_rule, reads = [Self::PASSES_NAME]),
        origin = "fact: cpu.levels", sources = "project, platform, user, session",
        writer = player
    });
    holds(&refused(&input)?, "write `TypeName::FIELD_NAME`")
}

#[test]
fn fixed_default_without_machine_none_refused() -> Result<(), String> {
    for setting in [
        quote::quote! {
            default = 4, origin = "reasoning: a choice", sources = "project", writer = author
        },
        quote::quote! {
            default = by_host(development = 4, shipped = 2), origin = "reasoning: a choice",
            sources = "project", writer = author
        },
    ] {
        holds(
            &refused(&one_setting(setting))?,
            "the setting `shadow.cascades` has a fixed default without `machine = none` (DEC-105)",
        )?;
    }
    Ok(())
}

#[test]
fn scene_source_needs_track_scope() -> Result<(), String> {
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a choice",
            sources = "project, scene", writer = author
        }))?,
        "the setting `shadow.cascades` takes the source `scene` without `scope = track`",
    )?;
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a choice", scope = output,
            sources = "scene", writer = author
        }))?,
        "(setting.not_per_track)",
    )?;
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a choice", scope = user,
            sources = "user, scene", writer = player
        }))?,
        "the setting `shadow.cascades` is per user profile: a scene sets nothing of a person, \
         the source `scene` is refused with `scope = user`",
    )
}

#[test]
fn simulation_setting_is_per_track() -> Result<(), String> {
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a rule of the game",
            sources = "project", writer = author, simulation
        }))?,
        "the setting `shadow.cascades` changes the simulation without `scope = track` (DEC-136)",
    )?;
    let code = written_by(
        derive,
        &one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a rule of the game", scope = track,
            sources = "project", writer = author, simulation
        }),
    )?;
    holds(&code, "simulation : true")
}

#[test]
fn admin_off_the_global_scope_is_refused() -> Result<(), String> {
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a right", scope = track,
            sources = "project", writer = author, admin
        }))?,
        "the setting `shadow.cascades` is marked `admin` without `scope = global`: a setting \
         marked admin is global: one value for the host",
    )?;
    // Global, in no group: accepted, and the declaration says the mark.
    let code = written_by(
        derive,
        &in_domain(
            "grant",
            quote::quote! {
                default = false, machine = none, origin = "reasoning: a right",
                sources = "user, session", writer = author, admin
            },
        ),
    )?;
    holds(&code, "admin : true")
}

#[test]
fn admin_in_a_named_group_is_refused() -> Result<(), String> {
    // The group of its set.
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a right",
            sources = "project", writer = author, admin
        }))?,
        "the setting `shadow.cascades` is marked `admin` in a named group: a setting marked \
         admin has group = none: no profile of a group may set it",
    )?;
    // Its own group, in a set of none.
    holds(
        &refused(&in_domain(
            "grant",
            quote::quote! {
                default = false, machine = none, origin = "reasoning: a right",
                sources = "user, session", writer = author, group = "grant_level", admin
            },
        ))?,
        "the setting `grant.enabled` is marked `admin` in a named group",
    )?;
    // Its own `group = none` in a set of a group: accepted.
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "grant", group = "grant_level")]
        struct GrantSettings {
            /// A right.
            #[setting(default = false, machine = none, origin = "reasoning: a right",
                      sources = "user, session", writer = author, group = none, admin)]
            enabled: bool,
        }
    };
    holds(&written_by(derive, &input)?, "admin : true")
}

/// A set of the domain `domain`, its one setting declared by `setting`.
fn in_domain(domain: &str, setting: proc_macro2::TokenStream) -> DeriveInput {
    parse_quote! {
        #[settings(domain = #domain, group = none)]
        struct FamilySettings {
            /// A setting of the family.
            #[setting(#setting)]
            enabled: bool,
        }
    }
}

#[test]
fn debug_setting_cannot_be_simulation() -> Result<(), String> {
    let text = refused(&in_domain(
        "debug.draw",
        quote::quote! {
            default = false, machine = none, origin = "reasoning: off by default",
            scope = track, sources = "project, session", writer = author, simulation,
            only_in = development
        },
    ))?;
    holds(
        &text,
        "the setting `debug.draw.enabled` of the family `debug.*` is marked `simulation`: \
         debugging never changes the simulation (DEC-144)",
    )?;
    // The same setting without the mark is accepted.
    written_by(
        derive,
        &in_domain(
            "debug.draw",
            quote::quote! {
                default = false, machine = none, origin = "reasoning: off by default",
                scope = track, sources = "project, session", writer = author, only_in = development
            },
        ),
    )
    .map(drop)
}

#[test]
fn editor_settings_refuse_project_source() -> Result<(), String> {
    for source in ["project", "platform", "scene"] {
        let sources = format!("user, {source}");
        let text = refused(&in_domain(
            "editor",
            quote::quote! {
                default = true, machine = none, origin = "reasoning: a layout of the editor",
                scope = track, sources = #sources, writer = player, only_in = development
            },
        ))?;
        holds(
            &text,
            &format!(
                "the setting `editor.enabled` of the family `editor.*` takes the source \
                 `{source}`: the editor is never in the versioned project, its settings come \
                 from the user and the session (setting.source_not_allowed)"
            ),
        )?;
    }
    // From the user and the session, per user profile: accepted.
    written_by(
        derive,
        &in_domain(
            "editor",
            quote::quote! {
                default = true, machine = none, origin = "reasoning: a layout of the editor",
                scope = user, sources = "user, session", writer = player, only_in = development
            },
        ),
    )
    .map(drop)
}

/// The file for all the projects written on a setting of the simulation, of the registry or of
/// the tooling: refused, each with its reason (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`,
/// point 7). Elsewhere, written by hand: accepted.
#[test]
fn all_projects_refused_on_simulation_registry_and_tooling() -> Result<(), String> {
    let simulation = refused(&in_domain(
        "world",
        quote::quote! {
            default = false, machine = none, origin = "reasoning: off by default",
            scope = track, sources = "all_projects, session", writer = author, simulation
        },
    ))?;
    holds(
        &simulation,
        "the setting `world.enabled` takes the source `all_projects`: a simulation setting \
         never comes from the all-projects file: two people in one game would see two worlds",
    )?;
    let registry = refused(&in_domain(
        "setting",
        quote::quote! {
            default = false, machine = none, origin = "reasoning: off by default",
            sources = "all_projects, project", writer = author
        },
    ))?;
    holds(
        &registry,
        "the setting `setting.enabled` takes the source `all_projects`: a setting of the \
         registry itself never comes from the all-projects file: it says how the files are read",
    )?;
    let tooling = refused(&in_domain(
        "dev",
        quote::quote! {
            default = false, machine = none, origin = "reasoning: off by default",
            sources = "all_projects, project", writer = author
        },
    ))?;
    holds(
        &tooling,
        "the setting `dev.enabled` takes the source `all_projects`: a setting of the tooling \
         never comes from the all-projects file: the hosts of the tooling never read it",
    )?;
    // The file for all the projects alone: a shipped game, the CI and a server would never read
    // a value of it.
    let alone = refused(&in_domain(
        "world",
        quote::quote! {
            default = false, machine = none, origin = "reasoning: off by default",
            sources = "all_projects", writer = author
        },
    ))?;
    holds(
        &alone,
        "the setting `world.enabled` takes the source `all_projects` alone",
    )?;
    written_by(
        derive,
        &in_domain(
            "world",
            quote::quote! {
                default = false, machine = none, origin = "reasoning: off by default",
                sources = "all_projects, session", writer = author
            },
        ),
    )
    .map(drop)
}

/// The rule of the derivation, by the whole name: the file for all the projects is added to a
/// setting that admits `project`, and to the preferences of the editor (`editor.*`,
/// `controls.look.*`) without it; never to a setting of the simulation, of the registry or of
/// the tooling, nor to one that admits neither (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`,
/// point 7).
#[test]
fn the_rule_adds_all_projects_by_the_whole_name() -> Result<(), String> {
    const ADDED: &str = ":: t3dd_settings :: Source :: AllProjects";
    let declared = |domain: &str, setting: proc_macro2::TokenStream| {
        written_by(derive, &in_domain(domain, setting)).map(|code| count(&code, ADDED))
    };
    let plain = quote::quote! {
        default = false, machine = none, origin = "reasoning: off by default",
        sources = "project, session", writer = author
    };
    let user_only = quote::quote! {
        default = false, machine = none, origin = "reasoning: off by default",
        sources = "user, session", writer = player
    };
    assert_eq!(declared("world", plain.clone())?, 1, "admits project");
    assert_eq!(declared("editor", user_only.clone())?, 1, "editor.*");
    for looks in [
        "controls.look",
        "controls.look_light",
        "controls.look_compact",
    ] {
        assert_eq!(declared(looks, user_only.clone())?, 1, "{looks}.*");
    }
    assert_eq!(declared("world", user_only.clone())?, 0, "neither");
    assert_eq!(
        declared("controls", user_only)?,
        0,
        "controls.* outside look"
    );
    assert_eq!(declared("setting", plain.clone())?, 0, "setting.*");
    assert_eq!(declared("dev", plain)?, 0, "dev.*");
    let simulation = quote::quote! {
        default = false, machine = none, origin = "reasoning: off by default",
        scope = track, sources = "project, session", writer = author, simulation
    };
    assert_eq!(declared("world", simulation)?, 0, "simulation");
    let built = quote::quote! {
        default = false, machine = none, origin = "reasoning: a build", writer = author,
        takes_effect = build(value = BUILT, reason = "compiled in")
    };
    assert_eq!(declared("world", built)?, 0, "fixed by the build");
    Ok(())
}

#[test]
fn development_settings_absent_from_production() -> Result<(), String> {
    // The macro's part: the mark reaches the declaration, which the registry reads to leave
    // the setting out of a shipped game.
    for (word, variant) in [
        (Some("development"), "Development"),
        (Some("test"), "Test"),
        (Some("all"), "All"),
        (None, "All"),
    ] {
        let only_in = word.map(|word| {
            let word = syn::Ident::new(word, proc_macro2::Span::call_site());
            quote::quote!(, only_in = #word)
        });
        let code = written_by(
            derive,
            &in_domain(
                "debug.draw",
                quote::quote! {
                    default = false, machine = none, origin = "reasoning: off by default",
                    sources = "session", writer = author #only_in
                },
            ),
        )?;
        holds(
            &code,
            &format!("only_in : :: t3dd_settings :: OnlyIn :: {variant}"),
        )?;
    }
    Ok(())
}

/// A set of one setting of type `ty`, bounded by the reflection.
fn of_type(ty: syn::Type) -> DeriveInput {
    parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A setting of the type tested.
            #[reflect(range(0..=9), unit = "none")]
            #[setting(default = Default::default(), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            value: #ty,
        }
    }
}

#[test]
fn interior_mutability_refused() -> Result<(), String> {
    for (ty, cell) in [
        (parse_quote!(core::cell::Cell<u32>), "Cell"),
        (parse_quote!(RefCell<u32>), "RefCell"),
        (parse_quote!(std::sync::atomic::AtomicU32), "AtomicU32"),
        (parse_quote!(Option<std::sync::Mutex<u32>>), "Mutex"),
        (parse_quote!(SettingList<OnceLock<u32>>), "OnceLock"),
        (parse_quote!(Atomic<u32>), "Atomic"),
        (
            parse_quote!(crossbeam_utils::atomic::AtomicCell<u32>),
            "AtomicCell",
        ),
        (parse_quote!(std::sync::atomic::AtomicU128), "AtomicU128"),
    ] {
        holds(
            &refused(&of_type(ty))?,
            &format!(
                "the setting `kit.value` holds `{cell}`, whose value changes behind a shared \
                 reference: a read of a setting is a plain load of a field"
            ),
        )?;
    }
    // A type of the author whose name only begins like an atomic passes.
    written_by(derive, &of_type(parse_quote!(AtomicityMode)))?;
    // So does a choice of the author named like a cell: the checks of its type judge it.
    for ty in [parse_quote!(Cell), parse_quote!(crate::Mutex)] {
        let written = written_by(derive, &of_type(ty))?;
        holds(&written.to_string(), "MaybeUninit")?;
    }
    Ok(())
}

#[test]
fn forms_the_derivation_cannot_read_are_refused_by_what_they_are() -> Result<(), String> {
    let of = |default: syn::Expr| -> DeriveInput {
        parse_quote! {
            #[settings(domain = "kit", group = none)]
            struct KitSettings {
                /// A setting.
                #[reflect(range(0..=9), unit = "none")]
                #[setting(default = #default, machine = none, origin = "reasoning: a test",
                          sources = "project", writer = author)]
                value: u32,
            }
        }
    };
    holds(
        &refused(&of(parse_quote!(derived(3))))?,
        "`self::derived(…)`",
    )?;
    holds(
        &refused(&of(parse_quote!(derived(three))))?,
        "`self::derived(…)`",
    )?;
    holds(
        &refused(&of(parse_quote!(by_host(3))))?,
        "`self::by_host(…)`",
    )?;
    let by_macro: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            #[doc = include_str!("value.md")]
            #[setting(default = true, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            value: bool,
        }
    };
    holds(
        &refused(&by_macro)?,
        "the description of the setting `kit.value` is given by a macro",
    )?;
    let by_case: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A setting.
            #[setting(default = true, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            flag: bool,
            /// The same name, by its case.
            #[reflect(rename = "other")]
            #[setting(default = true, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            Flag: bool,
        }
    };
    holds(&refused(&by_case)?, "`KitSettings::FLAG` would hold both")
}

#[test]
fn containers_outside_the_closed_list_refused() -> Result<(), String> {
    for (ty, refusal) in [
        (
            parse_quote!(Option<Option<u32>>),
            "an optional setting holds one value or none, never an optional one",
        ),
        (
            parse_quote!(Option<SettingList<u32>>),
            "an optional setting holds no list: an empty list already says none",
        ),
        (
            parse_quote!(SettingList<Option<u32>>),
            "a list of settings holds values of one admitted type, not containers",
        ),
        (
            parse_quote!(Option<KeyedSetting<u8>>),
            "a setting per key is a field of the set, never inside another value",
        ),
    ] {
        holds(
            &refused(&of_type(ty))?,
            &format!("the setting `kit.value`: {refusal}"),
        )?;
    }
    // A setting per key holds one scalar per key, never a container (`001-socle-du-moteur-et-reglages/187-reglages-decision-012-validation.md`).
    for ty in [
        parse_quote!(KeyedSetting<Option<u8>>),
        parse_quote!(KeyedSetting<SettingList<u8>>),
    ] {
        holds(
            &refused(&of_type(ty))?,
            "the setting `kit.value.*`: a setting per key holds one scalar per key, never a \
             container: a write of a key after the freeze allocates nothing",
        )?;
    }
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A text per key.
            #[setting(default = String::new(), machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author, keys = "kit_channels")]
            label: KeyedSetting<String>,
        }
    };
    holds(
        &refused(&input)?,
        "the setting `kit.label.*`: a setting per key holds one scalar per key, never a text: a \
         write of a key after the freeze allocates nothing",
    )
}

#[test]
fn setting_per_key_names_its_keys() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "journal", group = none)]
        struct JournalSettings {
            /// The level of each channel.
            #[setting(default = 2, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            level: KeyedSetting<u8>,
            /// One value, given a set of keys.
            #[setting(default = 2, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author, keys = "journal_channels")]
            depth: u8,
        }
    };
    let text = refused(&input)?;
    holds(
        &text,
        "the setting per key `journal.level.*` does not name its set of keys, known at the \
         freeze: `keys = \"<set of keys>\"`",
    )?;
    holds(
        &text,
        "the setting `journal.depth` names a set of keys but holds one value",
    )
}

#[test]
fn reload_without_reason_refused() -> Result<(), String> {
    for effect in [
        quote::quote!(reload(module)),
        quote::quote!(reload(host, reason = " ")),
        quote::quote!(build),
        quote::quote!(build(value = 4, reason = "")),
    ] {
        holds(
            &refused(&one_setting(quote::quote! {
                default = 4, machine = none, origin = "reasoning: a choice",
                sources = "project", writer = author, takes_effect = #effect
            }))?,
            "the setting `shadow.cascades` waits for a reload or a build without saying why",
        )?;
    }
    Ok(())
}

#[test]
fn incomplete_declarations_refused() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit")]
        struct KitSettings {
            #[setting(default = 1, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            undocumented: u8,
            /// Nothing said.
            undeclared: u8,
            /// No default, no origin, no source, no writer.
            #[setting(group = none)]
            bare: u8,
        }
    };
    let text = refused(&input)?;
    for part in [
        "the setting `kit.undocumented` has no description: write a `///` comment, in English",
        "the field `undeclared` of `KitSettings` is not declared: every field of a set is a \
         setting",
        "the setting `kit.bare` has no default",
        "the setting `kit.bare` does not say where its default comes from",
        "the setting `kit.bare` does not say who may change it in a shipped game",
        "the setting `kit.bare` admits no source besides its default: it would be a constant",
        "the setting `kit.undocumented` has no group of render levels",
    ] {
        holds(&text, part)?;
    }
    // The field that says its group is not asked for one.
    if text.contains("`kit.bare` has no group") {
        return Err(format!("a field with its group is asked for one: {text}"));
    }
    Ok(())
}

#[test]
fn reflection_takes_no_second_default_nor_skip() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A second default.
            #[reflect(default = 3, range(0..=9), unit = "none")]
            #[setting(default = 1, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            twice: u8,
            /// Out of the reflection.
            #[reflect(skip)]
            #[setting(default = 1, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            hidden: u8,
        }
    };
    let text = refused(&input)?;
    holds(
        &text,
        "the default of `kit.twice` is written once, in `#[setting(default = …)]`",
    )?;
    holds(
        &text,
        "every field of a set is a setting: `skip` would take `kit.hidden` out of the reflection",
    )
}

/// What follows `skip` or `default` in `#[reflect(…)]`, and a `rename` that is no text, are
/// the reflection's to refuse: this derivation passes over them without a word and says its
/// own refusal, once.
#[test]
fn reflection_keys_are_refused_once_whatever_follows_them() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// Out of the reflection, with a value it does not take, and a name that is no text.
            #[reflect(rename = 3, skip true)]
            #[setting(default = 1, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            hidden: u8,
        }
    };
    holds(
        &refused(&input)?,
        "every field of a set is a setting: `skip` would take `kit.hidden` out of the reflection",
    )
}

#[test]
fn numbers_are_bounded_and_have_a_unit_at_compile_time() -> Result<(), String> {
    let code = written_by(
        derive,
        &one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a choice", sources = "project",
            writer = author
        }),
    )?;
    for part in [
        "the setting `shadow.cascades` holds numbers without bounds: `#[reflect(range(a..=b))]`",
        "the setting `shadow.cascades` holds numbers without a unit",
        "< ShadowSettings as :: t3dd_reflect :: Reflected > :: TYPE_DESC . fields [0usize] . range \
         . is_some ()",
        "< ShadowSettings as :: t3dd_reflect :: Reflected > :: TYPE_DESC . fields . len () == 1usize",
        "const fn admitted < T : :: t3dd_settings :: SettingType > () { } admitted :: < u8 >",
        ":: t3dd_reflect :: derive_support :: is_name_segment (\"shadow\")",
        ":: t3dd_reflect :: derive_support :: is_name_segment (\"cascades\")",
        ":: t3dd_reflect :: derive_support :: is_name_segment (\"shadow_budget\")",
    ] {
        holds(&code, part)?;
    }
    Ok(())
}

#[test]
fn renamed_field_names_its_setting() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "shadow", group = none)]
        struct ShadowSettings {
            /// The edge of the atlas.
            #[reflect(rename = "atlas_edge", range(256..=16384), unit = "px")]
            #[setting(default = derived(atlas_edge_rule, reads = ["gpu.*", "memory.allowed_bytes"]),
                      origin = "fact: gpu.memory_bytes", sources = "project, user, session",
                      writer = player)]
            atlas_size: u32,
        }
    };
    let code = written_by(derive, &input)?;
    holds(&code, "name : \"shadow.atlas_edge\"")?;
    holds(&code, "const ATLAS_SIZE")?;
    // A family read names its segments, the `*` aside.
    holds(
        &code,
        ":: t3dd_reflect :: derive_support :: is_name_segment (\"gpu\")",
    )
}

#[test]
fn attribute_forms_refused() -> Result<(), String> {
    for (setting, refusal) in [
        (
            quote::quote!(takes_effect = reload(resource("a", "b"), reason = "made at start")),
            "one name only",
        ),
        (quote::quote!(selects = group("a", "b")), "one name only"),
        (
            quote::quote!(default = by_host(dev = 1, shipped = 2)),
            "a default by host takes `development` and `shipped`",
        ),
        (
            quote::quote!(default = by_host(development = 1, development = 2)),
            "this key is given twice",
        ),
        (
            quote::quote!(default = derived(rule, read = ["memory.allowed_bytes"])),
            "a derived default says what it reads: `derived(rule, reads = [\"fact\", …])`",
        ),
        (
            quote::quote!(default = derived(rule, reads = ["memory.allowed_bytes"], extra)),
            "a derived default takes its rule and `reads`, nothing more",
        ),
        (
            quote::quote!(takes_effect = reload(world, reason = "made at start")),
            "a reload is of `resource(\"<name>\")`, `scene`, `module` or `host`",
        ),
        (
            quote::quote!(takes_effect = reload(module, why = "made at start")),
            "say why: `reason = \"…\"`",
        ),
        (
            quote::quote!(takes_effect = build(value = 4, reason = "fixed by the build", extra)),
            "the reason is the last key",
        ),
        (
            quote::quote!(group = all),
            "a group is `none` or its name in quotes: `group = \"shadow_budget\"`",
        ),
        (
            quote::quote!(deprecated(replaced_by = "shadow.count", removed = "0.4")),
            "a deprecation takes `replaced_by` and `removed_in`",
        ),
        (
            quote::quote!(only_in = shipped),
            "`shipped` is not `all`, `development` or `test`",
        ),
        (
            quote::quote!(origin = "guess: none"),
            "an origin is `measure: <bench and result file>`",
        ),
        (
            quote::quote!(sources = "project, disk"),
            "`disk` is not a source: `all_projects`, `project`, `platform`, `scene`, `user` or \
             `session`, separated by commas; the default is always one",
        ),
        (
            quote::quote!(sources = "user, user"),
            "the source `user` is given twice",
        ),
        (
            quote::quote!(machine = some),
            "`machine = none` is the one value",
        ),
        (
            quote::quote!(writer = nobody),
            "`nobody` is not `author` or `player`",
        ),
        (
            quote::quote!(scope = world),
            "`world` is not a scope: `global`, `track`, `output` or `user`",
        ),
        (
            quote::quote!(writer = player, writer = author),
            "this key is given twice",
        ),
        (
            quote::quote!(admin = true),
            "`admin` takes no value: write `admin` alone",
        ),
        (
            quote::quote!(simulation("yes")),
            "`simulation` takes no value: write `simulation` alone",
        ),
        (quote::quote!(admin, admin), "this key is given twice"),
        (quote::quote!(colour = 3), "a setting takes `default`"),
        (
            quote::quote!(default = by_host(development = 1)),
            "a default by host gives both values",
        ),
        (
            quote::quote!(default = derived(rule, reads = [])),
            "a derived default reads one fact or setting at least",
        ),
        (
            quote::quote!(takes_effect = later),
            "a setting takes effect at `next_boundary`",
        ),
        (
            quote::quote!(selects = level("render")),
            "a selector chooses a profile of a `group(\"…\")`",
        ),
        (
            quote::quote!(deprecated(replaced_by = "kit.new")),
            "a deprecation names its replacement and the version that removes it",
        ),
    ] {
        holds(&refused(&one_setting(setting))?, refusal)?;
    }
    // An attribute that does not read does not hide the refusals of the other fields.
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// No writer.
            #[setting(default = true, machine = none, origin = "reasoning: a test",
                      sources = "project")]
            first: bool,
            /// A writer that does not exist.
            #[setting(default = true, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = nobody)]
            second: bool,
        }
    };
    let text = refused(&input)?;
    holds(
        &text,
        "the setting `kit.first` does not say who may change it in a shipped game",
    )?;
    holds(&text, "`nobody` is not `author` or `player`")
}

#[test]
fn set_shapes_refused() -> Result<(), String> {
    for (input, refusal) in [
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                struct KitSettings<T> { value: T }
            },
            "a set of settings has no parameter",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                struct KitSettings(u8);
            },
            "a set of settings is a structure with named fields",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                enum KitSettings { On }
            },
            "a set of settings is a structure with named fields",
        ),
        (
            parse_quote! {
                #[settings(group = none)]
                struct KitSettings {}
            },
            "a set of settings says its domain",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none, owner = "me")]
                struct KitSettings {}
            },
            "a set takes `domain`, `group`, `check` and `outweighs`",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none, outweighs = kit_floor, outweighs = kit_floor)]
                struct KitSettings {}
            },
            "this key is given twice",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                struct KitSettings {
                    /// Named like the declaration.
                    #[setting(default = true, machine = none, origin = "reasoning: a test",
                              sources = "project", writer = author)]
                    decl: bool,
                }
            },
            "the field `decl` would make the constant `DECL`, which holds the declaration of \
             the set, `KitSettings::DECL`",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                struct KitSettings {
                    /// Named like the declaration once in capitals.
                    #[reflect(rename = "decl_flag")]
                    #[setting(default = true, machine = none, origin = "reasoning: a test",
                              sources = "project", writer = author)]
                    Decl: bool,
                }
            },
            "the field `Decl` would make the constant `DECL`, which holds the declaration of \
             the set",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                struct KitSettings {
                    /// A setting whose default has a constant.
                    #[setting(default = true, machine = none, origin = "reasoning: a test",
                              sources = "project", writer = author)]
                    flag: bool,
                    /// Named like the constant of the default of the other.
                    #[setting(default = true, machine = none, origin = "reasoning: a test",
                              sources = "project", writer = author)]
                    flag_default: bool,
                }
            },
            "`KitSettings::FLAG_DEFAULT` would hold both the default of `kit.flag` and the \
             setting `kit.flag_default`: rename the field",
        ),
        (
            parse_quote! {
                #[settings(domain = "kit", group = none)]
                struct KitSettings {
                    /// Named like the texts of the declaration.
                    #[setting(default = true, machine = none, origin = "reasoning: a test",
                              sources = "project", writer = author)]
                    decl_texts: bool,
                }
            },
            "`KitSettings::DECL_TEXTS` would hold both the texts of its declaration and the \
             setting `kit.decl_texts`",
        ),
    ] {
        holds(&refused(&input)?, refusal)?;
    }
    Ok(())
}

#[test]
fn a_set_checks_its_combinations_and_selects() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "render", group = "render_level", check = levels_valid)]
        struct LevelSettings {
            /// The level of rendering.
            #[setting(default = high(), machine = none, origin = "reasoning: a test",
                      sources = "project, user", writer = player,
                      selects = group("render_level"), group = none)]
            level: NameId,
            /// A free profile.
            #[setting(default = false, machine = none, origin = "reasoning: a test",
                      sources = "session", writer = author, selects = free("demo"))]
            demo: bool,
        }
    };
    let code = written_by(derive, &input)?;
    for part in [
        "check : :: core :: option :: Option :: Some (levels_valid as :: t3dd_settings :: SetCheck)",
        "outweighs : :: core :: option :: Option :: None",
        "group : :: t3dd_settings :: GroupName :: Named (\"render_level\")",
        "selects : :: core :: option :: Option :: Some (:: t3dd_settings :: Selects :: Group \
         (\"render_level\"))",
        "group : :: core :: option :: Option :: Some (:: t3dd_settings :: GroupName :: None)",
        "selects : :: core :: option :: Option :: Some (:: t3dd_settings :: Selects :: Free \
         (\"demo\"))",
    ] {
        holds(&code, part)?;
    }
    Ok(())
}

/// A set that says which of its settings outweighs another gives the rule to its declaration
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
#[test]
fn a_set_gives_its_rule_of_outweighing() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none, outweighs = kit_floor)]
        struct KitSettings {
            /// The value asked.
            #[setting(default = 4, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author)]
            wanted: u32,
        }
    };
    holds(
        &written_by(derive, &input)?,
        "outweighs : :: core :: option :: Option :: Some (kit_floor as :: t3dd_settings :: \
         SetOutweighs)",
    )
}

#[test]
fn choice_values_are_ranks_of_variants() -> Result<(), String> {
    let expand = |input: DeriveInput| -> Result<String, String> {
        let code = choice::derive(&input)
            .map(|code| code.to_string())
            .map_err(|error| error.to_string())?;
        syn::parse_str::<syn::File>(&code).map_err(|error| format!("{error}: {code}"))?;
        Ok(code)
    };
    let rank_match = "match choice { Policy :: Clamp => 0 , Policy :: Refuse => 1 , Policy :: \
                      HdrPq => 2 , }";
    let from_rank_match = "match rank { 0 => :: core :: option :: Option :: Some (Policy :: \
                           Clamp) , 1 => :: core :: option :: Option :: Some (Policy :: Refuse) \
                           , 2 => :: core :: option :: Option :: Some (Policy :: HdrPq) , _ => \
                           :: core :: option :: Option :: None , }";
    // Without the option, the value is written by the rank and read back by the variant of a
    // rank, two functions of the derivation alone: nothing public on the type.
    let bare = expand(parse_quote! {
        enum Policy { Clamp, Refuse = 7, HdrPq }
    })?;
    for part in [
        "impl :: t3dd_settings :: SettingType for Policy",
        "const fn rank (choice : & Policy) -> usize",
        rank_match,
        "const fn from_rank (rank : usize) -> :: core :: option :: Option < Policy >",
        from_rank_match,
        ":: t3dd_settings :: SettingValue :: Choice (rank (self) as u16)",
        "from_rank (usize :: from (* rank)) . ok_or (:: t3dd_settings :: KindMismatch)",
        "_ => :: core :: result :: Result :: Err (:: t3dd_settings :: KindMismatch)",
    ] {
        holds(&bare, part)?;
    }
    for absent in [
        "pub const ALL",
        "pub const fn rank",
        "pub const fn from_rank",
    ] {
        if bare.contains(absent) {
            return Err(format!("`{absent}` written without the option: {bare}"));
        }
    }
    // `table`: `ALL` and `rank` on the type, the variant of a rank still the derivation's.
    let table = expand(parse_quote! {
        #[setting_choice(table)]
        enum Policy { Clamp, Refuse, HdrPq }
    })?;
    // The table is the macro's, with the words asked: never a second writing of it.
    let invoked = |words: &str| {
        format!(
            ":: t3dd_settings :: define_choice_table ! (Policy {{ Clamp , Refuse , HdrPq }}{words})"
        )
    };
    for part in [
        invoked("").as_str(),
        "const fn rank (choice : & Policy) -> usize { Policy :: rank (* choice) }",
        "const fn from_rank (rank : usize) -> :: core :: option :: Option < Policy >",
    ] {
        holds(&table, part)?;
    }
    if table.contains("pub const") {
        return Err(format!(
            "the table written by the derivation itself: {table}"
        ));
    }
    // `table, read`: `from_rank` on the type, the value read back by it.
    let read = expand(parse_quote! {
        #[setting_choice(table, read)]
        enum Policy { Clamp, Refuse, HdrPq }
    })?;
    for part in [
        invoked(" read").as_str(),
        "Policy :: from_rank (usize :: from (* rank)) . ok_or (:: t3dd_settings :: KindMismatch)",
    ] {
        holds(&read, part)?;
    }
    if read.contains("const fn from_rank") {
        return Err(format!("`from_rank` written beside the table: {read}"));
    }
    // `table, byte` and `table, read, byte, wide`: the words passed on, in the order of the macro.
    let byte = expand(parse_quote! {
        #[setting_choice(table, byte)]
        enum Policy { Clamp, Refuse, HdrPq }
    })?;
    holds(&byte, &invoked(" byte"))?;
    let read_byte_wide = expand(parse_quote! {
        #[setting_choice(wide, table, byte, read)]
        enum Policy { Clamp, Refuse, HdrPq }
    })?;
    holds(&read_byte_wide, &invoked(" read byte wide"))?;
    // `table, read, crate`: the table inside the crate of the type, never public.
    let inner = expand(parse_quote! {
        #[setting_choice(table, read, crate)]
        enum Policy { Clamp, Refuse, HdrPq }
    })?;
    holds(
        &inner,
        ":: t3dd_settings :: define_choice_table ! (pub (crate) Policy { Clamp , Refuse , HdrPq } \
         read)",
    )?;
    // The two words in two attributes, `read` first: the same as in one.
    let apart = expand(parse_quote! {
        #[setting_choice(read)]
        #[setting_choice(table)]
        enum Policy { Clamp, Refuse, HdrPq }
    })?;
    if apart != read {
        return Err(format!("two attributes differ from one: {apart}"));
    }
    // A word unknown, a word twice, and `read`, `byte`, `wide` or `crate` without `table` are
    // refused.
    choices_refused(&[
        (
            parse_quote! { #[setting_choice(list)] enum Policy { Clamp } },
            "`setting_choice` takes `table`, `read`, `byte`, `wide` and `crate`",
        ),
        (
            parse_quote! { #[setting_choice(table, table)] enum Policy { Clamp } },
            "a word of `setting_choice` read twice",
        ),
        (
            parse_quote! { #[setting_choice(read)] enum Policy { Clamp } },
            "`read`, `byte`, `wide` and `crate` speak of the table: they come with `table`",
        ),
        (
            parse_quote! { #[setting_choice(byte)] enum Policy { Clamp } },
            "`read`, `byte`, `wide` and `crate` speak of the table: they come with `table`",
        ),
        (
            parse_quote! { #[setting_choice(wide)] enum Policy { Clamp } },
            "`read`, `byte`, `wide` and `crate` speak of the table: they come with `table`",
        ),
        (
            parse_quote! { #[setting_choice(crate)] enum Policy { Clamp } },
            "`read`, `byte`, `wide` and `crate` speak of the table: they come with `table`",
        ),
    ])
}

#[test]
fn choice_shapes_refused() -> Result<(), String> {
    choices_refused(&[
        (
            parse_quote! { enum Mode { Off, Level(u8) } },
            "the variant `Level` of the closed choice `Mode` holds fields",
        ),
        (
            parse_quote! { enum Mode {} },
            "a closed choice has one variant at least",
        ),
        (
            parse_quote! { struct Mode { on: bool } },
            "a closed choice is an enumeration of variants without fields",
        ),
        (
            parse_quote! { enum Mode<T> { Off, On(T) } },
            "a closed choice has no parameter",
        ),
    ])
}

#[test]
fn keyed_former_name_holds_its_key_once() -> Result<(), String> {
    // Without its `*`, every key would read the same former name, and the freeze would refuse
    // the set for a name given twice (`001-socle-du-moteur-et-reglages/186-reglages-decision-011-validation.md`, point 9).
    let keyed = |renamed: &str, replaced_by: &str| -> DeriveInput {
        parse_quote! {
            #[settings(domain = "kit", group = none)]
            struct KitSettings {
                /// The level of each channel.
                #[reflect(range(0..=9), unit = "none")]
                #[setting(default = 2, machine = none, origin = "reasoning: a test",
                          sources = "project", writer = author, keys = "kit_channels",
                          renamed_from = [#renamed],
                          deprecated(replaced_by = #replaced_by, removed_in = "0.4"))]
                level: KeyedSetting<u32>,
            }
        }
    };
    // No `*`, two, or one inside a segment: each refused with the same rule.
    for former in ["kit.former_level", "kit.*.former.*", "kit.former_*"] {
        holds(
            &refused(&keyed(former, "kit.level_max"))?,
            &format!(
                "the former name `{former}` of the setting per key `kit.level.*` does not hold \
                 one `*`, a whole segment, wherever it is (first, in the middle or last)"
            ),
        )?;
    }
    // With its `.*`, accepted; a replacement need not end with it (a setting per key may be
    // replaced by a single setting), and may (by another setting per key).
    written_by(derive, &keyed("kit.former_level.*", "kit.level_max")).map(drop)?;
    written_by(derive, &keyed("kit.former_level.*", "kit.level_max.*")).map(drop)
}

#[test]
fn former_name_with_a_key_only_per_key() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "demo", group = none)]
        struct DemoSettings {
            /// Fog.
            #[setting(default = false, machine = none, origin = "reasoning: off",
                      sources = "project", writer = author, renamed_from = ["demo.old_fog.*"])]
            fog: bool,
        }
    };
    holds(
        &refused(&input)?,
        "the former name `demo.old_fog.*` of the setting `demo.fog` holds a segment `*`: only \
         a setting per key takes a former name with a `*`",
    )
}

#[test]
fn one_segment_names_are_checked_whole() -> Result<(), String> {
    // A group, a set of keys, a rebuilt part, a selected profile, a reloaded resource: one
    // segment each, a dot refused (`001-socle-du-moteur-et-reglages/186-reglages-decision-011-validation.md`, point 10).
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "shadow", group = "shadow.budget")]
        struct ShadowSettings {
            /// Cascades of the directional light.
            #[reflect(range(1..=8), unit = "count(cascades)")]
            #[setting(default = 4, machine = none, origin = "reasoning: a choice",
                      sources = "project", writer = author, group = "cascade.level",
                      rebuilds = ["gpu.memory"],
                      takes_effect = reload(resource("shadow.atlas"), reason = "made at start"))]
            cascades: u8,
            /// The channels.
            #[reflect(range(0..=9), unit = "none")]
            #[setting(default = 1, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author, keys = "kit.channels",
                      selects = free("demo.mode"))]
            level: KeyedSetting<u8>,
        }
    };
    let code = written_by(derive, &input)?;
    for whole in [
        "shadow.budget",
        "cascade.level",
        "gpu.memory",
        "shadow.atlas",
        "kit.channels",
        "demo.mode",
    ] {
        holds(
            &code,
            &format!(":: t3dd_reflect :: derive_support :: is_name_segment (\"{whole}\")"),
        )?;
    }
    Ok(())
}

#[test]
fn setting_of_the_build_needs_no_source() -> Result<(), String> {
    // Fixed by the build, it is in no file: no source, and none written.
    let built = one_setting(quote::quote! {
        default = 4, machine = none, origin = "reasoning: a choice", writer = author,
        takes_effect = build(value = CASCADES_BUILT, reason = "the cascades are compiled in")
    });
    let code = written_by(derive, &built)?;
    holds(
        &code,
        "sources : :: t3dd_settings :: SourceSet :: of (& [])",
    )?;
    // The set starts with the value compiled in; the declaration keeps the default beside it.
    holds(&code, "cascades : CASCADES_BUILT")?;
    holds(
        &code,
        "DefaultRule :: Built { declared : || { let declared : u8 = 4 ;",
    )?;
    // Any other setting without a source is refused: it would be a constant.
    let constant = one_setting(quote::quote! {
        default = 4, machine = none, origin = "reasoning: a choice", writer = author
    });
    holds(
        &refused(&constant)?,
        "the setting `shadow.cascades` admits no source besides its default: it would be a \
         constant",
    )
}

/// Fault seen: a setting of the build that declared its default alone was shown at that default,
/// whatever the build gave it.
#[test]
fn setting_of_the_build_says_its_compiled_value() -> Result<(), String> {
    holds(
        &refused(&one_setting(quote::quote! {
            default = 4, machine = none, origin = "reasoning: a choice", writer = author,
            takes_effect = build(reason = "the cascades are compiled in")
        }))?,
        "the setting `shadow.cascades` is fixed by the build without saying the value this build \
         was compiled with",
    )?;
    holds(
        &refused(&one_setting(quote::quote! {
            default = by_host(development = 4, shipped = 2), machine = none,
            origin = "reasoning: a choice", writer = author,
            takes_effect = build(value = 4, reason = "the cascades are compiled in")
        }))?,
        "its default is the one value a build takes when it says nothing",
    )
}

#[test]
fn setting_of_the_build_with_a_source_is_refused() -> Result<(), String> {
    let input = one_setting(quote::quote! {
        default = 4, machine = none, origin = "reasoning: a choice", sources = "project",
        writer = author, takes_effect = build(value = CASCADES_BUILT, reason = "the cascades are compiled in")
    });
    holds(
        &refused(&input)?,
        "the setting `shadow.cascades` is fixed by the build: no file sets it, it declares no \
         source",
    )
}

#[test]
fn a_length_on_a_setting_per_key_is_refused() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[settings(domain = "kit", group = none)]
        struct KitSettings {
            /// A setting per key that bounds a length.
            #[reflect(length(1..=4), unit = "none")]
            #[setting(default = 6, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author, keys = "kit_channels")]
            level: KeyedSetting<u32>,
        }
    };
    holds(
        &refused(&input)?,
        "the setting per key `kit.level.*` bounds a length",
    )
}
