//! A write of a scalar through the reflection allocates nothing (docs/design/ecs.md §3.14
//! and §12): by path, by the reader, and the checks and walks around it. Counted on this
//! thread only, so the other tests running meanwhile do not count.

use core::fmt;
use std::time::{Duration, Instant};

use t3dd_base::FieldPath;
use t3dd_reflect::{
    FieldDesc, NameRule, Reflect, ReflectReader, Reflected, TextSpan, UnknownFields,
    ValueEvent as E, ValueVisitor, check_bounds, resolve, resolve_mut, write_path_names,
};

use crate::Outcome;
use crate::kinds::kinds_sample;
use crate::reader::{path, spawn_expected};
use crate::types::{SPAWN_FIELDS, Spawn};

/// Counts the allocations `work` makes on this thread.
fn allocations(work: impl FnOnce()) -> u64 {
    allocation_counter::measure(work).count_total
}

#[test]
fn the_counter_sees_an_allocation() {
    assert_eq!(
        allocations(|| drop(std::hint::black_box(Box::new(1_u64)))),
        1
    );
}

#[test]
fn a_scalar_written_by_path_allocates_nothing() -> Outcome {
    let mut spawn = spawn_expected();
    let paths: [(FieldPath, &dyn Reflect); 4] = [
        (path(&[0])?, &7u32),
        (path(&[11, 1, 0])?, &9u16),
        (path(&[6, 1, 0])?, &3.5f32),
        (path(&[7, 2])?, &4.0f32),
    ];
    let mut failures = 0;
    let counted = allocations(|| {
        for (at, value) in &paths {
            let written = resolve_mut(&mut spawn, at).and_then(|target| target.set_from(*value));
            failures += usize::from(written.is_err());
        }
    });
    assert_eq!((counted, failures), (0, 0));
    assert_eq!(spawn.count, 7);
    assert_eq!(spawn.items[1].count, 9);
    assert_eq!(spawn.scale.z, 4.0);
    Ok(())
}

#[test]
fn the_reader_writes_a_scalar_without_allocating() {
    let mut count = 0u32;
    let mut failures = 0;
    let counted = allocations(|| {
        let mut reader = ReflectReader::new(&mut count, UnknownFields::Refuse, NameRule::Intern);
        failures += usize::from(reader.push(E::Int(42), TextSpan::NONE).is_err());
        failures += usize::from(reader.finish().is_err());
    });
    assert_eq!((counted, failures, count), (0, 0, 42));
}

/// A walk that keeps nothing.
struct Count(usize);

impl ValueVisitor for Count {
    fn begin_composite(&mut self, _desc: &'static t3dd_reflect::TypeDesc) {}
    fn variant(&mut self, _variant: &'static t3dd_reflect::VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static t3dd_reflect::FieldDesc, _rank: usize) {
        self.0 += 1;
    }
    fn end_composite(&mut self) {}
    fn begin_list(&mut self, _count: usize) {}
    fn end_list(&mut self) {}
    fn none(&mut self) {}
    fn bool(&mut self, _value: bool) {}
    fn signed(&mut self, _value: i64, _bits: u8) {}
    fn unsigned(&mut self, _value: u64, _bits: u8) {}
    fn float(&mut self, _value: f64, _bits: u8) {}
    fn text(&mut self, _value: &str) {}
    fn name(&mut self, _value: &str) {}
    fn stable_id(&mut self, _value: t3dd_base::StableId) {}
    fn entity(&mut self, _value: t3dd_base::RawHandle) {}
    fn world_position(&mut self, _value: [f64; 3]) {}
    fn asset_ref(&mut self, _value: t3dd_base::AssetId) {}
    fn rate(&mut self, _value: t3dd_base::Rate) {}
    fn timecode(
        &mut self,
        _value: t3dd_base::Timecode,
        _format: Option<t3dd_base::TimecodeFormat>,
    ) {
    }
    fn cell_key(&mut self, _value: t3dd_reflect::CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}

/// Writes nowhere.
struct Nowhere;

impl fmt::Write for Nowhere {
    fn write_str(&mut self, _text: &str) -> fmt::Result {
        Ok(())
    }
}

#[test]
fn walks_checks_and_names_allocate_nothing() -> Outcome {
    let spawn = spawn_expected();
    let kinds = kinds_sample()?;
    let deep = path(&[6, 1, 0])?;
    let whole = FieldDesc::of::<Spawn>("spawn");
    let mut walked = Count(0);
    let mut failures = 0;
    let counted = allocations(|| {
        spawn.visit(&mut walked);
        kinds.visit(&mut walked);
        failures += usize::from(check_bounds(&SPAWN_FIELDS[0], &spawn.count).is_err());
        failures += usize::from(check_bounds(&SPAWN_FIELDS[1], &spawn.label).is_err());
        // A whole composite: every field inside against its own bounds, patterns included.
        failures += usize::from(check_bounds(&whole, &spawn).is_err());
        failures += usize::from(resolve(&spawn, &deep).is_err());
        failures += usize::from(write_path_names(Spawn::TYPE_DESC, &deep, &mut Nowhere).is_err());
    });
    assert_eq!((counted, failures), (0, 0));
    assert!(walked.0 > SPAWN_FIELDS.len());
    Ok(())
}

/// Reads `count` floats into a list: the time it took, the allocations, the list.
fn read_floats(count: usize) -> (Duration, u64, Vec<f32>) {
    let mut list: Vec<f32> = Vec::new();
    let mut failures = 0;
    let start = Instant::now();
    let counted = allocations(|| {
        let mut reader = ReflectReader::new(&mut list, UnknownFields::Refuse, NameRule::Intern);
        failures += usize::from(reader.push(E::ListStart, TextSpan::NONE).is_err());
        for at in 0..count {
            let value = f64::from(u16::try_from(at % 1000).unwrap_or(0));
            failures += usize::from(reader.push(E::Float(value), TextSpan::NONE).is_err());
        }
        failures += usize::from(reader.push(E::ListEnd, TextSpan::NONE).is_err());
        failures += usize::from(reader.finish().is_err());
    });
    let elapsed = start.elapsed();
    assert_eq!(failures, 0);
    (elapsed, counted, list)
}

#[test]
fn a_long_list_is_read_in_linear_time() {
    const SHORT: usize = 10_000;
    const LONG: usize = 100_000;
    // Warmed up once, so that the first reading pays nothing the second does not.
    read_floats(SHORT);
    let (short, _, _) = read_floats(SHORT);
    let (long, allocated, list) = read_floats(LONG);
    assert_eq!(list.len(), LONG);
    assert_eq!(list[LONG - 1], 999.0);
    // Each item is made from the value read, unboxed: only the list grows, by doubling,
    // and the frame of the reader once.
    let doublings = u64::from(usize::BITS - LONG.leading_zeros());
    assert!(allocated <= doublings + 4, "{allocated} allocations");
    // Ten times the items, about ten times the time: never the square.
    assert!(
        long < short * 30,
        "{SHORT} items in {short:?}, {LONG} in {long:?}"
    );
}
