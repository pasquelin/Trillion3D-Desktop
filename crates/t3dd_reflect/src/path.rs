//! The meaning of the ranks of a `FieldPath` (defined in `t3dd_base`, re-exported here):
//! in a structure or a tuple, the rank of the field; in a list, the index of the item; in
//! an enumeration, two steps, the rank of the variant then that of the field (a variant
//! that is not the current one is refused); an optional value takes no step.

use core::fmt;
use core::iter::Peekable;

use t3dd_base::{FIELD_PATH_BYTES, FieldPath};

use crate::desc::{FieldDesc, FieldFlags, TypeDesc, TypeKind, ValueKind};
use crate::error::ReflectError;
use crate::reflect::Reflect;

/// Reads the next step of a path from `current`: the rank to give `field` or `field_mut`,
/// and the descriptor of the field it reaches in a composite (for its flags). `None` when
/// the path ends here, the current variant of an enumeration named as a whole included.
fn next_step(
    current: &dyn Reflect,
    steps: &mut Peekable<impl Iterator<Item = u32>>,
) -> Result<Option<(usize, Option<&'static FieldDesc>)>, ReflectError> {
    let Some(&step) = steps.peek() else {
        return Ok(None);
    };
    let desc = current.type_desc();
    let next = match (desc.kind, desc.value_kind) {
        // An optional value takes no step: the same step applies to the value inside.
        (TypeKind::Opaque, ValueKind::Optional) => (0, None),
        (TypeKind::Opaque, ValueKind::List { .. }) => {
            steps.next();
            (to_index(step)?, None)
        }
        (TypeKind::Struct | TypeKind::Tuple, _) => {
            steps.next();
            let rank = to_index(step)?;
            (rank, desc.fields.get(rank))
        }
        (TypeKind::Enum, _) => {
            steps.next();
            let variant = to_index(step)?;
            if current.variant_rank() != Some(variant) {
                return Err(ReflectError::NoSuchField);
            }
            let Some(field_step) = steps.next() else {
                return Ok(None);
            };
            let rank = to_index(field_step)?;
            let field = desc
                .variants
                .get(variant)
                .and_then(|current| current.fields.get(rank));
            (rank, field)
        }
        (TypeKind::Opaque, _) => return Err(ReflectError::NoSuchField),
    };
    Ok(Some(next))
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
    while let Some((rank, _)) = next_step(current, &mut steps)? {
        current = current.field(rank).ok_or(ReflectError::NoSuchField)?;
    }
    Ok(current)
}

/// The field a path reaches (`resolve_field`): the field whose bounds a write of the value
/// at the end of the path alone checks, and whether that value is an item of it.
#[derive(Clone, Copy, Debug)]
pub struct FieldReached {
    /// The field: the last the path names, or the list or the optional value that holds the
    /// value (neither has a field of its own for its items).
    pub field: &'static FieldDesc,
    /// Whether the value is an item of the list `field` (at any depth of lists): checked
    /// against the range and the pattern of the field, never its length, which counts the
    /// list (`check_reached_bounds_keeping_infinities`).
    pub item: bool,
}

/// The value at `path` in `root`, to read, with the field the path reaches by the same steps
/// as `resolve` (an optional value takes no step and keeps the field that holds it; an
/// enumeration takes two, its variant then its field; an item of a list keeps the field of
/// the list): what a write of that value alone checks its bounds against. `None` for the
/// value as a whole (an empty path), or a path whose first step is into a list or an optional
/// value at the root.
pub fn resolve_field<'a>(
    root: &'a dyn Reflect,
    path: &FieldPath,
) -> Result<(&'a dyn Reflect, Option<FieldReached>), ReflectError> {
    if path.is_truncated() {
        return Err(ReflectError::PathTooLong);
    }
    let mut current = root;
    let mut reached: Option<FieldReached> = None;
    let mut steps = path.steps().peekable();
    while let Some((rank, field)) = next_step(current, &mut steps)? {
        match (field, current.type_desc().value_kind) {
            (Some(field), _) => reached = Some(FieldReached { field, item: false }),
            // An item: the field of the list still says its range and its pattern.
            (None, ValueKind::List { .. }) => {
                reached = reached.map(|reached| FieldReached {
                    item: true,
                    ..reached
                });
            }
            // An optional value: the field that holds it still says its bounds.
            (None, _) => {}
        }
        current = current.field(rank).ok_or(ReflectError::NoSuchField)?;
    }
    Ok((current, reached))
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
    while let Some((rank, field)) = next_step(&*current, &mut steps)? {
        if guard && field.is_some_and(|field| field.flags.contains(FieldFlags::READ_ONLY)) {
            return Err(ReflectError::ReadOnly);
        }
        current = current.field_mut(rank).ok_or(ReflectError::NoSuchField)?;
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
        // The value as a whole; cut short, only the mark that says so.
        return out.write_str(if path.is_truncated() { "/…" } else { "/" });
    }
    while let Some(step) = pending {
        let Some(desc) = current else {
            write!(out, "/#{step}")?;
            pending = steps.next();
            continue;
        };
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
            (TypeKind::Struct | TypeKind::Tuple, _) => {
                current = write_field_name(out, desc.fields, desc.is_wrapper(), step)?;
            }
            (TypeKind::Enum, _) => match usize::try_from(step)
                .ok()
                .and_then(|rank| desc.variants.get(rank))
            {
                Some(variant) => {
                    write!(out, "/{}", variant.name)?;
                    pending = steps.next();
                    let Some(field_step) = pending else {
                        break;
                    };
                    current =
                        write_field_name(out, variant.fields, variant.is_wrapper(), field_step)?;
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

/// Writes the name of the field at `step` among `fields` (no name in a wrapper, `#rank` for
/// a rank they do not have), and gives the type it leads to.
fn write_field_name(
    out: &mut dyn fmt::Write,
    fields: &'static [FieldDesc],
    wrapper: bool,
    step: u32,
) -> Result<Option<&'static TypeDesc>, fmt::Error> {
    match usize::try_from(step).ok().and_then(|rank| fields.get(rank)) {
        Some(field) => {
            if !wrapper {
                write!(out, "/{}", field.name)?;
            }
            Ok(Some(field.type_desc()))
        }
        None => {
            write!(out, "/#{step}")?;
            Ok(None)
        }
    }
}

/// The path from the type `root` that `text` names, in the form `write_path_names` writes:
/// `/spawn/count`, `/items/3/count`, `/shape/sphere/radius`; `/` for the value as a whole.
/// A field and a variant are found by their name, then by a former name; a wrapper and an
/// optional value are passed without a name. `None` for a text that does not start with `/`, a
/// name the type does not have, an index that is not a number, or a path longer than a
/// `FieldPath` holds. Whether a value has the item or the variant named is known only by
/// `resolve`.
pub fn read_path_names(root: &'static TypeDesc, text: &str) -> Option<FieldPath> {
    let mut path = FieldPath::EMPTY;
    let names = text.strip_prefix('/')?;
    if names.is_empty() {
        return Some(path);
    }
    let mut push = |rank: usize| path.push(u32::try_from(rank).ok()?).ok();
    let mut current = root;
    let mut names = names.split('/');
    while let Some(name) = names.next() {
        // What adds no name is passed first.
        let held = loop {
            match (current.kind, current.value_kind) {
                (TypeKind::Opaque, ValueKind::Optional) => current = current.item()?.type_desc(),
                _ if current.is_wrapper() => {
                    push(0)?;
                    current = current.fields.first()?.type_desc();
                }
                _ => break current,
            }
        };
        current = match (held.kind, held.value_kind) {
            (TypeKind::Opaque, ValueKind::List { .. }) => {
                push(name.parse().ok()?)?;
                held.item()?.type_desc()
            }
            (TypeKind::Struct | TypeKind::Tuple, _) => {
                let rank = held.field_rank(name)?;
                push(rank)?;
                held.fields.get(rank)?.type_desc()
            }
            (TypeKind::Enum, _) => {
                let rank = held.variant_rank(name)?;
                push(rank)?;
                let variant = held.variants.get(rank)?;
                let field = if variant.is_wrapper() {
                    0
                } else {
                    match names.next() {
                        Some(name) => variant.field_rank(name)?,
                        // The variant as a whole.
                        None => break,
                    }
                };
                push(field)?;
                variant.fields.get(field)?.type_desc()
            }
            (TypeKind::Opaque, _) => return None,
        };
    }
    // A wrapper at the end is passed too: the path is that of the value it holds.
    while current.is_wrapper() {
        push(0)?;
        current = current.fields.first()?.type_desc();
    }
    Some(path)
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
/// it would be built (`ReflectError::PathTooLong`), never here. A composite met again at a
/// path no longer than before is not walked again, even when its walk was cut by a
/// recursion, as long as every composite it was cut on is still on the way: types that come
/// back to a root are walked once each.
pub fn check_field_paths_fit(root: &'static TypeDesc) -> Result<(), FieldPathOverflow> {
    let mut walk = PathWalk {
        root,
        path: FieldPath::EMPTY,
        bytes: 0,
        cuts: 0,
        open: Vec::new(),
        entries: 0,
        walked: Vec::new(),
    };
    walk.paths(root)
}

/// A composite on the way: its descriptor and the serial of its entry.
#[derive(Clone, Copy)]
struct Open {
    desc: &'static TypeDesc,
    serial: usize,
}

/// The composites on the way a recursion was cut on: one bit per rank on the way.
type Cuts = u64;

// Each composite past the root takes a step, of a byte at least: every rank on the way has its
// bit.
const _: () = assert!(FIELD_PATH_BYTES < Cuts::BITS as usize);

/// A composite walked whole.
#[derive(Clone, Copy)]
struct Walked {
    desc: &'static TypeDesc,
    /// The longest path, in bytes, it was walked from.
    from: usize,
    /// The composites below it on the way its walk was cut on.
    cuts: Cuts,
    /// The last entered of them, by rank on the way and serial of entry: the walk holds while
    /// that entry is open, since those below it are then open too. `None`: never cut below
    /// itself.
    last_cut: Option<(usize, usize)>,
}

/// The walk of every path of a type.
struct PathWalk {
    root: &'static TypeDesc,
    path: FieldPath,
    /// The bytes the path holds.
    bytes: usize,
    /// The composites on the way a recursion was cut on, in the walk under way.
    cuts: Cuts,
    /// The composites on the way.
    open: Vec<Open>,
    /// How many composites were entered: the serial of the next entry.
    entries: usize,
    /// The composites walked, one entry per type.
    walked: Vec<Walked>,
}

/// A rank of a field as a step.
fn rank_step(rank: usize) -> u32 {
    // A type has far fewer than 2³² fields; past that, the widest step is counted.
    t3dd_base::saturated_u32(rank)
}

impl PathWalk {
    /// Adds a step, or says where the path stopped fitting.
    fn push_step(&mut self, rank: u32) -> Result<(), FieldPathOverflow> {
        self.path.push(rank).map_err(|_| {
            let mut cut = self.path;
            cut.mark_truncated();
            FieldPathOverflow {
                root: self.root,
                path: cut,
            }
        })?;
        self.bytes += FieldPath::step_bytes(rank);
        Ok(())
    }

    /// Removes the step `rank`, the last one.
    fn pop_step(&mut self, rank: u32) {
        self.path.pop();
        self.bytes -= FieldPath::step_bytes(rank);
    }

    /// Walks the value at `rank` of type `desc`, one step further.
    fn step(&mut self, rank: u32, desc: &'static TypeDesc) -> Result<(), FieldPathOverflow> {
        self.push_step(rank)?;
        let walked = self.paths(desc);
        self.pop_step(rank);
        walked
    }

    /// Walks every path from `desc`.
    fn paths(&mut self, desc: &'static TypeDesc) -> Result<(), FieldPathOverflow> {
        match (desc.kind, desc.value_kind) {
            (TypeKind::Opaque, ValueKind::Optional) => match desc.item() {
                Some(item) => self.paths(item.type_desc()),
                None => Ok(()),
            },
            (TypeKind::Opaque, ValueKind::List { fixed }) => {
                let index = match fixed {
                    Some(0) => return Ok(()),
                    Some(count) => count - 1,
                    None => u32::MAX,
                };
                match desc.item() {
                    Some(item) => self.step(index, item.type_desc()),
                    None => Ok(()),
                }
            }
            (TypeKind::Opaque, _) => Ok(()),
            (TypeKind::Struct | TypeKind::Tuple | TypeKind::Enum, _) => self.composite(desc),
        }
    }

    /// Walks a composite once per path, unless it was walked whole from a path as long.
    fn composite(&mut self, desc: &'static TypeDesc) -> Result<(), FieldPathOverflow> {
        if let Some(rank) = self.open.iter().position(|open| open.desc.same_type(desc)) {
            self.cuts |= 1 << rank;
            return Ok(());
        }
        let length = self.bytes;
        let kept = self
            .walked
            .iter()
            .position(|walked| walked.desc.same_type(desc));
        if let Some(walked) = kept.and_then(|at| self.walked.get(at).copied())
            && walked.from >= length
        {
            match walked.last_cut {
                None => return Ok(()),
                // Cut on composites all still on the way: the same cuts hold here.
                Some((rank, serial))
                    if self.open.get(rank).map(|open| open.serial) == Some(serial) =>
                {
                    self.cuts |= walked.cuts;
                    return Ok(());
                }
                Some(_) => {}
            }
        }
        let rank = self.open.len();
        let serial = self.entries;
        self.entries += 1;
        let before = core::mem::take(&mut self.cuts);
        self.open.push(Open { desc, serial });
        let walked = self.composite_fields(desc);
        self.open.pop();
        // A cut on this composite itself comes back the same at each entry; a cut below it
        // holds while that composite is open.
        let cuts = self.cuts & ((1 << rank) - 1);
        self.cuts = before | cuts;
        let last_cut = cuts
            .checked_ilog2()
            .and_then(|last| usize::try_from(last).ok())
            .and_then(|last| self.open.get(last).map(|open| (last, open.serial)));
        if walked.is_ok() {
            let entry = Walked {
                desc,
                from: length,
                cuts,
                last_cut,
            };
            match kept.and_then(|at| self.walked.get_mut(at)) {
                Some(kept) => *kept = entry,
                None => self.walked.push(entry),
            }
        }
        walked
    }

    /// Walks the fields of a composite, and of each variant.
    fn composite_fields(&mut self, desc: &'static TypeDesc) -> Result<(), FieldPathOverflow> {
        if matches!(desc.kind, TypeKind::Enum) {
            for (rank, variant) in desc.variants.iter().enumerate() {
                self.push_step(rank_step(rank))?;
                let walked = self.fields(variant.fields);
                self.pop_step(rank_step(rank));
                walked?;
            }
            Ok(())
        } else {
            self.fields(desc.fields)
        }
    }

    fn fields(&mut self, fields: &'static [FieldDesc]) -> Result<(), FieldPathOverflow> {
        for (rank, field) in fields.iter().enumerate() {
            self.step(rank_step(rank), field.type_desc())?;
        }
        Ok(())
    }
}
