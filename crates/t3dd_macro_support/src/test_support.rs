//! What the tests of the crates of procedural macros share, and nothing a macro ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids shared between crates;
//! `008-modules-et-compilation/amendements/058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois.md`): a text read spaces aside, a part looked for in it, and
//! the code a derivation writes, as text.

use proc_macro2::TokenStream;
use syn::DeriveInput;

/// `text` without its spaces, so that a search does not depend on how tokens are printed.
pub fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether `text` holds `part`, spaces aside; the failure says both.
pub fn holds(text: &str, part: &str) -> Result<(), String> {
    if compact(text).contains(&compact(part)) {
        Ok(())
    } else {
        Err(format!("`{part}` is not in: {text}"))
    }
}

/// The code `derive` writes for `input`, as text; a failure that names the type when it refuses.
pub fn written_by(
    derive: fn(&DeriveInput) -> syn::Result<TokenStream>,
    input: &DeriveInput,
) -> Result<String, String> {
    derive(input)
        .map(|code| code.to_string())
        .map_err(|error| format!("`{}` was refused: {error}", input.ident))
}
