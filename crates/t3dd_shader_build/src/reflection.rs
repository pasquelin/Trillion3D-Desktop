//! The reflection `slangc -reflection-json` writes, read into the layouts of the engine
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.7): the block of pushed data and its closed shape, the structures read by index, the
//! bindings and their convention.

use serde_json::Value;
use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_gpu_words::PUSH_DATA_HIGHEST_U32;

use crate::BuildError;
use crate::closure::hash_text;
use crate::codes::{BINDING_OUTSIDE_CONVENTION, COMPILE_FAILED, PUSH_BLOCK_SHAPE, STRUCTURE_SHAPE};

/// Fixed (structure): the binding of the resources in every shader.
const RESOURCES: u64 = 0;
/// Fixed (structure): the binding of the samplers.
const SAMPLERS: u64 = 1;
/// Fixed (structure): the binding of the pushed data.
const PUSHED: u64 = 2;

/// Fixed (format): the bytes a block of pushed data is a multiple of.
const PUSH_STEP: u32 = 16;

/// Fixed (format): the bytes of a word of a block of pushed data.
const WORD: u32 = 4;

/// The type of a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FieldType {
    /// One value, by its type in Rust.
    Scalar(&'static str),
    /// Values of one type side by side.
    Vector(&'static str, u32),
    /// Columns, each of these rows.
    Matrix {
        scalar: &'static str,
        rows: u32,
        columns: u32,
    },
    /// Elements side by side.
    Array(Box<FieldType>, u32),
    /// Another structure.
    Struct(Box<Layout>),
}

impl FieldType {
    /// Its text in Rust.
    pub(crate) fn rust(&self) -> String {
        match self {
            Self::Scalar(scalar) => (*scalar).to_owned(),
            Self::Vector(scalar, count) => format!("[{scalar}; {count}]"),
            Self::Matrix {
                scalar,
                rows,
                columns,
            } => format!("[[{scalar}; {rows}]; {columns}]"),
            Self::Array(element, count) => format!("[{}; {count}]", element.rust()),
            Self::Struct(held) => held.name.clone(),
        }
    }

    /// The most elements of an array in it: past 32, the standard library gives no default.
    pub(crate) fn longest(&self) -> u32 {
        match self {
            Self::Scalar(_) => 0,
            Self::Struct(held) => {
                let fields = held.fields.iter().map(|field| field.kind.longest());
                fields.max().unwrap_or(0)
            }
            Self::Vector(_, count) => *count,
            Self::Matrix { rows, columns, .. } => (*rows).max(*columns),
            Self::Array(element, count) => element.longest().max(*count),
        }
    }

    /// The structure it holds, when it holds one.
    pub(crate) fn structure(&self) -> Option<&Layout> {
        match self {
            Self::Struct(held) => Some(held),
            Self::Array(element, _) => element.structure(),
            _ => None,
        }
    }
}

/// A field of a structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) kind: FieldType,
    pub(crate) offset: u32,
    pub(crate) size: u32,
}

/// The layout of a structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) name: String,
    pub(crate) fields: Vec<Field>,
    pub(crate) size: u32,
}

impl Layout {
    /// The hash of its fields, their types and their offsets, in their order, and of its size; that
    /// of a structure it holds is of its fields too.
    pub(crate) fn hash(&self) -> ContentHash {
        let mut hasher = ContentHasher::new();
        for field in &self.fields {
            hash_text(&mut hasher, &field.name);
            hash_text(&mut hasher, &field.kind.rust());
            if let Some(held) = field.kind.structure() {
                hasher.update(&held.hash().0);
            }
            hasher.update(&field.offset.to_le_bytes());
        }
        hasher.update(&self.size.to_le_bytes());
        hasher.finish()
    }

    /// Refuses a block of pushed data whose shape is not the closed one, naming the field.
    ///
    /// # Errors
    ///
    /// `shader_build.push_block_shape`.
    pub(crate) fn check_push_shape(&self) -> Result<(), BuildError> {
        let refuse = |what: String| Err(BuildError::new(PUSH_BLOCK_SHAPE, what));
        for field in &self.fields {
            let count = match &field.kind {
                FieldType::Scalar("f32" | "u32" | "i32") => 1,
                FieldType::Vector("f32" | "u32" | "i32", count @ (2 | 4)) => *count,
                other => {
                    return refuse(format!(
                        "the field `{}` of the pushed data `{}` is `{}`: words of 32 bits and \
                         vectors of two or four of them only",
                        field.name,
                        self.name,
                        other.rust()
                    ));
                }
            };
            if !field.offset.is_multiple_of(count * WORD) {
                return refuse(format!(
                    "the field `{}` of the pushed data `{}` is at the byte {}, which is not a \
                     multiple of its {} bytes: write a filling before it",
                    field.name,
                    self.name,
                    field.offset,
                    count * WORD
                ));
            }
        }
        if self.size == 0 || !self.size.is_multiple_of(PUSH_STEP) {
            return refuse(format!(
                "the pushed data `{}` is of {} bytes, not a multiple of {PUSH_STEP}: write a \
                 filling after its last field `{}`",
                self.name,
                self.size,
                self.fields.last().map_or("", |field| &field.name)
            ));
        }
        if self.size > PUSH_DATA_HIGHEST_U32 {
            return refuse(format!(
                "the pushed data `{}` is of {} bytes, past the {PUSH_DATA_HIGHEST_U32} every API \
                 takes: read the rest by index",
                self.name, self.size
            ));
        }
        Ok(())
    }
}

/// A reflection read.
#[derive(Debug)]
pub(crate) struct Reflection {
    value: Value,
    shown: String,
}

impl Reflection {
    /// The reflection of the job `shown`, of the bytes `bytes`.
    ///
    /// # Errors
    ///
    /// `shader_build.compile_failed` for bytes that are no JSON.
    pub(crate) fn read(bytes: &[u8], shown: &str) -> Result<Self, BuildError> {
        serde_json::from_slice(bytes)
            .map(|value| Self {
                value,
                shown: shown.to_owned(),
            })
            .map_err(|error| {
                BuildError::new(
                    COMPILE_FAILED,
                    format!("the reflection of `{shown}` does not read: {error}"),
                )
            })
    }

    fn unread(&self, what: &str) -> BuildError {
        BuildError::new(
            COMPILE_FAILED,
            format!("the reflection of `{}` has no {what}", self.shown),
        )
    }

    fn parameters(&self) -> &[Value] {
        list(&self.value, "parameters")
    }

    /// Refuses a binding that is not one of the three of the convention, each of its sort.
    ///
    /// # Errors
    ///
    /// `shader_build.binding_outside_convention`, naming the parameter.
    pub(crate) fn check_bindings(&self) -> Result<(), BuildError> {
        for parameter in self.parameters() {
            let name = text(parameter, "name");
            let pushed = bindings(parameter)
                .iter()
                .any(|binding| text(binding, "kind") == "pushConstantBuffer");
            let kept = bindings(parameter)
                .iter()
                .filter(|binding| text(binding, "kind") != "pushConstantBuffer")
                .all(|binding| {
                    let index = binding.get("index").and_then(Value::as_u64);
                    let space = binding.get("space").and_then(Value::as_u64).unwrap_or(0);
                    text(binding, "kind") == "descriptorTableSlot"
                        && space == 0
                        && if pushed {
                            index == Some(PUSHED)
                        } else {
                            matches!(index, Some(RESOURCES | SAMPLERS))
                        }
                });
            if !kept || bindings(parameter).is_empty() {
                return Err(BuildError::new(
                    BINDING_OUTSIDE_CONVENTION,
                    format!(
                        "`{name}` of `{}` is bound outside the convention (resources at 0, \
                         samplers at 1, pushed data at 2): include `t3dd_binding.slang` and \
                         declare no binding",
                        self.shown
                    ),
                ));
            }
        }
        // What an entry point takes for itself has a place no recipe knows.
        for entry in list(&self.value, "entryPoints") {
            let bound = list(entry, "parameters").iter().find(|parameter| {
                bindings(parameter)
                    .iter()
                    .any(|binding| !text(binding, "kind").starts_with("varying"))
            });
            if let Some(parameter) = bound {
                return Err(BuildError::new(
                    BINDING_OUTSIDE_CONVENTION,
                    format!(
                        "the entry point `{}` of `{}` takes `{}` for itself: write it in the \
                         pushed data",
                        text(entry, "name"),
                        self.shown,
                        text(parameter, "name")
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The layout of the block of pushed data, `None` when the shader has none.
    ///
    /// # Errors
    ///
    /// `shader_build.structure_shape` for a type Rust does not mirror.
    pub(crate) fn push_block(&self) -> Result<Option<Layout>, BuildError> {
        self.parameters()
            .iter()
            .find(|parameter| {
                bindings(parameter)
                    .iter()
                    .any(|binding| text(binding, "kind") == "pushConstantBuffer")
            })
            .and_then(|parameter| parameter.get("type")?.get("elementType"))
            .map(|kind| self.layout(kind))
            .transpose()
    }

    /// The layout of the structure whose buffer is the parameter `parameter`.
    ///
    /// # Errors
    ///
    /// `shader_build.structure_shape` for a type Rust does not mirror.
    pub(crate) fn element_of(&self, parameter: &str) -> Result<Layout, BuildError> {
        let kind = self
            .parameters()
            .iter()
            .find(|found| text(found, "name") == parameter)
            .and_then(|found| found.get("type")?.get("resultType"))
            .ok_or_else(|| self.unread(parameter))?;
        self.layout(kind)
    }

    /// The threads of a group of the entry point `entry`, `None` when it says none.
    pub(crate) fn group_of(&self, entry: &str) -> Option<Vec<u64>> {
        list(&self.value, "entryPoints")
            .iter()
            .find(|found| text(found, "name") == entry)?
            .get("threadGroupSize")?
            .as_array()?
            .iter()
            .map(Value::as_u64)
            .collect()
    }

    fn layout(&self, kind: &Value) -> Result<Layout, BuildError> {
        let name = text(kind, "name").to_owned();
        let refuse = |field: &str, what: &str| {
            BuildError::new(
                STRUCTURE_SHAPE,
                format!("the field `{field}` of `{name}` {what}"),
            )
        };
        let mut fields = Vec::new();
        for field in list(kind, "fields") {
            let field_name = text(field, "name");
            let binding = field.get("binding");
            let place = |key: &str| {
                binding
                    .and_then(|binding| number(binding, key))
                    .ok_or_else(|| refuse(field_name, "has no place in memory"))
            };
            let field_kind = field
                .get("type")
                .and_then(|kind| self.field_type(kind))
                .ok_or_else(|| refuse(field_name, "is of a type Rust does not mirror"))?;
            fields.push(Field {
                name: field_name.to_owned(),
                kind: field_kind,
                offset: place("offset")?,
                size: place("size")?,
            });
        }
        // The type of a block of pushed data says its size on some of its forms only: that of its
        // last field, rounded to its alignment, is the same.
        let sizes = list(kind, "sizes").first();
        let alignment = sizes
            .and_then(|sizes| number(sizes, "alignment"))
            .unwrap_or(WORD)
            .max(1);
        let end = fields
            .last()
            .map_or(0, |field| field.offset.saturating_add(field.size));
        let size = sizes
            .and_then(|sizes| number(sizes, "value"))
            .unwrap_or(end)
            .max(end);
        if !size.is_multiple_of(alignment) {
            return Err(refuse(
                fields.last().map_or("", |field| &field.name),
                &format!(
                    "ends it at {size} bytes, not a multiple of its alignment of {alignment}: \
                     write a filling after it"
                ),
            ));
        }
        Ok(Layout { name, fields, size })
    }

    /// The type `kind` of a field; `None` for one Rust does not mirror (a truth value, a resource, a
    /// pointer).
    fn field_type(&self, kind: &Value) -> Option<FieldType> {
        let element = || kind.get("elementType");
        match text(kind, "kind") {
            "scalar" => scalar(kind).map(FieldType::Scalar),
            "vector" => Some(FieldType::Vector(
                scalar(element()?)?,
                number(kind, "elementCount")?,
            )),
            "matrix" => Some(FieldType::Matrix {
                scalar: scalar(element()?)?,
                rows: number(kind, "rowCount")?,
                columns: number(kind, "columnCount")?,
            }),
            "array" => Some(FieldType::Array(
                Box::new(self.field_type(element()?)?),
                number(kind, "elementCount").filter(|count| *count > 0)?,
            )),
            "struct" => Some(FieldType::Struct(Box::new(self.layout(kind).ok()?))),
            _ => None,
        }
    }
}

/// The type in Rust of the scalar `kind`. One of 16 bits that is a real is its word: Rust has no
/// stable type for it.
fn scalar(kind: &Value) -> Option<&'static str> {
    Some(match text(kind, "scalarType") {
        "float32" => "f32",
        "uint32" => "u32",
        "int32" => "i32",
        "uint64" => "u64",
        "int64" => "i64",
        "float64" => "f64",
        "uint16" | "float16" => "u16",
        "int16" => "i16",
        "uint8" => "u8",
        "int8" => "i8",
        _ => return None,
    })
}

fn text<'v>(value: &'v Value, key: &str) -> &'v str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list<'v>(value: &'v Value, key: &str) -> &'v [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn number(value: &Value, key: &str) -> Option<u32> {
    u32::try_from(value.get(key)?.as_u64()?).ok()
}

/// The bindings of a parameter: a list, or one alone.
fn bindings(parameter: &Value) -> &[Value] {
    match parameter.get("binding") {
        Some(one) => core::slice::from_ref(one),
        None => list(parameter, "bindings"),
    }
}
