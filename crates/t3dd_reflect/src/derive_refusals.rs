//! The refusals of `#[derive(Reflect)]` at compile time (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md §14, lots L2
//! and L2b): each an example of documentation that must not compile, in a module named after
//! its test. Read only by the tests of the documentation (`cfg(doctest)`). They live here,
//! and not in `t3dd_reflect_macros`, because they need the reflection, which that crate may
//! not depend on: the reflection depends on it.
//!
//! A refusal of the syntax has no error code, so an example that does not compile proves
//! its refusal only beside a twin that compiles: `refused_examples_have_twins` holds, in a
//! module named after each refused example without a code, the same text with its one
//! defect corrected. A refusal at compile time carries its code (`E0080`, a check of a
//! constant), which proves it alone. The texts of the refusals are proven by the tests of
//! `t3dd_reflect_macros`.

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

/// A field marked `untrusted`, `trusted` or `path` carries the very flag a descriptor written
/// by hand sets with `FieldFlags` (`004-monde-entites-et-composants` 8.1 and `004-monde-entites-et-composants`), beside the flags
/// of the other keys, on a field of a structure as on a field of a variant.
///
/// ```
/// use t3dd_reflect::{FieldDesc, FieldFlags, Reflected};
///
/// #[derive(Default, t3dd_reflect::Reflect)]
/// #[reflect(name = "demo.report")]
/// struct Report {
///     #[reflect(untrusted)]
///     object_name: String,
///     #[reflect(trusted, read_only)]
///     code: String,
///     #[reflect(path)]
///     file: Option<String>,
///     #[reflect(untrusted, path, saved = false)]
///     given: Vec<String>,
///     plain: String,
/// }
///
/// #[derive(t3dd_reflect::Reflect)]
/// #[reflect(name = "demo.source")]
/// enum Source {
///     Engine,
///     File(#[reflect(path, trusted)] String),
/// }
///
/// let by_hand = [
///     FieldDesc::of::<String>("object_name").with_flags(FieldFlags::UNTRUSTED),
///     FieldDesc::of::<String>("code")
///         .with_flags(FieldFlags::READ_ONLY)
///         .with_flags(FieldFlags::TRUSTED),
///     FieldDesc::of::<Option<String>>("file").with_flags(FieldFlags::PATH),
///     FieldDesc::of::<Vec<String>>("given")
///         .with_flags(FieldFlags::UNTRUSTED.with(FieldFlags::PATH))
///         .without_flags(FieldFlags::SAVED),
///     FieldDesc::of::<String>("plain"),
/// ];
/// let derived = Report::TYPE_DESC.fields;
/// assert_eq!(derived.len(), by_hand.len());
/// for (derived, by_hand) in derived.iter().zip(&by_hand) {
///     assert_eq!(derived.name, by_hand.name);
///     assert_eq!(derived.flags, by_hand.flags, "{}", derived.name);
/// }
///
/// let file = &Source::TYPE_DESC.variants[1].fields[0];
/// let by_hand =
///     FieldDesc::of::<String>("0").with_flags(FieldFlags::PATH.with(FieldFlags::TRUSTED));
/// assert_eq!(file.flags, by_hand.flags);
/// ```
mod derived_flags_equal_handwritten {}

/// The twins of the examples refused below without an error code, each in a module named
/// after it: the same text, its one defect corrected. They compile. Only
/// `type_with_parameter_refused` changes its type: without its parameter, its field takes a
/// type.
///
/// ```
/// mod color_field_without_space_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.light")]
///     struct Light {
///         #[reflect(color_space = "linear_srgb", editor(display = "color"))]
///         tint: [f32; 4],
///     }
/// }
///
/// mod pattern_outside_the_subset_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.tag")]
///     struct Tag {
///         #[reflect(pattern = "^word")]
///         text: String,
///     }
/// }
///
/// mod text_pattern_outside_the_subset_refused {
///     const WORD: &t3dd_reflect::TextPattern = t3dd_reflect::text_pattern!("^word");
/// }
///
/// mod text_pattern_too_big_refused {
///     const CODE: &t3dd_reflect::TextPattern = t3dd_reflect::text_pattern!("a{8}");
/// }
///
/// mod type_without_name_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.level")]
///     struct Level {
///         value: u8,
///     }
/// }
///
/// mod field_name_twice_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.twice")]
///     struct Twice {
///         count: u8,
///         amount: u8,
///     }
/// }
///
/// mod former_name_of_another_field_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.twice")]
///     struct Twice {
///         count: u8,
///         #[reflect(alias("number"))]
///         amount: u8,
///     }
/// }
///
/// mod variant_name_twice_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.twice")]
///     enum Twice {
///         FooBar,
///         Other,
///     }
/// }
///
/// mod skip_with_a_description_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.cache")]
///     struct Cache {
///         #[reflect(skip)]
///         hits: u32,
///     }
/// }
///
/// mod type_with_parameter_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.boxed")]
///     struct Boxed {
///         value: u32,
///     }
/// }
///
/// mod text_both_untrusted_and_trusted_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report")]
///     struct Report {
///         #[reflect(untrusted)]
///         object_name: String,
///     }
/// }
///
/// mod path_given_twice_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report")]
///     struct Report {
///         #[reflect(path)]
///         file: String,
///     }
/// }
///
/// mod skip_with_a_mark_of_trust_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report")]
///     struct Report {
///         #[reflect(skip)]
///         cache: String,
///     }
/// }
///
/// mod empty_path_of_the_reflection_refused {
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report", crate = "::t3dd_reflect")]
///     struct Report {
///         count: u32,
///     }
/// }
///
/// mod named_range_in_reverse_refused {
///     const LEAST: u8 = 1;
///     const MOST: u8 = 9;
///
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.level")]
///     struct Level {
///         #[reflect(range(LEAST..=MOST))]
///         value: u8,
///     }
/// }
///
/// mod named_range_not_finite_refused {
///     const MOST: f32 = 1.0e6;
///
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.body")]
///     struct Body {
///         #[reflect(range(0.0..=MOST))]
///         mass: f32,
///     }
/// }
///
/// mod named_length_in_reverse_refused {
///     const LEAST: u32 = 1;
///     const MOST: u32 = 64;
///
///     #[derive(t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.tag")]
///     struct Tag {
///         #[reflect(length(LEAST..=MOST))]
///         text: String,
///     }
/// }
///
/// mod flattened_field_with_a_description_refused {
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.counts")]
///     struct Counts {
///         hits: u64,
///     }
///
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report")]
///     struct Report {
///         #[reflect(flatten)]
///         counts: Counts,
///     }
/// }
///
/// mod flattened_and_skipped_refused {
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.counts")]
///     struct Counts {
///         hits: u64,
///     }
///
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report")]
///     struct Report {
///         #[reflect(skip)]
///         counts: Counts,
///     }
/// }
///
/// mod flattened_field_by_rank_refused {
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.counts")]
///     struct Counts {
///         hits: u64,
///     }
///
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.report")]
///     struct Report(Counts);
/// }
///
/// mod flattened_field_of_a_variant_refused {
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.counts")]
///     struct Counts {
///         hits: u64,
///     }
///
///     #[derive(Default, t3dd_reflect::Reflect)]
///     #[reflect(name = "demo.event")]
///     enum Event {
///         #[default]
///         Quiet,
///         Counted { counts: Counts },
///     }
/// }
/// ```
mod refused_examples_have_twins {}

/// A bound of `range(…)` or `length(…)` named by a constant (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md, amendment
/// 19) gives the very descriptor a written number gives: a bound shared by several fields is
/// written once.
///
/// ```
/// use t3dd_reflect::Reflected;
///
/// const COUNT_MAX: u64 = 1 << 53;
/// const OFFSET_MAX: i32 = 1_000;
/// const MASS_MAX: f32 = 1.0e6;
/// const NAME_MAX: u32 = 64;
///
/// #[derive(Default, t3dd_reflect::Reflect)]
/// #[reflect(name = "demo.written")]
/// struct Written {
///     #[reflect(range(0..=9_007_199_254_740_992))]
///     count: u64,
///     #[reflect(range(-1_000..=1_000))]
///     offset: i32,
///     #[reflect(range(0.0..=1.0e6))]
///     mass: f32,
///     #[reflect(length(1..=64))]
///     name: String,
/// }
///
/// #[derive(Default, t3dd_reflect::Reflect)]
/// #[reflect(name = "demo.written")]
/// struct Named {
///     #[reflect(range(0..=COUNT_MAX))]
///     count: u64,
///     #[reflect(range(-OFFSET_MAX..=OFFSET_MAX))]
///     offset: i32,
///     #[reflect(range(0.0..=MASS_MAX))]
///     mass: f32,
///     #[reflect(length(1..=Self::NAME_MAX))]
///     name: String,
/// }
///
/// impl Named {
///     /// A bound named in the type itself.
///     const NAME_MAX: u32 = NAME_MAX;
/// }
///
/// let (written, named) = (Written::TYPE_DESC, Named::TYPE_DESC);
/// assert_eq!(written.shape_hash, named.shape_hash);
/// for (written, named) in written.fields.iter().zip(named.fields) {
///     assert_eq!(written.range, named.range, "{}", written.name);
///     assert_eq!(written.length, named.length, "{}", written.name);
/// }
/// ```
mod named_bounds_equal_written_ones {}

/// A type derived through a crate that re-exports the reflection, which names it by
/// `crate = "…"` (`004-monde-entites-et-composants` 18.6): it compiles through that
/// path. That the code written never names `t3dd_reflect` is proven by the test
/// `the_reflection_is_named_by_the_path_the_type_gives` of `t3dd_reflect_macros`, which reads
/// the code itself; this example still derives with `t3dd_reflect` at hand.
///
/// ```
/// mod support {
///     pub mod reflect {
///         pub use t3dd_reflect::*;
///     }
/// }
///
/// #[derive(Default, t3dd_reflect::Reflect)]
/// #[reflect(name = "demo.report", crate = "crate::support::reflect")]
/// struct Report {
///     #[reflect(untrusted, length(0..=64))]
///     name: String,
/// }
///
/// fn main() {
///     use t3dd_reflect::{FieldFlags, Reflected};
///     assert_eq!(Report::TYPE_DESC.stable_name, "demo.report");
///     assert!(Report::TYPE_DESC.fields[0].flags.contains(FieldFlags::UNTRUSTED));
/// }
/// ```
mod derived_through_a_reexport {}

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

mod text_pattern_outside_the_subset_refused {
    //! A pattern written by hand outside the subset the reflection checks:
    //!
    //! ```compile_fail
    //! const WORD: &t3dd_reflect::TextPattern = t3dd_reflect::text_pattern!("\\bword");
    //! ```
}

mod text_pattern_too_big_refused {
    //! A pattern written by hand with more instructions, once its repetitions are unrolled, than
    //! any value of `reflect.pattern.program_capacity` holds:
    //!
    //! ```compile_fail
    //! const CODE: &t3dd_reflect::TextPattern = t3dd_reflect::text_pattern!("a{70000}");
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

mod field_default_on_a_default_type_refused {
    //! A field `default` on a type that implements `Default`, whose starting value that is:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.half")]
    //! struct Half {
    //!     #[reflect(default = 1)]
    //!     a: u8,
    //!     b: u8,
    //! }
    //! ```
}

mod field_name_twice_refused {
    //! Two fields of the same stable name, after `rename`:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.twice")]
    //! struct Twice {
    //!     count: u8,
    //!     #[reflect(rename = "count")]
    //!     amount: u8,
    //! }
    //! ```
}

mod former_name_of_another_field_refused {
    //! A former name that is the name of another field:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.twice")]
    //! struct Twice {
    //!     count: u8,
    //!     #[reflect(alias("count"))]
    //!     amount: u8,
    //! }
    //! ```
}

mod variant_name_twice_refused {
    //! Two variants of the same stable name, after `snake_case` and `rename`:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.twice")]
    //! enum Twice {
    //!     FooBar,
    //!     #[reflect(rename = "foo_bar")]
    //!     Other,
    //! }
    //! ```
}

mod timecode_zero_rate_refused {
    //! A fixed format of a time code at a rate of zero:
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::Timecode;
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.cue")]
    //! struct Cue {
    //!     #[reflect(timecode(format = "0"))]
    //!     at: Timecode,
    //! }
    //! ```
}

mod timecode_zero_denominator_refused {
    //! A fixed format of a time code whose rate divides by zero:
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::Timecode;
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.cue")]
    //! struct Cue {
    //!     #[reflect(timecode(format = "1/0"))]
    //!     at: Timecode,
    //! }
    //! ```
}

mod timecode_drop_frame_outside_video_rates_refused {
    //! Dropped frame numbers at a rate other than 30000/1001 and 60000/1001:
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::Timecode;
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.cue")]
    //! struct Cue {
    //!     #[reflect(timecode(format = "25", drop_frame = true))]
    //!     at: Timecode,
    //! }
    //! ```
}

mod range_on_a_text_refused {
    //! `range` on a field that is not a number:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.label")]
    //! struct Label {
    //!     #[reflect(range(0..=9))]
    //!     text: String,
    //! }
    //! ```
}

mod length_on_a_number_refused {
    //! `length` on a field that is neither a text nor a list:
    //!
    //! ```compile_fail,E0080
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.count")]
    //! struct Count {
    //!     #[reflect(length(0..=9))]
    //!     value: u32,
    //! }
    //! ```
}

mod length_on_a_wrapper_refused {
    //! `length` on a wrapper of a text:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.title")]
    //! struct Title(String);
    //!
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.card")]
    //! struct Card {
    //!     #[reflect(length(0..=9))]
    //!     title: Title,
    //! }
    //! ```
}

mod pattern_on_a_wrapper_refused {
    //! `pattern` on a wrapper of a text:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.title")]
    //! struct Title(String);
    //!
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.card")]
    //! struct Card {
    //!     #[reflect(pattern = "^[a-z]+$")]
    //!     title: Title,
    //! }
    //! ```
}

mod skip_with_a_description_refused {
    //! A skipped field described by another key than `default`:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.cache")]
    //! struct Cache {
    //!     #[reflect(skip, range(0..=9))]
    //!     hits: u32,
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

mod text_both_untrusted_and_trusted_refused {
    //! A text said to come both from outside the engine and from the engine itself:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(untrusted, trusted)]
    //!     object_name: String,
    //! }
    //! ```
}

mod path_given_twice_refused {
    //! The mark of a path given twice:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(path, path)]
    //!     file: String,
    //! }
    //! ```
}

mod skip_with_a_mark_of_trust_refused {
    //! A skipped field marked as a text of a client:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(skip, untrusted)]
    //!     cache: String,
    //! }
    //! ```
}

mod empty_path_of_the_reflection_refused {
    //! An empty path to the reflection:
    //!
    //! ```compile_fail
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report", crate = "")]
    //! struct Report {
    //!     count: u32,
    //! }
    //! ```
}

mod named_range_in_reverse_refused {
    //! A range named by constants whose least is above its greatest, refused at compile time,
    //! where their values are known (`004-monde-entites-et-composants` 19.1):
    //!
    //! ```compile_fail,E0080
    //! const LEAST: u8 = 9;
    //! const MOST: u8 = 1;
    //!
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.level")]
    //! struct Level {
    //!     #[reflect(range(LEAST..=MOST))]
    //!     value: u8,
    //! }
    //! ```
}

mod named_range_not_finite_refused {
    //! A range of a float named by a constant that is not finite:
    //!
    //! ```compile_fail,E0080
    //! const MOST: f32 = f32::INFINITY;
    //!
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.body")]
    //! struct Body {
    //!     #[reflect(range(0.0..=MOST))]
    //!     mass: f32,
    //! }
    //! ```
}

mod named_length_in_reverse_refused {
    //! A length named by constants whose least is above its greatest:
    //!
    //! ```compile_fail,E0080
    //! const LEAST: u32 = 64;
    //! const MOST: u32 = 1;
    //!
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.tag")]
    //! struct Tag {
    //!     #[reflect(length(LEAST..=MOST))]
    //!     text: String,
    //! }
    //! ```
}

mod flattened_field_with_a_description_refused {
    //! A flattened field described by another key than `default`: the fields of its type
    //! describe themselves (`004-monde-entites-et-composants`):
    //!
    //! ```compile_fail
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(flatten, rename = "tally")]
    //!     counts: Counts,
    //! }
    //! ```
}

mod flattened_and_skipped_refused {
    //! A field both flattened and skipped:
    //!
    //! ```compile_fail
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(skip, flatten)]
    //!     counts: Counts,
    //! }
    //! ```
}

mod flattened_field_by_rank_refused {
    //! A field by rank flattened: the fields of its type keep their names, which a structure of
    //! fields by rank has none of:
    //!
    //! ```compile_fail
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report(#[reflect(flatten)] Counts);
    //! ```
}

mod flattened_field_of_a_variant_refused {
    //! A field of a variant flattened:
    //!
    //! ```compile_fail
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.event")]
    //! enum Event {
    //!     #[default]
    //!     Quiet,
    //!     Counted {
    //!         #[reflect(flatten)]
    //!         counts: Counts,
    //!     },
    //! }
    //! ```
}

mod flattened_name_taken_by_the_owner_refused {
    //! A field of the owner named as a field flattened into it, refused at compile time, where
    //! the fields of the type flattened are known:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     hits: u32,
    //!     #[reflect(flatten)]
    //!     counts: Counts,
    //! }
    //! ```
}

mod flattened_former_name_taken_by_the_owner_refused {
    //! A former name of a field of the owner that is the name of a field flattened into it:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(alias("hits"))]
    //!     total: u32,
    //!     #[reflect(flatten)]
    //!     counts: Counts,
    //! }
    //! ```
}

mod two_flattened_fields_sharing_a_name_refused {
    //! Two flattened fields whose types share a name, here as a former name:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.counts")]
    //! struct Counts {
    //!     hits: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.timing")]
    //! struct Timing {
    //!     #[reflect(alias("hits"))]
    //!     took_ns: u64,
    //! }
    //!
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(flatten)]
    //!     counts: Counts,
    //!     #[reflect(flatten)]
    //!     timing: Timing,
    //! }
    //! ```
}

mod flattened_value_read_whole_refused {
    //! A field flattened whose type is not a structure of named fields:
    //!
    //! ```compile_fail,E0080
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.report")]
    //! struct Report {
    //!     #[reflect(flatten)]
    //!     hits: u64,
    //! }
    //! ```
}

mod flattened_time_code_format_of_another_kind_refused {
    //! A time code whose format a field flattened beside it names, but that field holds no
    //! format: refused at compile time, where the fields of the type flattened are known:
    //!
    //! ```compile_fail,E0080
    //! # use t3dd_base::Timecode;
    //! #[derive(Default, t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.timing")]
    //! struct Timing {
    //!     format: u32,
    //! }
    //!
    //! #[derive(t3dd_reflect::Reflect)]
    //! #[reflect(name = "demo.clip")]
    //! struct Clip {
    //!     #[reflect(timecode(format_field = "format"))]
    //!     start: Timecode,
    //!     #[reflect(flatten)]
    //!     timing: Timing,
    //! }
    //! ```
}
