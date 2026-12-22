//! The manifest of the shaders of a crate, `shaders/manifest.toml`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.5, §3.7): the one declaration of its recipes and of the structures it shares with Rust. A
//! key the form does not know is refused, so that a word misspelt never goes unseen.
//!
//! ```toml
//! [[structure]]
//! name = "CoverPush"
//! source = "cover.slang"
//! push = true                     # the block of pushed data of a recipe
//! indices = ["texture"]           # its fields that are indices of resources
//! samplers = ["sampler"]          # its fields that are indices of samplers
//!
//! [[recipe]]
//! name = "screen.cover"           # one word
//! sort = "render"                 # render, mesh, compute or tile
//! push = "CoverPush"
//! reads = ["MeshletHeader"]       # the structures read by index
//! entries = [
//!     { stage = "vertex", source = "cover.slang", name = "cover" },
//!     { stage = "fragment", source = "cover.slang", name = "paint" },
//! ]                               # `math = "precise"` in one: its operations, as they are written
//! axes = [{ name = "profile", values = 4, changes_interface = true }]
//! development_only = false        # `true`: no shipped game draws it; in an axis, the list of its
//!                                 # values no shipped game draws
//! targets = { colors = ["bgra8_unorm"] }
//! fixed = { cull = "none" }
//! ```

use std::path::{Path, PathBuf};

use t3dd_collections::ContentHash;
use t3dd_gpu::TARGET_SHAPE_COLORS;
use t3dd_gpu_words::{TextureFormat, WRITE_ALL};
use t3dd_shader_package::format::{
    AxisKindRecord, BlendFactorRecord, BlendOpRecord, BlendTermRecord, CompareRecord, CullRecord,
    DrawSlot, FillRecord, FixedStateRecord, GROUP_AXES, PipelineSortRecord, STAGES_PER_PIPELINE,
    Stage, StencilFaceRecord, StencilOpRecord, StencilRecord, TargetBlendRecord, TargetShapeRecord,
    TopologyRecord,
};
use toml_edit::{Document, Item, TableLike, Value};

use crate::BuildError;
use crate::codes::{MANIFEST_INVALID, SOURCE_MISSING};
use crate::math::MATH_MODES;

/// Fixed (structure): the folder of the shaders of a crate, under the folder of the crate.
pub const SHADERS_FOLDER: &str = "shaders";

pub use crate::math::{MANIFEST_FILE, MathMode};

/// Fixed (structure): the Rust text generated from the manifest, under the folder of the crate.
pub const GENERATED_FILE: &str = "src/shaders/generated.rs";

/// Fixed (standard): the name of entry point Metal refuses, which each compiler then changes in its
/// own way.
const RESERVED_ENTRY: &str = "main";

/// A structure shared between the shaders and Rust.
#[derive(Clone, Debug, PartialEq)]
pub struct StructureDecl {
    /// Its name, in Slang as in Rust.
    pub name: String,
    /// The source that declares it, relative to the folder of the shaders.
    pub source: String,
    /// Whether it is a block of pushed data, of the closed shape every API lays out alike.
    pub push: bool,
    /// Its fields that are indices of resources.
    pub indices: Vec<String>,
    /// Its fields that are indices of samplers.
    pub samplers: Vec<String>,
    /// Its line in the manifest.
    pub line: u32,
}

/// An entry point of a recipe.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryDecl {
    /// Its stage.
    pub stage: Stage,
    /// Its source, relative to the folder of the shaders.
    pub source: String,
    /// Its name.
    pub name: String,
    /// How its real numbers are reckoned.
    pub math: MathMode,
}

/// An axis of variation of a recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AxisDecl {
    /// Its name.
    pub name: String,
    /// Its count of values, two at least.
    pub values: u32,
    /// Its kind: the one declared, or `program` when it changes the interface, `constant`
    /// otherwise.
    pub kind: AxisKindRecord,
    /// Whether it changes what the shader reads or writes.
    pub changes_interface: bool,
    /// Its values no shipped game draws.
    pub development_only: Vec<u32>,
}

/// A recipe: the one declaration of its pipelines.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeSource {
    /// Its name, one word.
    pub name: String,
    /// The sort of its pipelines.
    pub sort: PipelineSortRecord,
    /// The threads of one group, for a computation; zeros otherwise.
    pub group: [u32; GROUP_AXES],
    /// Its entry points, one per stage.
    pub entries: Vec<EntryDecl>,
    /// Its block of pushed data, a structure of the manifest.
    pub push: Option<String>,
    /// The structures it reads by index, of the manifest.
    pub reads: Vec<String>,
    /// Its axes.
    pub axes: Vec<AxisDecl>,
    /// The state its pipelines fix.
    pub fixed: FixedStateRecord,
    /// The targets its pipelines write.
    pub targets: TargetShapeRecord,
    /// The family of geometry and the pass it draws for.
    pub slot: Option<DrawSlot>,
    /// Whether it is the neutral matter of its slot.
    pub neutral: bool,
    /// Whether it is a program of the engine, prepared first at the gate.
    pub engine: bool,
    /// Whether no shipped game draws it, whatever its values.
    pub development_only: bool,
    /// Its line in the manifest.
    pub line: u32,
}

impl RecipeSource {
    /// Whether one of its entry points is in the source `source`.
    pub(crate) fn takes(&self, source: &str) -> bool {
        self.entries.iter().any(|entry| entry.source == source)
    }
}

/// A manifest read.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// The folder of its shaders, which its sources are relative to.
    pub folder: PathBuf,
    /// The name it is said by, relative to the root of the repository or of the project.
    pub shown: String,
    /// The hash of its text, which the generated text it gives holds.
    pub(crate) text_hash: ContentHash,
    /// Its structures.
    pub structures: Vec<StructureDecl>,
    /// Its recipes.
    pub recipes: Vec<RecipeSource>,
}

impl Manifest {
    /// The manifest of the file `path`, said `shown`.
    ///
    /// # Errors
    ///
    /// `shader_build.source_missing` when it does not read, `shader_build.manifest_invalid` with
    /// the line of what it refuses.
    pub fn read(path: &Path, shown: &str) -> Result<Self, BuildError> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            BuildError::new(
                SOURCE_MISSING,
                format!("the manifest does not read: {error}"),
            )
            .at(shown, 0)
        })?;
        let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
        Self::parse(&text, folder, shown)
    }

    /// The manifest written in `text`, whose shaders are in `folder`.
    ///
    /// # Errors
    ///
    /// `shader_build.manifest_invalid`, with the line of what it refuses.
    pub fn parse(text: &str, folder: PathBuf, shown: &str) -> Result<Self, BuildError> {
        let document = Document::parse(text).map_err(|error| {
            let line = error.span().map_or(0, |span| line_of(text, span.start));
            BuildError::new(MANIFEST_INVALID, error.message()).at(shown, line)
        })?;
        let root = Row {
            table: document.as_table(),
            line: 1,
            text,
            shown,
        };
        root.only(&["structure", "recipe"])?;
        let structures = root
            .rows("structure")?
            .iter()
            .map(read_structure)
            .collect::<Result<Vec<_>, _>>()?;
        let recipes = root
            .rows("recipe")?
            .iter()
            .map(read_recipe)
            .collect::<Result<Vec<_>, _>>()?;
        let manifest = Self {
            folder,
            shown: shown.to_owned(),
            text_hash: ContentHash::of(text.as_bytes()),
            structures,
            recipes,
        };
        manifest.check()?;
        Ok(manifest)
    }

    /// The file of its generated text, in the crate that owns the manifest; `None` when it declares
    /// nothing Rust reads.
    pub fn generated_file(&self) -> Option<PathBuf> {
        let declares = !self.structures.is_empty() || !self.recipes.is_empty();
        declares.then(|| {
            self.folder
                .parent()
                .unwrap_or(Path::new(""))
                .join(GENERATED_FILE)
        })
    }

    /// What its folder of shaders is said by.
    pub(crate) fn shown_folder(&self) -> &str {
        self.shown
            .rsplit_once('/')
            .map_or(SHADERS_FOLDER, |(folder, _)| folder)
    }

    /// What its source `source` is said by: with its folder of shaders.
    pub(crate) fn shown_source(&self, source: &str) -> String {
        format!("{}/{source}", self.shown_folder())
    }

    /// The sources it names, those of its structures then those of its entry points: one is given
    /// as many times as it is named.
    pub(crate) fn sources(&self) -> impl Iterator<Item = &str> {
        let entries = self.recipes.iter().flat_map(|recipe| &recipe.entries);
        self.structures
            .iter()
            .map(|structure| structure.source.as_str())
            .chain(entries.map(|entry| entry.source.as_str()))
    }

    /// The structure `name`.
    pub fn structure(&self, name: &str) -> Option<&StructureDecl> {
        self.structures
            .iter()
            .find(|structure| structure.name == name)
    }

    /// Refuses two structures or two recipes of one name, and a recipe that names a structure the
    /// manifest does not declare, or not as it is used.
    fn check(&self) -> Result<(), BuildError> {
        let refuse = |line: u32, what: String| {
            Err(BuildError::new(MANIFEST_INVALID, what).at(&*self.shown, line))
        };
        for (rank, structure) in self.structures.iter().enumerate() {
            if self.structures[..rank]
                .iter()
                .any(|before| before.name == structure.name)
            {
                return refuse(
                    structure.line,
                    format!("the structure `{}` is declared twice", structure.name),
                );
            }
        }
        for (rank, recipe) in self.recipes.iter().enumerate() {
            if self.recipes[..rank]
                .iter()
                .any(|before| before.name == recipe.name)
            {
                return refuse(
                    recipe.line,
                    format!("the recipe `{}` is declared twice", recipe.name),
                );
            }
            let used = recipe
                .push
                .iter()
                .map(|name| (name, true))
                .chain(recipe.reads.iter().map(|name| (name, false)));
            for (name, push) in used {
                match self.structure(name) {
                    Some(structure) if structure.push == push => {}
                    Some(_) => {
                        return refuse(
                            recipe.line,
                            format!(
                                "the recipe `{}` takes `{name}` as {}, and it is declared as {}",
                                recipe.name,
                                said(push),
                                said(!push)
                            ),
                        );
                    }
                    None => {
                        return refuse(
                            recipe.line,
                            format!(
                                "the recipe `{}` names the structure `{name}`, which the manifest \
                                 does not declare",
                                recipe.name
                            ),
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

/// What a structure is, in words.
fn said(push: bool) -> &'static str {
    if push {
        "a block of pushed data"
    } else {
        "a structure read by index"
    }
}

/// The line, from 1, of the byte `at` of `text`.
fn line_of(text: &str, at: usize) -> u32 {
    let before = text.as_bytes().iter().take(at);
    t3dd_base::saturated_u32(before.filter(|byte| **byte == b'\n').count()).saturating_add(1)
}

/// A table of a manifest, read by its keys, whose refusals say its line.
struct Row<'a> {
    table: &'a dyn TableLike,
    line: u32,
    text: &'a str,
    shown: &'a str,
}

impl<'a> Row<'a> {
    fn refuse(&self, what: String) -> BuildError {
        BuildError::new(MANIFEST_INVALID, what).at(self.shown, self.line)
    }

    /// The table `table` found inside this one, at the bytes `span`.
    fn inside(&self, table: &'a dyn TableLike, span: Option<core::ops::Range<usize>>) -> Row<'a> {
        Row {
            table,
            line: span.map_or(self.line, |span| line_of(self.text, span.start)),
            text: self.text,
            shown: self.shown,
        }
    }

    /// Refuses a key that is not one of `keys`.
    fn only(&self, keys: &[&str]) -> Result<(), BuildError> {
        match self.table.iter().find(|(key, _)| !keys.contains(key)) {
            Some((key, _)) => {
                Err(self.refuse(format!("`{key}` is not a key here: {}", keys.join(", "))))
            }
            None => Ok(()),
        }
    }

    /// The value of `key` read by `read`, `None` when the key is absent; refused, said `form`,
    /// when it is of another form.
    fn optional<T>(
        &self,
        key: &str,
        form: &str,
        read: impl FnOnce(&'a Item) -> Option<T>,
    ) -> Result<Option<T>, BuildError> {
        match self.table.get(key) {
            None => Ok(None),
            Some(item) => read(item)
                .map(Some)
                .ok_or_else(|| self.refuse(format!("`{key}` is not {form}"))),
        }
    }

    fn text(&self, key: &str) -> Result<Option<String>, BuildError> {
        self.optional(key, "a text", |item| item.as_str().map(str::to_owned))
    }

    fn required_text(&self, key: &str) -> Result<String, BuildError> {
        self.text(key)?
            .filter(|text| !text.is_empty())
            .ok_or_else(|| self.refuse(format!("`{key}` is missing")))
    }

    fn flag(&self, key: &str) -> Result<bool, BuildError> {
        Ok(self
            .optional(key, "true or false", Item::as_bool)?
            .unwrap_or(false))
    }

    fn whole<T: TryFrom<i64>>(&self, key: &str, absent: T) -> Result<T, BuildError> {
        Ok(self
            .optional(key, "a whole number of its range", |item| {
                item.as_integer().and_then(|value| T::try_from(value).ok())
            })?
            .unwrap_or(absent))
    }

    fn real(&self, key: &str) -> Result<f32, BuildError> {
        Ok(self
            .optional(key, "a finite number of 32 bits", |item| {
                let value = item.as_float().or_else(|| {
                    item.as_integer()
                        .and_then(|value| i32::try_from(value).ok())
                        .map(f64::from)
                })?;
                // Rounded to the nearest value of 32 bits, which the state holds; one past them is
                // infinite, refused below.
                let narrowed = value as f32;
                narrowed.is_finite().then_some(narrowed)
            })?
            .unwrap_or(0.0))
    }

    /// The word of `key`, one of `words`; `absent` when the key is.
    fn word<T: Copy>(&self, key: &str, words: &[(&str, T)], absent: T) -> Result<T, BuildError> {
        match self.text(key)? {
            None => Ok(absent),
            Some(text) => words
                .iter()
                .find(|(word, _)| *word == text)
                .map(|(_, value)| *value)
                .ok_or_else(|| {
                    let known: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
                    self.refuse(format!("`{key}` is `{text}`: {}", known.join(", ")))
                }),
        }
    }

    fn texts(&self, key: &str) -> Result<Vec<String>, BuildError> {
        Ok(self
            .optional(key, "a list of texts", |item| {
                item.as_array()?
                    .iter()
                    .map(|value| value.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })?
            .unwrap_or_default())
    }

    /// The table `key`, if it is there.
    fn row(&self, key: &str) -> Result<Option<Row<'a>>, BuildError> {
        self.optional(key, "a table", |item| {
            item.as_table_like()
                .map(|table| self.inside(table, item.span()))
        })
    }

    /// The tables of `key`, `[[key]]` or a list of tables in line; none when it is absent.
    fn rows(&self, key: &str) -> Result<Vec<Row<'a>>, BuildError> {
        Ok(self
            .optional(key, "a list of tables", |item| {
                if let Some(tables) = item.as_array_of_tables() {
                    return Some(
                        tables
                            .iter()
                            .map(|table| self.inside(table, table.span()))
                            .collect(),
                    );
                }
                item.as_array()?
                    .iter()
                    .map(|value: &'a Value| {
                        let table = value.as_inline_table()?;
                        Some(self.inside(table, value.span()))
                    })
                    .collect::<Option<Vec<_>>>()
            })?
            .unwrap_or_default())
    }
}

/// Whether `name` is a name of Slang and of Rust: a letter, then letters, digits and `_`.
fn is_identifier(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphabetic())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn read_structure(row: &Row<'_>) -> Result<StructureDecl, BuildError> {
    row.only(&["name", "source", "push", "indices", "samplers"])?;
    let name = row.required_text("name")?;
    if !is_identifier(&name) {
        return Err(row.refuse(format!("`{name}` is not the name of a structure")));
    }
    Ok(StructureDecl {
        name,
        source: read_source(row, "source")?,
        push: row.flag("push")?,
        indices: row.texts("indices")?,
        samplers: row.texts("samplers")?,
        line: row.line,
    })
}

/// The path of a source, relative to the folder of the shaders and inside it.
fn read_source(row: &Row<'_>, key: &str) -> Result<String, BuildError> {
    let source = row.required_text(key)?;
    let inside = Path::new(&source)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    // A name that starts as an option would be one for the compiler.
    if !inside || source.contains('\\') || source.starts_with('-') {
        return Err(row.refuse(format!(
            "`{source}` is not a path inside the folder of the shaders, its parts separated by `/`, the \
             first without a `-` before it"
        )));
    }
    Ok(source)
}

/// The words of the stages.
pub(crate) const STAGES: &[(&str, Stage)] = &[
    ("vertex", Stage::Vertex),
    ("task", Stage::Task),
    ("mesh", Stage::Mesh),
    ("fragment", Stage::Fragment),
    ("compute", Stage::Compute),
    ("tile", Stage::Tile),
];

const SORTS: &[(&str, PipelineSortRecord)] = &[
    ("render", PipelineSortRecord::Render),
    ("mesh", PipelineSortRecord::Mesh),
    ("compute", PipelineSortRecord::Compute),
    ("tile", PipelineSortRecord::Tile),
];

const AXIS_KINDS: &[(&str, AxisKindRecord)] = &[
    ("program", AxisKindRecord::Program),
    ("constant", AxisKindRecord::Constant),
    ("branch", AxisKindRecord::Branch),
];

const COMPARES: &[(&str, CompareRecord)] = &[
    ("never", CompareRecord::Never),
    ("less", CompareRecord::Less),
    ("equal", CompareRecord::Equal),
    ("less_equal", CompareRecord::LessEqual),
    ("greater", CompareRecord::Greater),
    ("not_equal", CompareRecord::NotEqual),
    ("greater_equal", CompareRecord::GreaterEqual),
    ("always", CompareRecord::Always),
];

const STENCIL_OPS: &[(&str, StencilOpRecord)] = &[
    ("keep", StencilOpRecord::Keep),
    ("zero", StencilOpRecord::Zero),
    ("replace", StencilOpRecord::Replace),
    ("increment_clamp", StencilOpRecord::IncrementClamp),
    ("decrement_clamp", StencilOpRecord::DecrementClamp),
    ("invert", StencilOpRecord::Invert),
    ("increment_wrap", StencilOpRecord::IncrementWrap),
    ("decrement_wrap", StencilOpRecord::DecrementWrap),
];

const BLEND_FACTORS: &[(&str, BlendFactorRecord)] = &[
    ("zero", BlendFactorRecord::Zero),
    ("one", BlendFactorRecord::One),
    ("source_color", BlendFactorRecord::SourceColor),
    (
        "one_minus_source_color",
        BlendFactorRecord::OneMinusSourceColor,
    ),
    ("source_alpha", BlendFactorRecord::SourceAlpha),
    (
        "one_minus_source_alpha",
        BlendFactorRecord::OneMinusSourceAlpha,
    ),
    ("destination_color", BlendFactorRecord::DestinationColor),
    (
        "one_minus_destination_color",
        BlendFactorRecord::OneMinusDestinationColor,
    ),
    ("destination_alpha", BlendFactorRecord::DestinationAlpha),
    (
        "one_minus_destination_alpha",
        BlendFactorRecord::OneMinusDestinationAlpha,
    ),
];

const BLEND_OPS: &[(&str, BlendOpRecord)] = &[
    ("add", BlendOpRecord::Add),
    ("subtract", BlendOpRecord::Subtract),
    ("reverse_subtract", BlendOpRecord::ReverseSubtract),
    ("min", BlendOpRecord::Min),
    ("max", BlendOpRecord::Max),
];

/// The stages each sort of pipeline takes: those it needs, then those it may have.
fn stages_of(sort: PipelineSortRecord) -> (&'static [Stage], &'static [Stage]) {
    match sort {
        PipelineSortRecord::Render => (&[Stage::Vertex], &[Stage::Fragment]),
        PipelineSortRecord::Mesh => (&[Stage::Mesh], &[Stage::Task, Stage::Fragment]),
        PipelineSortRecord::Compute => (&[Stage::Compute], &[]),
        PipelineSortRecord::Tile => (&[Stage::Tile], &[]),
    }
}

fn read_recipe(row: &Row<'_>) -> Result<RecipeSource, BuildError> {
    row.only(&[
        "name",
        "sort",
        "group",
        "entries",
        "push",
        "reads",
        "axes",
        "fixed",
        "targets",
        "slot",
        "neutral",
        "engine",
        "development_only",
    ])?;
    let name = row.required_text("name")?;
    if name.contains(char::is_whitespace) {
        return Err(row.refuse(format!("the name of a recipe is one word, not `{name}`")));
    }
    let sort = row.word("sort", SORTS, PipelineSortRecord::Render)?;
    let entries = row
        .rows("entries")?
        .iter()
        .map(|entry| read_entry(entry))
        .collect::<Result<Vec<_>, _>>()?;
    let (needed, optional) = stages_of(sort);
    let once = |stage: &Stage| entries.iter().filter(|entry| entry.stage == *stage).count();
    if !needed.iter().all(|stage| once(stage) == 1)
        || !optional.iter().all(|stage| once(stage) <= 1)
        || entries
            .iter()
            .any(|entry| !needed.contains(&entry.stage) && !optional.contains(&entry.stage))
        || entries.len() > STAGES_PER_PIPELINE
    {
        return Err(row.refuse(format!(
            "the entries of `{name}` are not the stages of its sort, each once"
        )));
    }
    let group = read_group(row, sort)?;
    let axes = row
        .rows("axes")?
        .iter()
        .map(|axis| read_axis(axis))
        .collect::<Result<Vec<_>, _>>()?;
    for (rank, axis) in axes.iter().enumerate() {
        if axes[..rank].iter().any(|before| before.name == axis.name) {
            return Err(row.refuse(format!("the axis `{}` is declared twice", axis.name)));
        }
    }
    let targets = match row.row("targets")? {
        Some(targets) => read_targets(&targets)?,
        None => TargetShapeRecord {
            flexible: false,
            colors: Vec::new(),
            depth: None,
        },
    };
    let fixed = read_fixed(row, &targets)?;
    let slot = match row.row("slot")? {
        Some(slot) => {
            slot.only(&["family", "pass"])?;
            Some(DrawSlot {
                family: slot.required_text("family")?,
                pass: slot.required_text("pass")?,
            })
        }
        None => None,
    };
    let neutral = row.flag("neutral")?;
    if neutral && slot.is_none() {
        return Err(row.refuse(format!("the neutral matter `{name}` names no slot")));
    }
    let development_only = row.flag("development_only")?;
    if development_only && neutral {
        return Err(row.refuse(format!(
            "the neutral matter `{name}` is what a shipped game falls back on"
        )));
    }
    Ok(RecipeSource {
        name,
        sort,
        group,
        entries,
        push: row.text("push")?,
        reads: row.texts("reads")?,
        axes,
        fixed,
        targets,
        slot,
        neutral,
        engine: row.flag("engine")?,
        development_only,
        line: row.line,
    })
}

fn read_entry(row: &Row<'_>) -> Result<EntryDecl, BuildError> {
    row.only(&["stage", "source", "name", "math"])?;
    let word = row.required_text("stage")?;
    let stage = STAGES
        .iter()
        .find(|(known, _)| *known == word)
        .map(|(_, stage)| *stage)
        .ok_or_else(|| row.refuse(format!("`{word}` is not a stage")))?;
    let name = row.required_text("name")?;
    if !is_identifier(&name) {
        return Err(row.refuse(format!("`{name}` is not the name of an entry point")));
    }
    if name == RESERVED_ENTRY {
        return Err(row.refuse(format!(
            "an entry point is not named `{name}`, which Metal gives no function"
        )));
    }
    Ok(EntryDecl {
        stage,
        source: read_source(row, "source")?,
        name,
        math: row.word("math", MATH_MODES, MathMode::default())?,
    })
}

/// The threads of one group: three, each one at least, for a computation; none otherwise.
fn read_group(row: &Row<'_>, sort: PipelineSortRecord) -> Result<[u32; GROUP_AXES], BuildError> {
    let given = row.optional("group", "three whole numbers", |item| {
        let threads: Vec<u32> = item
            .as_array()?
            .iter()
            .map(|value| {
                value
                    .as_integer()
                    .and_then(|threads| u32::try_from(threads).ok())
                    .filter(|threads| *threads > 0)
            })
            .collect::<Option<_>>()?;
        <[u32; GROUP_AXES]>::try_from(threads).ok()
    })?;
    match (sort, given) {
        (PipelineSortRecord::Compute, Some(group)) => Ok(group),
        (PipelineSortRecord::Compute, None) => {
            Err(row.refuse("a computation says the threads of its `group`".to_owned()))
        }
        (_, None) => Ok([0; GROUP_AXES]),
        (_, Some(_)) => Err(row.refuse("only a computation has a `group`".to_owned())),
    }
}

fn read_axis(row: &Row<'_>) -> Result<AxisDecl, BuildError> {
    row.only(&[
        "name",
        "values",
        "kind",
        "changes_interface",
        "development_only",
    ])?;
    let name = row.required_text("name")?;
    if !t3dd_base::is_name_segment(&name) {
        return Err(row.refuse(format!("`{name}` is not the name of an axis")));
    }
    if name == crate::variants::BRANCHING_AXIS {
        return Err(row.refuse(format!("the axis `{name}` is the one the build adds")));
    }
    let values = row.whole("values", 0_u32)?;
    if values < crate::variants::LEAST_VALUES {
        return Err(row.refuse(format!("the axis `{name}` has two values at least")));
    }
    let changes_interface = row.flag("changes_interface")?;
    let by_default = if changes_interface {
        AxisKindRecord::Program
    } else {
        AxisKindRecord::Constant
    };
    let kind = row.word("kind", AXIS_KINDS, by_default)?;
    if changes_interface && kind != AxisKindRecord::Program {
        return Err(row.refuse(format!(
            "the axis `{name}` changes the interface: it is a `program`"
        )));
    }
    let development_only = row
        .optional("development_only", "a list of values of the axis", |item| {
            let listed = item.as_array()?.iter();
            listed
                .map(|value| {
                    let value = u32::try_from(value.as_integer()?).ok()?;
                    (value < values).then_some(value)
                })
                .collect::<Option<Vec<u32>>>()
        })?
        .unwrap_or_default();
    if !development_only.is_empty() && kind == AxisKindRecord::Branch {
        return Err(row.refuse(format!(
            "the axis `{name}` makes no pipeline of its own: none of its values is left out"
        )));
    }
    if (0..values).all(|value| development_only.contains(&value)) {
        return Err(row.refuse(format!(
            "every value of the axis `{name}` is left out: write `development_only` in the recipe"
        )));
    }
    Ok(AxisDecl {
        name,
        values,
        kind,
        changes_interface,
        development_only,
    })
}

fn read_targets(row: &Row<'_>) -> Result<TargetShapeRecord, BuildError> {
    row.only(&["flexible", "colors", "depth"])?;
    let shape = TargetShapeRecord {
        flexible: row.flag("flexible")?,
        colors: row.texts("colors")?,
        depth: row.text("depth")?,
    };
    if shape.flexible && (!shape.colors.is_empty() || shape.depth.is_some()) {
        return Err(row.refuse("flexible targets name no format".to_owned()));
    }
    if shape.colors.len() > TARGET_SHAPE_COLORS {
        return Err(row.refuse(format!(
            "a pipeline writes {TARGET_SHAPE_COLORS} targets of color at most"
        )));
    }
    let known = |name: &String, depth: bool| {
        TextureFormat::ALL
            .iter()
            .any(|format| format.as_str() == name && format.is_depth() == depth)
    };
    if let Some(name) = shape.colors.iter().find(|name| !known(name, false)) {
        return Err(row.refuse(format!("`{name}` is not a format of color")));
    }
    if let Some(name) = shape.depth.iter().find(|name| !known(name, true)) {
        return Err(row.refuse(format!("`{name}` is not a format of depth")));
    }
    Ok(shape)
}

/// The state the recipe `recipe` fixes: what it says of it, and for the rest a filled triangle,
/// both faces drawn, no test, one sample, each target replaced whole.
fn read_fixed(
    recipe: &Row<'_>,
    targets: &TargetShapeRecord,
) -> Result<FixedStateRecord, BuildError> {
    let opaque = TargetBlendRecord {
        blend: None,
        write_mask: WRITE_ALL,
    };
    let mut fixed = FixedStateRecord {
        cull: CullRecord::None,
        front_clockwise: false,
        fill: FillRecord::Solid,
        bias_constant: 0,
        bias_slope: 0.0,
        bias_clamp: 0.0,
        depth_clamp: false,
        depth: None,
        stencil: None,
        blend: vec![opaque; targets.colors.len()],
        topology: TopologyRecord::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    };
    let Some(row) = recipe.row("fixed")? else {
        // Without a blending, a target of a flexible shape would take no channel, in silence.
        return if targets.flexible {
            Err(recipe.refuse("flexible targets say the `blend` of each in `fixed`".to_owned()))
        } else {
            Ok(fixed)
        };
    };
    row.only(&[
        "cull",
        "front_clockwise",
        "fill",
        "bias_constant",
        "bias_slope",
        "bias_clamp",
        "depth_clamp",
        "depth",
        "stencil",
        "blend",
        "topology",
        "samples",
        "alpha_to_coverage",
    ])?;
    fixed.cull = row.word(
        "cull",
        &[
            ("none", CullRecord::None),
            ("front", CullRecord::Front),
            ("back", CullRecord::Back),
        ],
        fixed.cull,
    )?;
    fixed.fill = row.word(
        "fill",
        &[("solid", FillRecord::Solid), ("lines", FillRecord::Lines)],
        fixed.fill,
    )?;
    fixed.topology = row.word(
        "topology",
        &[
            ("points", TopologyRecord::Points),
            ("lines", TopologyRecord::Lines),
            ("line_strip", TopologyRecord::LineStrip),
            ("triangles", TopologyRecord::Triangles),
            ("triangle_strip", TopologyRecord::TriangleStrip),
        ],
        fixed.topology,
    )?;
    fixed.front_clockwise = row.flag("front_clockwise")?;
    fixed.bias_constant = row.whole("bias_constant", 0)?;
    fixed.bias_slope = row.real("bias_slope")?;
    fixed.bias_clamp = row.real("bias_clamp")?;
    fixed.depth_clamp = row.flag("depth_clamp")?;
    fixed.samples = row.whole("samples", fixed.samples)?;
    if fixed.samples == 0 {
        return Err(row.refuse("a pixel has one sample at least".to_owned()));
    }
    fixed.alpha_to_coverage = row.flag("alpha_to_coverage")?;
    if let Some(depth) = row.row("depth")? {
        depth.only(&["compare", "write"])?;
        fixed.depth = Some((
            depth.word("compare", COMPARES, CompareRecord::Always)?,
            depth.flag("write")?,
        ));
    }
    if let Some(stencil) = row.row("stencil")? {
        stencil.only(&["front", "back", "read_mask", "write_mask"])?;
        fixed.stencil = Some(StencilRecord {
            front: read_stencil_face(&stencil, "front")?,
            back: read_stencil_face(&stencil, "back")?,
            read_mask: stencil.whole("read_mask", u8::MAX)?,
            write_mask: stencil.whole("write_mask", u8::MAX)?,
        });
    }
    let blend = row.rows("blend")?;
    if blend.is_empty() && targets.flexible {
        return Err(row.refuse("flexible targets say the `blend` of each".to_owned()));
    }
    if blend.len() > TARGET_SHAPE_COLORS {
        return Err(row.refuse(format!(
            "a pipeline writes {TARGET_SHAPE_COLORS} targets of color at most"
        )));
    }
    if !blend.is_empty() {
        if blend.len() != targets.colors.len() && !targets.flexible {
            return Err(row.refuse("`blend` says each target of color, in their order".to_owned()));
        }
        fixed.blend = blend
            .iter()
            .map(|target| read_blend(target))
            .collect::<Result<Vec<_>, _>>()?;
    }
    Ok(fixed)
}

fn read_stencil_face(row: &Row<'_>, key: &str) -> Result<StencilFaceRecord, BuildError> {
    let Some(face) = row.row(key)? else {
        return Ok(StencilFaceRecord {
            compare: CompareRecord::Always,
            fail: StencilOpRecord::Keep,
            depth_fail: StencilOpRecord::Keep,
            pass: StencilOpRecord::Keep,
        });
    };
    face.only(&["compare", "fail", "depth_fail", "pass"])?;
    Ok(StencilFaceRecord {
        compare: face.word("compare", COMPARES, CompareRecord::Always)?,
        fail: face.word("fail", STENCIL_OPS, StencilOpRecord::Keep)?,
        depth_fail: face.word("depth_fail", STENCIL_OPS, StencilOpRecord::Keep)?,
        pass: face.word("pass", STENCIL_OPS, StencilOpRecord::Keep)?,
    })
}

fn read_blend(row: &Row<'_>) -> Result<TargetBlendRecord, BuildError> {
    row.only(&["color", "alpha", "write_mask"])?;
    let term = |key: &str| -> Result<Option<BlendTermRecord>, BuildError> {
        let Some(term) = row.row(key)? else {
            return Ok(None);
        };
        term.only(&["source", "destination", "op"])?;
        Ok(Some(BlendTermRecord {
            source: term.word("source", BLEND_FACTORS, BlendFactorRecord::One)?,
            destination: term.word("destination", BLEND_FACTORS, BlendFactorRecord::Zero)?,
            op: term.word("op", BLEND_OPS, BlendOpRecord::Add)?,
        }))
    };
    let blend = match (term("color")?, term("alpha")?) {
        (Some(color), Some(alpha)) => Some((color, alpha)),
        (None, None) => None,
        _ => return Err(row.refuse("a blending says its `color` and its `alpha`".to_owned())),
    };
    Ok(TargetBlendRecord {
        blend,
        write_mask: row.whole("write_mask", WRITE_ALL)?,
    })
}
