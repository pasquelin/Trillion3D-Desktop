//! `#[derive(Reflect)]`: the one static description of a type, for the commands, the
//! settings, the scene, the network and the inspector of the editor.
//!
//! Work package P1, lot L2. Design: `docs/design/ecs.md` (§3.14, §4, §14; amendments 2 to 5,
//! §15).
//!
//! The derivation writes what a person would write by hand with the constructors of
//! `t3dd_reflect` (`TypeDesc::structure`, `FieldDesc::of`, `with_*`), so that a derived
//! descriptor is equal to its twin written by hand; and the `Reflect` of the type, a `match`
//! on the rank of each field, in safe Rust. Its expansion names `::t3dd_reflect`, which the
//! crate that derives depends on. A type without parameter only: its descriptor is one
//! static description.
//!
//! ```
//! # use t3dd_base::RawHandle;
//! #[derive(Default, t3dd_reflect_macros::Reflect)]
//! #[reflect(name = "physics.rigid_body", version = 2, alias("physics.body"))]
//! struct RigidBody {
//!     /// The mass of the body.
//!     #[reflect(range(0.0..=1.0e6), unit = "kg")]
//!     mass: f32,
//!     #[reflect(color_space = "linear_srgb", editor(display = "color"))]
//!     debug_tint: [f32; 3],
//!     #[reflect(skip)]
//!     cache: Vec<u8>,
//! }
//!
//! use t3dd_reflect::Reflected;
//! assert_eq!(RigidBody::TYPE_DESC.fields.len(), 2);
//! assert!(RigidBody::starting().is_some());
//! ```
//!
//! # The attributes
//!
//! On the type, `#[reflect(…)]`:
//!
//! | Key | Meaning |
//! |-----|---------|
//! | `name = "module.name"` | the stable name, required |
//! | `version = N` | the version the author sets, `1` when not said |
//! | `alias("module.former", …)` | former stable names, read only when a name is unknown |
//! | `relation` | a link type: a composite of kind `relation` |
//! | `default` | the starting value is the `Default` of the type, checked |
//! | `editor(title = "…", category = "…", display = "…", hidden)` | the level "texts" |
//!
//! The starting value of the type is its `Default` when it implements one, found at compile
//! time; otherwise, for a structure, a `default` on every field; otherwise none.
//!
//! On a field: `rename = "…"`, `alias("…", …)`, `skip`, `default` or `default = expr`,
//! `range(a..=b)`, `length(a..=b)`, `pattern = "…"` (the subset of `t3dd_reflect`),
//! `unit = "…"` (the closed list; a count is `count(<noun>)`), `color_space = "…"`,
//! `replicate = bool`, `saved = bool`, `read_only`, `quantize = "domain.setting"`,
//! `text_key`, `timecode(format = "24000/1001", drop_frame = false)` or
//! `timecode(format_field = "…")`, and `editor(title, category, group, order, display,
//! hidden, multi_edit)`. A reference to an entity, a link and a stable identity are never
//! edited across several objects.
//!
//! On a variant: `rename = "…"`, `alias("…", …)`, `editor(title = "…")`. A variant is named
//! by its name in `snake_case`.
//!
//! The documentation of the type, of each field and of each variant comes from their `///`
//! comments, kept with the option `descriptions` of `t3dd_reflect` only.
//!
//! # Refused at compile time
//!
//! Each refusal is a documentation example that must not compile, in a module named after
//! its test (`timecode_field_without_format_refused`…), read only by the tests of the
//! documentation.

mod attrs;
mod expand;
/// The patterns of texts: the very source of `t3dd_reflect`, compiled here as well, so that
/// a pattern is checked at the attribute against the one definition of the subset, without
/// a dependency of the derivation on the reflection (whose checker is not constant, so the
/// expansion could not ask it at compile time).
#[path = "../../t3dd_reflect/src/pattern.rs"]
#[expect(
    dead_code,
    reason = "the derivation only compiles a pattern to know whether it is supported; the \
              search of a text, the other half of the shared source, serves the reflection"
)]
mod pattern;

use proc_macro::TokenStream;

/// Derives `t3dd_reflect::Reflected` and `t3dd_reflect::Reflect`: the static descriptor of
/// the type and the reading and writing of its fields by rank. The attributes are those of
/// the documentation of this crate.
#[proc_macro_derive(Reflect, attributes(reflect))]
pub fn derive_reflect(input: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(input as syn::DeriveInput);
    expand::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[cfg(doctest)]
mod timecode_field_without_format_refused {
    //! A field of a time code that does not say where its format comes from
    //! (`ecs.timecode_without_format`, naming the field):
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::Timecode;
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.cue")]
    //! struct Cue {
    //!     at: Timecode,
    //! }
    //! ```
}

#[cfg(doctest)]
mod color_field_without_space_refused {
    //! A field shown as a color without its color space:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.light")]
    //! struct Light {
    //!     #[reflect(editor(display = "color"))]
    //!     tint: [f32; 4],
    //! }
    //! ```
}

#[cfg(doctest)]
mod unit_outside_the_list_refused {
    //! A unit outside the closed list; a word alone is not a count:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.wall")]
    //! struct Wall {
    //!     #[reflect(unit = "metre")]
    //!     height: f32,
    //! }
    //! ```
}

#[cfg(doctest)]
mod pattern_outside_the_subset_refused {
    //! A pattern outside the subset the reflection checks:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.tag")]
    //! struct Tag {
    //!     #[reflect(pattern = "\\bword")]
    //!     text: String,
    //! }
    //! ```
}

#[cfg(doctest)]
mod range_outside_the_integer_refused {
    //! A range that does not fit the integer of its field:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.level")]
    //! struct Level {
    //!     #[reflect(range(0..=300))]
    //!     value: u8,
    //! }
    //! ```
}

#[cfg(doctest)]
mod stable_name_outside_the_grammar_refused {
    //! A stable name outside the grammar:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "Level")]
    //! struct Level {
    //!     value: u8,
    //! }
    //! ```
}

#[cfg(doctest)]
mod type_without_name_refused {
    //! A type without a stable name:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! struct Level {
    //!     value: u8,
    //! }
    //! ```
}

#[cfg(doctest)]
mod text_key_over_a_number_refused {
    //! A key of text over a value that is not a text:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.label")]
    //! struct Label {
    //!     #[reflect(text_key)]
    //!     key: u32,
    //! }
    //! ```
}

#[cfg(doctest)]
mod default_without_default_refused {
    //! A type that says `default` without implementing `Default`:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.level", default)]
    //! struct Level {
    //!     value: u8,
    //! }
    //! ```
}

#[cfg(doctest)]
mod entity_edited_together_refused {
    //! A reference to an entity edited across several objects:
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::RawHandle;
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.aim")]
    //! struct Aim {
    //!     #[reflect(editor(multi_edit = true))]
    //!     target: RawHandle,
    //! }
    //! ```
}

#[cfg(doctest)]
mod some_field_defaults_refused {
    //! A structure whose starting value would come from some of its fields only:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.half")]
    //! struct Half {
    //!     #[reflect(default = 1)]
    //!     a: u8,
    //!     b: u8,
    //! }
    //! ```
}

#[cfg(doctest)]
mod type_with_parameter_refused {
    //! A type with a parameter:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect_macros::Reflect)]
    //! #[reflect(name = "demo.boxed")]
    //! struct Boxed<T> {
    //!     value: T,
    //! }
    //! ```
}
