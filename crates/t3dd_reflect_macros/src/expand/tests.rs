//! The proofs of the refusals of the derivation, on types written for the test: a refusal of
//! the syntax is an error whose text names what is refused; a refusal at compile time is a
//! check in the code written, whose text names the field. (The place of an error in the
//! source is not readable here: outside a compiler, the spans of `proc-macro2` carry no
//! position. The examples that must not compile, in `t3dd_reflect`, show it.)

use syn::{DeriveInput, parse_quote};

use super::{derive, snake_case};
use t3dd_macro_support::test_support::{compact, written_by};

/// The text of the refusal of `input`; a failure when the derivation accepts it.
fn refused(input: &DeriveInput) -> Result<String, String> {
    match derive(input) {
        Ok(_) => Err(format!("`{}` was accepted", input.ident)),
        Err(error) => Ok(error.to_string()),
    }
}

/// Whether `text` holds `part`; the failure says both.
fn holds(text: &str, part: &str) -> Result<(), String> {
    if text.contains(part) {
        Ok(())
    } else {
        Err(format!("`{part}` is not in: {text}"))
    }
}

#[test]
fn refusals_of_the_syntax_name_what_is_refused() -> Result<(), String> {
    let cases: [(DeriveInput, &str); 26] = [
        (
            parse_quote! {
                #[reflect(name = "demo.light")]
                struct Light {
                    #[reflect(editor(display = "color"))]
                    tint: [f32; 4],
                }
            },
            "the field `tint` of `Light` is shown as a color",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.tag")]
                struct Tag {
                    #[reflect(pattern = "\\bword")]
                    text: String,
                }
            },
            "the pattern of the field `text` of `Tag` is outside the subset the reflection checks",
        ),
        (
            parse_quote! {
                struct Level {
                    value: u8,
                }
            },
            "says its stable name",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.twice")]
                struct Twice {
                    count: u8,
                    #[reflect(rename = "count")]
                    amount: u8,
                }
            },
            "the name `count` is given twice among the fields of `Twice`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.twice")]
                struct Twice {
                    count: u8,
                    #[reflect(alias("count"))]
                    amount: u8,
                }
            },
            "the name `count` is given twice among the fields of `Twice`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.twice")]
                enum Twice {
                    FooBar,
                    #[reflect(rename = "foo_bar")]
                    Other,
                }
            },
            "the name `foo_bar` is given twice among the variants of `Twice`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cache")]
                struct Cache {
                    #[reflect(skip, range(0..=9))]
                    hits: u32,
                }
            },
            "beside `skip`, only `default`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.boxed")]
                struct Boxed<T> {
                    value: T,
                }
            },
            "a reflected type has no parameter",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.either")]
                union Either {
                    a: u32,
                    b: f32,
                }
            },
            "a union is not reflected",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.pair")]
                struct Pair(#[reflect(rename = "first")] u8);
            },
            "a field by rank is named by its rank",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cue")]
                struct Cue {
                    #[reflect(timecode(format = "29.97"))]
                    at: u32,
                }
            },
            "a decimal is never guessed into a fraction",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(untrusted, trusted)]
                    name: String,
                }
            },
            "(`untrusted`), or from the engine itself (`trusted`), not both",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(trusted)]
                    #[reflect(untrusted)]
                    name: String,
                }
            },
            "keep `untrusted` when any part of it can come from outside the engine",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(path, path)]
                    file: String,
                }
            },
            "this key is given twice",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(untrusted, untrusted)]
                    name: String,
                }
            },
            "this key is given twice",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(trusted)]
                    #[reflect(trusted)]
                    name: String,
                }
            },
            "this key is given twice",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(skip, untrusted)]
                    cache: String,
                }
            },
            "beside `skip`, only `default`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(editor(display = "color", hidden))]
                    tint: u32,
                }
            },
            "`display` and `hidden` both say how the editor shows the value",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(editor(hidden))]
                    #[reflect(editor(display = "angle"))]
                    tint: u32,
                }
            },
            "`display` and `hidden` both say how the editor shows the value",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(editor(hidden, hidden))]
                    tint: u32,
                }
            },
            "this key is given twice",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(editor(display = "bold"))]
                    tint: u32,
                }
            },
            "`bold` is not a display: `color`, `angle`, `length`, `slider` or `hidden`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(flatten, unit = "s")]
                    counts: Counts,
                }
            },
            "beside `flatten`, only `default`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(flatten, skip)]
                    counts: Counts,
                }
            },
            "a field is flattened or skipped, not both",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report(#[reflect(flatten)] Counts);
            },
            "a field by rank is not flattened",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.event")]
                enum Event {
                    Counted {
                        #[reflect(flatten)]
                        counts: Counts,
                    },
                }
            },
            "a field of a variant is not flattened",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cue")]
                struct Cue {
                    #[reflect(timecode(format_field = "format"))]
                    at: Timecode,
                }
            },
            "no field `format` beside this one holds the format of the time code",
        ),
    ];
    for (input, expected) in &cases {
        holds(&refused(input)?, expected)?;
    }
    Ok(())
}

/// A key without value written with one is refused by its name, in the words every macro of
/// the engine gives that fault (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, point 4), rather than
/// in the words of the parser.
#[test]
fn a_reflect_flag_with_a_value_names_its_key() -> Result<(), String> {
    let cases: [(DeriveInput, &str); 7] = [
        (
            parse_quote! {
                #[reflect(name = "demo.cache", relation = true)]
                struct Cache {
                    hits: u32,
                }
            },
            "relation",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cache", default("yes"))]
                struct Cache {
                    hits: u32,
                }
            },
            "default",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cache")]
                struct Cache {
                    #[reflect(skip = true)]
                    hits: u32,
                }
            },
            "skip",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cache")]
                struct Cache {
                    #[reflect(read_only = 1, unit = "m")]
                    hits: u32,
                }
            },
            "read_only",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(untrusted = true)]
                    name: String,
                }
            },
            "untrusted",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(trusted("engine"))]
                    name: String,
                }
            },
            "trusted",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(editor(hidden = true))]
                    name: String,
                }
            },
            "hidden",
        ),
    ];
    for (input, key) in &cases {
        let expected = format!("`{key}` takes no value: write `{key}` alone");
        let refusal = refused(input)?;
        if refusal != expected {
            return Err(format!("expected `{expected}`, got `{refusal}`"));
        }
    }
    Ok(())
}

#[test]
fn the_reflection_is_named_by_the_path_the_type_gives() -> Result<(), String> {
    // `004-monde-entites-et-composants` 18.6: a crate that re-exports the reflection
    // derives through it, and the code written never names `t3dd_reflect`.
    let inputs: [DeriveInput; 2] = [
        parse_quote! {
            #[reflect(name = "demo.report", crate = "::commands::__support::reflect")]
            struct Report {
                #[reflect(untrusted, range(0..=9), unit = "m")]
                count: u32,
                #[reflect(timecode(format = "25"))]
                at: Timecode,
                #[reflect(color_space = "linear_srgb")]
                tint: [f32; 3],
            }
        },
        parse_quote! {
            #[reflect(name = "demo.mode", crate = "::commands::__support::reflect")]
            enum Mode {
                Off,
                On(#[reflect(trusted)] String),
            }
        },
    ];
    for input in &inputs {
        let code = written_by(derive, input)?;
        holds(&code, ":: commands :: __support :: reflect :: Reflected")?;
        if code.contains("t3dd_reflect") {
            return Err(format!("`t3dd_reflect` is named in: {code}"));
        }
    }
    let refused_paths: [DeriveInput; 10] = [
        parse_quote! {
            #[reflect(name = "demo.report", crate = "")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "::commands::reflect<u8>")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "commands reflect")]
            struct Report { count: u32 }
        },
        // The keywords of a path out of their place.
        parse_quote! {
            #[reflect(name = "demo.report", crate = "commands::crate::reflect")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "commands::self::reflect")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "commands::Self")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "commands::super::reflect")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "super::self::reflect")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "crate::super::reflect")]
            struct Report { count: u32 }
        },
        parse_quote! {
            #[reflect(name = "demo.report", crate = "::super::reflect")]
            struct Report { count: u32 }
        },
    ];
    for input in &refused_paths {
        holds(
            &refused(input)?,
            "`crate` names the path the reflection is reached by",
        )?;
    }
    // In their place, the same keywords are taken.
    for path in [
        "crate::support::reflect",
        "self::reflect",
        "super::super::reflect",
        "self::super::reflect",
        "self::super::super::reflect",
    ] {
        let input: DeriveInput = parse_quote! {
            #[reflect(name = "demo.report", crate = #path)]
            struct Report { count: u32 }
        };
        written_by(derive, &input)?;
    }
    Ok(())
}

#[test]
fn marks_of_trust_and_paths_are_written_as_their_flags() -> Result<(), String> {
    let input: DeriveInput = parse_quote! {
        #[reflect(name = "demo.report")]
        struct Report {
            #[reflect(untrusted)]
            object_name: String,
            #[reflect(trusted, read_only)]
            code: String,
            #[reflect(path)]
            file: String,
            plain: String,
        }
    };
    let code = written_by(derive, &input)?;
    for flag in ["UNTRUSTED", "TRUSTED", "PATH", "READ_ONLY"] {
        holds(
            &code,
            &format!("with_flags (:: t3dd_reflect :: FieldFlags :: {flag})"),
        )?;
    }
    // One flag each, for the three fields marked and the field read only; none for the last.
    assert_eq!(code.matches("with_flags").count(), 4, "{code}");
    Ok(())
}

#[test]
fn refusals_at_compile_time_are_written_with_the_field() -> Result<(), String> {
    let cases: [(DeriveInput, &str); 13] = [
        (
            parse_quote! {
                #[reflect(name = "demo.cue")]
                struct Cue {
                    at: Timecode,
                }
            },
            "ecs.timecode_without_format: the field `at` of `Cue`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.wall")]
                struct Wall {
                    #[reflect(unit = "metre")]
                    height: f32,
                }
            },
            "the unit `metre` of the field `height` of `Wall`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.level")]
                struct Level {
                    #[reflect(range(0..=300))]
                    value: u8,
                }
            },
            "the range of the field `value` of `Level`",
        ),
        (
            parse_quote! {
                #[reflect(name = "Level")]
                struct Level {
                    value: u8,
                }
            },
            "the stable name `Level` of `Level`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.label")]
                struct Label {
                    #[reflect(text_key)]
                    key: u32,
                }
            },
            "the field `key` of `Label` is `text_key`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.level", default)]
                struct Level {
                    value: u8,
                }
            },
            "`Level` says `default`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.aim")]
                struct Aim {
                    #[reflect(editor(multi_edit = true))]
                    target: RawHandle,
                }
            },
            "the field `target` of `Aim` is never edited across several objects",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.cue")]
                struct Cue {
                    #[reflect(timecode(format = "25", drop_frame = true))]
                    at: Timecode,
                }
            },
            "the format 25/1 of the time code of the field `at` of `Cue`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.card")]
                struct Card {
                    #[reflect(length(0..=9), pattern = "^a$")]
                    title: Title,
                }
            },
            "the field `title` of `Card` takes no `length`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(flatten)]
                    hits: u64,
                }
            },
            "the field `hits` of `Report` is flattened: its type is a structure of named fields",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(alias("tally"))]
                    hits: u64,
                    #[reflect(flatten)]
                    counts: Counts,
                }
            },
            "the name `tally` of a field of `Report` is also a name or a former name of the fields \
             flattened from `counts`",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.report")]
                struct Report {
                    #[reflect(flatten)]
                    counts: Counts,
                    #[reflect(flatten)]
                    timing: Timing,
                }
            },
            "the fields flattened from `timing` and from `counts` into `Report` share a name or a \
             former name",
        ),
        (
            parse_quote! {
                #[reflect(name = "demo.clip")]
                struct Clip {
                    #[reflect(timecode(format_field = "format"))]
                    start: Timecode,
                    #[reflect(flatten)]
                    timing: Timing,
                }
            },
            "no field `format` beside the field `start` of `Clip`, of its own or flattened, holds \
             a `TimecodeFormat` for its time code",
        ),
    ];
    for (input, expected) in &cases {
        holds(&written_by(derive, input)?, expected)?;
    }
    Ok(())
}

#[test]
fn variant_names_in_snake_case() {
    for (name, expected) in [
        ("Off", "off"),
        ("BlinkFast", "blink_fast"),
        ("RGB", "rgb"),
        ("HDRPq", "hdr_pq"),
        ("Foo_Bar", "foo_bar"),
        ("Rec2100Pq", "rec2100_pq"),
        ("LinearSRGB", "linear_srgb"),
        ("A", "a"),
    ] {
        assert_eq!(snake_case(name), expected, "{name}");
    }
}

#[test]
fn bounds_named_by_constants_are_checked_at_compile_time() -> Result<(), String> {
    let code = written_by(
        derive,
        &parse_quote! {
            #[reflect(name = "demo.counter")]
            struct Counter {
                #[reflect(range(0..=limits::COUNT_MAX))]
                count: u64,
                #[reflect(range(-OFFSET_MAX..=OFFSET_MAX))]
                offset: i32,
                #[reflect(length(NAME_MIN..=64))]
                name: String,
                #[reflect(length(1..=Self::TAG_MAX))]
                tag: String,
            }
        },
    )?;
    let spaceless = compact(&code);
    for part in [
        // The value of the constant, made a bound by its type, checked with the written one.
        "derive_support::Bound::Int(0i128),::t3dd_reflect::derive_support::NamedBound(limits::COUNT_MAX).bound()",
        "::t3dd_reflect::derive_support::NamedBound(-OFFSET_MAX).bound(),::t3dd_reflect::derive_support::NamedBound(OFFSET_MAX).bound()",
        // A named length: its order checked in the descriptor, where its value is known.
        "::t3dd_reflect::derive_support::checked_length(::t3dd_reflect::FieldDesc::of::<String>(\"name\")",
        ",NAME_MIN,64u32,\"theleastlengthofthefield`name`of`Counter`isabovethegreatest\")",
        // Read in the descriptor, inside the implementation: `Self::…` names the type.
        ",1u32,Self::TAG_MAX,\"theleastlengthofthefield`tag`of`Counter`isabovethegreatest\")",
        // The refusal of a range says every rule a named bound is checked against.
        "integerboundswithinwhatitsintegerholds,finiteboundsforafloat,notbothpastwhatitholds,theleastfirst",
    ] {
        holds(&spaceless, part)?;
    }
    // Two numbers are checked at the expansion, and written without a check of order.
    let code = written_by(
        derive,
        &parse_quote! {
            #[reflect(name = "demo.label")]
            struct Label {
                #[reflect(length(1..=64))]
                text: String,
            }
        },
    )?;
    let spaceless = compact(&code);
    holds(&spaceless, ".with_length(1u32,64u32)")?;
    if spaceless.contains("isabovethegreatest") || spaceless.contains("checked_length") {
        return Err(format!("a check of order for two numbers: {code}"));
    }
    let text = refused(&parse_quote! {
        #[reflect(name = "demo.label")]
        struct Label {
            #[reflect(length(1..="64"))]
            text: String,
        }
    })?;
    holds(
        &text,
        "a bound of a length is a whole number, or the path of a constant `u32`",
    )?;
    let text = refused(&parse_quote! {
        #[reflect(name = "demo.counter")]
        struct Counter {
            #[reflect(range(0..="9"))]
            count: u64,
        }
    })?;
    holds(
        &text,
        "a bound is a number, or the path of a constant of a number type",
    )?;
    Ok(())
}

#[test]
fn a_refusal_names_the_field_and_the_setting_to_raise() -> Result<(), String> {
    use crate::pattern::tables::PROGRAM_CAPACITY_SETTING;
    let capacity = PROGRAM_CAPACITY_SETTING.value();
    // More instructions than any capacity the build setting admits.
    let input: DeriveInput = parse_quote! {
        #[reflect(name = "demo.code")]
        struct Code {
            #[reflect(pattern = "a{70000}")]
            text: String,
        }
    };
    let text = refused(&input)?;
    holds(
        &text,
        &format!(
            "the pattern of the field `text` of `Code` needs more than {capacity} instructions \
             once its repetitions are unrolled"
        ),
    )?;
    // The setting it hangs on, by its key, whatever its value; what to write, the setting to
    // raise or the pattern to simplify, is held by the test of the refusal itself.
    holds(
        &text,
        "the build setting `reflect.pattern.program_capacity`",
    )
}

#[test]
fn a_structure_without_a_flattened_field_is_written_as_before() -> Result<(), String> {
    // The derivation of a structure that flattens nothing names no joined descriptors: its
    // ranks stay the arms of one `match`.
    let plain = written_by(
        derive,
        &parse_quote! {
            #[reflect(name = "demo.plain")]
            struct Plain {
                hits: u64,
            }
        },
    )?;
    if plain.contains("FlattenedFields") {
        return Err(format!(
            "a structure without a flattened field joins: {plain}"
        ));
    }
    let flat = written_by(
        derive,
        &parse_quote! {
            #[reflect(name = "demo.report")]
            struct Report {
                name: String,
                #[reflect(flatten)]
                counts: Counts,
            }
        },
    )?;
    holds(&flat, "FlattenedFields")?;
    holds(&flat, "joined_fields")
}
