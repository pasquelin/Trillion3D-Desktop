# Describing your types: `#[derive(Reflect)]`

Every type the engine reads or writes for you — a component, a resource, the arguments of a
command, a group of settings — carries one static description: its stable name, its version,
its fields, their bounds and units. The commands, the settings, the scene files, the network
and the editor all read that one description. You write it once, with `#[derive(Reflect)]`.

Your crate depends on `t3dd_reflect`: `use t3dd_reflect::Reflect` brings the trait and its
derivation.

```rust
use t3dd_reflect::Reflect;

/// A body that falls.
#[derive(Default, Reflect)]
#[reflect(name = "physics.rigid_body", version = 2, alias("physics.body"))]
pub struct RigidBody {
    /// The mass of the body.
    #[reflect(range(0.0..=1.0e6), unit = "kg")]
    pub mass: f32,
    #[reflect(color_space = "linear_srgb", editor(display = "color", group = "debug"))]
    pub debug_tint: [f32; 3],
    #[reflect(skip)]
    pub cache: Vec<u8>,
}
```

## Names and versions

- `name = "module.name"` is required: lowercase words joined by dots. It is what a scene file
  writes; renaming the Rust type changes nothing.
- `version = N` (1 when omitted). Raise it when you change the kind, the unit or the color
  space of an existing field.
- `alias("module.former_name")` keeps old documents readable after a rename. Fields and
  variants take `alias(…)` and `rename = "…"` too. Two fields, or two variants, never share
  a name or a former name.
- Variants are named in `snake_case`, a run of capitals making one word: `RGB` is `rgb`,
  `HDRPq` is `hdr_pq`, `Foo_Bar` is `foo_bar`. The name is written in your files: renaming a
  variant needs an `alias` of its former name.

## The type

Beside `name`, `version` and `alias(…)`, the type takes:

| Attribute | Effect |
|-----------|--------|
| `relation` | the type is the payload of a link between two entities |
| `default` | its starting value is its `Default`, checked (see below) |
| `crate = "::path"` | the path the derived code names the reflection by, `::t3dd_reflect` when not said: a crate that re-exports the reflection passes it, so that your crate depends on that crate alone |
| `editor(title = "…", category = "…", display = "…", hidden)` | how the editor lists and shows it: its title, the category of the menu that adds a component, its form of display |

## Fields

| Attribute | Effect |
|-----------|--------|
| `range(a..=b)` | bounds of a number (or of the numbers of a list or a position), both included, checked against the width of the field; on a type that wraps one number, or a list or an optional value of one, in the kind of that number, and within its own bounds; on a 32-bit float, refused when both bounds lie past what it holds |
| `length(a..=b)` | bounds of the length of a text or a list, optional or not; not on a wrapper |
| `pattern = "…"` | a pattern a text (or each text of a list) must match, a documented subset of JSON Schema patterns; not on a wrapper |
| `unit = "…"` | a unit of the closed list (`m`, `m/s`, `kg`, `lm`, `dB`, `samples`…); a count is `count(<noun>)`, for example `count(workers)` |
| `color_space = "…"` | the space a color is written in (`srgb`, `linear_srgb`, `acescg`…, or a space your project names, `named:studio_log`); required on a field shown as a color |
| `text_key` | the text is a key that localisation resolves, never shown as is |
| `timecode(format = "24000/1001", drop_frame = false)` or `timecode(format_field = "…")` | where the format of a time code comes from; a time code without it does not compile, nor does a rate of zero, or dropped frame numbers at a rate other than 30000/1001 and 60000/1001 |
| `read_only` | never written by a command or by the inspector |
| `untrusted` | the text comes from a document, a client or a player: never copied into a description an agent reads; on a list or an optional text, it marks each text |
| `trusted` | the text is written by the engine itself, safe to show; a text is `untrusted` or `trusted`, never both |
| `path` | the text is a file path: a game action that takes one is refused |
| `replicate = true`, `quantize = "net.position"` | sent over the network, with the setting that sets its precision |
| `saved = false` | not written to scenes and saves |
| `skip` | not described at all; beside it, only `default` |
| `default = expr`, `default` | the starting value of the field (see below) |
| `editor(title, category, group, order, display, hidden, multi_edit)` | how the editor shows it |

A bound of `range` or `length` is a number, or the name of a constant (`range(0..=COUNT_MAX)`;
for a length, a constant `u32`): a bound shared by several fields is written once, and
checked when the crate compiles, like a number written.

`display` is one of `color`, `angle`, `length`, `slider`, `hidden`. References to entities,
links and stable identities are never edited across several selected objects.

A float field without a `range` reads `inf` and `-inf` from a scene and keeps them in the
world; a `range`, whose bounds are always finite, refuses them; `nan` is always refused, and
so is an infinity in a position in the world. A command, which speaks JSON, can neither give
nor return an infinity.

A value of a document that is refused leaves its field as it was. An array (`[T; N]`) with one
refused item is refused whole and keeps the values it had; a list leaves out the refused item
and keeps the others. A tuple given too few or too many values is refused whole too, as is the
tuple of an enumeration variant: it never mixes new values with old ones. An enumeration given as
a table of more than one key, in any order, is refused whole, whatever the other keys are. A
refused field of a structure, or of a tuple given the right number of values, does not refuse the
structure or the tuple. A document that stops before its end is refused, and a list item, an
array, a tuple or an enumeration it leaves open is refused too. A tuple or an enumeration whose
own type has no default value cannot be copied, so it cannot be put back: give it a default
value.

The `editor(…)` attributes, like the documentation, belong to the level "texts": a build
without the `descriptions` option of `t3dd_reflect` keeps none of them, and its exported
catalog has no `editor` block.

## Starting values

A type that implements `Default` starts from it; `#[reflect(default)]` on the type says so
and checks it, and its fields then take no `default`.

A structure without `Default` starts field by field: each field from its `default = expr`
(`default` alone is the `Default` of the field's type; the expression may name `Self`), or
else from the starting value of its type. A `skip` field, which the reflection does not
describe, starts from its `default` or else from the `Default` of its type. When one field
has neither, the structure has no starting value: it can be loaded and edited in place, but
not created from nothing. Only a structure whose every field has a `default` shows its
starting value in its description, the one a command reads for its arguments.

An enumeration starts from its `Default`. A variant made current starts its fields the same
way, field by field.

## Documentation

`///` comments on the type, its fields and its variants become their documentation in the
editor and in the command schemas. A shipped game keeps them only if its project turns on the
`descriptions` option of `t3dd_reflect`.

## Mistakes caught when you build

A name outside the grammar or given twice, a unit outside the list, a range that does not
fit the field, a length or a pattern on a field that cannot take it, a pattern outside the
subset or too big (see below), a color without its space, a time code without its format or
with an invalid one, a skipped field that is described: each stops the build with a message
that names the field or the name. A type without a stable name, a type with a parameter and
a union stop it too, with a message on the type.

## Patterns of texts

`pattern = "…"` is written in the syntax of JSON Schema patterns and keeps their meaning: the
pattern is searched anywhere in the text, unless `^` and `$` anchor it. The subset the engine
checks:

- characters, `.` (any character but a line end), classes `[a-z_]` and `[^…]`, and `\d`, `\w`,
  `\s` and their negations, inside or outside a class;
- escapes of the characters of the syntax (`\.`, `\(`, `\/`…; `\-` inside a class), and `\n`,
  `\r`, `\t`, `\f`, `\v`;
- groups `(…)` and `(?:…)`, alternatives `|`, anchors `^` and `$`;
- repetitions `*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`, greedy or lazy (the same verdict).

A pattern is compiled when your crate builds, into a small table placed in your program.
Checking a text reads each of its bytes once, in a time that grows with the length of the text
only, and prepares, allocates and keeps nothing.

A description written by hand takes its pattern from `t3dd_reflect::text_pattern!`, compiled
the same way:

```rust
use t3dd_reflect::{FieldDesc, text_pattern};

const LABEL: FieldDesc = FieldDesc::of::<String>("label").with_pattern(text_pattern!("^[a-z]+$"));
```

A description written by hand names its own type in its first argument: the identity of the
type it describes, `core::any::TypeId::of::<T>()`. The engine knows a type by that identity,
never by the address or the shape of its description, so a description that carries the
identity of another type is refused when the modules are frozen. For a resource declared with
`ResourceDecl::opaque`:

```rust
use core::any::TypeId;
use t3dd_reflect::{TypeDesc, ValueKind};

static GAUGE_DESC: TypeDesc =
    TypeDesc::opaque(TypeId::of::<u64>(), "hold.gauge", ValueKind::Composite, None);
```

A pattern stops the build, with a message on its text, when it is outside the subset, or when
it is too big:

- it needs more instructions, once its repetitions are unrolled (`a{3}` is three), than the
  build setting `reflect.pattern.program_capacity` allows: 256 by default, from 165 to 4 096,
  set by the variable `T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY` when the engine is built. The
  least value is the longest pattern of the engine, so every value admitted builds the engine;
  a test of the macros of the reflection reads every pattern of the engine and fails when one
  needs more, or when the longest needs less.
  The message gives the instructions the pattern needs and the value compiled. Write fewer
  repetitions, or raise the setting to what the pattern needs while that is at most 4 096; the
  bound keeps the work and the memory of compiling one pattern small;
- its classes hold more than 65 535 characters and ranges together, whatever the setting;
- its table passes 65 536 entries while it is built, before it is made minimal, whatever the
  setting: a pattern whose finished table would be small can still be refused. This comes
  from many counted repetitions of a choice in a pattern searched anywhere in the text:
  `a[ab]{16}` goes through more than ten thousand states while it is built, though its
  finished table has about twenty rows. Anchor the pattern at its start (`^a[ab]{16}` is
  admitted at the default setting), or write fewer repetitions.

## Exporting the catalog

`t3dd_reflect::export_catalog(&types, &mut out)` writes the descriptions of a list of types
as JSON, sorted by stable name, with a fingerprint of the whole. Two processes compare their
fingerprints before they share a scene. The `editor` blocks are written only by a build with
the `descriptions` option.
