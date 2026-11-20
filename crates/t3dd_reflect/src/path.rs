//! The meaning of the ranks of a `FieldPath` (defined in `t3dd_base`, re-exported here):
//! in a structure or a tuple, the rank of the field; in a list, the index of the item; in
//! an enumeration, two steps, the rank of the variant then that of the field (a variant
//! that is not the current one is refused); an optional value takes no step.

use core::fmt;

use t3dd_base::FieldPath;

use crate::desc::{FieldDesc, FieldFlags, TypeDesc, TypeKind, ValueKind};
use crate::error::ReflectError;
use crate::reflect::Reflect;

/// The field a path step reaches in a composite, for its flags; `None` when there is none.
fn step_field(desc: &TypeDesc, variant: Option<usize>, rank: usize) -> Option<&'static FieldDesc> {
    match variant {
        Some(variant) => desc.variants.get(variant)?.fields.get(rank),
        None => desc.fields.get(rank),
    }
}

/// The value at `path` in `root`, to read.
pub fn resolve<'a>(
    root: &'a dyn Reflect,
    path: &FieldPath,
) -> Result<&'a dyn Reflect, ReflectError> {
    if path.is_truncated() {
        return Err(ReflectError::PathTooLong);
    }
    let mut current = root;
    let mut steps = path.steps().peekable();
    while let Some(&step) = steps.peek() {
        let desc = current.type_desc();
        let rank = match (desc.kind, desc.value_kind) {
            (TypeKind::Opaque, ValueKind::Optional) => 0,
            (TypeKind::Opaque, ValueKind::List { .. })
            | (TypeKind::Struct | TypeKind::Tuple, _) => {
                steps.next();
                to_index(step)?
            }
            (TypeKind::Enum, _) => {
                steps.next();
                if current.variant_rank() != Some(to_index(step)?) {
                    return Err(ReflectError::NoSuchField);
                }
                let Some(field) = steps.next() else {
                    return Ok(current);
                };
                to_index(field)?
            }
            (TypeKind::Opaque, _) => return Err(ReflectError::NoSuchField),
        };
        current = current.field(rank).ok_or(ReflectError::NoSuchField)?;
    }
    Ok(current)
}

/// The value at `path` in `root`, to write. A read-only field on the way is refused
/// (`ReadOnly`), as is a truncated path (`PathTooLong`).
pub fn resolve_mut<'a>(
    root: &'a mut dyn Reflect,
    path: &FieldPath,
) -> Result<&'a mut dyn Reflect, ReflectError> {
    resolve_for_write(root, path, true)
}

/// The value at `path` in `root`, to write; a read-only field refused when `guard`. The
/// value reader loads read-only fields like any other: it passes `false`.
pub(crate) fn resolve_for_write<'a>(
    root: &'a mut dyn Reflect,
    path: &FieldPath,
    guard: bool,
) -> Result<&'a mut dyn Reflect, ReflectError> {
    if path.is_truncated() {
        return Err(ReflectError::PathTooLong);
    }
    let mut current = root;
    let mut steps = path.steps().peekable();
    while let Some(&step) = steps.peek() {
        let desc = current.type_desc();
        let (rank, field) = match (desc.kind, desc.value_kind) {
            (TypeKind::Opaque, ValueKind::Optional) => (0, None),
            (TypeKind::Opaque, ValueKind::List { .. }) => {
                steps.next();
                (to_index(step)?, None)
            }
            (TypeKind::Struct | TypeKind::Tuple, _) => {
                steps.next();
                let rank = to_index(step)?;
                (rank, step_field(desc, None, rank))
            }
            (TypeKind::Enum, _) => {
                steps.next();
                let variant = to_index(step)?;
                if current.variant_rank() != Some(variant) {
                    return Err(ReflectError::NoSuchField);
                }
                let Some(field) = steps.next() else {
                    return Ok(current);
                };
                let rank = to_index(field)?;
                (rank, step_field(desc, Some(variant), rank))
            }
            (TypeKind::Opaque, _) => return Err(ReflectError::NoSuchField),
        };
        if guard && field.is_some_and(|field| field.flags.contains(FieldFlags::READ_ONLY)) {
            return Err(ReflectError::ReadOnly);
        }
        let next = current.field_mut(rank).ok_or(ReflectError::NoSuchField)?;
        current = next;
    }
    Ok(current)
}

/// A step as an index of the value.
fn to_index(step: u32) -> Result<usize, ReflectError> {
    usize::try_from(step).map_err(|_| ReflectError::NoSuchField)
}

/// Writes the form in names of `path` from the type `root`: `/spawn/count`,
/// `/items/3/count`, `/shape/sphere/radius`; `/` for the value as a whole. A wrapper (a
/// tuple of one field) and an optional value add no name; a rank the type does not have is
/// written `#rank`, and a truncated path ends with `/…`.
pub fn write_path_names(
    root: &'static TypeDesc,
    path: &FieldPath,
    out: &mut dyn fmt::Write,
) -> fmt::Result {
    let mut current = Some(root);
    let mut steps = path.steps();
    let mut pending = steps.next();
    if pending.is_none() {
        out.write_str("/")?;
    }
    while let Some(step) = pending {
        let Some(desc) = current else {
            write!(out, "/#{step}")?;
            pending = steps.next();
            continue;
        };
        let rank = usize::try_from(step).unwrap_or(usize::MAX);
        match (desc.kind, desc.value_kind) {
            (TypeKind::Opaque, ValueKind::Optional) => {
                // No step: the same rank applies to the value inside.
                current = desc.item().map(FieldDesc::type_desc);
                continue;
            }
            (TypeKind::Opaque, ValueKind::List { .. }) => {
                write!(out, "/{step}")?;
                current = desc.item().map(FieldDesc::type_desc);
            }
            (TypeKind::Struct | TypeKind::Tuple, _) => match desc.fields.get(rank) {
                Some(field) => {
                    if !desc.is_wrapper() {
                        write!(out, "/{}", field.name)?;
                    }
                    current = Some(field.type_desc());
                }
                None => {
                    write!(out, "/#{step}")?;
                    current = None;
                }
            },
            (TypeKind::Enum, _) => match desc.variants.get(rank) {
                Some(variant) => {
                    write!(out, "/{}", variant.name)?;
                    pending = steps.next();
                    let Some(field_step) = pending else {
                        break;
                    };
                    let field_rank = usize::try_from(field_step).unwrap_or(usize::MAX);
                    match variant.fields.get(field_rank) {
                        Some(field) => {
                            if !variant.is_wrapper() {
                                write!(out, "/{}", field.name)?;
                            }
                            current = Some(field.type_desc());
                        }
                        None => {
                            write!(out, "/#{field_step}")?;
                            current = None;
                        }
                    }
                }
                None => {
                    write!(out, "/#{step}")?;
                    current = None;
                }
            },
            (TypeKind::Opaque, _) => {
                write!(out, "/#{step}")?;
                current = None;
            }
        }
        pending = steps.next();
    }
    if path.is_truncated() {
        out.write_str("/…")?;
    }
    Ok(())
}

/// A declared type with a path to a field longer than a `FieldPath` holds, counting five
/// bytes for the index of an item of a list of any count: the type and the path, cut where
/// it stopped fitting.
#[derive(Clone, Copy, Debug)]
pub struct FieldPathOverflow {
    /// The type.
    pub root: &'static TypeDesc,
    /// The path, marked truncated.
    pub path: FieldPath,
}

impl fmt::Display for FieldPathOverflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "type `{}`: the path ", self.root.stable_name)?;
        write_path_names(self.root, &self.path, f)?;
        f.write_str(" is longer than a field path holds")
    }
}

impl std::error::Error for FieldPathOverflow {}

/// Checks that every path to a field of `root` fits in a `FieldPath`, counting five bytes
/// for the index of an item of a list of any count, and the last index of an array. A
/// recursive type is entered once per path: a path through the recursion is refused where
/// it would be built (`ReflectError::PathTooLong`), never here.
pub fn check_field_paths_fit(root: &'static TypeDesc) -> Result<(), FieldPathOverflow> {
    let mut open = Vec::new();
    let mut path = FieldPath::EMPTY;
    walk_paths(root, root, &mut path, &mut open)
}

/// Adds a step, or says where the path stopped fitting.
fn push_step(
    root: &'static TypeDesc,
    path: &mut FieldPath,
    rank: u32,
) -> Result<(), FieldPathOverflow> {
    path.push(rank).map_err(|_| {
        let mut cut = *path;
        cut.mark_truncated();
        FieldPathOverflow { root, path: cut }
    })
}

/// A rank of a field as a step.
fn rank_step(rank: usize) -> u32 {
    // A type has far fewer than 2³² fields; past that, the widest step is counted.
    u32::try_from(rank).unwrap_or(u32::MAX)
}

/// Walks every path from `desc`, `open` holding the composites on the way.
fn walk_paths(
    root: &'static TypeDesc,
    desc: &'static TypeDesc,
    path: &mut FieldPath,
    open: &mut Vec<&'static TypeDesc>,
) -> Result<(), FieldPathOverflow> {
    match (desc.kind, desc.value_kind) {
        (TypeKind::Opaque, ValueKind::Optional) => match desc.item() {
            Some(item) => walk_paths(root, item.type_desc(), path, open),
            None => Ok(()),
        },
        (TypeKind::Opaque, ValueKind::List { fixed }) => {
            let index = match fixed {
                Some(0) => return Ok(()),
                Some(count) => count - 1,
                None => u32::MAX,
            };
            let Some(item) = desc.item() else {
                return Ok(());
            };
            push_step(root, path, index)?;
            let walked = walk_paths(root, item.type_desc(), path, open);
            path.pop();
            walked
        }
        (TypeKind::Opaque, _) => Ok(()),
        (TypeKind::Struct | TypeKind::Tuple | TypeKind::Enum, _) => {
            if open.iter().any(|entered| entered.same_type(desc)) {
                return Ok(());
            }
            open.push(desc);
            let walked = walk_composite(root, desc, path, open);
            open.pop();
            walked
        }
    }
}

/// Walks the fields of a composite, and of each variant.
fn walk_composite(
    root: &'static TypeDesc,
    desc: &'static TypeDesc,
    path: &mut FieldPath,
    open: &mut Vec<&'static TypeDesc>,
) -> Result<(), FieldPathOverflow> {
    let walk_fields =
        |path: &mut FieldPath, open: &mut Vec<&'static TypeDesc>, fields: &'static [FieldDesc]| {
            for (rank, field) in fields.iter().enumerate() {
                push_step(root, path, rank_step(rank))?;
                let walked = walk_paths(root, field.type_desc(), path, open);
                path.pop();
                walked?;
            }
            Ok(())
        };
    if matches!(desc.kind, TypeKind::Enum) {
        for (rank, variant) in desc.variants.iter().enumerate() {
            push_step(root, path, rank_step(rank))?;
            let walked = walk_fields(path, open, variant.fields);
            path.pop();
            walked?;
        }
        Ok(())
    } else {
        walk_fields(path, open, desc.fields)
    }
}
