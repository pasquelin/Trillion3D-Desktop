//! The generated text of a crate that owns shaders, `src/shaders/generated.rs`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.7): the Rust side of its shared structures and the declarations of its recipes. It is
//! versioned beside its owner, without a build script, and holds two hashes:
//!
//! - `SOURCE_HASH`, of the manifest, and of the sources of its structures with everything they take
//!   in: a source changed without a new generation no longer gives it;
//! - `GENERATED_HASH`, of the text itself, its own line left out: a text touched by hand no longer
//!   gives it.
//!
//! [`check_hashes`] reads both again without a compiler, on every machine; the build compares the
//! whole text with what the reflection of `slangc` gives today.

use core::fmt::{self, Write as _};
use std::collections::{BTreeMap, BTreeSet};

use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_gpu::TARGET_SHAPE_COLORS;
use t3dd_gpu_words::TextureFormat;
use t3dd_shader_package::format::{
    FixedStateRecord, StencilFaceRecord, TargetBlendRecord, TargetShapeRecord,
};

use crate::BuildError;
use crate::closure::{Closure, hash_text};
use crate::codes::{PUSH_BLOCK_SHAPE, STRUCTURE_SHAPE};
use crate::manifest::{Manifest, RecipeSource, StructureDecl};
use crate::reflection::{FieldType, Layout};
use crate::variants::plan;

/// Fixed (format): the starts of the two lines that hold the hashes: comments, for the check of
/// the text alone.
const SOURCE_LINE: &str = "// SOURCE_HASH: ";
const GENERATED_LINE: &str = "// GENERATED_HASH: ";

/// Fixed (format): the bytes of a hash on one line of the text, which the formatter keeps.
const HASH_BYTES_PER_LINE: usize = 15;

/// Fixed (standard): the longest array the standard library gives a default value.
const LONGEST_DEFAULT: u32 = 32;

/// The hash of the sources a generated text follows: the manifest `manifest`, then the closure of
/// the sources of its structures.
fn source_hash(manifest: &Manifest) -> Result<ContentHash, BuildError> {
    let closure = Closure::read(
        &manifest.folder,
        manifest.shown_folder(),
        manifest
            .structures
            .iter()
            .map(|structure| structure.source.as_str()),
    )?;
    let mut hasher = ContentHasher::new();
    hasher.update(&manifest.text_hash.0);
    hasher.update(&closure.hash().0);
    Ok(hasher.finish())
}

/// The hash of a generated text, the line of `GENERATED_HASH` left out.
fn text_hash(text: &str) -> ContentHash {
    let mut hasher = ContentHasher::new();
    for line in text
        .lines()
        .filter(|line| !line.starts_with(GENERATED_LINE))
    {
        hash_text(&mut hasher, line);
    }
    hasher.finish()
}

/// Which of the hashes of a generated text no longer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outdated {
    /// The manifest or a source changed since the generation.
    Sources,
    /// The text was touched by hand.
    Text,
}

impl fmt::Display for Outdated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Sources => {
                "its manifest or a source changed since: run `shader_build.bindings.generate`"
            }
            Self::Text => {
                "it was changed by hand: change the source, then run \
                 `shader_build.bindings.generate`"
            }
        })
    }
}

/// Reads again, without a compiler, the two hashes of the generated text `text` of `manifest`:
/// `None` when both hold.
///
/// # Errors
///
/// `shader_build.source_missing` when a source does not read.
pub fn check_hashes(manifest: &Manifest, text: &str) -> Result<Option<Outdated>, BuildError> {
    let held = |start: &str| text.lines().find_map(|line| line.strip_prefix(start));
    if held(SOURCE_LINE) != Some(&*source_hash(manifest)?.to_string()) {
        return Ok(Some(Outdated::Sources));
    }
    if held(GENERATED_LINE) != Some(&*text_hash(text).to_string()) {
        return Ok(Some(Outdated::Text));
    }
    Ok(None)
}

/// The generated text of `manifest`, whose structures have the layouts `layouts`, by their names.
///
/// # Errors
///
/// `shader_build.push_block_shape`, `shader_build.structure_shape`, or a source that does not
/// read.
pub(crate) fn generate(
    manifest: &Manifest,
    layouts: &BTreeMap<String, Layout>,
) -> Result<String, BuildError> {
    let mut out = String::new();
    let written = write_text(&mut out, manifest, layouts)?;
    // A text in memory never fails to be written.
    written.map_err(|error| BuildError::new(STRUCTURE_SHAPE, error.to_string()))?;
    let hash = text_hash(&out);
    Ok(out.replacen(
        &format!("{GENERATED_LINE}\n"),
        &format!("{GENERATED_LINE}{hash}\n"),
        1,
    ))
}

fn write_text(
    out: &mut String,
    manifest: &Manifest,
    layouts: &BTreeMap<String, Layout>,
) -> Result<fmt::Result, BuildError> {
    let sources = source_hash(manifest)?;
    let mut written = writeln!(
        out,
        "//! What this crate shares with its shaders, generated from `shaders/manifest.toml` by the\n\
         //! command `shader_build.bindings.generate`: never changed by hand.\n"
    );
    if !manifest.structures.is_empty() {
        written = written.and_then(|()| writeln!(out, "use bytemuck::{{Pod, Zeroable}};\n"));
    }
    written = written.and_then(|()| {
        writeln!(
            out,
            "// The hash of the manifest and of the sources of the structures, then that of this text,\n\
             // its line left out.\n\
             {SOURCE_LINE}{sources}\n\
             {GENERATED_LINE}"
        )
    });
    let mut lengths = BTreeSet::new();
    for structure in &manifest.structures {
        if let Some(layout) = layouts.get(&structure.name) {
            lengths_of(layout, &mut lengths);
        }
    }
    for length in lengths {
        written = written.and_then(|()| {
            writeln!(
                out,
                "\n/// Fixed (format): a length the shaders give a field.\n\
                 const {}: usize = {length};",
                written_length(length)
            )
        });
    }
    for structure in &manifest.structures {
        let layout = layouts.get(&structure.name).ok_or_else(|| {
            BuildError::new(
                STRUCTURE_SHAPE,
                format!("`{}` was not read", structure.name),
            )
        })?;
        check_structure(manifest, structure, layout)?;
        written = written.and_then(|()| write_structure(out, structure, layout));
    }
    for recipe in &manifest.recipes {
        let plan = plan(recipe, &manifest.shown)?;
        let axes: Vec<&str> = plan.axes.iter().map(|axis| axis.name.as_str()).collect();
        written = written.and_then(|()| write_recipe(out, recipe, &axes));
    }
    Ok(written)
}

/// Refuses a structure Rust cannot mirror: one that holds a structure the manifest does not
/// declare, one whose manifest names a field it has not, or a block of pushed data of another shape
/// than the closed one.
fn check_structure(
    manifest: &Manifest,
    structure: &StructureDecl,
    layout: &Layout,
) -> Result<(), BuildError> {
    let refuse = |what: String| {
        Err(BuildError::new(STRUCTURE_SHAPE, what).at(&*manifest.shown, structure.line))
    };
    if structure.push {
        layout.check_push_shape().map_err(|error| {
            BuildError::new(PUSH_BLOCK_SHAPE, error.what()).at(&*manifest.shown, structure.line)
        })?;
    }
    for field in &layout.fields {
        if let Some(held) = field.kind.structure()
            && manifest.structure(&held.name).is_none()
        {
            return refuse(format!(
                "the field `{}` of `{}` is `{}`, which the manifest does not declare",
                field.name, structure.name, held.name
            ));
        }
    }
    for index in structure.indices.iter().chain(&structure.samplers) {
        let is_word = layout
            .fields
            .iter()
            .any(|field| field.name == *index && matches!(field.kind, FieldType::Scalar("u32")));
        if !is_word {
            return refuse(format!(
                "`{index}`, said an index, is not a `uint` of `{}`",
                structure.name
            ));
        }
    }
    Ok(())
}

fn write_structure(out: &mut String, structure: &StructureDecl, layout: &Layout) -> fmt::Result {
    let has_default = layout
        .fields
        .iter()
        .all(|field| field.kind.longest() <= LONGEST_DEFAULT);
    let default = if has_default { "Default, " } else { "" };
    let name = &structure.name;
    writeln!(
        out,
        "\n/// `{name}` of `shaders/{}`: {} bytes, in scalar alignment.\n\
         #[repr(C)]\n\
         #[derive(Clone, Copy, Debug, {default}PartialEq, Pod, Zeroable)]\n\
         pub struct {name} {{",
        structure.source, layout.size
    )?;
    let mut end = 0;
    let mut fillings = 0;
    let mut fill = |out: &mut String, from: u32, to: u32| -> fmt::Result {
        if to > from {
            writeln!(
                out,
                "    /// Filling, zero.\n    pub filling_{fillings}: [u8; {}],",
                written_length(to - from)
            )?;
            fillings += 1;
        }
        Ok(())
    };
    for field in &layout.fields {
        fill(out, end, field.offset)?;
        let index = if structure.indices.contains(&field.name) {
            ", the index of a resource"
        } else if structure.samplers.contains(&field.name) {
            ", the index of a sampler"
        } else {
            ""
        };
        writeln!(
            out,
            "    /// At the byte {}{index}.\n    pub {}: {},",
            field.offset,
            rust_name(&field.name),
            written_type(&field.kind)
        )?;
        end = field.offset.saturating_add(field.size);
    }
    fill(out, end, layout.size)?;
    writeln!(
        out,
        "}}\n\n\
         impl {name} {{\n    \
             /// Fixed (format): the hash of its fields, their types and their offsets, which a package\n    \
             /// of shaders holds too.\n    \
             pub const LAYOUT_HASH: [u8; 32] = ["
    )?;
    for line in layout.hash().0.chunks(HASH_BYTES_PER_LINE) {
        let bytes: Vec<String> = line.iter().map(|byte| format!("{byte:#04x}")).collect();
        writeln!(out, "        {},", bytes.join(", "))?;
    }
    writeln!(out, "    ];")?;
    let resources = structure
        .indices
        .iter()
        .map(|field| (field, "BindIndex", "resource"));
    let samplers = structure
        .samplers
        .iter()
        .map(|field| (field, "SamplerIndex", "sampler"));
    for (field, kind, what) in resources.chain(samplers) {
        writeln!(
            out,
            "\n    /// Writes the index of the {what} `{field}`.\n    \
                 pub fn set_{field}(&mut self, index: t3dd_gpu::{kind}) {{\n        \
                     self.{} = index.0;\n    \
                 }}",
            rust_name(field)
        )?;
    }
    writeln!(
        out,
        "}}\n\n/// Fixed (format): the bytes of `{name}` in the shaders.\nconst _: () = assert!(size_of::<{name}>() == {});",
        layout.size
    )
}

/// The type `kind` in Rust, each of its lengths by its constant.
fn written_type(kind: &FieldType) -> String {
    match kind {
        FieldType::Scalar(_) | FieldType::Struct(_) => kind.rust(),
        FieldType::Vector(scalar, count) => format!("[{scalar}; {}]", written_length(*count)),
        FieldType::Matrix {
            scalar,
            rows,
            columns,
        } => format!(
            "[[{scalar}; {}]; {}]",
            written_length(*rows),
            written_length(*columns)
        ),
        FieldType::Array(element, count) => {
            format!("[{}; {}]", written_type(element), written_length(*count))
        }
    }
}

/// The name of the constant of the length `count`.
fn written_length(count: u32) -> String {
    format!("LENGTH_{count}")
}

/// Adds to `lengths` those of the type `kind`.
fn add_lengths(kind: &FieldType, lengths: &mut BTreeSet<u32>) {
    match kind {
        FieldType::Scalar(_) | FieldType::Struct(_) => {}
        FieldType::Vector(_, count) => {
            lengths.insert(*count);
        }
        FieldType::Matrix { rows, columns, .. } => lengths.extend([*rows, *columns]),
        FieldType::Array(element, count) => {
            lengths.insert(*count);
            add_lengths(element, lengths);
        }
    }
}

/// The lengths the text of the structure `layout` names: those of its fields and of its fillings.
fn lengths_of(layout: &Layout, lengths: &mut BTreeSet<u32>) {
    let mut end = 0_u32;
    for field in &layout.fields {
        add_lengths(&field.kind, lengths);
        lengths.insert(field.offset.saturating_sub(end));
        end = field.offset.saturating_add(field.size);
    }
    lengths.insert(layout.size.saturating_sub(end));
    // Nothing to fill.
    lengths.remove(&0);
}

/// The name of a field in Rust: a word of the language keeps its letters behind `r#`.
fn rust_name(name: &str) -> String {
    /// Fixed (standard): the words of Rust that Slang lets a field have.
    const WORDS: &[&str] = &[
        "abstract", "as", "async", "await", "become", "box", "dyn", "final", "fn", "gen", "impl",
        "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "trait",
        "try", "type", "unsafe", "unsized", "use", "virtual", "where", "yield",
    ];
    if WORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_owned()
    }
}

/// The name of the constant of the recipe `name`: `screen.cover` gives `SCREEN_COVER`.
fn constant_name(name: &str) -> String {
    let word: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if word.starts_with(|first: char| first.is_ascii_digit()) {
        format!("R{word}")
    } else {
        word
    }
}

fn write_recipe(out: &mut String, recipe: &RecipeSource, axes: &[&str]) -> fmt::Result {
    // The formatter leaves a recipe as it is written here: its form is that of its table.
    writeln!(
        out,
        "\n/// Fixed (format): the recipe `{name}`, as its manifest declares it.\n\
         #[rustfmt::skip]\n\
         pub const {constant}: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {{\n    \
             name: {name:?},\n    \
             entries: &[",
        name = recipe.name,
        constant = constant_name(&recipe.name),
    )?;
    for entry in &recipe.entries {
        writeln!(
            out,
            "        (t3dd_shader_package::format::Stage::{:?}, {:?}),",
            entry.stage, entry.name
        )?;
    }
    writeln!(out, "    ],\n    axes: &{axes:?},")?;
    write_fixed(out, &recipe.fixed)?;
    write_targets(out, &recipe.targets)?;
    writeln!(out, "    structures: &[")?;
    for name in recipe.push.iter().chain(&recipe.reads) {
        writeln!(
            out,
            "        ({name:?}, t3dd_collections::ContentHash({name}::LAYOUT_HASH)),"
        )?;
    }
    writeln!(out, "    ],\n}};")
}

/// The state, each word of the record being the word of the layer of the GPU.
fn write_fixed(out: &mut String, fixed: &FixedStateRecord) -> fmt::Result {
    let front = if fixed.front_clockwise {
        "Clockwise"
    } else {
        "CounterClockwise"
    };
    writeln!(
        out,
        "    fixed: t3dd_gpu::FixedState {{\n        \
             raster: t3dd_gpu::RasterState {{\n            \
                 cull: t3dd_gpu::CullMode::{:?},\n            \
                 front: t3dd_gpu::FrontFace::{front},\n            \
                 fill: t3dd_gpu::FillMode::{:?},\n            \
                 bias: t3dd_gpu::DepthBias {{ constant: {:?}, slope: {:?}, clamp: {:?} }},\n            \
                 depth_clamp: {},\n        \
             }},",
        fixed.cull,
        fixed.fill,
        fixed.bias_constant,
        fixed.bias_slope,
        fixed.bias_clamp,
        fixed.depth_clamp
    )?;
    match fixed.depth {
        Some((compare, write)) => writeln!(
            out,
            "        depth: Some(t3dd_gpu::DepthState {{ compare: \
             t3dd_gpu::CompareOp::{compare:?}, write: {write} }}),"
        )?,
        None => writeln!(out, "        depth: None,")?,
    }
    match &fixed.stencil {
        Some(stencil) => {
            writeln!(out, "        stencil: Some(t3dd_gpu::StencilState {{")?;
            write_face(out, "front", stencil.front)?;
            write_face(out, "back", stencil.back)?;
            writeln!(
                out,
                "            read_mask: {},\n            write_mask: {},\n        }}),",
                stencil.read_mask, stencil.write_mask
            )?;
        }
        None => writeln!(out, "        stencil: None,")?,
    }
    writeln!(out, "        blend: [")?;
    for rank in 0..TARGET_SHAPE_COLORS {
        write_blend(out, fixed.blend.get(rank))?;
    }
    writeln!(
        out,
        "        ],\n        \
             topology: t3dd_gpu::PrimitiveKind::{:?},\n        \
             samples: {},\n        \
             alpha_to_coverage: {},\n    \
         }},",
        fixed.topology, fixed.samples, fixed.alpha_to_coverage
    )
}

fn write_face(out: &mut String, side: &str, face: StencilFaceRecord) -> fmt::Result {
    writeln!(
        out,
        "            {side}: t3dd_gpu::StencilFace {{\n                \
                 compare: t3dd_gpu::CompareOp::{:?},\n                \
                 fail: t3dd_gpu::StencilOp::{:?},\n                \
                 depth_fail: t3dd_gpu::StencilOp::{:?},\n                \
                 pass: t3dd_gpu::StencilOp::{:?},\n            \
             }},",
        face.compare, face.fail, face.depth_fail, face.pass
    )
}

/// The blending of one target; `None`, past the targets of the recipe, writes no channel.
fn write_blend(out: &mut String, target: Option<&TargetBlendRecord>) -> fmt::Result {
    let term = |term: t3dd_shader_package::format::BlendTermRecord| {
        format!(
            "t3dd_gpu::BlendTerm {{ source: t3dd_gpu::BlendFactor::{:?}, destination: \
             t3dd_gpu::BlendFactor::{:?}, op: t3dd_gpu::BlendOp::{:?} }}",
            term.source, term.destination, term.op
        )
    };
    let blend = match target.and_then(|target| target.blend) {
        Some((color, alpha)) => format!(
            "Some(t3dd_gpu::BlendState {{ color: {}, alpha: {} }})",
            term(color),
            term(alpha)
        ),
        None => "None".to_owned(),
    };
    writeln!(
        out,
        "            t3dd_gpu::TargetBlend {{ blend: {blend}, write_mask: {} }},",
        target.map_or(0, |target| target.write_mask)
    )
}

fn write_targets(out: &mut String, targets: &TargetShapeRecord) -> fmt::Result {
    if targets.flexible {
        return writeln!(out, "    targets: t3dd_gpu::TargetShape::Flexible,");
    }
    // The manifest refused a format the table does not hold.
    let format = |name: Option<&String>| {
        name.and_then(|name| {
            TextureFormat::ALL
                .iter()
                .find(|format| format.as_str() == name)
        })
        .map_or_else(
            || "None".to_owned(),
            |format| format!("Some(t3dd_gpu::TextureFormat::{format:?})"),
        )
    };
    let colors: Vec<String> = (0..TARGET_SHAPE_COLORS)
        .map(|rank| format(targets.colors.get(rank)))
        .collect();
    writeln!(
        out,
        "    targets: t3dd_gpu::TargetShape::Fixed {{\n        \
             colors: [{}],\n        \
             depth: {},\n    \
         }},",
        colors.join(", "),
        format(targets.depth.as_ref())
    )
}
