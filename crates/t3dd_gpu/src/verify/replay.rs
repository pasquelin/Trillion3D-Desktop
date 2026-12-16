//! The strict verifier (`docs/design/gpu.md` §3.9, amendment 77 line 6): each list is judged as
//! it leaves on its native queue, against the state of every resource its passes declare, the
//! state reserved at the opening, one writer at a time, never a lock nor an allocation.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use atomic_refcell::{AtomicRefCell, AtomicRefMut};
use t3dd_base::{ErrorCode, HasErrorCode, RawHandle};
use t3dd_journal::journal;

use crate::backend::DeviceOptions;
use crate::backend::submit::{BatchList, DeclaredUse, DeclaredView, DeclaredWait};
use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, TextureId};
use crate::model::identity::GpuApiLevel;
use crate::module::GPU_CHANNEL;
use crate::queue::{QueueMap, QueueRole};
use crate::settings::memory::ObjectSizes;
use crate::tape::cut::{AccessMask, Layout, StageMask, SyncCut};
use crate::verify::LastAccess;
use crate::verify::birth::{Births, Facts};

/// Fixed (format): a free list or a link that names no case.
const NO_CASE: u32 = u32::MAX;
/// Fixed (structure): the size classes of the runs of cases, powers of two up to `u32`.
const CLASSES: usize = 32;

/// A read of a resource on one logical queue since its last write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Read {
    stages: StageMask,
    accesses: AccessMask,
    value: u64,
}

/// What the verifier holds of a buffer or a texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tracked {
    /// The generation of the handle it was read for; 0 for a slot never seen.
    generation: u32,
    /// The first of its cases of subresources, and their count (none for a buffer, one for a
    /// texture tracked whole).
    first: u32,
    count: u32,
    /// The size class of its run of cases.
    class: u8,
    /// Its levels and layers.
    mips: u32,
    layers: u32,
    /// Its heap, by rank, its offset and its bytes, when placed.
    placed: Option<(u32, u64, u64)>,
    /// The moment of its last access, by the clock of the verifier; 0 before any: an object
    /// of a heap accessed after another that overlaps it took its memory last.
    claimed: u64,
    /// Its last write.
    writer: Option<LastAccess>,
    /// Its reads per logical queue since that write.
    readers: [Option<Read>; QueueRole::COUNT],
    /// Whether anything wrote it since its making or a cut `Discard`.
    produced: bool,
}

impl Tracked {
    /// A slot never seen.
    const UNSEEN: Self = Self {
        generation: 0,
        first: NO_CASE,
        count: 0,
        class: 0,
        mips: 0,
        layers: 0,
        placed: None,
        claimed: 0,
        writer: None,
        readers: [None; QueueRole::COUNT],
        produced: false,
    };
}

/// A case of a subresource: its layout, or the link of its free run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Subresource {
    layout: Layout,
    next: u32,
}

/// A change the judgement made, to undo when the list is not sent.
#[derive(Clone, Copy, Debug)]
enum Undo {
    Object(bool, u32, Tracked),
    Case(u32, Subresource),
}

/// The state of every resource the passes declared, reserved at the opening.
#[derive(Debug)]
struct TrackState {
    buffers: Vec<Tracked>,
    textures: Vec<Tracked>,
    /// Per heap, by rank, the first of the objects placed in it the verifier tracks: a node,
    /// the rank of a buffer, or the count of buffers plus the rank of a texture.
    heads: Vec<u32>,
    /// Per node, the one before and the one after it in the list of its heap.
    links: Vec<(u32, u32)>,
    /// The clock of the accesses of placed objects.
    clock: u64,
    cases: Vec<Subresource>,
    free: [u32; CLASSES],
    /// The textures tracked whole, their run not found.
    coarse: u64,
    undo: Vec<Undo>,
    /// The changes not undone, their log full.
    lost_undo: u64,
}

/// A fault the verifier found, kept in its ring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VerifyFault {
    /// Its code.
    pub code: ErrorCode,
    /// The pass, by its name.
    pub pass: u32,
    /// The resource.
    pub resource: Option<DeviceObject>,
    /// The logical queue of the last access.
    pub queue: Option<QueueRole>,
    /// How many times it was found.
    pub count: u64,
    /// The rank of its last finding, from the opening.
    pub seen: u64,
}

impl VerifyFault {
    /// Whether `other` has its fingerprint: its code, pass, resource and queue.
    fn same(&self, other: &Self) -> bool {
        self.code == other.code
            && self.pass == other.pass
            && self.resource == other.resource
            && self.queue == other.queue
    }
}

/// The ring of the faults, deduplicated by fingerprint.
#[derive(Debug)]
struct FaultRing {
    faults: Vec<VerifyFault>,
    next: usize,
    found: u64,
    mark: u64,
}

/// What `gpu.validate.status` reads of the verifier.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct VerifyStatus {
    /// Whether the boundary checks the declared accesses (`gpu.validate.declared_accesses`).
    pub declared_accesses: bool,
    /// Whether it judges (`gpu.validate.tracking`).
    pub tracking: bool,
    /// Whether the validation of the API was asked (`gpu.validate.api`).
    pub api: bool,
    /// Whether the validation of the API is in force: asked and absent, the process is to be
    /// launched again with it (`gpu.validate.api_needs_relaunch`).
    pub api_active: bool,
    /// The cases of subresources taken, of those reserved.
    pub cases: u32,
    /// The cases reserved (`gpu.validate.max_subresources`).
    pub capacity: u32,
    /// The textures tracked whole.
    pub coarse: u64,
    /// The faults found since the opening.
    pub found: u64,
    /// The faults found since the last mark (`gpu.validate.clear`).
    pub since_mark: u64,
    /// The changes not undone after a list not sent, their log full.
    pub lost_undo: u64,
}

/// The strict verifier of a device.
#[derive(Debug)]
pub(crate) struct Verifier {
    declared_accesses: bool,
    tracking: bool,
    api: bool,
    api_active: bool,
    /// The realization does not judge the declared accesses itself: the verifier refuses a cut
    /// missing.
    refuses_missing: bool,
    /// The API has no layouts: the verifier refuses a layout mismatch.
    refuses_layout: bool,
    busy: AtomicBool,
    /// A judgement refused while the state was taken: whoever gives it back rereads the queues.
    contended: AtomicBool,
    state: AtomicRefCell<TrackState>,
    /// The facts of each object, written at its creation.
    births: Births,
    faults: AtomicRefCell<FaultRing>,
    /// The faults found, read without the ring.
    found: AtomicU64,
}

impl Verifier {
    /// The verifier of a device opened with `options`, of `sizes`, speaking `api`: nothing
    /// reserved when `gpu.validate.tracking` is off.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a size of the verifier outside its range.
    /// `api_active` says whether the realization runs with the validation of its API.
    pub(crate) fn new(
        options: &DeviceOptions,
        sizes: &ObjectSizes,
        (api, api_active): (GpuApiLevel, bool),
    ) -> Result<Self, GpuError> {
        let validate = &options.validate;
        say_at_opening(validate.declared_accesses, validate.api, api_active);
        let tracking = validate.tracking;
        let boundary_judges =
            matches!(api, GpuApiLevel::Metal4 | GpuApiLevel::Metal3) && validate.declared_accesses;
        let (cases, ring, undo) = if tracking {
            let per_pass = validate.declared_per_pass()?.get();
            (
                validate.max_subresources()?.get(),
                validate.error_ring()?.get(),
                // A change per access and per cut of an image of one pass per tape, and room.
                to_index(options.tapes.tape.tapes_per_image)
                    .saturating_mul(to_index(per_pass).saturating_mul(4)),
            )
        } else {
            (0, 0, 0)
        };
        let objects = |count: u32| {
            if tracking {
                vec![Tracked::UNSEEN; to_index(count)]
            } else {
                Vec::new()
            }
        };
        Ok(Self {
            declared_accesses: validate.declared_accesses,
            tracking,
            api: validate.api,
            api_active,
            refuses_missing: !boundary_judges,
            refuses_layout: matches!(
                api,
                GpuApiLevel::Metal4 | GpuApiLevel::Metal3 | GpuApiLevel::Reference
            ),
            busy: AtomicBool::new(false),
            contended: AtomicBool::new(false),
            state: AtomicRefCell::new(TrackState {
                buffers: objects(sizes.max_buffers),
                textures: objects(sizes.max_textures),
                heads: if tracking {
                    vec![NO_CASE; to_index(sizes.max_heaps)]
                } else {
                    Vec::new()
                },
                links: if tracking {
                    vec![
                        (NO_CASE, NO_CASE);
                        to_index(sizes.max_buffers).saturating_add(to_index(sizes.max_textures))
                    ]
                } else {
                    Vec::new()
                },
                clock: 0,
                cases: Vec::with_capacity(to_index(cases)),
                free: [NO_CASE; CLASSES],
                coarse: 0,
                undo: Vec::with_capacity(undo),
                lost_undo: 0,
            }),
            births: Births::new(tracking, sizes.max_buffers, sizes.max_textures),
            faults: AtomicRefCell::new(FaultRing {
                faults: Vec::with_capacity(to_index(ring)),
                next: 0,
                found: 0,
                mark: 0,
            }),
            found: AtomicU64::new(0),
        })
    }

    /// Whether anything reads a declared entry: the check of the boundary or the verifier.
    pub(crate) fn declares(&self) -> bool {
        self.declared_accesses || self.tracking
    }

    /// Says that the pass `pass` declares `object`, destroyed already (`gpu.retired_still_declared`).
    pub(crate) fn retired(&self, pass: u32, object: DeviceObject) {
        if self.tracking {
            self.say(&GpuError::RetiredStillDeclared {
                pass,
                resource: object,
            });
        }
    }

    /// Takes the state and judges `list`, about to leave on a native queue: `None` when there is
    /// nothing to judge. The judgement held is given back by `Judged::sent` once the list is
    /// sent, or undone as it drops.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` when another queue holds the state (the list is deposited behind, and
    /// whoever gives the state back rereads the queues); `gpu.cut_missing` where the realization
    /// does not judge it, `gpu.layout_mismatch` where the API has no layouts: the list is not
    /// sent, the state as it was.
    pub(crate) fn judge<'v>(
        &'v self,
        queues: &QueueMap,
        list: &BatchList,
    ) -> Result<Option<Judged<'v>>, GpuError> {
        let view = list.declared();
        if !self.tracking || view.is_empty() {
            return Ok(None);
        }
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            self.contended.store(true, Ordering::SeqCst);
            return Err(GpuError::QueueBusy);
        }
        let Ok(state) = self.state.try_borrow_mut() else {
            // Never: the flag taken, nobody else borrows it.
            self.busy.store(false, Ordering::Release);
            return Err(GpuError::QueueBusy);
        };
        let mut judged = Judged {
            verifier: self,
            state,
            sent: false,
        };
        judged.replay(queues, view)?;
        Ok(Some(judged))
    }

    /// Writes the facts of `object`, just made by the calling thread (`create_buffer`,
    /// `create_texture`): what the verifier reads at its first sight of it, without the lock of
    /// the table of the objects (`docs/design/gpu.md` amendment 79 line 3). Nothing when it does
    /// not track.
    pub(crate) fn born(&self, object: DeviceObject, facts: Facts) {
        self.births.write(object, facts);
    }

    /// Whether a judgement was refused while the state was taken, the mark cleared.
    pub(crate) fn take_contended(&self) -> bool {
        self.contended.swap(false, Ordering::SeqCst)
    }

    /// Keeps the fault `error` in the ring, said once per fingerprint in the journal.
    fn say(&self, error: &GpuError) {
        let (pass, resource, queue) = fingerprint(error);
        let fault = VerifyFault {
            code: error.code(),
            pass,
            resource,
            queue,
            count: 1,
            seen: 0,
        };
        self.found.fetch_add(1, Ordering::Relaxed);
        let Ok(mut ring) = self.faults.try_borrow_mut() else {
            // Read by a command at this instant: counted, not kept.
            return;
        };
        ring.found += 1;
        let seen = ring.found;
        if let Some(known) = ring.faults.iter_mut().find(|known| known.same(&fault)) {
            known.count += 1;
            known.seen = seen;
            return;
        }
        let fault = VerifyFault { seen, ..fault };
        if ring.faults.len() < ring.faults.capacity() {
            ring.faults.push(fault);
        } else if let Some(place) = {
            let next = ring.next;
            ring.faults.get_mut(next)
        } {
            *place = fault;
        }
        ring.next = (ring.next + 1) % ring.faults.capacity().max(1);
        drop(ring);
        journal!(
            warn,
            GPU_CHANNEL,
            "{}: the pass {} breaks the order of its declared accesses",
            fault.code,
            fault.pass
        );
    }

    /// What `gpu.validate.status` says, and the faults of the ring found since the opening
    /// (`from_start`) or since the last mark, given to `each`.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` when a judgement holds the ring at this instant: the caller asks again.
    pub(crate) fn status(
        &self,
        from_start: bool,
        each: &mut dyn FnMut(&VerifyFault),
    ) -> Result<VerifyStatus, GpuError> {
        let ring = self.faults.try_borrow().map_err(|_| GpuError::QueueBusy)?;
        for fault in ring
            .faults
            .iter()
            .filter(|fault| from_start || fault.seen > ring.mark)
        {
            each(fault);
        }
        let mut status = VerifyStatus {
            declared_accesses: self.declared_accesses,
            tracking: self.tracking,
            api: self.api,
            api_active: self.api_active,
            found: self.found.load(Ordering::Relaxed),
            since_mark: ring.found.saturating_sub(ring.mark),
            ..VerifyStatus::default()
        };
        drop(ring);
        if let Ok(state) = self.state.try_borrow() {
            status.cases = u32::try_from(state.cases.len()).unwrap_or(u32::MAX);
            status.capacity = u32::try_from(state.cases.capacity()).unwrap_or(u32::MAX);
            status.coarse = state.coarse;
            status.lost_undo = state.lost_undo;
        }
        Ok(status)
    }

    /// Marks the faults found so far: the count of those under the mark.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` as for `status`.
    pub(crate) fn clear(&self) -> Result<u64, GpuError> {
        let mut ring = self
            .faults
            .try_borrow_mut()
            .map_err(|_| GpuError::QueueBusy)?;
        let under = ring.found.saturating_sub(ring.mark);
        ring.mark = ring.found;
        Ok(under)
    }
}

/// What the opening of a device says of its checks, once: the check of the declared accesses
/// turned off (`gpu.validate.declared_accesses_off`), an exception of the project; the validation
/// of the API asked and not in force (`gpu.validate.api_needs_relaunch`), which takes a new
/// launch of the process with it.
fn say_at_opening(declared_accesses: bool, api: bool, api_active: bool) {
    if !declared_accesses {
        journal!(
            warn,
            GPU_CHANNEL,
            "gpu.validate.declared_accesses_off: the check of the declared accesses is off; a missing cut is no longer refused; turn {} on",
            crate::GpuValidateSettings::DECLARED_ACCESSES_NAME
        );
    }
    if api && !api_active {
        journal!(
            warn,
            GPU_CHANNEL,
            "gpu.validate.api_needs_relaunch: {} asks the validation of the API, which is not in force; launch the process again with it (under Metal, MTL_DEBUG_LAYER=1)",
            crate::GpuValidateSettings::API_NAME
        );
    }
}

/// What `gpu.status` says of the validation of the API: `off` when not asked, `on` when in
/// force, `needs_relaunch` when asked and not in force.
pub(crate) fn api_validation_text(status: &VerifyStatus) -> &'static str {
    match (status.api, status.api_active) {
        (false, _) => "off",
        (true, true) => "on",
        (true, false) => "needs_relaunch",
    }
}

/// The pass, the resource and the queue a fault names.
fn fingerprint(error: &GpuError) -> (u32, Option<DeviceObject>, Option<QueueRole>) {
    match *error {
        GpuError::CutMissing { pass, last, .. } => (pass, None, Some(last.queue)),
        GpuError::LayoutMismatch { pass, texture } => {
            (pass, Some(DeviceObject::Texture(texture)), None)
        }
        GpuError::AliasStillLive { pass, resource, .. }
        | GpuError::ReadBeforeWritten { pass, resource }
        | GpuError::RetiredStillDeclared { pass, resource } => (pass, Some(resource), None),
        GpuError::HandoffMissing {
            pass,
            resource,
            from,
            ..
        } => (pass, Some(resource), Some(from)),
        _ => (0, None, None),
    }
}

/// A judgement held: the state taken, the changes of the list made with values pending.
#[derive(Debug)]
pub(crate) struct Judged<'v> {
    verifier: &'v Verifier,
    state: AtomicRefMut<'v, TrackState>,
    sent: bool,
}

impl Judged<'_> {
    /// The list was sent and received `value`: its accesses take it, the state is given back.
    pub(crate) fn sent(mut self, value: u64) {
        let TrackState {
            buffers,
            textures,
            undo,
            ..
        } = &mut *self.state;
        for change in undo.iter() {
            if let Undo::Object(texture, index, _) = *change {
                let table = if texture {
                    &mut *textures
                } else {
                    &mut *buffers
                };
                if let Some(tracked) = table.get_mut(to_index(index)) {
                    if let Some(writer) = tracked.writer.as_mut()
                        && writer.value == LastAccess::PENDING
                    {
                        writer.value = value;
                    }
                    for read in tracked.readers.iter_mut().flatten() {
                        if read.value == LastAccess::PENDING {
                            read.value = value;
                        }
                    }
                }
            }
        }
        undo.clear();
        self.sent = true;
    }

    /// Replays the passes of `view`, each access against the state before its pass.
    fn replay(&mut self, queues: &QueueMap, view: DeclaredView<'_>) -> Result<(), GpuError> {
        for (pass, uses, cuts) in view.each_pass() {
            for cut in cuts {
                match *cut {
                    SyncCut::Layout {
                        texture,
                        range,
                        from,
                        to,
                    } => self.change_layout(pass.pass, texture, range, (from, to))?,
                    SyncCut::Discard { texture } => {
                        if let Some((index, tracked)) = self.tracked(DeviceObject::Texture(texture))
                        {
                            self.log_object(true, index, tracked);
                            if let Some(tracked) = self.state.textures.get_mut(to_index(index)) {
                                tracked.produced = false;
                            }
                        }
                    }
                    SyncCut::Stages { .. } | SyncCut::Alias { .. } | SyncCut::Handoff { .. } => {}
                }
            }
            let border = Border {
                queues,
                waits: view.waits,
                cuts,
                pass: pass.pass,
                queue: pass.queue,
            };
            for (rank, used) in (0_u32..).zip(uses) {
                self.judge_use(&border, rank, used)?;
            }
            for used in uses {
                self.apply(pass.queue, used);
            }
        }
        Ok(())
    }

    /// Judges the access `used`, of rank `rank` in the pass of `border`, against the state
    /// before its pass, its border cuts and the waits of the list.
    fn judge_use(
        &mut self,
        border: &Border<'_>,
        rank: u32,
        used: &DeclaredUse,
    ) -> Result<(), GpuError> {
        let (pass, queue, cuts) = (border.pass, border.queue, border.cuts);
        let Some((_, tracked)) = self.tracked(used.object) else {
            return Ok(());
        };
        let verifier = self.verifier;
        if !cuts
            .iter()
            .any(|cut| matches!(cut, SyncCut::Alias { after, .. } if *after == used.object))
            && let Some(other) = self.alias_live(used.object, &tracked)
        {
            verifier.say(&GpuError::AliasStillLive {
                pass,
                resource: used.object,
                other,
            });
        }
        if !used.writes && !tracked.produced {
            verifier.say(&GpuError::ReadBeforeWritten {
                pass,
                resource: used.object,
            });
        }
        if let Some(writer) = tracked.writer
            && writer.queue != queue
            && !cuts.iter().any(|cut| {
                matches!(cut, SyncCut::Handoff { object, to, .. }
                    if *object == used.object && *to == queue)
            })
        {
            verifier.say(&GpuError::HandoffMissing {
                pass,
                resource: used.object,
                from: writer.queue,
                to: queue,
            });
        }
        if !verifier.refuses_missing {
            return Ok(());
        }
        let ordered = |last: &LastAccess| border.orders(used, last);
        if let Some(writer) = tracked.writer
            && !ordered(&writer)
        {
            return Err(GpuError::CutMissing {
                pass,
                access: rank,
                last: writer,
            });
        }
        if used.writes {
            for (role, read) in QueueRole::ALL.into_iter().zip(tracked.readers) {
                let Some(read) = read else {
                    continue;
                };
                let last = LastAccess {
                    queue: role,
                    value: read.value,
                    stages: read.stages,
                    access: read.accesses,
                    write: false,
                };
                if !ordered(&last) {
                    return Err(GpuError::CutMissing {
                        pass,
                        access: rank,
                        last,
                    });
                }
            }
        }
        Ok(())
    }

    /// Writes the access `used` of a pass on `queue` into the state, its value pending.
    fn apply(&mut self, queue: QueueRole, used: &DeclaredUse) {
        let Some((index, before)) = self.tracked(used.object) else {
            return;
        };
        let texture = matches!(used.object, DeviceObject::Texture(_));
        self.log_object(texture, index, before);
        let state = &mut *self.state;
        // The clock is never undone: a moment skipped orders nothing differently.
        let claimed = if before.placed.is_some() {
            state.clock += 1;
            state.clock
        } else {
            0
        };
        let table = if texture {
            &mut state.textures
        } else {
            &mut state.buffers
        };
        let Some(tracked) = table.get_mut(to_index(index)) else {
            return;
        };
        tracked.claimed = claimed;
        if used.writes {
            tracked.writer = Some(LastAccess {
                queue,
                value: LastAccess::PENDING,
                stages: used.stages,
                access: used.accesses,
                write: true,
            });
            tracked.readers = [None; QueueRole::COUNT];
            tracked.produced = true;
        } else if let Some(read) = tracked.readers.get_mut(queue.rank()) {
            let (stages, accesses) = read.map_or((StageMask::NONE, AccessMask::NONE), |read| {
                (read.stages, read.accesses)
            });
            *read = Some(Read {
                stages: stages.with(used.stages),
                accesses: accesses.with(used.accesses),
                value: LastAccess::PENDING,
            });
        }
    }

    /// Changes the layout of the subresources of `range` of `texture` from `from` to `to`.
    fn change_layout(
        &mut self,
        pass: u32,
        texture: crate::model::handles::TextureId,
        range: crate::tape::cut::SubresourceRange,
        (from, to): (Layout, Layout),
    ) -> Result<(), GpuError> {
        let Some((_, tracked)) = self.tracked(DeviceObject::Texture(texture)) else {
            return Ok(());
        };
        if tracked.first == NO_CASE {
            return Ok(());
        }
        // A texture tracked whole: its layouts per subresource are not judged.
        let whole = tracked.count == 1 && tracked.mips.saturating_mul(tracked.layers) > 1;
        let mips = range.first_mip..range.first_mip.saturating_add(range.mips).min(tracked.mips);
        for mip in mips {
            let layers = range.first_layer
                ..range
                    .first_layer
                    .saturating_add(range.layers)
                    .min(tracked.layers);
            for layer in layers {
                let case = if whole {
                    tracked.first
                } else {
                    tracked
                        .first
                        .saturating_add(mip.saturating_mul(tracked.layers).saturating_add(layer))
                };
                let Some(before) = self.state.cases.get(to_index(case)).copied() else {
                    continue;
                };
                if !whole && from != Layout::Undefined && before.layout != from {
                    let error = GpuError::LayoutMismatch { pass, texture };
                    if self.verifier.refuses_layout {
                        return Err(error);
                    }
                    self.verifier.say(&error);
                }
                self.log(Undo::Case(case, before));
                if let Some(subresource) = self.state.cases.get_mut(to_index(case)) {
                    subresource.layout = to;
                }
            }
        }
        Ok(())
    }

    /// What the verifier holds of `object`, its rank in its table: read again from the table of
    /// objects when its slot holds another generation, its cases taken then. `None` for neither
    /// a buffer nor a texture, or a slot out of the table.
    fn tracked(&mut self, object: DeviceObject) -> Option<(u32, Tracked)> {
        let (texture, raw) = match object {
            DeviceObject::Buffer(id) => (false, id.raw()),
            DeviceObject::Texture(id) => (true, id.raw()),
            DeviceObject::Heap(_) | DeviceObject::View(_) | DeviceObject::Sampler(_) => {
                return None;
            }
        };
        let index = raw.index();
        let generation = raw.generation().get();
        let known = if texture {
            self.state.textures.get(to_index(index)).copied()?
        } else {
            self.state.buffers.get(to_index(index)).copied()?
        };
        if known.generation == generation {
            return Some((index, known));
        }
        // Read once per generation of its slot, from the facts its creation wrote, without a
        // lock (amendment 79 line 3); an object gone is not tracked.
        let facts = self.verifier.births.read(object)?;
        self.free_run(known);
        let node = self.node(texture, index);
        if let Some((heap, ..)) = known.placed {
            self.unlink(heap, node);
        }
        let mut fresh = Tracked {
            generation,
            ..Tracked::UNSEEN
        };
        if texture {
            fresh.mips = facts.mips.max(1);
            fresh.layers = facts.layers.max(1);
            self.take_run(&mut fresh);
        }
        fresh.placed = facts.placed;
        if let Some((heap, ..)) = facts.placed {
            self.link(heap, node);
        }
        let table = if texture {
            &mut self.state.textures
        } else {
            &mut self.state.buffers
        };
        *table.get_mut(to_index(index))? = fresh;
        Some((index, fresh))
    }

    /// The node of the object of rank `index` in the lists of the heaps.
    fn node(&self, texture: bool, index: u32) -> u32 {
        if texture {
            t3dd_base::saturated_u32(self.state.buffers.len()).saturating_add(index)
        } else {
            index
        }
    }

    /// What the verifier holds of the node `node`, and the object it names.
    fn of_node(&self, node: u32) -> Option<(DeviceObject, Tracked)> {
        let buffers = t3dd_base::saturated_u32(self.state.buffers.len());
        let (texture, index) = match node.checked_sub(buffers) {
            Some(index) => (true, index),
            None => (false, node),
        };
        let tracked = if texture {
            self.state.textures.get(to_index(index)).copied()?
        } else {
            self.state.buffers.get(to_index(index)).copied()?
        };
        let raw = RawHandle::new(index, NonZeroU32::new(tracked.generation)?);
        let object = if texture {
            DeviceObject::Texture(TextureId::from_raw(raw))
        } else {
            DeviceObject::Buffer(BufferId::from_raw(raw))
        };
        Some((object, tracked))
    }

    /// Puts `node` at the head of the list of the heap `heap`.
    fn link(&mut self, heap: u32, node: u32) {
        let state = &mut *self.state;
        let Some(head) = state.heads.get_mut(to_index(heap)) else {
            return;
        };
        let next = *head;
        *head = node;
        if let Some(links) = state.links.get_mut(to_index(node)) {
            *links = (NO_CASE, next);
        }
        if let Some(links) = state.links.get_mut(to_index(next)) {
            links.0 = node;
        }
    }

    /// Takes `node` out of the list of the heap `heap`.
    fn unlink(&mut self, heap: u32, node: u32) {
        let state = &mut *self.state;
        let Some((before, after)) = state.links.get(to_index(node)).copied() else {
            return;
        };
        if let Some(links) = state.links.get_mut(to_index(before)) {
            links.1 = after;
        } else if let Some(head) = state.heads.get_mut(to_index(heap))
            && *head == node
        {
            *head = after;
        }
        if let Some(links) = state.links.get_mut(to_index(after)) {
            links.0 = before;
        }
        if let Some(links) = state.links.get_mut(to_index(node)) {
            *links = (NO_CASE, NO_CASE);
        }
    }

    /// Another object of the heap of `tracked`, `object`, that overlaps its range and took its
    /// memory after its last access (amendment 79 line 4): every object of the heap the
    /// verifier tracks is read, its list walked; `None` for an object not placed, or alone.
    fn alias_live(&self, object: DeviceObject, tracked: &Tracked) -> Option<DeviceObject> {
        let (heap, offset, bytes) = tracked.placed?;
        let mut node = self.state.heads.get(to_index(heap)).copied()?;
        while node != NO_CASE {
            if let Some((other, held)) = self.of_node(node)
                && other != object
                && held.claimed > tracked.claimed
                && let Some((_, other_offset, other_bytes)) = held.placed
                && offset < other_offset.saturating_add(other_bytes)
                && other_offset < offset.saturating_add(bytes)
            {
                return Some(other);
            }
            node = self
                .state
                .links
                .get(to_index(node))
                .map_or(NO_CASE, |links| links.1);
        }
        None
    }

    /// Takes the run of cases of `tracked`, a texture: one per level and layer, from the free
    /// list of its class or the end of the reserve; else one case, the texture tracked whole;
    /// else none.
    fn take_run(&mut self, tracked: &mut Tracked) {
        let wanted = tracked.mips.saturating_mul(tracked.layers);
        for (count, coarse) in [(wanted, false), (1, true)] {
            let class = count.next_power_of_two();
            let rank = class.trailing_zeros();
            let state = &mut *self.state;
            let Some(head) = state.free.get_mut(to_index(rank)) else {
                continue;
            };
            let first = if *head == NO_CASE {
                let first = state.cases.len();
                if first.saturating_add(to_index(class)) > state.cases.capacity() {
                    continue;
                }
                for _ in 0..class {
                    state.cases.push(Subresource {
                        layout: Layout::Undefined,
                        next: NO_CASE,
                    });
                }
                u32::try_from(first).unwrap_or(NO_CASE)
            } else {
                let first = *head;
                *head = state
                    .cases
                    .get(to_index(first))
                    .map_or(NO_CASE, |case| case.next);
                for case in state
                    .cases
                    .iter_mut()
                    .skip(to_index(first))
                    .take(to_index(class))
                {
                    *case = Subresource {
                        layout: Layout::Undefined,
                        next: NO_CASE,
                    };
                }
                first
            };
            tracked.first = first;
            tracked.count = count;
            tracked.class = u8::try_from(rank).unwrap_or(u8::MAX);
            if coarse && wanted > 1 {
                state.coarse += 1;
            }
            return;
        }
    }

    /// Gives the run of `tracked` back to the free list of its class.
    fn free_run(&mut self, tracked: Tracked) {
        if tracked.first == NO_CASE {
            return;
        }
        let state = &mut *self.state;
        let Some(head) = state.free.get_mut(usize::from(tracked.class)) else {
            return;
        };
        if let Some(case) = state.cases.get_mut(to_index(tracked.first)) {
            case.next = *head;
            *head = tracked.first;
        }
    }

    /// Notes the state of an object before a change.
    fn log_object(&mut self, texture: bool, index: u32, before: Tracked) {
        self.log(Undo::Object(texture, index, before));
    }

    /// Notes a change, or counts it lost when the log is full.
    fn log(&mut self, change: Undo) {
        let state = &mut *self.state;
        if state.undo.len() < state.undo.capacity() {
            state.undo.push(change);
        } else {
            state.lost_undo += 1;
        }
    }
}

impl Drop for Judged<'_> {
    fn drop(&mut self) {
        if !self.sent {
            // Not sent: every change undone, the last first.
            let state = &mut *self.state;
            while let Some(change) = state.undo.pop() {
                match change {
                    Undo::Object(texture, index, before) => {
                        let table = if texture {
                            &mut state.textures
                        } else {
                            &mut state.buffers
                        };
                        if let Some(place) = table.get_mut(to_index(index)) {
                            *place = before;
                        }
                    }
                    Undo::Case(case, before) => {
                        if let Some(place) = state.cases.get_mut(to_index(case)) {
                            *place = before;
                        }
                    }
                }
            }
        }
        // Release: the next judge (acquire) finds the state as it was left.
        self.verifier.busy.store(false, Ordering::Release);
    }
}

/// The border of a pass being judged: its name, its logical queue, its cuts, and the waits of
/// its list.
struct Border<'a> {
    queues: &'a QueueMap,
    waits: &'a [DeclaredWait],
    cuts: &'a [SyncCut],
    pass: u32,
    queue: QueueRole,
}

impl Border<'_> {
    /// Whether the access `used` of the pass is ordered after `last`: on the same logical
    /// queue, by a cut of its border; on another, by a wait of the list on that queue at its
    /// value or folded on the same native queue, then, folded, by a cut of its border too.
    fn orders(&self, used: &DeclaredUse, last: &LastAccess) -> bool {
        let (queues, waits, cuts, queue) = (self.queues, self.waits, self.cuts, self.queue);
        let cut = || {
            cuts.iter().any(|cut| match *cut {
                SyncCut::Stages { before, after, .. } => {
                    before.contains(last.stages) && after.contains(used.stages)
                }
                SyncCut::Layout { texture, .. } => used.object == DeviceObject::Texture(texture),
                SyncCut::Alias { after, .. } => after == used.object,
                SyncCut::Handoff { object, .. } => object == used.object,
                SyncCut::Discard { .. } => false,
            })
        };
        if last.queue == queue {
            return cut();
        }
        let folded = queues.native(last.queue) == queues.native(queue);
        let waited = waits.iter().any(|wait| {
            wait.on == queue
                && wait.of == last.queue
                && (wait.value == DeclaredWait::SAME_QUEUE
                    || (last.value != LastAccess::PENDING && wait.value >= last.value))
        });
        waited && (!folded || cut())
    }
}

/// A count of 32 bits, as an index.
fn to_index(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests;
