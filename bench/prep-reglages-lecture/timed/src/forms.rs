//! The forms of the read (README.md of the bench, « Formes ») and the reference loop of each: a
//! column of `f32` scaled by the setting, read at each element. One loop per form, the shortest
//! that reads the setting the form's way, each a function of its own that the compiler does not
//! inline (`reference_*`): its arguments are what a system receives, a column it writes and a
//! source it reads, so the compiler knows of them what it would know in a system.
//!
//! No code of the engine: the published copy is an ordinary field of a structure, modelled here
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §12).

use crate::fields;
use arc_swap::ArcSwap;
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Instant;

/// The values a writer writes in turn, the first being the value every source starts with. Two
/// powers of two: a column of values in [1, 2] scaled by either stays normal and finite, so that
/// no value of the loop ever takes the slow path of a subnormal float. Part of the load, not a
/// setting: they change nothing the bench reads, as long as they keep the column normal.
pub const WRITTEN: [f32; 2] = [1.0, 2.0];

/// One form of the read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// R0, the control: the value in a local variable, passed once through `black_box` before
    /// the loop.
    Local,
    /// R1, the published copy: a `&Published` taken once per pass, its field read in the loop;
    /// written between two passes only, in exclusive.
    Published,
    /// R2, `AtomicU64::load` at each read, `Relaxed`.
    AtomicRelaxed,
    /// R2 for information, `AtomicU64::load` at each read, `Acquire`.
    AtomicAcquire,
    /// R3, `RwLock::read` at each read.
    Lock,
    /// R4, `ArcSwap::load` at each read.
    Swap,
}

impl Form {
    /// Every form, in the order of the demand.
    pub const ALL: [Form; 6] = [
        Form::Local,
        Form::Published,
        Form::AtomicRelaxed,
        Form::AtomicAcquire,
        Form::Lock,
        Form::Swap,
    ];

    /// The name of the form, as the settings and the result write it.
    pub fn id(self) -> &'static str {
        match self {
            Form::Local => fields::R0,
            Form::Published => fields::R1,
            Form::AtomicRelaxed => fields::R2_RELAXED,
            Form::AtomicAcquire => fields::R2_ACQUIRE,
            Form::Lock => fields::R3,
            Form::Swap => fields::R4,
        }
    }

    /// The form named `id`.
    pub fn from_id(id: &str) -> Option<Form> {
        Form::ALL.into_iter().find(|f| f.id() == id)
    }
}

/// The published copy, as the bench models it: a structure of ordinary fields, no interior
/// mutability, one of them the setting.
#[derive(Clone, Copy)]
pub struct Published {
    /// The setting the loop reads.
    pub scale: f32,
}

/// A value alone on its cache line, so that the writes to one source never slow the reads of
/// another, nor of a column. 128 bytes: a constant of the type, not a setting (`repr(align)`
/// takes a literal). It assumes nothing of the machine: the program reports it (`--describe`,
/// [`LINE_ALIGNMENT`]), and the command reads the cache line of the machine at the start and
/// refuses a line wider than this, or none read (DEC-148): some chips have lines of 256 bytes.
#[repr(align(128))]
pub struct Line<T>(pub T);

/// The alignment of [`Line`], as the compiler gives it, in bytes: what `--describe` reports.
pub const LINE_ALIGNMENT: usize = std::mem::align_of::<Line<u8>>();

/// The sources of one series, every form's, made new for each run of a series.
pub struct Sources {
    /// R1. The lock stands for the scheduler of the engine, which gives a system its reference
    /// and keeps every writer out while a system holds it: a reader takes it once per pass,
    /// outside the timing; the leader writes between two passes, when no reader holds it. The
    /// copy is on a line of its own, inside the lock: a reader that lets the lock go writes its
    /// counter, which must not share a line with the field another reader is still reading.
    published: RwLock<Line<Published>>,
    /// R2: the bits of the `f32` in the low half, the high half zero.
    cell: Line<AtomicU64>,
    /// R3.
    lock: Line<RwLock<Published>>,
    /// R4.
    swap: Line<ArcSwap<Published>>,
    /// The two values R4's writer stores in turn, made before the series: a store clones one
    /// (no allocation), as a writer at its best would.
    prepared: [Arc<Published>; 2],
}

/// The bits R2 stores for `value`.
fn bits_of(value: f32) -> u64 {
    u64::from(value.to_bits())
}

/// The value R2 reads from its bits: the low half (the high half is zero by [`bits_of`]).
fn value_of(bits: u64) -> f32 {
    f32::from_bits(bits as u32)
}

/// The index in [`WRITTEN`] of the `n`-th write: the first value again when `n` is even.
fn written_index(n: u64) -> usize {
    usize::from(!n.is_multiple_of(2))
}

impl Sources {
    /// Every source at the first written value.
    pub fn new() -> Self {
        let first = Published { scale: WRITTEN[0] };
        let prepared = [Arc::new(first), Arc::new(Published { scale: WRITTEN[1] })];
        Sources {
            published: RwLock::new(Line(first)),
            cell: Line(AtomicU64::new(bits_of(WRITTEN[0]))),
            lock: Line(RwLock::new(first)),
            swap: Line(ArcSwap::new(Arc::clone(&prepared[0]))),
            prepared,
        }
    }

    /// The `n`-th write of `form`'s source (the first value again when `n` is even). R0 has no
    /// source to write.
    pub fn write(&self, form: Form, n: u64) {
        let index = written_index(n);
        let value = WRITTEN[index];
        match form {
            Form::Local => {}
            Form::Published => {
                self.published
                    .write()
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
                    .scale = value;
            }
            Form::AtomicRelaxed | Form::AtomicAcquire => {
                self.cell.0.store(bits_of(value), Ordering::Release);
            }
            Form::Lock => {
                self.lock
                    .0
                    .write()
                    .unwrap_or_else(PoisonError::into_inner)
                    .scale = value;
            }
            Form::Swap => self.swap.0.store(Arc::clone(&self.prepared[index])),
        }
    }

    /// One pass of `form` over the column `x` into `y`: its source taken (R0's value through
    /// `black_box`, R1's reference), then the loop alone timed; its duration in nanoseconds.
    pub fn pass(&self, form: Form, x: &[f32], y: &mut [f32]) -> u64 {
        match form {
            Form::Local => {
                let scale = black_box(WRITTEN[0]);
                timed(|| reference_by_value(x, y, scale))
            }
            Form::Published => {
                let guard = self
                    .published
                    .read()
                    .unwrap_or_else(PoisonError::into_inner);
                let published: &Published = &guard.0;
                timed(|| reference_by_published(x, y, published))
            }
            Form::AtomicRelaxed => timed(|| reference_by_atomic_relaxed(x, y, &self.cell.0)),
            Form::AtomicAcquire => timed(|| reference_by_atomic_acquire(x, y, &self.cell.0)),
            Form::Lock => timed(|| reference_by_lock(x, y, &self.lock.0)),
            Form::Swap => timed(|| reference_by_swap(x, y, &self.swap.0)),
        }
    }
}

/// The duration of `run`, in whole nanoseconds.
fn timed(run: impl FnOnce()) -> u64 {
    let start = Instant::now();
    run();
    bench_runner::whole_nanos(start.elapsed())
}

/// R0: the value in a register for the whole loop.
#[inline(never)]
fn reference_by_value(x: &[f32], y: &mut [f32], scale: f32) {
    for (out, value) in y.iter_mut().zip(x) {
        *out = *value * scale;
    }
}

/// R1: the field of a shared reference to a structure without interior mutability, which the
/// compiler may keep in a register for the whole loop: what the design expects.
#[inline(never)]
fn reference_by_published(x: &[f32], y: &mut [f32], published: &Published) {
    for (out, value) in y.iter_mut().zip(x) {
        *out = *value * published.scale;
    }
}

/// R2: one relaxed atomic load at each element.
#[inline(never)]
fn reference_by_atomic_relaxed(x: &[f32], y: &mut [f32], cell: &AtomicU64) {
    for (out, value) in y.iter_mut().zip(x) {
        *out = *value * value_of(cell.load(Ordering::Relaxed));
    }
}

/// R2 for information: one acquiring atomic load at each element.
#[inline(never)]
fn reference_by_atomic_acquire(x: &[f32], y: &mut [f32], cell: &AtomicU64) {
    for (out, value) in y.iter_mut().zip(x) {
        *out = *value * value_of(cell.load(Ordering::Acquire));
    }
}

/// R3: a read lock taken and released at each element.
#[inline(never)]
fn reference_by_lock(x: &[f32], y: &mut [f32], lock: &RwLock<Published>) {
    for (out, value) in y.iter_mut().zip(x) {
        *out = *value * lock.read().unwrap_or_else(PoisonError::into_inner).scale;
    }
}

/// R4: one `load` of `arc-swap` at each element.
#[inline(never)]
fn reference_by_swap(x: &[f32], y: &mut [f32], swap: &ArcSwap<Published>) {
    for (out, value) in y.iter_mut().zip(x) {
        *out = *value * swap.load().scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_is_named_once_and_read_back() {
        for form in Form::ALL {
            assert_eq!(Form::from_id(form.id()), Some(form));
        }
        assert_eq!(Form::from_id("R5"), None);
    }

    /// Every form computes the same column from the same value, and each sees a write.
    #[test]
    fn every_form_scales_by_the_value_written() {
        let x = [1.0_f32, 1.5, 1.75];
        let sources = Sources::new();
        for form in Form::ALL {
            let mut y = [0.0_f32; 3];
            sources.pass(form, &x, &mut y);
            assert_eq!(y, x, "{form:?} at the first value");
        }
        for form in Form::ALL.into_iter().filter(|f| *f != Form::Local) {
            sources.write(form, 1);
            let mut y = [0.0_f32; 3];
            sources.pass(form, &x, &mut y);
            assert_eq!(y, [2.0, 3.0, 3.5], "{form:?} after a write");
            sources.write(form, 2);
            sources.pass(form, &x, &mut y);
            assert_eq!(y, x, "{form:?} after a second write");
        }
    }

    #[test]
    fn the_bits_of_a_value_come_back() {
        for value in WRITTEN {
            assert_eq!(value_of(bits_of(value)), value);
        }
        assert_eq!(bits_of(1.0) >> 32, 0);
    }
}
