//! Trimming the caches of the engine, on command and on pressure, and nudging the global
//! allocator to give its memory back to the system.
//!
//! A trim never reaches a container through a shared pointer: each owner trims what it
//! holds, with its exclusive access. Modules at their `trim` step; the arenas, by their
//! worker, at the end of the next stage or at its next rest, once they see that the trim
//! request number moved (`trim_requested_epoch`). What owners give back returns to the global
//! allocator; that the allocator gives it on to the system is not certain, hence the release
//! nudge, behind the setting `memory.release.on`.

use core::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{ErrorCode, HasErrorCode, Nanos};

use crate::codes;
use crate::settings::{MemorySettingsValues, ReleaseOn, names};

/// What a trim covers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TrimScope {
    /// `arenas`: the task arenas, back to their recent high-water mark.
    Arenas,
    /// `pools`: the blocks of pools left entirely free.
    Pools,
    /// `buffers`: the capacity of frame buffers and retained vectors above their need.
    Buffers,
    /// `all`: the three above.
    All,
    /// `allocator`: the three above, then the release nudge of the global allocator.
    /// Refused while `memory.release.on` is `never`, or where memory never returns to the
    /// system.
    Allocator,
}

t3dd_base::define_choice_table!(TrimScope {
    Arenas,
    Pools,
    Buffers,
    All,
    Allocator,
} read byte);

impl TrimScope {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arenas => "arenas",
            Self::Pools => "pools",
            Self::Buffers => "buffers",
            Self::All => "all",
            Self::Allocator => "allocator",
        }
    }

    /// Whether the arenas are trimmed.
    pub const fn covers_arenas(self) -> bool {
        matches!(self, Self::Arenas | Self::All | Self::Allocator)
    }

    /// Whether the free blocks of pools are given back.
    pub const fn covers_pools(self) -> bool {
        matches!(self, Self::Pools | Self::All | Self::Allocator)
    }

    /// Whether the spare capacity of buffers is given back.
    pub const fn covers_buffers(self) -> bool {
        matches!(self, Self::Buffers | Self::All | Self::Allocator)
    }

    /// Whether the global allocator is nudged afterwards.
    pub const fn covers_allocator(self) -> bool {
        matches!(self, Self::Allocator)
    }
}

/// Whether giving memory back to the system exists on this target: the fact
/// `memory.returns_to_system`, published at start. False for WebAssembly, whose memory
/// never shrinks.
pub const fn memory_returns_to_system() -> bool {
    !cfg!(target_family = "wasm")
}

/// The trim request number: moved by each trim that covers the arenas, read by
/// each worker at the end of a stage and at each rest.
static TRIM_EPOCH: AtomicU64 = AtomicU64::new(0);

/// The trim request number, read by each worker at the end of a stage and at each rest: when it
/// moved, the worker trims its arena (`WorkerArena::end_stage`). One relaxed load.
#[inline]
pub fn trim_requested_epoch() -> u64 {
    TRIM_EPOCH.load(Ordering::Relaxed)
}

/// Accepts a trim of `scope` and, if it covers the arenas, moves the request number so
/// that each worker trims its arena at the end of its next stage or at its next rest.
/// Refused, and nothing moves, when the scope asks the allocator and that is not available.
/// `returns_to_system` is the fact `memory.returns_to_system`.
pub fn request_trim(
    scope: TrimScope,
    release_on: ReleaseOn,
    returns_to_system: bool,
) -> Result<(), ReleaseUnavailable> {
    request_trim_on(&TRIM_EPOCH, scope, release_on, returns_to_system)
}

/// `request_trim`, on the request number `epoch`: the process's, or a test's own.
fn request_trim_on(
    epoch: &AtomicU64,
    scope: TrimScope,
    release_on: ReleaseOn,
    returns_to_system: bool,
) -> Result<(), ReleaseUnavailable> {
    if scope.covers_allocator() {
        check_allocator_release(release_on, returns_to_system)?;
    }
    if scope.covers_arenas() {
        epoch.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

/// Whether the scope `allocator` may run.
pub const fn check_allocator_release(
    release_on: ReleaseOn,
    returns_to_system: bool,
) -> Result<(), ReleaseUnavailable> {
    if !returns_to_system {
        Err(ReleaseUnavailable::NeverShrinks)
    } else if matches!(release_on, ReleaseOn::Never) {
        Err(ReleaseUnavailable::ReleaseOff)
    } else {
        Ok(())
    }
}

/// `memory.release_unavailable`: why the global allocator's memory is not given back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReleaseUnavailable {
    /// `memory.release.on` is `never`.
    ReleaseOff,
    /// Memory never returns to the system on this target (`memory.returns_to_system` is
    /// false).
    NeverShrinks,
}

impl HasErrorCode for ReleaseUnavailable {
    fn code(&self) -> ErrorCode {
        codes::RELEASE_UNAVAILABLE
    }
}

impl fmt::Display for ReleaseUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReleaseOff => f.write_str(t3dd_base::joined_text!(
                "the global allocator is not asked to give memory back while the setting `",
                names::MEMORY_RELEASE_ON,
                "` is `never`; set it to `trim` to add this scope to every trim",
            )),
            Self::NeverShrinks => f.write_str(t3dd_base::joined_text!(
                "memory never returns to the system on this target (`",
                names::MEMORY_RETURNS_TO_SYSTEM,
                "` is false): the engine reuses what it holds",
            )),
        }
    }
}

impl std::error::Error for ReleaseUnavailable {}

/// What a trim gave back, owner by owner: written by each owner at its `trim` step,
/// returned by `memory.trim` and carried by `memory.trimmed`. Off the frame: it allocates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrimReport {
    given_back: Vec<(&'static str, u64)>,
    nudge: Option<NudgeReport>,
}

impl TrimReport {
    /// An empty report.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `owner` gave `bytes` back to the global allocator.
    pub fn record(&mut self, owner: &'static str, bytes: u64) {
        match self.given_back.iter_mut().find(|(name, _)| *name == owner) {
            Some((_, total)) => *total = total.saturating_add(bytes),
            None => self.given_back.push((owner, bytes)),
        }
    }

    /// Adds what each owner of `other` gave back.
    pub fn add_given_back(&mut self, other: &Self) {
        for (owner, bytes) in &other.given_back {
            self.record(owner, *bytes);
        }
    }

    /// Records the release nudge.
    pub fn record_nudge(&mut self, nudge: NudgeReport) {
        self.nudge = Some(nudge);
    }

    /// What each owner gave back, in the order owners first wrote.
    pub fn given_back(&self) -> &[(&'static str, u64)] {
        &self.given_back
    }

    /// The bytes given back by every owner.
    pub fn total_bytes(&self) -> u64 {
        self.given_back
            .iter()
            .map(|(_, bytes)| *bytes)
            .fold(0, u64::saturating_add)
    }

    /// The release nudge, when one ran or was refused its block.
    pub fn nudge(&self) -> Option<NudgeReport> {
        self.nudge
    }
}

/// What a release nudge did, once its delay passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NudgeReport {
    /// A block of `bytes` was taken, written one byte per page, and given back.
    Done {
        /// The size of the block.
        bytes: u64,
    },
    /// The global allocator refused a block of `bytes`: nothing was nudged. Said in the
    /// trim report (`memory.trimmed`), never lost without a word.
    Refused {
        /// The size of the block asked.
        bytes: u64,
    },
}

/// The release nudge of the global allocator: the allocator purges a page only when a
/// page is freed after its purge delay; a program that frees no more page gives nothing
/// back. Once the delay has passed after a trim, the nudge takes a large block, writes one
/// byte per page so that pages are really used, and gives it back, so that a purge leaves.
/// It relies on the allocator's inner working, and its effect is measured, not assumed.
/// Owned by the memory service; polled on the service thread, never in a frame.
#[derive(Debug, Default)]
pub struct AllocatorRelease {
    asked_at: Option<Nanos>,
}

impl AllocatorRelease {
    /// No nudge pending.
    pub const fn new() -> Self {
        Self { asked_at: None }
    }

    /// Asks a nudge after the delay of `values`, counted from `now`; refused like the scope
    /// `allocator`.
    pub fn request(
        &mut self,
        now: Nanos,
        values: &MemorySettingsValues,
        returns_to_system: bool,
    ) -> Result<(), ReleaseUnavailable> {
        check_allocator_release(values.release_on, returns_to_system)?;
        self.asked_at = Some(now);
        Ok(())
    }

    /// Whether a nudge waits for its delay.
    pub const fn pending(&self) -> bool {
        self.asked_at.is_some()
    }

    /// Runs the nudge if one is pending and its delay has passed at `now`. Three outcomes:
    /// `None`, not yet (nothing pending, or the delay runs); `Done`, the block of
    /// `memory.release.nudge_bytes` was taken and given back; `Refused`, the allocator gave
    /// no such block. The last two end the request.
    pub fn poll(&mut self, now: Nanos, values: &MemorySettingsValues) -> Option<NudgeReport> {
        let asked_at = self.asked_at?;
        if now.saturating_since(asked_at) < values.release_nudge_delay() {
            return None;
        }
        self.asked_at = None;
        let asked = values.release_nudge_bytes;
        let refused = Some(NudgeReport::Refused { bytes: asked });
        let Ok(bytes) = usize::try_from(asked) else {
            return refused;
        };
        let page = crate::rules::page_size_of(values.facts.page_bytes);
        let mut block: Vec<u8> = Vec::new();
        if block.try_reserve_exact(bytes).is_err() {
            return refused;
        }
        // One byte per page, written in the reserved capacity: every page is used, without
        // filling the whole block.
        for page_start in block.spare_capacity_mut().iter_mut().step_by(page) {
            page_start.write(1);
        }
        drop(std::hint::black_box(block));
        Some(NudgeReport::Done { bytes: asked })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::WorkerArena;
    use crate::settings::{ArenaPolicy, ArenaRetention};
    use crate::test_support::desktop_values;
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{GIB, MIB, NanoDuration};

    fn values() -> MemorySettingsValues {
        desktop_values(16_384, 8 * GIB)
    }

    #[test]
    fn allocator_trim_refused_where_memory_never_shrinks() -> Outcome {
        let account = crate::account::declare_account("test.trim.never_shrinks")?;
        let policy = ArenaPolicy {
            retention: ArenaRetention::Keep,
            high_water_window: NanoDuration(u64::MAX),
            prefault: false,
            page_bytes: 16_384,
        };
        let mut arena = WorkerArena::with_policy(account, 16_384, policy);
        let _ = arena.lend().alloc_slice_fill_copy(4 << 20, 0_u8);
        let _ = arena.end_stage(None);
        let kept = arena.stats().capacity_bytes;

        // The fact given: this target's memory never shrinks. The request number is the
        // test's own, so that no other test of the process moves it.
        let epoch = AtomicU64::new(0);
        let mut values = values();
        values.release_on = ReleaseOn::Trim;
        let refused = request_trim_on(&epoch, TrimScope::Allocator, values.release_on, false);
        assert_eq!(refused, Err(ReleaseUnavailable::NeverShrinks));
        assert_eq!(
            refused.map_err(|e| e.code()),
            Err(codes::RELEASE_UNAVAILABLE)
        );
        let mut release = AllocatorRelease::new();
        assert_eq!(
            release.request(Nanos(0), &values, false),
            Err(ReleaseUnavailable::NeverShrinks)
        );
        assert!(!release.pending());
        // Refused: no request reached the arenas. The worker, at the end of its stage, sees
        // no new request and keeps what its arena holds.
        assert_eq!(epoch.load(Ordering::Relaxed), 0);
        let _ = arena.lend().alloc(1_u8);
        let trim = (epoch.load(Ordering::Relaxed) != 0).then_some(TrimScope::Arenas);
        assert_eq!(trim, None);
        let report = arena.end_stage(trim);
        assert_eq!(report.given_back_bytes, 0);
        assert_eq!(arena.stats().capacity_bytes, kept);
        // The same number moves when a trim of the arenas is accepted.
        assert_eq!(
            request_trim_on(&epoch, TrimScope::Arenas, values.release_on, false),
            Ok(())
        );
        assert_eq!(epoch.load(Ordering::Relaxed), 1);
        // Each accepted request moves it again: a worker that read 1 sees the next one.
        assert_eq!(
            request_trim_on(&epoch, TrimScope::Arenas, values.release_on, false),
            Ok(())
        );
        assert_eq!(epoch.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn allocator_trim_refused_while_release_is_never() {
        let values = values();
        assert_eq!(values.release_on, ReleaseOn::Never);
        assert_eq!(
            request_trim(TrimScope::Allocator, values.release_on, true),
            Err(ReleaseUnavailable::ReleaseOff)
        );
        assert!(
            ReleaseUnavailable::ReleaseOff
                .to_string()
                .contains("memory.release.on")
        );
        // `pools` leaves the arenas' request number alone, which the test above reads.
        assert_eq!(
            request_trim(TrimScope::Pools, values.release_on, true),
            Ok(())
        );
        assert_eq!(check_allocator_release(ReleaseOn::Trim, true), Ok(()));
        assert!(memory_returns_to_system());
    }

    #[test]
    fn the_nudge_waits_for_its_delay() {
        let mut values = values();
        values.release_on = ReleaseOn::Trim;
        values.release_nudge_bytes = 4 * MIB;
        let mut release = AllocatorRelease::new();
        assert_eq!(release.poll(Nanos(0), &values), None);
        assert_eq!(release.request(Nanos(1_000), &values, true), Ok(()));
        let delay = values.release_nudge_delay().0;
        assert_eq!(release.poll(Nanos(1_000 + delay - 1), &values), None);
        assert!(release.pending());
        let done = release.poll(Nanos(1_000 + delay), &values);
        assert_eq!(done, Some(NudgeReport::Done { bytes: 4 * MIB }));
        assert!(!release.pending());
        let mut report = TrimReport::new();
        if let Some(nudge) = done {
            report.record_nudge(nudge);
        }
        assert_eq!(report.nudge(), Some(NudgeReport::Done { bytes: 4 * MIB }));
    }

    #[test]
    fn a_refused_block_is_said_not_lost() {
        let mut values = values();
        values.release_on = ReleaseOn::Trim;
        values.release_nudge_bytes = u64::MAX;
        let mut release = AllocatorRelease::new();
        assert_eq!(release.request(Nanos(0), &values, true), Ok(()));
        let delay = values.release_nudge_delay().0;
        let refused = release.poll(Nanos(delay), &values);
        assert_eq!(refused, Some(NudgeReport::Refused { bytes: u64::MAX }));
        assert!(!release.pending());
        let mut report = TrimReport::new();
        if let Some(nudge) = refused {
            report.record_nudge(nudge);
        }
        assert_eq!(report.nudge(), refused);
    }

    #[test]
    fn scopes_cover_what_they_say() {
        let all = [
            TrimScope::Arenas,
            TrimScope::Pools,
            TrimScope::Buffers,
            TrimScope::All,
            TrimScope::Allocator,
        ];
        let covered: Vec<_> = all
            .iter()
            .map(|s| {
                (
                    s.as_str(),
                    s.covers_arenas(),
                    s.covers_pools(),
                    s.covers_buffers(),
                    s.covers_allocator(),
                )
            })
            .collect();
        assert_eq!(
            covered,
            [
                ("arenas", true, false, false, false),
                ("pools", false, true, false, false),
                ("buffers", false, false, true, false),
                ("all", true, true, true, false),
                ("allocator", true, true, true, true),
            ]
        );
    }

    #[test]
    fn a_report_sums_its_owners() {
        let mut report = TrimReport::new();
        report.record("ecs", 4096);
        report.record("frame", 1024);
        report.record("ecs", 4096);
        assert_eq!(report.given_back(), &[("ecs", 8192), ("frame", 1024)]);
        assert_eq!(report.total_bytes(), 9216);
    }
}
