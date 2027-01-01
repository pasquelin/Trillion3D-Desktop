//! The limit a fact of the machine gives to a setting, `fact_limit(max = "…")`
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`,
//! point 13): what the derivation writes, and each of its refusals, whose text says what to write.

use proc_macro2::TokenStream;
use syn::{DeriveInput, Type, parse_quote};

use super::{holds, refused};
use crate::expand::derive;
use t3dd_macro_support::test_support::written_by;

/// The set `MemorySettings`, of one setting `budget_bytes` of type `ty`, its attribute
/// `#[setting(…)]` ending with `setting`.
fn budget(ty: &Type, setting: &TokenStream) -> DeriveInput {
    parse_quote! {
        #[settings(domain = "memory", group = none)]
        struct MemorySettings {
            /// The budget.
            #[reflect(range(1..=1000), unit = "bytes")]
            #[setting(default = 1, machine = none, origin = "reasoning: a test",
                      sources = "project", writer = author, #setting)]
            budget_bytes: #ty,
        }
    }
}

/// The refusal of `fact_limit` written as `limit` on a plain setting.
fn refusal_of(limit: &TokenStream) -> Result<String, String> {
    refused(&budget(&parse_quote!(u64), limit))
}

/// Fault caught: a side written in the place of the other, or a method that gives none.
#[test]
fn fact_limit_is_written_for_the_fields_that_declare_one() -> Result<(), String> {
    let code = written_by(
        derive,
        &budget(
            &parse_quote!(u64),
            &quote::quote!(fact_limit(max = "memory.allowed_bytes")),
        ),
    )?;
    for part in [
        "const DECL_FACT_LIMITS : & 'static [:: t3dd_settings :: FactLimit] = & \
         [:: t3dd_settings :: FactLimit { field : :: t3dd_settings :: FieldIndex (0u16) , \
         min : :: core :: option :: Option :: None , \
         max : :: core :: option :: Option :: Some (\"memory.allowed_bytes\") }] ;",
        "fn fact_limits (& self) -> & 'static [:: t3dd_settings :: FactLimit] { \
         Self :: DECL_FACT_LIMITS }",
    ] {
        holds(&code, part)?;
    }
    Ok(())
}

/// Fault caught: an empty `fact_limit()` taken for a setting without a limit.
#[test]
fn fact_limit_without_a_side_is_refused() -> Result<(), String> {
    holds(
        &refusal_of(&quote::quote!(fact_limit()))?,
        "a limit by a fact names one fact at least: `fact_limit(max = \"memory.allowed_bytes\")`",
    )
}

/// Fault caught: the second fact silently taken, or a side of another name passed over.
#[test]
fn fact_limit_side_given_twice_is_refused() -> Result<(), String> {
    holds(
        &refusal_of(&quote::quote!(fact_limit(
            max = "memory.allowed_bytes",
            max = "memory.total_bytes"
        )))?,
        t3dd_macro_support::GIVEN_TWICE,
    )?;
    holds(
        &refusal_of(&quote::quote!(fact_limit(most = "memory.allowed_bytes")))?,
        "a limit by a fact takes `min` and `max`, each the name of a fact",
    )
}

/// Fault caught: a family, which a derived default reads, taken for the name of one fact.
#[test]
fn fact_limit_naming_a_family_is_refused() -> Result<(), String> {
    holds(
        &refusal_of(&quote::quote!(fact_limit(max = "memory.*")))?,
        "the limit `memory.*` of the setting `memory.budget_bytes` is a family of facts: a limit \
         is one number, name one whole fact, e.g. `memory.allowed_bytes`",
    )
}

/// Fault caught: a name no fact can have, left to the start of the program.
#[test]
fn fact_limit_outside_the_grammar_is_refused() -> Result<(), String> {
    holds(
        &written_by(
            derive,
            &budget(
                &parse_quote!(u64),
                &quote::quote!(fact_limit(min = "memory.Allowed")),
            ),
        )?,
        "is_name_segment (\"Allowed\") , \"{}\" , \"the limit by a fact `memory.Allowed` of the \
         setting `memory.budget_bytes` is outside the grammar of names: segments \
         `[a-z][a-z0-9_]*` joined by dots\") ;",
    )
}

/// Fault caught: a limit declared for every key, which no resolution reads by key.
#[test]
fn fact_limit_on_a_keyed_setting_is_refused() -> Result<(), String> {
    holds(
        &refused(&budget(
            &parse_quote!(KeyedSetting<u64>),
            &quote::quote!(
                keys = "device_classes",
                fact_limit(max = "memory.allowed_bytes")
            ),
        ))?,
        "the setting per key `memory.budget_bytes.*` takes a limit by a fact: no setting per key \
         has one; bound each value with `range(…)`",
    )
}

/// Fault caught: a value fixed by the build said to be brought within a limit of the machine.
#[test]
fn fact_limit_on_a_build_setting_is_refused() -> Result<(), String> {
    holds(
        &refusal_of(&quote::quote!(
            takes_effect = build(value = 1, reason = "a test"),
            fact_limit(max = "memory.allowed_bytes")
        ))?,
        "the setting `memory.budget_bytes` is fixed by the build and takes a limit by a fact: a \
         build is made before the machine is known; take `fact_limit` out",
    )
}
