//! The reflection of the engine: one static description per type, and the one reader and
//! writer of values that every format goes through.
//!
//! Work package P1. Design: `docs/design/ecs.md` (§3.14, §4, §14 lot L1; amendments 1 to 5,
//! §15).
//!
//! - **The descriptors** (`TypeDesc`, `FieldDesc`, `VariantDesc`) are a contract of data:
//!   stable names, versions, aliases, kinds, bounds, units, color spaces, flags and the
//!   fingerprint of the shape. They are built at compile time, never registered at start;
//!   a module names them at its step `declare`. The commands, the settings, the scene, the
//!   network and the inspector read these and the trait `Reflect`, nothing else: a
//!   descriptor written by hand is worth a derived one.
//! - **The trait `Reflect`** reads and writes a field by rank, in safe Rust: a `match` on
//!   the rank gives `&self.field`, and an assignment goes through `dyn Any` to the concrete
//!   type, checked. No offset of bytes, no pointer. A write of a scalar allocates nothing.
//! - **The path of a field** (`FieldPath`, defined in `t3dd_base`) is a sequence of ranks
//!   whose meaning this crate gives (`path`), and whose form in names it writes.
//! - **One walk** (`Reflect::visit`, `ValueVisitor`) for every writer, and **one reader**
//!   (`ReflectReader`) fed with value events, for every format; under the option `serde`,
//!   the two adapters of the commands (`ReflectSeed`, `ValueToSerde`). A value refused
//!   leaves its field as it was; a name read is interned or only looked up, as the caller
//!   says (`NameRule`).
//! - **The bounds** of a field (`check_bounds`): ranges, lengths, patterns, keys of text,
//!   down to the fields of a composite inside, without allocation. The room of a compiled
//!   pattern is three build settings, `reflect.pattern.program_capacity`,
//!   `reflect.pattern.interval_capacity` and `reflect.pattern.kept_on_stack`, read at compile
//!   time from `T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`, `…_INTERVAL_CAPACITY` and
//!   `…_KEPT_ON_STACK`; a fourth, `reflect.pattern.stack_room_bytes`
//!   (`…_STACK_ROOM_BYTES`), is the stack a thread leaves to a check, and the compilation
//!   stops when the patterns hold more (`PATTERN_STACK_BYTES`). Their defaults and bounds are
//!   the public constants `DEFAULT_PATTERN_*` and `PATTERN_*_MIN`, `PATTERN_*_MAX`, which the
//!   declaration of each setting names, and the values this build was compiled with,
//!   `PATTERN_*`.
//! - **The level "texts"** (documentation, titles, categories, hints of the editor) only
//!   with the option `descriptions`.
//! - **The catalog** of descriptors written out of the process (`export_catalog`), for an
//!   isolated extension or a child process of a game, with its fingerprint.
//! - **`#[derive(Reflect)]`**, re-exported from `t3dd_reflect_macros`: `use
//!   t3dd_reflect::Reflect` brings the trait and its derivation, which writes what a person
//!   would write by hand with the constructors of the descriptors; `derive_support` is what
//!   its expansion names, hidden.
//!
//! The provided types: booleans, integers, floats, `String`, `Option<T>`, `Vec<T>`,
//! arrays; `NameId`, `StableId`, `Nanos`, `NanoDuration`, `TickIndex`, `RawHandle`,
//! `AssetId`, `Rate`, `Timecode`, `TimecodeFormat`, `NameKey`, `ColorSpace` and
//! `PhotometricUnit` of the foundation; `Vec3`, `Vec4`, `Quat`, `Mat3`, `Mat4` and
//! `WorldPosition` of the maths; `CellCoords`, the carrier of the kind `cell_key`.

mod bounds;
mod catalog;
mod cell;
#[cfg(doctest)]
mod derive_refusals;
#[doc(hidden)]
pub mod derive_support;
mod desc;
mod error;
mod path;
mod pattern;
mod pattern_syntax;
mod provided;
mod reader;
mod reflect;
#[cfg(feature = "serde")]
mod serde_adapters;
pub mod shape;
mod text_form;
mod texts;
mod unit;
mod visit;

pub use t3dd_base::FieldPath;

pub use bounds::{Admitted, check_bounds, check_bounds_keeping_infinities};
pub use catalog::{CATALOG_FORMAT, CatalogFingerprint, catalog_fingerprint, export_catalog};
pub use cell::{CELL_COORDS_TEXT_BYTES, CellCoords};
pub use desc::{
    EXACT_JSON_INTEGER, FieldDesc, FieldFlags, LengthRange, NumericRange, TimecodeFormatSource,
    TypeDesc, TypeKind, ValueKind, VariantDesc,
};
pub use error::{ReflectError, codes};
pub use path::{FieldPathOverflow, check_field_paths_fit, resolve, resolve_mut, write_path_names};
pub use pattern::{
    DEFAULT_PATTERN_INTERVAL_CAPACITY, DEFAULT_PATTERN_KEPT_ON_STACK,
    DEFAULT_PATTERN_PROGRAM_CAPACITY, DEFAULT_PATTERN_STACK_ROOM_BYTES, PATTERN_INDEX_LIMIT,
    PATTERN_INTERVAL_CAPACITY, PATTERN_INTERVAL_CAPACITY_MAX, PATTERN_INTERVAL_CAPACITY_MIN,
    PATTERN_KEPT_ON_STACK, PATTERN_KEPT_ON_STACK_MAX, PATTERN_KEPT_ON_STACK_MIN,
    PATTERN_PROGRAM_CAPACITY, PATTERN_PROGRAM_CAPACITY_MAX, PATTERN_PROGRAM_CAPACITY_MIN,
    PATTERN_STACK_BYTES, PATTERN_STACK_ROOM_BYTES, PATTERN_STACK_ROOM_BYTES_MAX,
    PATTERN_STACK_ROOM_BYTES_MIN, PatternError, pattern_is_supported, pattern_matches,
};
pub use reader::{
    NameRule, ReadError, ReaderStacks, ReflectReader, TextSpan, UnknownFields, UnknownSink,
    ValueEvent,
};
pub use reflect::{
    Reflect, Reflected, boxed_default, copy_value, desc_of, value_as, value_as_mut, visit_composite,
};
#[cfg(feature = "serde")]
pub use serde_adapters::{ReflectSeed, ValueToSerde};
pub use shape::shape_hash;
pub use text_form::is_text_key;
pub use texts::{EditorDisplay, FieldTexts, TypeTexts, VariantTexts};
pub use unit::Unit;
pub use visit::ValueVisitor;

/// Whether this build has the option `descriptions`: the build setting `reflect.descriptions`.
pub const DESCRIPTIONS_BUILT: bool = cfg!(feature = "descriptions");

/// Derives `Reflected` and `Reflect`: the static descriptor of a type and the reading and
/// writing of its fields by rank. Its attributes are documented in `t3dd_reflect_macros`.
pub use t3dd_reflect_macros::Reflect;
