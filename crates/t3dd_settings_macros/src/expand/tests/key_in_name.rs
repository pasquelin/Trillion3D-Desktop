//! The key of a setting per key placed in its name by `name = "…"` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`,
//! amendment 20, point 4): what the derivation writes, and each of its refusals, whose text
//! says what to write.

use proc_macro2::TokenStream;
use syn::{DeriveInput, Type, parse_quote};

use super::{count, holds, refused};
use crate::expand::derive;
use t3dd_macro_support::test_support::written_by;

/// The set `FrameFamilyBudgets`, of one setting `budget_permille` of type `ty`, its attribute
/// `#[setting(…)]` ending with `setting`, which gives its default.
fn budgets(ty: &Type, setting: &TokenStream) -> DeriveInput {
    parse_quote! {
        #[settings(domain = "frame", group = none)]
        struct FrameFamilyBudgets {
            /// The budget of one family.
            #[reflect(range(1..=1000), unit = "none")]
            #[setting(origin = "reasoning: a test", sources = "project", writer = author,
                      #setting)]
            budget_permille: #ty,
        }
    }
}

/// A fixed default.
fn fixed() -> TokenStream {
    quote::quote!(default = 1, machine = none)
}

/// The setting per key `budget_permille`, of the keys `frame_families`, at a fixed default, its
/// attribute ending with `more`.
fn per_key(more: &TokenStream) -> DeriveInput {
    let fixed = fixed();
    budgets(
        &parse_quote!(KeyedSetting<u32>),
        &quote::quote!(#fixed, keys = "frame_families", #more),
    )
}

/// The setting per key `budget_permille`, named `name`.
fn keyed(name: &str) -> DeriveInput {
    per_key(&quote::quote!(name = #name))
}

/// The text of the refusal of the name `name` of the setting per key.
fn refusal_of(name: &str) -> Result<String, String> {
    refused(&keyed(name))
}

#[test]
fn keyed_name_with_the_key_in_the_middle_is_written() -> Result<(), String> {
    let code = written_by(derive, &keyed("frame.family.*.budget_permille"))?;
    syn::parse_str::<syn::File>(&code).map_err(|error| format!("{error}: {code}"))?;
    holds(&code, "name : \"frame.family.*.budget_permille\"")?;
    holds(
        &code,
        "keys : :: core :: option :: Option :: Some (\"frame_families\")",
    )?;
    // What it writes between the domain and the field is checked at compile time.
    holds(
        &code,
        ":: t3dd_reflect :: derive_support :: is_name_segment (\"family\")",
    )?;
    // The name of the key at the end is written nowhere.
    if code.contains("frame.budget_permille.*") {
        return Err(format!(
            "the name with the key at the end is written: {code}"
        ));
    }
    Ok(())
}

#[test]
fn keyed_name_with_the_key_at_the_end_writes_the_same_declaration() -> Result<(), String> {
    // Written or not, the name with the key at the end is today's: the same expansion, token
    // for token.
    let without = written_by(derive, &per_key(&TokenStream::new()))?;
    let with = written_by(derive, &keyed("frame.budget_permille.*"))?;
    if with == without {
        Ok(())
    } else {
        Err(format!("{with}\nis not\n{without}"))
    }
}

#[test]
fn keyed_name_with_two_stars_is_refused() -> Result<(), String> {
    holds(
        &refusal_of("frame.*.family.*.budget_permille")?,
        "the name `frame.*.family.*.budget_permille` of the setting per key `budget_permille` \
         of `FrameFamilyBudgets` holds more than one `*`: one key per setting, one `*`, a whole \
         segment, e.g. `frame.*.budget_permille`",
    )
}

#[test]
fn keyed_name_with_a_star_inside_a_segment_is_refused() -> Result<(), String> {
    holds(
        &refusal_of("frame.family_*.budget_permille")?,
        "the name `frame.family_*.budget_permille` of the setting per key `budget_permille` of \
         `FrameFamilyBudgets` holds a `*` inside a segment: the `*` is a whole segment, between \
         two dots or at the end, e.g. `frame.*.budget_permille`",
    )
}

#[test]
fn keyed_name_without_a_star_is_refused() -> Result<(), String> {
    holds(
        &refusal_of("frame.family.budget_permille")?,
        "the name `frame.family.budget_permille` of the setting per key `budget_permille` of \
         `FrameFamilyBudgets` has no `*`: write where each key goes, a whole segment, e.g. \
         `frame.*.budget_permille`; without `name`, the key goes at the end",
    )
}

#[test]
fn name_on_a_setting_without_key_is_refused() -> Result<(), String> {
    // One value, an optional one or a list: none is a setting per key.
    let fixed = fixed();
    let types: Vec<Type> = vec![
        parse_quote!(u32),
        parse_quote!(Option<u32>),
        parse_quote!(SettingList<u32>),
    ];
    for ty in &types {
        holds(
            &refused(&budgets(
                ty,
                &quote::quote!(#fixed, name = "frame.family.*.budget_permille"),
            ))?,
            "the setting `frame.budget_permille` is not a setting per key: `name` places the key \
             of a setting per key (a field `KeyedSetting<T>` with `keys = \"…\"`); any other \
             setting is named after its domain and its field, renamed by \
             `#[reflect(rename = \"…\")]`",
        )?;
    }
    Ok(())
}

#[test]
fn keyed_name_outside_its_domain_is_refused() -> Result<(), String> {
    // The `*` in place of the domain is outside it too, and so is a domain that only starts
    // like it.
    for name in [
        "family.*.budget_permille",
        "*.budget_permille",
        "frame_x.*.budget_permille",
    ] {
        holds(
            &refusal_of(name)?,
            &format!(
                "the name `{name}` of the setting per key `budget_permille` of \
                 `FrameFamilyBudgets` does not start with the domain `frame` of the set, then a \
                 dot: write the full name, e.g. `frame.*.budget_permille`"
            ),
        )?;
    }
    Ok(())
}

#[test]
fn keyed_name_not_ending_with_its_field_is_refused() -> Result<(), String> {
    for name in ["frame.family.*.budget", "frame.*"] {
        holds(
            &refusal_of(name)?,
            &format!(
                "the name `{name}` of the setting per key `budget_permille` of \
                 `FrameFamilyBudgets` does not end with its field `budget_permille` once its \
                 `*` is taken out, e.g. `frame.*.budget_permille`; to change the last word, \
                 rename the field (`#[reflect(rename = \"…\")]`)"
            ),
        )?;
    }
    Ok(())
}

#[test]
fn keyed_name_outside_the_grammar_is_refused_at_compile_time() -> Result<(), String> {
    // The segments of the domain and of the field have their own checks; those written between
    // them are checked here, an empty one too.
    for (name, segment) in [
        ("frame.Family.*.budget_permille", "Family"),
        ("frame..*.budget_permille", ""),
    ] {
        // The condition and its message, in one assertion.
        holds(
            &written_by(derive, &keyed(name))?,
            &format!(
                ":: core :: assert ! (:: t3dd_reflect :: derive_support :: is_name_segment \
                 (\"{segment}\") , \"{{}}\" , \"the name `{name}` of the setting per key \
                 `budget_permille` of `FrameFamilyBudgets` is outside the grammar of names: \
                 segments `[a-z][a-z0-9_]*` joined by dots, and one `*`, e.g. \
                 `frame.*.budget_permille`\") ;"
            ),
        )?;
    }
    Ok(())
}

#[test]
fn keyed_former_name_and_replacement_may_hold_the_key_in_the_middle() -> Result<(), String> {
    let code = written_by(
        derive,
        &per_key(&quote::quote!(
            name = "frame.family.*.budget_permille",
            renamed_from = ["frame.family_budget.*", "frame.former.*.budget"],
            deprecated(
                replaced_by = "frame.group.*.budget_permille",
                removed_in = "0.4"
            )
        )),
    )?;
    // Each segment but the `*` is checked at compile time; the `*` never is, which would
    // refuse every such name.
    for segment in ["family_budget", "former", "budget", "group"] {
        holds(
            &code,
            &format!(":: t3dd_reflect :: derive_support :: is_name_segment (\"{segment}\")"),
        )?;
    }
    if count(&code, "is_name_segment (\"*\")") != 0 {
        return Err(format!("the `*` of a name is checked as a segment: {code}"));
    }
    holds(
        &code,
        "renamed_from : & [\"frame.family_budget.*\" , \"frame.former.*.budget\"]",
    )
}

#[test]
fn keyed_replacement_with_a_misplaced_key_is_refused() -> Result<(), String> {
    for replaced_by in [
        "frame.*.group.*.budget_permille",
        "frame.group_*.budget_permille",
    ] {
        holds(
            &refused(&per_key(&quote::quote!(
                deprecated(replaced_by = #replaced_by, removed_in = "0.4")
            )))?,
            &format!(
                "the replacement `{replaced_by}` of the setting per key \
                 `frame.budget_permille.*` holds more than one `*`, or a `*` inside a segment: a \
                 setting per key gives way to one setting, without `*`, or to a setting per key, \
                 whose one `*` is a whole segment, wherever it is"
            ),
        )?;
    }
    Ok(())
}

#[test]
fn a_rule_reads_the_keys_of_a_name_by_its_prefix_only() -> Result<(), String> {
    let reading = |read: &str| {
        written_by(
            derive,
            &budgets(
                &parse_quote!(KeyedSetting<u32>),
                &quote::quote!(
                    default = derived(budget_rule, reads = [#read]),
                    keys = "frame_families"
                ),
            ),
        )
    };
    // A family by its prefix, its `*` last: it reads every name under the prefix, the keys
    // of a name with its `*` in the middle too.
    let family = reading("frame.family.*")?;
    if count(&family, "is_name_segment (\"*\")") != 0 {
        return Err(format!(
            "the `*` of a family is checked as a segment: {family}"
        ));
    }
    // A `*` elsewhere in a read is a segment outside the grammar: refused at compile time.
    holds(
        &reading("frame.family.*.budget_permille")?,
        "is_name_segment (\"*\") && :: t3dd_reflect :: derive_support :: is_name_segment \
         (\"budget_permille\") , \"{}\" , \"the read `frame.family.*.budget_permille` of the \
         setting `frame.budget_permille.*` is outside the grammar of names: segments \
         `[a-z][a-z0-9_]*` joined by dots\") ;",
    )
}
