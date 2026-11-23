//! The refusals of `#[derive(Reflect)]` at compile time (docs/design/ecs.md §14, lot L2):
//! each an example of documentation that must not compile, in a module named after its
//! test. Read only by the tests of the documentation (`cfg(doctest)`). They live here, and
//! not in `t3dd_reflect_macros`, because they need the reflection, which that crate may not
//! depend on: the reflection depends on it.

/// A type that derives, as a crate that depends on `t3dd_reflect` alone writes it.
///
/// ```
/// #[derive(Default, t3dd_reflect::Reflect)]
/// #[reflect(name = "physics.rigid_body", version = 2, alias("physics.body"))]
/// struct RigidBody {
///     /// The mass of the body.
///     #[reflect(range(0.0..=1.0e6), unit = "kg")]
///     mass: f32,
///     #[reflect(color_space = "linear_srgb", editor(display = "color"))]
///     debug_tint: [f32; 3],
///     #[reflect(skip)]
///     cache: Vec<u8>,
/// }
///
/// use t3dd_reflect::Reflected;
/// assert_eq!(RigidBody::TYPE_DESC.fields.len(), 2);
/// assert!(RigidBody::starting().is_some());
/// ```
mod derived_type_compiles {}

mod timecode_field_without_format_refused {
    //! A field of a time code that does not say where its format comes from
    //! (`ecs.timecode_without_format`, naming the field):
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::Timecode;
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.cue")]
    //! struct Cue {
    //!     at: Timecode,
    //! }
    //! ```
}

mod color_field_without_space_refused {
    //! A field shown as a color without its color space:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.light")]
    //! struct Light {
    //!     #[reflect(editor(display = "color"))]
    //!     tint: [f32; 4],
    //! }
    //! ```
}

mod named_color_space_outside_the_grammar_refused {
    //! A space a project names whose key is outside the grammar of `NameKey`
    //! (`base.name_key_invalid`):
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.grade")]
    //! struct Grade {
    //!     #[reflect(color_space = "named:Studio Log")]
    //!     lift: [f32; 3],
    //! }
    //! ```
}

mod unit_outside_the_list_refused {
    //! A unit outside the closed list; a word alone is not a count:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.wall")]
    //! struct Wall {
    //!     #[reflect(unit = "metre")]
    //!     height: f32,
    //! }
    //! ```
}

mod pattern_outside_the_subset_refused {
    //! A pattern outside the subset the reflection checks:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.tag")]
    //! struct Tag {
    //!     #[reflect(pattern = "\\bword")]
    //!     text: String,
    //! }
    //! ```
}

mod range_outside_the_integer_refused {
    //! A range that does not fit the integer of its field:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.level")]
    //! struct Level {
    //!     #[reflect(range(0..=300))]
    //!     value: u8,
    //! }
    //! ```
}

mod stable_name_outside_the_grammar_refused {
    //! A stable name outside the grammar:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "Level")]
    //! struct Level {
    //!     value: u8,
    //! }
    //! ```
}

mod type_without_name_refused {
    //! A type without a stable name:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! struct Level {
    //!     value: u8,
    //! }
    //! ```
}

mod text_key_over_a_number_refused {
    //! A key of text over a value that is not a text:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.label")]
    //! struct Label {
    //!     #[reflect(text_key)]
    //!     key: u32,
    //! }
    //! ```
}

mod default_without_default_refused {
    //! A type that says `default` without implementing `Default`:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.level", default)]
    //! struct Level {
    //!     value: u8,
    //! }
    //! ```
}

mod entity_edited_together_refused {
    //! A reference to an entity edited across several objects:
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::RawHandle;
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.aim")]
    //! struct Aim {
    //!     #[reflect(editor(multi_edit = true))]
    //!     target: RawHandle,
    //! }
    //! ```
}

mod some_field_defaults_refused {
    //! A structure whose starting value would come from some of its fields only:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.half")]
    //! struct Half {
    //!     #[reflect(default = 1)]
    //!     a: u8,
    //!     b: u8,
    //! }
    //! ```
}

mod type_with_parameter_refused {
    //! A type with a parameter:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.boxed")]
    //! struct Boxed<T> {
    //!     value: T,
    //! }
    //! ```
}
