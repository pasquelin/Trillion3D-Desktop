# gpu — 4. API publique
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates :
les seuls traits sont des traits objets appelés à des frontières froides (§3.23), et le chemin
chaud (enregistrer) est fait de types concrets de `t3dd_gpu`.

```rust
// t3dd_gpu — identities and capabilities
pub struct GpuSystem;                                          // one per process, made by the module's install
impl GpuSystem {
    pub fn adapters(&self) -> &[GpuAdapterInfo];
    pub fn reread_adapters(&mut self) -> Result<AdapterChange, GpuError>;   // off-frame
    pub fn open(&mut self, adapter: AdapterId, options: &DeviceOptions) -> Result<GpuDevice, GpuError>;
    pub fn realization(&self) -> &dyn core::any::Any;          // cold; the backend's as_any, never the trait (`002-boucle-d-image` A7 touch-ups)
}
pub struct AdapterId(pub u64);                                 // stable across a session; LUID, registry id or vendor+device+index
pub enum AdapterKind { Integrated, Discrete, Software, Virtual }
pub struct GpuAdapterInfo { pub id: AdapterId, pub kind: AdapterKind, pub name: NameId, pub driver: DriverIdentity,
                            pub unified_memory: bool, pub floor: FloorVerdict, pub displays: Box<[DisplayId]> }  // no cap: read off-frame
pub enum FloorVerdict { Meets, Below { missing: &'static str } }   // refused by name, never chosen silently
pub struct DriverIdentity { pub vendor: u32, pub device: u32, pub driver_version: u64, pub os_version: u64, pub api: GpuApiLevel }
pub enum GpuApiLevel { Metal4, Metal3, Vulkan13, Vulkan14, D3d12Sm66, Reference }
pub enum PathState { Taken(PathId), Forced(PathId), Blocked { capability: &'static str, reason: &'static str } }
pub struct GpuCapabilities { /* limits, families, queues, memory, one PathState per technique of §3.5 */ }
// GpuLimits (`002-boucle-d-image` A29 line 2, carried by `002-boucle-d-image` A32), three fields more, each at least 1: texture_to_buffer_align_bytes: u32 (the step of the offset
// in the buffer of a copy from a texture to a buffer), buffer_to_texture_align_bytes: u32 (the same for a copy from a buffer to a texture), copy_row_pitch_align_bytes: u32
// (the step of the rows of a copy between buffer and texture, both ways); Metal 16, 1 and 1, the reference 1, 1 and 1; a copy off its step is a fault of the caller
// (gpu.out_of_bounds, SkipReason::Faulty), never a blocked path; upload_align_bytes stays a multiple of buffer_to_texture_align_bytes

// devices, queues, timelines
pub struct GpuDevice { /* backend: Arc<dyn DeviceBackend> (`002-boucle-d-image` A10 line 220, 2026-12-02: shared with the watcher thread, cloned once at its start), tables, heaps, rings, retire queue, watcher */ }
pub fn module_device(world: &World) -> Option<Weak<GpuDevice>>;   // `002-boucle-d-image` A10 line 223 (validated), carried in place 2026-12-03; the carrying written by the architect in draft, its validation falls to the conducting agent, DEC-233: off the frame; the weak reference the state of the module holds; upgraded for one step, let go before every service point and before the stop of the host
pub enum QueueRole { Main, Compute, Copy, Background }
pub struct TimelinePoint { pub role: QueueRole, pub value: u64 }
impl GpuDevice {
    pub fn capabilities(&self) -> &GpuCapabilities;
    pub fn completed(&self, role: QueueRole) -> u64;           // one relaxed atomic load
    pub fn arm_wake(&self, point: TimelinePoint, wake: &WakeHandle);   // the watcher wakes `wake` once the point is reached
    pub fn wait_until(&self, point: TimelinePoint, timeout: NanoDuration) -> Result<(), GpuError>; // tools only: gpu.wait_in_frame on frame workers and the conductor
    pub fn mark_loading_done(&self);                           // C-3: pipelines created from now on are counted
    pub fn realization(&self) -> &dyn core::any::Any;          // cold; only the realization names its device type (pub(crate)) and can downcast it
}

// memory and resources (creation off-frame or at the service point; never inside a tape)
pub enum MemoryKind { Device, Upload, Readback, DeviceVisible }
define_handle! { pub struct BufferId; }  define_handle! { pub struct TextureId; }
define_handle! { pub struct PipelineId; } define_handle! { pub struct AccelId; } define_handle! { pub struct HeapId; }
pub struct BindIndex(pub u32);  pub struct SamplerIndex(pub u32);
define_handle! { pub struct ViewId; }      // a view held by its owner; ViewId::index() -> BindIndex, what shaders index (`002-boucle-d-image` A10)
define_handle! { pub struct SamplerId; }   // a sampler held by its owner; SamplerId::index() -> SamplerIndex, what shaders index (`002-boucle-d-image` A10)
pub enum DeviceObject { Buffer(BufferId), Texture(TextureId), Heap(HeapId), View(ViewId), Sampler(SamplerId) }   // an object of a device, as destroy takes it; a view by its ViewId, a sampler by its SamplerId (`002-boucle-d-image` A10)
pub struct BufferDesc { pub bytes: u64, pub kind: MemoryKind, pub usage: BufferUsage, pub account: MemoryAccount, pub name: NameId }
pub struct TextureDesc { /* extent, format, mips, layers, samples, usage, transient: bool, account, name */ }
// `002-boucle-d-image` A10 line 204 (inserted 2026-12-01; validated by DEC-233): transient is the use TextureUsage::TRANSIENT, not a field of TextureDesc
pub struct Placement { pub heap: HeapId, pub offset: u64 }   // render-graph aliasing
pub enum ResourceState { Ready, AwaitingResidency }  // AwaitingResidency: Metal, own allocation, before the service point that commits it; Direct3D 12, evicted, before the service point that makes it resident again (P151); Vulkan and the reference backend: always Ready (`002-boucle-d-image` A2 line 11)
impl GpuDevice {
    pub fn create_buffer(&self, desc: &BufferDesc, at: Option<Placement>) -> Result<BufferId, GpuError>;  // placed: nameable at once; own allocation under Metal: nameable once buffer_state (texture_state) says Ready (after the next service point); a command naming it earlier is skipped and counted (gpu.not_resident_yet), a buffer view on it is refused (see create_view), and the next image is requested (ImageRequestHandle::request_all of `002-boucle-d-image` A2 line 11, `002-boucle-d-image` A3 line 5)
    pub fn create_texture(&self, desc: &TextureDesc, at: Option<Placement>) -> Result<TextureId, GpuError>;  // same residency rule as create_buffer; a view on it reserves its case, which holds the neutral texture until the service point
    pub fn create_view(&self, view: &ViewDesc) -> Result<ViewId, GpuError>;          // gpu.table_full when full; a buffer view on a buffer whose buffer_state is AwaitingResidency: GpuError::NotResidentYet (gpu.not_resident_yet), nothing taken; make the view again once buffer_state says Ready, an image later (`002-boucle-d-image` A8 line 9, its touch-ups line 18)
    pub fn create_sampler(&self, desc: &SamplerDesc) -> Result<SamplerId, GpuError>;   // the live sampler of an equal description, one more use taken; one destroy per use (§3.7)
    pub fn create_heap(&self, desc: &HeapDesc) -> Result<HeapId, GpuError>;
    pub fn buffer_state(&self, id: BufferId) -> ResourceState;    // one atomic read through DeviceBackend::is_ready (`002-boucle-d-image` A2 line 11)
    pub fn texture_state(&self, id: TextureId) -> ResourceState;  // same
    pub fn destroy(&self, object: DeviceObject) -> Result<(), GpuError>;   // gpu.stale_handle, gpu.already_retiring, gpu.retire_full; nothing marked on a refusal                  // any thread; retired after every queue passed (§3.12)
    pub fn create_pipeline(&self, desc: &PipelineDesc<'_>) -> PipelineId;                // Pending at once; built off-frame; desc holds SealedArtifact values only
pub struct VerifiedPackage { /* built only by the boundary (verify_package): the signed table whose Ed25519 signature it checked (key fixed at build: gpu.shader.trust_key), keyed by the BLAKE3 hash of the table bytes; per artifact: its hash and the capability bits it requires */ }
pub struct SealedArtifact<'p> { /* artifact bytes + &'p VerifiedPackage + its index in the table; at creation the boundary hashes the bytes against the table and compares the required capabilities with those enabled at open */ }
    pub fn pipeline_state(&self, id: PipelineId) -> PipelineState;                       // Pending | Ready | Failed { error }
    pub fn export_allocation(&self, buffer_or_texture: DeviceObject) -> Result<ExportableAllocation, GpuError>;
    pub fn import_allocation(&self, from: &ExportedHandle) -> Result<DeviceObject, GpuError>;
}
// memory settings and sizes (gpu-L2; `002-boucle-d-image` A10, lines 156, 170 (a), 180 and 195)
impl ObjectOptions { pub fn sizes(&self, profile: &CapabilityProfile) -> Result<ObjectSizes, GpuError>; }   // off the frame, once per opening; an empty setting takes its rule; last, a table the card bounds is brought down to the profile's limit and said (card_limited); gpu.setting_out_of_range for a value set outside its declaration
impl GpuDevice {
    pub fn set_dedicated_min_bytes(&self, value: Option<u64>, permille: u32) -> Result<(), GpuError>;   // takes effect at once; gpu.setting_out_of_range: nothing changed
    pub fn set_memory_settings(&self, settings: &GpuMemorySettings);   // both pressure thresholds together, from the next service point on
}

// tapes and recording (hot path: concrete types, no allocation, no destructor per command)
pub struct CommandTape { /* chunk ids; header: pass id, declared resources and accesses, timing labels */ }
pub struct PassRecorder<'t> { /* the tape being written; no upload chunk kept: each upload takes its exact bytes */ }
impl GpuDevice {
    pub fn begin_render(&self, pass: &RenderPassDesc<'_>, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError>;
    pub fn begin_compute(&self, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError>;
    pub fn begin_copy(&self, header: &PassHeader<'_>) -> Result<PassRecorder<'_>, GpuError>;
}
impl PassRecorder<'_> {
    pub fn cuts(&mut self, cuts: &[SyncCut]);
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), GpuError>;          // gpu.pipeline_not_ready
    pub fn push_data(&mut self, bytes: &[u8]) -> Result<(), GpuError>;                    // at most gpu.push_data_bytes; gpu.usage_mismatch off the main native queue
    pub fn upload(&mut self, bytes: usize, write: &mut dyn FnMut(&mut [MaybeUninit<u8>])) -> Result<BufferRange, GpuError>;           // gpu.upload_full; exactly bytes, at an offset the realization aligns on GpuLimits::upload_align_bytes
    // `002-boucle-d-image` A10 line 202 (inserted 2026-12-01; validated by DEC-233): write takes &mut UploadBytes<'_>, which writes initialized bytes only, so that the reference backend reads its ring without unsafe; same for take_upload_chunk and ObjectBackend::upload_write
    pub fn draw(&mut self, draw: &DrawArgs);
    pub fn draw_indirect(&mut self, batch: &IndirectBatch);   // level 1 everywhere (§3.15)
    pub fn draw_one_indirect(&mut self, args: BufferRange);   // `002-boucle-d-image` A62: one draw whose four words the GPU reads at args; no count; everywhere, no capability
    pub fn draw_mesh(&mut self, groups: [u32; 3]);  pub fn draw_mesh_indirect(&mut self, batch: &IndirectBatch);
    pub fn dispatch(&mut self, groups: [u32; 3]);   pub fn dispatch_indirect(&mut self, args: BufferRange);
    pub fn next_phase(&mut self) -> Result<(), GpuError>;     // tile phases of one render pass (§3.16)
    pub fn copy_buffer(&mut self, copy: &BufferCopy);  pub fn copy_texture(&mut self, copy: &TextureCopy);
    pub fn fill_buffer(&mut self, range: BufferRange, value: u32);   // `002-boucle-d-image` A10 line 206 (inserted 2026-12-01; validated by DEC-233): offset and bytes multiples of 4, COPY_DESTINATION; otherwise skipped and counted at encoding, as a faulty copy
    pub fn build_accel(&mut self, build: &AccelBuild);
    pub fn begin_timing(&mut self, label: TimingLabel);  pub fn end_timing(&mut self);
    pub fn read_back(&mut self, ring: &ReadbackRing, from: ReadSource) -> Result<ReadTicket, GpuError>;
    pub fn finish(self) -> Result<CommandTape, GpuError>;      // GpuError::TapeFull { dropped, chunks }: never half a pass; UsageMismatch: the tape names the upload ring without a region of it, or in an image off the main queue (demande 144)
}
impl CommandTape { pub fn keep(self) -> Result<KeptTape, GpuError>; }  // reused while unchanged (D16); refused if it writes a readback slot or if it names the upload ring (gpu.kept_tape_names_upload_ring); takes a part of the kept table by one atomic operation, none free: kept without a form (`002-boucle-d-image` A10 line 220, 2026-12-02); KeptTape::form is withdrawn
pub struct IndirectBatch { pub args: BufferRange, pub count: BufferRange, pub max_count: u32, pub stride: u32 }
pub enum SyncCut {
    Stages { before: StageMask, after: StageMask, before_access: AccessMask, after_access: AccessMask },
    Layout { texture: TextureId, range: SubresourceRange, from: Layout, to: Layout },
    Alias { before: Option<DeviceObject>, after: DeviceObject },
    Handoff { object: DeviceObject, from: QueueRole, to: QueueRole },
    Discard { texture: TextureId },
}

// submission (exclusive node of the image graph), watcher, readback
pub struct SubmitTask { /* ExclusiveTask of 005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md: encodes nothing, submits blocks in queue order */ }
pub struct NativeEncodeTask { /* FrameTask: whole tapes grouped into balanced blocks by word count over the applied frame worker count (Scheduler::worker_counts, at least 1); one native command buffer per block */ } // `002-boucle-d-image` A10 line 218 (draft 2026-12-02, DEC-233): W' = PlanInput::participants of its plan, at most gpu.pools.max_per_queue; the blocks of the image in a BlockOutput<ImageBlock>; no WorkerLocal; NativeEncodeTask::new(device: &Arc<GpuDevice>) and SubmitTask::new(device: &Arc<GpuDevice>) keep a Weak<GpuDevice>; what they change lives in GpuDevice's ImageWork (point (5))
pub struct HandleTable { /* concrete: generation check and native slot lookup, inlined; no virtual call per handle */ }
impl HandleTable { #[inline] pub fn resolve(&self, word: HandleWord) -> Resolved; }   // four loads and no fence: the word (acquire), the native slot (acquire), the device, the word again (`002-boucle-d-image` A10 line 172)   // Live(NativeSlot) | Stale | Retiring
// `002-boucle-d-image` A10 line 206 (inserted 2026-12-01; validated by DEC-233): HandleTable<'d> borrows its device's tables; GpuDevice::handles(&self) -> HandleTable<'_>; encode takes handles: &HandleTable<'_>
// `002-boucle-d-image` A10 line 202 (inserted 2026-12-01; validated by DEC-233): pub struct UploadBytes<'a> { /* the mapped memory of a realization, or, under the reference module only, the reference's own bytes */ }
// impl UploadBytes<'a> { pub fn mapped(bytes: &'a mut [MaybeUninit<u8>]) -> UploadBytes<'a>; pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool;
//                        pub fn write(&mut self, at: usize, bytes: &[u8]) -> Result<(), GpuError>; pub fn fill(&mut self, at: usize, count: usize, byte: u8) -> Result<(), GpuError>; }   // gpu.out_of_bounds, nothing written
pub struct Submission<'a> { pub role: QueueRole, pub tapes: &'a [TapeRef], pub waits: &'a [TimelinePoint] }   // `002-boucle-d-image` A10 line 218 point (5) (draft 2026-12-02; its validation is the conducting agent's, DEC-233): for an image, pub struct ImageTapes { /* tapes in submission order, a wait per pair of queue roles */ }, made by GpuDevice::new_image_tapes(&self) -> ImageTapes (off the frame);
// ImageTapes::push(&mut self, tape: ImageTape) -> Result<(), ImageTape>; ImageTapes::wait(&mut self, on: QueueRole, point: TimelinePoint); len, is_empty, drain(&mut self) -> std::vec::Drain<'_, ImageTape>; pub enum ImageTape { Recorded(CommandTape), Kept(KeptTape) }: the owned form of TapeRef
// GpuDevice::lend_image_tapes(&self, tapes: ImageTapes) -> Result<(), ImageTapes> (before NativeEncodeTask); GpuDevice::take_back_image_tapes(&self) -> Option<ImageTapes> (after SubmitTask); never wait, never allocate
pub struct ReadbackRing { /* cases of Readback memory, reserved at creation */ }
impl ReadbackRing { pub fn try_take(&self, ticket: ReadTicket) -> ReadOutcome<'_>; }  // Ready(MappedRead) | NotYet | Lost; never waits
// MappedRead derefs to &[u8]; made by the boundary only once the writing batch is complete; while it lives no batch writing the slot is submitted (§3.13)
// `002-boucle-d-image` A10 line 207 (inserted 2026-12-01; validated by DEC-233): ReadbackRing::try_take(&self, device: &GpuDevice, ticket: ReadTicket, read: &mut dyn FnMut(&[u8])) -> ReadOutcome;
//   Ready: read got the bytes of the slot once, the slot borrowed for the time of the call only (the boundary's MappedRead lives inside the realization's call) | NotYet | Lost; never waits
// ReadbackRing::abandon(&self, device: &GpuDevice, ticket: ReadTicket) -> Result<(), GpuError>; GpuDevice::create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadbackRing, GpuError>;
// GpuDevice::release_readback_ring(&self, ring: &ReadbackRing) -> Result<(), GpuError>; ReadTicket { ring, slot, bytes, row_bytes }: Copy; ReadSource { Buffer(BufferRange), Texture { from: TextureRegion, extent: [u32; 2] } }
//   `002-boucle-d-image` A10 line 231 (validated), carried in place 2026-12-03; the carrying written by the architect in draft, its validation falls to the conducting agent, DEC-233: release_readback_ring: given back now, or at a service point once no copy runs into it; every call that follows on it is refused
// `002-boucle-d-image` A10 line 212 (inserted 2026-12-01; validated by DEC-233): a submission outside an image; never waits; refused on frame workers and the conductor (gpu.background_in_frame)
// GpuDevice::submit_background(&self, role: QueueRole, tapes: &[&CommandTape], waits: &[TimelinePoint], region: Option<&mut BackgroundRegion<'_>>) -> Result<BackgroundSubmit, GpuError>;
//   pub enum BackgroundSubmit { Submitted(TimelinePoint), Queued(BackgroundTicket) }; BackgroundTicket: Copy; GpuDevice::background_state(&self, ticket: BackgroundTicket) -> Result<BackgroundState, GpuError>; BackgroundState { Pending, Submitted(TimelinePoint), Lost }
// GpuDevice::begin_background_region(&self) -> Result<BackgroundRegion<'_>, GpuError>;   // never waits: gpu.upload_region_busy; gpu.path_blocked when gpu.upload.background_regions is 0
//   BackgroundRegion<'d>: neither Copy nor Clone; pass_region(&self) -> PassRegion; dropped unsubmitted, its region opens again at the next service point
// UploadRing, what tells a form that waits for a larger ring from one at fault (2026-12-25, demande 381; the rule: `012-graphe-de-rendu` part 002):
//   UploadRing::has_refused(&self, region: u32) -> bool;   // the region refused a slice since its opening; one load
//   pub struct RingLook(..): Copy, Eq; UploadRing::look(&self) -> RingLook;   // what the service point last found as it looked for a larger ring; one load; whoever is refused keeps the look of its first refusal
//   UploadRing::makes_room(&self, region: u32, since: RingLook) -> bool;   // the refusal waits for a larger ring; false when nothing was refused, and once a service point looked after `since` and found none (budget, refusal of the card, largest region)
//   GpuDevice::upload_room(&self, region: u32) -> u64;   // the bytes left for the pushed data of the tapes, by the thread that gathers the image; GpuDevice::refuse_pushed(&self, region: u32, bytes: u64): counts those it has no room for, the ring grows for them
//   CommandTape::pushed_bytes(&self) -> u64;   // the bytes the pushed data of the tape take from the ring at its encoding
// GpuDevice::wait_service_point(&self, timeout: NanoDuration) -> Result<bool, GpuError>;   // tools only: gpu.wait_in_frame on frame workers and the conductor; false at the deadline, not a failure; `002-boucle-d-image` A10 line 233 (validated), carried in place 2026-12-03; the carrying written by the architect in draft, its validation falls to the conducting agent, DEC-233: its box full (gpu.wait.max_waiters places), refused gpu.table_full naming gpu.wait.max_waiters at once, counted; false means only that the deadline passed; a wait gives its place back as it ends, at its deadline too
// PassHeader<'_> gains region: PassRegion in place of the region index; its other fields stay (the declared resources and accesses, §3.9) (retouched after the third conformity reading, 2026-12-01); PassRegion: Copy; PassRegion::image(region: u32), PassRegion::without(), or BackgroundRegion::pass_region
// `002-boucle-d-image` A10 line 212, retouched after the third conformity reading (2026-12-01; validated by DEC-233): BackgroundState gains Refused(code); one image case per image in flight on each native queue (an image deposit never skips the image); GpuDevice::claim_image_cases(&self, region: u32) -> Result<(), GpuError>: called just before reserve_frame_pools; a case still taken: gpu.pool_exhausted { reservoir: image_case }, no growth
//   GpuDevice::after_queue_call(&self, role: QueueRole) -> Result<(), GpuError>;   // after a call that held the submission token outside this layer (XrFrameGate): rereads the deposits and drains; never waits; gpu.background_in_frame on frame workers
pub struct RangeBuffer { /* durable Device buffer cut in ranges (T-ANI-11) */ }
pub struct RangeId { /* the node, its offset, its bytes and its generation; Copy */ }
pub type SendSpan<'a> = dyn FnMut(u64, &[u8]) -> Result<u64, GpuError> + 'a;   // the bytes it took from the start of the span (`002-boucle-d-image` A10 line 165)
impl RangeBuffer { pub fn take_range(&mut self, bytes: u64, align: u64) -> Option<RangeId>; pub fn pending_bytes(&self) -> u64; pub fn destroy(&mut self, device: &GpuDevice) -> Result<(), GpuError>; }   // destroy: refused, the buffer stays whole, to destroy again; done, it is emptied at once, no allocation (`002-boucle-d-image` A10 line 173)   // pending_bytes: the bytes of the two spans of every listed node, the one leaving and the fresh one (they may overlap)
impl RangeBuffer { pub fn give_range(&mut self, range: RangeId) -> Result<(), GpuError>; }   // gpu.stale_handle for a range given back already: nothing changed
impl RangeBuffer { pub fn write(&mut self, range: RangeId, offset: u64, bytes: &[u8]) -> Result<(), GpuError>; }   // gpu.stale_handle; gpu.out_of_bounds
impl RangeBuffer { pub fn send(&mut self, send: &mut SendSpan<'_>) -> Result<(), GpuError>; }   // SendSpan<'a> = dyn FnMut(u64, &[u8]) -> Result<u64, GpuError> + 'a: the bytes it took from the start of the span; fewer than handed, the rest stays pending and the send stops; its zone put last only when it is the head of the send and took a byte (`002-boucle-d-image` A10 lines 186 and 187) (`002-boucle-d-image` A10 line 165)   // stops at the first refusal and returns it; the zones not sent, the refused one included, stay pending

// surfaces (policy: 011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md)
pub struct GpuSurface { /* owns its SurfaceTarget: the window cannot be dropped before the surface; Send, not Sync */ }
pub trait SurfaceWindow: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + Send + Sync {}
impl GpuDevice { pub fn create_surface(&self, target: SurfaceTarget, desc: &SurfaceDesc) -> Result<GpuSurface, GpuError>; }
pub enum SurfaceTarget { Window(Box<dyn SurfaceWindow>), Runtime(RuntimeImages), Offscreen }   // owned, off-frame
impl GpuSurface {
    pub fn formats(&self) -> &[SurfaceFormat];                 // formats, colour spaces, modes announced
    pub fn acquire(&mut self, timeout: NanoDuration) -> Result<Option<SurfaceImage>, GpuError>; // None: none free yet, counted; Metal: timeout ignored and said so (gpu.surface.list shows the acquisition bound as the layer's), the layer's own bound (one second, allowsNextDrawableTimeout set true at creation), the wait measured by two CACurrentMediaTime reads and counted by the bridge; with a link, never waits (`002-boucle-d-image` A5 line 8)
    pub fn present(&mut self, output: TextureId, image: SurfaceImage, compose: Option<&CommandTape>, target: Option<MonotonicInstant>) -> Result<PresentTicket, GpuError>; // ticket carries the engine frame number
    pub fn resize_layer(&mut self, extent: Extent2d, main: MainThreadToken) -> Result<(), GpuError>;   // Apple: main thread only; MainThreadToken (ours, !Send, !Sync, every platform): Some only on the main thread under Apple, always Some elsewhere; the bridge re-checks with objc2 itself
    pub fn presented_times(&self) -> &[PresentedTime];         // brought to the engine's monotonic clock; under Metal the bridge gives its ring in two parts, oldest first, and metal-L1 converts only the new times into this history, kept in one piece (each time written twice, in a buffer of twice the history, the window of the last ones read whole; `002-boucle-d-image` A6)
    pub fn counters(&self) -> SurfaceCounters;                 // missed acquisitions, dropped presents, lost
    pub fn display_link(&mut self, desc: &DisplayLinkDesc, sink: DisplayLinkSink, main: MainThreadToken)
        -> Result<DisplayLinkControl, GpuError>;               // Metal; gpu.path_blocked elsewhere; a second call ends the first link (`002-boucle-d-image` A3 line 1)
    pub fn link_update(&mut self) -> Option<LinkUpdate>;      // present thread: the newest update, popped from a one-place sink the delegate force-pushes into (the newest wins, the one before is let go and counted); its image is held for acquire; never waits (`002-boucle-d-image` A4 line 1; `002-boucle-d-image` A8 line 1); starts the turn: the presented times are read here, not again by acquire nor present (`002-boucle-d-image` A8 line 2)
    // display_link: refused by gpu.surface.target_time_with_link while a presentation at a time waits; present: an image whose size or format no longer matches is released, gpu.surface.image_stale (`002-boucle-d-image` A5 line 15)
    // SurfaceCounters: missed and expired acquisitions, dropped presents, lost, updates the link deposits (link_deposits), link images replaced (in the sink or held, one count, `002-boucle-d-image` A8 line 1), past target times, skipped and overwritten presentation times, delegate calls off the main thread (`002-boucle-d-image` A5 lines 13 and 15)
}   // present: while the surface has a live link, any target time or minimum duration is refused before the native call, gpu.surface.target_time_with_link (`002-boucle-d-image` A4 line 2)
pub struct DisplayLinkSink { pub wake: std::thread::Thread }  // the thread the delegate unparks after every update (deposited, or replacing the one before: `002-boucle-d-image` A8); Send + Sync; no code of the caller runs on the main thread
pub struct LinkUpdate { pub render_deadline: MonotonicInstant, pub target_display: MonotonicInstant }  // targetTimestamp and targetPresentationTimestamp, on the engine's monotonic clock: the bridge gives Core Animation seconds (f64), metal-L1 converts (`002-boucle-d-image` A5 line 11)
pub struct DisplayLinkDesc { pub latency_frames: u8, pub rate: FrameRateRange }   // latency 1 or 2 (APPLE_LINK_LATENCY_FRAMES, P155)
pub struct FrameRateRange { pub minimum_hz: f32, pub maximum_hz: f32, pub preferred_hz: Option<f32> }  // finite, positive, minimum <= preferred <= maximum
pub struct DisplayLinkControl { /* the link, not the surface: rank and generation of its entry in the bridge's main-thread table; Send + Sync by its fields, no mark */ }
impl DisplayLinkControl {                                      // main thread only; one message to the link per call, nothing per image
    pub fn set_paused(&self, paused: bool, main: MainThreadToken) -> Result<(), GpuError>;
    pub fn set_latency(&self, frames: u8, main: MainThreadToken) -> Result<(), GpuError>;            // gpu.surface.link_out_of_bounds
    pub fn set_rate_range(&self, range: FrameRateRange, main: MainThreadToken) -> Result<(), GpuError>;  // gpu.surface.link_out_of_bounds
}   // every call: gpu.not_main_thread off the main thread; gpu.surface.link_ended once its surface is destroyed or its link replaced

// diagnostics
pub struct PassMarkers { /* one ring per image in flight, written by the GPU at pass begin and end */ }
pub struct CrashReport { /* JSON-serialisable: device, driver, fault, last pass per queue, resources, timelines, settings */ }

// `002-boucle-d-image` A29 line 1 (carried by `002-boucle-d-image` A32): PassKinds, three bits (render, compute, copy), a type of the layer, never a bare u8 between crates; TapeShape keeps `serves` and `owes` (PassKinds) in place of ends_with_cut;
// one table of the kind of each command and each stage (tape/cut.rs, a match with no default arm); HeadCuts carries, by marked rank, the kinds of the `after` of its mark
// (ranks: [u32; QueueRole::COUNT + 1], afters: [PassKinds; QueueRole::COUNT + 1], len: u8; fn after_of(&self, rank: u32) -> Option<PassKinds>; two marks of one rank join; HeadCuts::AT_HEAD carries the three bits; a mark of the due cut is written for the sorts due only)
// backend contract (§3.23): trait objects at cold boundaries only
pub trait GpuBackend: Send {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError>;               // off-frame, may allocate; driver.os_version left 0, written by t3dd_gpu from the fact os.version (§3.6)
    fn open(&mut self, adapter: AdapterId, options: &DeviceOptions) -> Result<Box<dyn DeviceBackend>, GpuError>;
    fn as_any(&self) -> &dyn core::any::Any;                    // cold: read through GpuSystem::realization only (xr_adapter, `002-boucle-d-image` A7)
}
// DeviceOptions gains `runtime: Option<RuntimeConstraints>` (`002-boucle-d-image` A7): plain values read from the XR runtime by the
// module `xr` — instance and device extension names, API version bounds, imposed adapter — no type of OpenXR in t3dd_gpu
// WatchOptions (src/settings/watch.rs; `002-boucle-d-image` A10 line 221, 2026-12-02): what a realization reads at the opening for the parts that watch the card: gpu.readback.*, gpu.watch.*, gpu.device.*; close_wait_ms() -> Result<u32, GpuError>, the one wait of the closing (§9)
pub struct RuntimeConstraints { pub instance_extensions: Box<[NameId]>, pub device_extensions: Box<[NameId]>,
                                pub api_version: (u32, u32), pub adapter: Option<AdapterId> }
pub struct DeviceId(u64);   // boundary instance id: process-wide counter, new at every open (reopen included), never reused
pub struct NativeSlot { rank: u32, generation: u32, device: DeviceTag }   // fields private to the boundary; DeviceTag = low 32 bits of DeviceId, opens refused past u32::MAX
// NativeBatch, KeptBatch, EpochGuard, MappedRead, KeptObjects, SurfaceImage carry the DeviceId of the device that made them;
// every boundary call that receives one compares it first (one integer comparison) and refuses with gpu.wrong_device.
pub trait DeviceBackend: Send + Sync {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError>;  // views: the boundary writes the descriptor into the given case itself and records the link view -> resource
    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError>; // stale slot (wrong generation or device) or already retiring: refused, nothing marked
    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet>; // the proof is here: epochs, dependants, then null written (Released::Nulled) and a second wait (Released::Gone) (§3.12; `002-boucle-d-image` A10 line 191); from the second time of gpu-L2; until then `Result<(), NotYet>`
    fn service(&self) -> ServiceNote;                                        // once per service point: advances the epoch if the previous one is closed (§3.12 point 3)
//   `002-boucle-d-image` A25 line 4 and `002-boucle-d-image` A26 line 2 (carried by `002-boucle-d-image` A32): #[must_use] pub struct ServiceNote { pub growth_refused: Option<GrowthRefusal>, pub epochs_held: Option<EpochHold> } (Clone, Copy, Debug, Default, PartialEq, Eq);
//   GrowthRefusal { pub wanted: u32, pub error: GpuError }; EpochHold { pub epoch: u64, pub held: NanoDuration, pub open_batches: u64, pub open_background: u64 }; a growth of the image cases refused is returned once per number of parts wanted, tried again only when more parts are wanted or a native object was destroyed since; the layer counts it (encode.image_case_growth_refused), says it once, declares gpu.epoch.stall_ms and gpu.epoch.background_stall_ms and compares them with `held`
    fn encode(&self, block: &[&CommandTape], handles: &HandleTable<'_>, out: &mut NativeBatch) -> EncodeReport;  // one call per block; HandleTable<'_>: `002-boucle-d-image` A10 line 206, accorded in place (2026-12-01; validated by DEC-233) // `002-boucle-d-image` A10 line 218 (draft 2026-12-02; its validation is the conducting agent's, DEC-233): becomes fn encode(&self, block: &[&CommandTape], handles: &HandleTable<'_>, part: u32, out: &mut NativeBatch) -> EncodeReport; part: the rank of the part of the encoding node for an image batch (< W' <= gpu.pools.max_per_queue), 0 and unread for a background batch
    fn submit(&self, queue: NativeQueue, batches: &mut BatchList, waits: &[NativeWait]) -> Result<u64, GpuError>;  // drains the list (reused, reserved: no allocation): each batch moved out once; returns the value the boundary signals (next of that native queue); waits are taken here, never when a batch opens, each checked against the value already submitted on its queue (Metal 3: a wait-only command buffer committed just before, `002-boucle-d-image` A2 line 3)
//   `002-boucle-d-image` A10 line 220 (2026-12-02): pub struct KeptEntry { pub before: u32, pub slot: NativeSlot } (Clone, Copy); BatchList gains its kept entries, gpu.kept.max_tapes places reserved: pub fn kept(&self) -> &[KeptEntry]; pub(crate) fn push_kept(&mut self, kept: &KeptBatch) -> Result<(), GpuError> (full: gpu.table_full); submit runs batches and kept forms in their order, in one native call; drain and discard empty the entries too; discard of a kept entry closes its epoch token only, never touches the form nor its case (`002-boucle-d-image` A10 line 221, 2026-12-02)
    fn verify_kept(&self, queue: NativeQueue, kept: &KeptBatch) -> Result<(), KeptStale>;  // `002-boucle-d-image` A10 line 220 (2026-12-02): device, pending state, queue, then retirements (§3.10); no native call; opens the epoch token of the form, held until the submission that carries it is submitted or discarded
// NativeQueue: index into this device's native queues, checked against their count; NativeWait { queue, value }: value checked to be already
// submitted on that queue and within the device's timeline limit. Neither carries a DeviceId: an index from another device can only name
// one of this device's own queues and an already submitted value, which is a valid call (wrong waiting, never an invalid API call).
    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome;  // the watcher thread only
    fn cut_wait(&self);  // `002-boucle-d-image` A10 line 221 (2026-12-02): any thread, no wait, no allocation: the wait_any in progress returns WaitOutcome::Cut (a new variant) at once, and every later one: a cut is final, as the stop it follows; called by the stop of the module and the drop of the watch (§3.11)
    fn wake_wait(&self);  // `002-boucle-d-image` A10 line 228 (validated), carried in place 2026-12-03; the carrying written by the architect in draft, its validation falls to the conducting agent, DEC-233: any thread, no wait, no allocation: the wait_any in progress, or the next one, returns Woken once; never final; WaitOutcome gains Woken
    fn completed(&self, queue: NativeQueue) -> u64;
    fn read_fault(&self, out: &mut FaultInfo);                 // device fault, DRED, encoder status
    fn is_ready(&self, slot: NativeSlot) -> bool;              // residency of an object (Metal: the ready bit of its state word; Direct3D 12: not evicted; others: true) (`002-boucle-d-image` A2 line 11)
//   `002-boucle-d-image` A25 line 1 (carried by `002-boucle-d-image` A32): ResourceDesc gains Heap(&HeapDesc); footprint of a heap = Footprint { bytes: the size the API will make for desc.bytes, align: the step of that rounding, a power of two }; fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError>; (the size the API made, at least the one asked; off the image, after create); the layer counts the size made (HeapInfo::taken) and says a heap made past its footprint (heaps_past_footprint)
//   `002-boucle-d-image` A25 line 3: switch_upload_ring refuses with gpu.usage_mismatch the ring already in use (a ring left never serves again, and the one in use is never switched to), on every realization, the reference too
//   `002-boucle-d-image` A30 line 5 (b), `002-boucle-d-image` A31 line 1 (the fifteenth method of the contract of the realizations, a reading, no allocation, off the image): fn count_background_reserves(&self, queue: NativeQueue) -> ReserveCount; #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct ReserveCount { pub free: u32, pub places: u32 } (the reserves of the background pool of the main family, free and places, growth and presentation reserves included; exact at rest only; a queue with no background pool: 0 and 0); GpuDevice::count_service_points(&self) -> u64 and GpuDevice::count_background_reserves(&self) -> ReserveCount read them for tools and tests
    fn as_any(&self) -> &dyn core::any::Any;                    // cold, never on the path of an image; read through GpuDevice::realization only (`002-boucle-d-image` A7)
}

// t3dd_gpu_vulkan and t3dd_gpu_d3d12, Cargo feature `xr` only, enabled by t3dd_xr alone (`002-boucle-d-image` A7; §3.20 "la session d'un casque")
pub fn xr_adapter(system: &GpuSystem, instance: &openxr::Instance, system_id: openxr::SystemId) -> Result<AdapterId, GpuError>;
pub fn create_xr_session(device: &GpuDevice, instance: &openxr::Instance, system: openxr::SystemId, desc: &XrSessionDesc)
    -> Result<XrSessionParts, GpuError>;   // gpu.path_blocked { capability: "xr_session" } while the audit list of its card is not empty (§3.20 point 6), or for a device of another realization
pub struct XrSessionParts { pub session: XrSession, pub waiter: openxr::FrameWaiter, pub frames: XrFrameGate, pub surface: GpuSurface }
// XrSession: the session of the bridge's API, wrapped; no swapchain creation, no frame begin or end (P197).
// XrFrameGate: begin(), end(display_time, &[XrViewLayer], blend) under the submission token of the main queue; gpu.queue_busy if held.
// GpuSurface of SurfaceTarget::Runtime(RuntimeImages): RuntimeImages is made by a realization only.

// t3dd_gpu_metal, Cargo feature `xr` only, enabled by t3dd_xr alone (`002-boucle-d-image` A7 touch-ups; §3.20 point 7; visionOS, macOS 26)
pub fn compositor_adapter(system: &GpuSystem, renderer: &CompositorRenderer) -> Result<AdapterId, GpuError>;
pub fn create_compositor_session(device: &GpuDevice, renderer: CompositorRenderer, desc: &CompositorSessionDesc)
    -> Result<CompositorSessionParts, GpuError>;   // gpu.path_blocked { capability: "xr_session" } while P204 to P206 are not read
pub struct CompositorSessionParts { pub frames: CompositorFrameGate, pub surface: GpuSurface }
// CompositorRenderer: the layer renderer received from 011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md's shell, wrapped by the bridge (P204).
// CompositorFrameGate: next frame, update, submission, drawables; one thread at a time; plain predicted times and views out (P205).

// t3dd_offload (module `offload`)
pub struct GpuJob { pub label: TimingLabel, pub budget: NanoDuration, pub tape: KeptTape, pub result: JobResult }
pub trait OffloadSink: Send { fn submit_job(&mut self, job: GpuJob) -> Result<JobTicket, OffloadError>; }
```

`WakeHandle`, `FrameLoad` et `ImageRequestHandle` (`002-boucle-d-image` A13.91 ; ici, l'ancien texte `003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1` (archive),
ligne 5) viennent de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; `MemoryAccount`, `NameId`,
`NanoDuration`, `define_handle!` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `ExclusiveTask`, `FrameTask`,
`WorkerLocal` d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`. `GpuAdapterInfo` est rendu dans un `Vec` par le backend au
démarrage seulement (hors image), avec la liste de ses écrans sans plafond. `SurfaceWindow`
est réalisé par le type de fenêtre de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (§13.6). `HandleTable` est un type
concret de `t3dd_gpu`, que les réalisations reçoivent par référence : elles dépendent déjà de
`t3dd_gpu`, aucun générique public n'est nécessaire, et la résolution d'une poignée est une
lecture et une comparaison en ligne.

### Ce que la première image 3D attend de cette couche (G-R3 et G6)

Précision du 2026-12-21. **État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Elle ne retire aucune promesse. Deux lots : `gpu-besoins-du-rendu`
(G-R3) et `gpu-empreinte` (G6). G-R2 est déjà codée (`metal-pont-dessin`, `9db10a2fa` ; `metal-dessin`, `e124880a1`).

#### G-R3 : l'anneau d'envoi lu par un shader, une cible entière, l'image exportée

**G-R3.1** **Le manque, constaté dans le code le 2026-12-21.** (a) Un shader lit seulement `table[indice]`. Une vue
nomme un `BufferId` ou un `TextureId` (`ViewResource`, `crates/t3dd_gpu/src/binding/mod.rs`). L'anneau d'envoi n'a ni
l'un ni l'autre, et la réalisation Metal refuse une vue sur lui. Un bloc de l'image a donc une adresse
(`ImageBlockAddress`) qu'aucun shader ne peut lire. La caméra du rendu et les placements d'un pas passent par là.
(b) `TextureFormat` n'a aucun format entier. Le tampon de visibilité du rendu demande une cible entière de 32 bits.
(c) `gpu.texture.export` refuse les demi-flottants. Le critère de fin de `rendu-L1` exporte une couleur en demi-flottants.

**G-R3.2** **La surface.** Esquisse :

```rust
// t3dd_gpu
/// Where a shader reads bytes of the upload ring: a view of one region, and the offset in it.
pub struct UploadSpan { pub index: BindIndex, pub offset: u32 }
impl PassRecorder<'_> {
    /// The span of a range `upload` gave, in the region of the pass. Marks the tape as naming the ring.
    pub fn upload_span(&mut self, range: &BufferRange) -> Result<UploadSpan, GpuError>;
}
pub struct GpuLimits { /* … */ pub buffer_view_bytes: u64, pub buffer_view_align_bytes: u32 }
pub enum CreateRequest<'a> { /* … */ UploadView { ring: NativeSlot, offset: u64, bytes: u64, case: BindIndex } }
// t3dd_gpu_words
pub enum TextureFormat { /* … */ R32Uint }          // last, so that no written rank moves
impl TextureFormat { pub const fn is_integer(self) -> bool; }
// t3dd_render_graph
pub struct ImageBlockAddress { pub region: u32, pub offset: u64, pub shader: UploadSpan }
```

`region` et `offset` ne changent pas : le nœud du verrou réécrit par eux.

**G-R3.3** **Une vue par région, jamais une vue de tout l'anneau.** Vulkan garantit seulement 2^27 octets par vue de
tampon (`maxStorageBufferRange`), et un anneau peut dépasser 4 Gio. Une région tient dans une vue, et un décalage de
32 bits suffit. La taille d'une région est arrondie à `buffer_view_align_bytes` et bornée par `buffer_view_bytes`, à
l'ouverture et à chaque croissance. Une taille réduite est dite une fois au journal.

**G-R3.4** **Deux jeux de cases, pris à l'ouverture.** Chaque jeu a une case par région, celles du fond comprises. Le
jeu en service change quand l'anneau change de tampon. La couche n'écrit jamais une case que la carte peut lire :
l'autre jeu n'est écrit qu'après le rendu de l'ancien tampon et de ses vues. Au plus deux tampons vivent à la fois, la
règle actuelle. Ces cases sont prises dans `gpu.table.resource_slots` : 8 au défaut (3 images et 1 région de fond).
La table pleine refuse l'ouverture par `gpu.table_full`.

**G-R3.5** **La croissance se fait en deux points de service.** Point N : la couche fait le tampon neuf, sous le
budget. Point N+1 : le tampon est résident ; la couche écrit ses vues, puis change d'anneau, aucune région d'image
prise par son image (G-R3.19). Une vue refusée laisse l'ancien anneau en service (`upload.switch_refused`). À l'ouverture, les vues sont
écrites au premier point de service qui trouve l'anneau résident.

**G-R3.6** **Les erreurs de `upload_span`.** `gpu.not_resident_yet` avant les vues ; `gpu.usage_mismatch` pour une plage
hors de l'anneau ou une passe sans région ; `gpu.out_of_bounds` pour une plage d'une autre région. Rien n'est
enregistré. L'auteur de la passe rend l'erreur, et la passe est sautée et comptée.

**G-R3.7** **L'ordre et la sûreté.** Le processeur écrit avant la soumission ; la carte lit seulement. Une région ne se
rouvre qu'après le compteur de sa dernière soumission. Aucune coupure n'est due pour cette lecture. Une vue modifiable
de l'anneau reste refusée. Une bande qui prend un `UploadSpan` nomme l'anneau : elle ne se garde pas
(`gpu.kept_tape_names_upload_ring`). La racine d'image (G1 du graphe) lèvera cette limite ; elle reste demandée.

**G-R3.8** **Le coût par image.** Zéro allocation, zéro verrou, zéro attente. Un `UploadSpan` : une lecture atomique
(le jeu en service), une soustraction et trois comparaisons. Mémoire : deux descripteurs par région.

**G-R3.9** **Le format `R32Uint`.** Cible, lecture et écriture par un shader. Le mélange est refusé
(`gpu.invalid_description`), sur toute réalisation. Un effacement autre que zéro est refusé de même : la couleur
d'effacement est en `f32`, qui ne tient pas tout entier de 32 bits. Vulkan reçoit zéro par le membre `uint32`. Le
tampon de visibilité n'a pas besoin d'une autre valeur : la profondeur dit si un pixel est couvert.
`gpu.texture.export` le refuse : un PNG de 8 bits ne le tient pas.

**G-R3.10** **L'export d'une couleur en demi-flottants.** `gpu.texture.export` prend `Rgba16Float` : valeurs linéaires
bornées entre 0 et 1, puis fonction sRGB, 8 bits. La réponse gagne `clamped`, le nombre de texels bornés : l'image dit
ce qu'elle a perdu. Aucune tonalité : celle de l'écran est à la passe finale, exportée par `gpu.surface.export`.
**Précision** : `region` (facultatif) écrit une partie du niveau. Une vue est dessinée dans un coin de sa texture,
qui garde une marge : `render.view.get` dit la partie dessinée (`drawn_px`).

**G-R3.11** **Réglages, commandes, événements.** Aucun réglage neuf. `gpu.memory.status` gagne `upload.readable` (les
vues sont écrites) et `upload.view_bytes` (la borne lue). Aucun événement, aucun code neuf.

**G-R3.12** **Écartés.** (a) *Pousser une adresse de la carte* : une quatrième sorte de liaison, contre la convention à
trois liaisons. (b) *Copier chaque bloc dans un tampon de la carte* : une passe de copie et une coupure par image, contre
la promesse « aucune passe ne copie la caméra ». (c) *Récrire la même case à la croissance* : la carte peut la lire.
(d) *Ranger le tampon de visibilité dans `R32Float`* : un motif de bits « pas un nombre » peut être changé par la carte.

**G-R3.13** **État de l'art, vérifié sur internet le 2026-12-21.**

| Constat | Source | Ce que nous en faisons |
|---------|--------|------------------------|
| la plus petite borne garantie d'une vue de tampon est 2^27 octets, l'alignement va jusqu'à 256 | Khronos, *Required Limits*, https://docs.vulkan.org/refpages/latest/refpages/source/Required_Limits.html | une vue par région, deux limites lues |
| un shader peut lire un tampon d'envoi sans copie, plus lentement à travers le bus | AMD, https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/ | lecture directe pour de petits blocs |
| cacher cette latence par une copie avant l'emploi | NVIDIA, https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram | copie pour les gros envois d'une carte séparée (R2.12 du rendu) |
| processeur et carte partagent la mémoire sur les puces Apple | Apple, https://developer.apple.com/documentation/metal/choosing-a-resource-storage-mode-for-apple-gpus | aucune copie là où la mémoire est partagée, lu par `gpu.memory_unified` |
| une cible entière non signée s'efface par `uint32` | Khronos, https://docs.vulkan.org/refpages/latest/refpages/source/VkClearColorValue.html | zéro seulement |

Non vérifié mot à mot : la garantie de Vulkan sur l'ordre des écritures du processeur avant une soumission. Le lot Vulkan
relit la section « Host Write Ordering Guarantees ». Il y vérifie aussi la vidange d'une mémoire non cohérente.

**G-R3.14** **Les défauts.**

| # | Réponse | Vérification |
|---|---------|--------------|
| D2 | des passes de plusieurs workers prennent leur `UploadSpan` sans verrou | `a_shader_reads_what_the_ring_was_given` |
| D3, D15 | aucune attente ; la croissance se fait entre deux images | `a_ring_that_grows_keeps_what_the_images_in_flight_read` |
| D4 | zéro allocation à l'image | `reading_the_ring_allocates_nothing_once_warm` |
| D8 | aucune coupure inutile : la carte ne fait que lire | jeu de conformité sous le contrôle des accès |
| D16 | les vues sont écrites une fois par tampon, jamais par image | `a_ring_that_grows_keeps_what_the_images_in_flight_read` |

D1, D5, D6, D7, D9 à D14 : sans objet. Aucun `unsafe` neuf, aucune dépendance neuve. C-10 : une passe de copie et une
coupure de moins par image. C-11 : la caméra verrouillée au plus tard arrive telle quelle au shader.

**G-R3.15** **Le lot `gpu-besoins-du-rendu`.** **Dépend de** : `metal-dessin` (fusionné). Jamais ouvert en même temps
que `graphe-sortie` (`crates/t3dd_render_graph/src/nodes.rs`) : le second part de la fusion du premier. **Fichiers** :

- `crates/t3dd_gpu_words/src/memory.rs` ;
- `crates/t3dd_gpu/src/` : `memory/upload_ring.rs`, `binding/table.rs`, `backend/objects.rs`, `model/capability.rs`,
  `tape/recorder.rs`, `retire.rs`, `device.rs`, `lib.rs`, `pipeline/mod.rs`, `commands/read.rs`, `commands/memory.rs`,
  `reference/{memory,retire,execute,mod}.rs`, `conformance/{mod,copies,sealed}.rs`, et leurs essais ;
- `crates/t3dd_metal_bridge/src/{memory,device}.rs` (la plage d'une vue de tampon), `src/sealed_tests.rs`,
  `tests/shaders/{read_span,write_id}.slang` (neufs, pour les essais seulement) ;
- `crates/t3dd_gpu_metal/src/{memory,adapter}.rs`, `src/tests/{draw,sealed_tests}.rs` ;
- `crates/t3dd_render_graph/src/{record,nodes,nodes_tests}.rs` (le champ `shader`) ;
- `docs/help/en/gpu-and-display/{gpu,gpu-tapes,gpu-drawing}.md`, `docs/help/en/rendering/render-graph.md`.

**G-R3.16** **Les essais**, chacun vu rouge avec sa faute.

| Essai | Ce qu'il montre | Faute |
|-------|-----------------|-------|
| `a_shader_reads_what_the_ring_was_given` (scellé, carte) | un noyau recopie une tranche de l'anneau ; les octets relus sont ceux écrits, dans chaque région | le décalage compté depuis le début de l'anneau |
| `a_block_rewritten_before_the_submission_reaches_the_shader` (scellé, carte) | la valeur du verrou est lue, pas la première | la vue faite sur une copie du bloc |
| `a_ring_that_grows_keeps_what_the_images_in_flight_read` (carte) | une image en vol lit l'ancien tampon pendant la croissance | un seul jeu de cases |
| `a_ring_not_resident_is_not_read` | avant les vues : `gpu.not_resident_yet`, rien d'enregistré | la case neutre rendue |
| `a_region_never_passes_the_view_of_the_card` | borne de 2^27 dans le profil de référence : région réduite et dite | la borne non lue |
| `a_tape_that_reads_the_ring_is_not_kept` | `gpu.kept_tape_names_upload_ring` | la marque retirée |
| `reading_the_ring_allocates_nothing_once_warm` | zéro allocation | une liste faite à chaque lecture |
| `an_integer_target_holds_every_bit` (scellé, carte) | un entier au-dessus de 2^24 et un motif « pas un nombre » reviennent au bit près | le format fait en `R32Float` |
| `an_integer_target_refuses_a_blend_and_a_clear_past_zero` | deux refus nommés | le contrôle retiré |
| `a_half_float_image_is_exported_and_says_what_it_clamped` | le PNG et le compte | la fonction sRGB oubliée |

**G-R3.17** **Critère de fin** : ces essais ; les étapes `sealed-draw`, `gpu-metal` et `bridge-alloc` ;
`tools/check.sh --lot` ; le manuel ; relecture complète et conformité. Vulkan et Direct3D 12 réalisent
`UploadView`, les deux limites et le format à leur lot de dessin ; d'ici là, chaque essai s'y dit « non joué ».

**G-R3.18** **Précisions écrites par le lot, là où le texte est muet.**

- **La taille d'une région** est arrondie au plus petit multiple commun de `buffer_view_align_bytes` et de
  `upload_align_bytes` : la couche et la réalisation comptent alors les mêmes régions.
- **L'effacement d'une cible entière** est refusé à l'encodage, par `check_clear` (`backend/submit.rs`), une seule
  écriture pour toute réalisation. L'enregistrement ne lit pas le format d'une texture : il prendrait un verrou.
  La passe est sautée et comptée.
- **Le graphe de rendu.** Une image dont la tranche de blocs n'a pas encore de vue est perdue, comme celle dont la
  région n'est pas ouverte. `PassContext::image_block` prend `&mut self`. Un bloc refusé à une passe met la passe
  en faute, même si son code l'oublie.
- **`gpu.surface.export`** partage le chemin de `gpu.texture.export` : sa réponse gagne aussi `clamped`.
- **Le bloc récrit.** La fonction promise (`rewrite_before_submit`, §3.20 demande 7 (a), P166) n'est pas encore écrite.
  L'essai récrit donc le bloc pendant que sa tranche est prêtée. Ce lot ne l'ajoute pas : le tableau des lots la donne
  à `metal-pont-L2` pour Metal.
- **Un pipeline à cibles souples** (`TargetShape::Flexible`) ne dit pas ses formats : le refus du mélange (G-R3.9) ne
  peut pas les lire. Metal refuse aujourd'hui tout pipeline de rendu de cette forme. Le lot qui l'acceptera contrôle le
  mélange à l'encodage, sur le format des cibles de la passe.
- **L'alignement d'un `UploadSpan` sous Metal** est de 16 octets. Un shader n'y lit donc pas directement un vecteur de
  trois ou quatre valeurs de 64 bits, aligné sur 32.
- **Les fichiers en plus de G-R3.15**, chacun par nécessité : `crates/t3dd_gpu/src/{backend,backend/submit}.rs` et
  `crates/t3dd_gpu_metal/src/encode_draw.rs` (`check_clear`) ; `crates/t3dd_gpu/src/commands/surface.rs` (`clamped`) ;
  `crates/t3dd_metal_bridge/src/lib.rs` (la plage d'une vue) ; `crates/t3dd_gpu_kernels/src/kernel/tests.rs` (les deux
  limites) ; `crates/t3dd_shader/src/sealed_tests/{load,mod}.rs` (les deux shaders d'essai) ;
  `docs/help/en/gpu-and-display/gpu-readback.md`.

**G-R3.19** **Une région ouverte et inutilisée ne retient pas l'anneau** (précision du 2026-12-22, issue 103). Le
graphe de rendu ouvre d'avance toutes les régions libres (R1.12 du graphe). Une région ouverte retenait tout
changement : l'anneau ne grandissait jamais et `gpu.memory.trim` ne le réduisait jamais.

- **Deux états.** Une région d'image est ouverte, puis prise. La réservation de l'image (`claim_image_cases`) la marque
  par un échange atomique, sinon la première tranche ; les tranches suivantes paient une lecture. Une image tient ainsi
  l'anneau avant son encodage, où ses données poussées prennent leurs tranches. Seule une région prise retient le
  changement, jusqu'à son sceau.
- **Le changement.** Au point de service, la couche met de côté chaque région ouverte et inutilisée, par un échange
  atomique, puis change d'anneau. Elle rouvre ces régions dans le tampon neuf, au même point. Si une région est prise,
  la couche rouvre les autres dans l'ancien tampon et réessaie au point suivant.
- **La course.** La prise et la mise de côté échangent le même mot : une seule gagne. Une tranche prise reste donc dans
  le tampon servi jusqu'à la soumission de son image.
- **Le choix.** Une image qui réserve pendant la mise de côté est refusée en entier (`gpu.usage_mismatch`), avant tout
  enregistrement, sans attente. Le graphe perd alors cette image et la compte. Cela arrive au plus à un changement de
  tampon, jamais en régime établi.
- **L'image perdue avant sa soumission.** `GpuDevice::abandon_upload_region` rend sa région, scellée à son sceau
  d'avant. Le point de service lit alors ce qu'elle a refusé. Le graphe l'appelle quand il perd
  une image déjà réservée : ses blocs refusés, son plan interrompu, une passe en faute. Sans cela, un envoi refusé à chaque image
  tiendrait toutes les régions, et l'anneau ne grandirait jamais.
- **Une image arrêtée par une panique** rend aussi sa région (demande 111, 2026-12-22). Une région que la carte
  lit peut-être attend d'abord la preuve de sa fin (« Une panique d'un nœud de la carte », §3.10).
- **Écarté : n'ouvrir que la région de l'image suivante.** Cette région serait encore ouverte à chaque point de
  service, et un point de service manqué perdrait une image.

**G-R3.20** **Une image ouvre elle-même sa région** (précision du 2026-12-22, issue 162). Avant, seul le point de
service ouvrait une région d'image. Passé avant la fin de l'image d'avant, il la laissait fermée. L'image suivante
s'enregistrait quand même, la carte sautait ses commandes, et la fenêtre montrait du noir.

- **L'appel.** `GpuDevice::hold_image_region(region) -> bool`, sur le fil de l'image, juste après `claim_image_cases`.
  Il ouvre la région si la carte a atteint son sceau, puis la marque prise. Il n'attend pas et n'alloue pas.
- **Le refus.** `false` : la carte lit encore la région, sa fin n'est pas prouvée, le point de service l'ouvre ou
  l'anneau change à cet instant, ou la réalisation refuse de l'ouvrir. L'appel demande le service. L'appelant
  n'enregistre rien et perd l'image. Une région qui n'est pas d'une image rend `false` sans demander le service.
- **Une seule ouverture.** L'image et le point de service peuvent venir ensemble. Un échange atomique donne la région à
  un seul (état « en ouverture »). Sans lui, le second remettrait à zéro la position d'une région déjà écrite.
- **La course perdue.** Une image qui arrive pendant l'ouverture par le point de service est refusée. Le point de
  service lit donc d'abord la fin de la carte : il ne tient l'état que le temps d'ouvrir. L'image suivante passe.
- **Le changement d'anneau.** Il attend une région en ouverture. Il met de côté toute région qu'aucune image ne tient,
  ouverte, scellée ou jamais ouverte (G-R3.19 : seulement les ouvertes). Une image n'ouvre donc rien pendant le
  changement. Seules les régions ouvertes avant lui rouvrent aussitôt.
- **Écarté : attendre la carte** au début de l'image. Aucun fil n'attend la carte (T-LAT-6).

**G-R3.21** **Une bande gardée pousse ses données dans la région de l'image qui l'encode** (précision du 2026-12-22,
issue 162). L'en-tête d'une bande garde la région de l'image qui l'a enregistrée. Une image suivante qui encode encore
cette bande prenait sa tranche dans cette ancienne région. Avec deux images en vol, la carte la lit encore : les
commandes de la bande étaient sautées, une image sur deux. Avec une seule, la région était souvent rouverte : la tranche
passait, mais dans la région d'une autre image.

- **La règle.** Pendant l'encodage d'une image, `HandleTable` porte la région tenue par cette image.
  `take_pushed_slice` y prend les données poussées de toute bande d'image. Chaque réalisation l'obtient sans rien faire.
- **Inchangé.** Une bande d'un bail garde la région de son bail. Une bande sans région reste refusée.
- **La technique connue**, vérifiée le 2026-12-22 : un anneau d'envoi range les données par image et rend leur place quand
  la barrière de cette image est atteinte (<https://learn.microsoft.com/en-us/windows/win32/direct3d12/fence-based-resource-management>).
  L'anneau fait de même : une région par image, rendue par la fin prouvée sur la carte.
- **Écarté : récrire l'en-tête** de la bande à chaque emploi. La bande gardée est partagée et ne change plus.
- **La forme native.** Le §3.10 la promet à toute bande gardée, ses données poussées copiées une fois dans une plage
  durable. Cette promesse reste due : la copie manque encore (issue 214). D'ici là, la couche refuse la tranche d'une
  forme native (`HandleTable::of_native_form`), et une bande gardée qui pousse des données s'encode à chaque image. Sa
  tranche serait dans une région qui rouvre pour une autre image, alors que la forme part encore.

#### G6 : l'empreinte mémoire d'une ressource

**G6.1** **L'état, constaté dans le code le 2026-12-21.** La lecture existe dans chaque réalisation
(`ObjectBackend::footprint` : Metal et référence) et sert à la couche (`GpuDevice::place`, l'anneau d'envoi). Elle n'a
**aucune voie publique**. Le module du graphe de rendu répond donc `NoFootprints` : toute forme qui tient une ressource à
elle est refusée par `render_graph.memory_over_budget`. La profondeur du rendu en est une : `rendu-L1` serait refusé.

**G6.2** **La surface.** Esquisse :

```rust
// t3dd_gpu
impl GpuDevice {
    /// What `resource` takes placed in a heap: its bytes, and the alignment of its offset. Off the frame.
    pub fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError>;
}
// t3dd_render_graph: `Footprint` is the one of t3dd_gpu, its own copy removed
pub trait FootprintSource { fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError>; }
pub(crate) struct DeviceFootprints { access: ImageAccess, account: MemoryAccount, name: NameId }
```

**G6.3** **Qui l'appelle, et quand.** La compilation d'une forme, sur un worker de service, une fois par ressource de la
forme. Jamais dans une image. `RenderGraphs::post` fait une source par compilation, sur la porte de l'appareil **de la
sortie** (`OutputDesc::access`) : deux sorties sur deux cartes lisent chacune la leur. `RenderGraphs::new` reçoit la
fonction qui fait cette source, au lieu d'une source unique ; les essais y donnent la leur. `NoFootprints` disparaît.

**G6.4** **La porte n'est tenue que le temps d'une question.** Un appareil qui se ferme n'attend donc jamais une
compilation entière.

**G6.5** **Une seule écriture de la description.** La question et la création emploient la même fonction
(`texture_desc`, `buffer_desc` de `crates/t3dd_render_graph/src/graphs.rs`). Une description différente donnerait une
place trop petite, et deux ressources se recouvriraient.

**G6.6** **Les erreurs et les cas limites.**

| Cas | Réponse |
|-----|---------|
| porte fermée, appareil perdu | `RenderGraphError::DeviceEnded` ; la forme en place reste |
| description refusée (taille nulle, trop grande, format non pris) | code neuf `render_graph.footprint_refused`, avec la ressource et le code de la carte ; la forme en place reste |
| la somme dépasse le budget | `render_graph.memory_over_budget`, comme aujourd'hui, avec la vraie somme |
| Direct3D 12 rend `UINT64_MAX` pour une description fausse | sa réalisation le traduit en refus, jamais en taille |
| Vulkan : tampons et textures voisins dans un tas | sa réalisation relève l'alignement à `bufferImageGranularity` |
| ressource qui ne vit que dans la tuile (`TRANSIENT`) | hors de ce lot : le graphe n'en déclare pas encore (`graphe-tuiles`) |

**G6.7** **Coût, réglages, commandes.** Rien dans une image : zéro allocation, zéro verrou, zéro attente. Par
compilation, une question au pilote par ressource, sans créer d'objet. Aucun réglage neuf. `render_graph.status`
perd sa ligne « bloqué » sur les empreintes ; `arena_bytes` montre les vraies tailles. Aucun événement neuf.

**G6.8** **État de l'art, vérifié sur internet le 2026-12-21.** Chaque API donne cette taille sans créer la ressource :
Vulkan 1.3, `vkGetDeviceImageMemoryRequirements`
(https://docs.vulkan.org/refpages/latest/refpages/source/vkGetDeviceImageMemoryRequirements.html) ; Direct3D 12,
`GetResourceAllocationInfo`
(https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12device-getresourceallocationinfo(uint_uint_constd3d12_resource_desc)) ;
Metal, `heapTextureSizeAndAlign`
(https://developer.apple.com/documentation/metal/mtldevice/heaptexturesizeandalign(descriptor:)). Écartés : calculer la
taille nous-mêmes (faux dès qu'un pilote ajoute des données) ; créer une ressource d'essai puis la détruire (plus lent).

**G6.9** **Les défauts.** D3, D13 et D15 : la question se pose en fond, jamais dans l'image
(`a_form_with_a_transient_compiles_off_the_image`). D4 : rien à l'image. D14 : aucun `unsafe` neuf, aucune dépendance
neuve. D16 : une question par compilation, jamais par image. Les autres : sans objet. C-10 et C-11 : les transitoires
partagent leur mémoire, et la première image 3D devient possible.

**G6.10** **Le lot `gpu-empreinte`.** **Dépend de** : `graphe-L1`, `graphe-compilation-de-fond`, `metal-L1` (fusionnés).
Il part de la fusion de `graphe-sortie`, qui change `graphs.rs`. **Fichiers** : `crates/t3dd_gpu/src/memory/heap.rs`,
`crates/t3dd_gpu/src/conformance/{mod,residency}.rs` ; dans `crates/t3dd_render_graph/src/` : `compile/mod.rs`,
`compile/memory.rs`, `compile/tests.rs`, `compile_work.rs`, `graphs.rs`, `graphs_tests.rs`, `commands.rs`,
`commands_tests.rs`, `module.rs`, `error.rs`,
`lib.rs`, `test_kit.rs` ; `docs/help/en/rendering/render-graph.md`, `docs/help/en/gpu-and-display/gpu.md`.

**G6.11** **Les essais**, chacun vu rouge avec sa faute.

| Essai | Ce qu'il montre | Faute |
|-------|-----------------|-------|
| `the_footprint_is_what_the_realization_reads` | la voie publique rend la taille et l'alignement de la réalisation | l'alignement mis à 1 |
| `neighbours_placed_by_their_footprint_keep_their_bytes` (conformité, carte) | deux textures côte à côte dans un tas gardent chacune leur contenu | la seconde placée un alignement trop tôt |
| `a_form_with_a_transient_compiles_off_the_image` | une forme avec une profondeur transitoire entre en service | `NoFootprints` remis |
| `the_question_and_the_creation_say_the_same_resource` | description posée égale à description créée, pour chaque sorte | un usage oublié dans la question |
| `two_outputs_ask_their_own_device` | deux appareils aux tailles différentes : deux placements | la source de la première sortie partagée |
| `a_device_that_ends_refuses_the_form_by_its_name` | `DeviceEnded`, jamais « budget dépassé » | la porte fermée rendue en taille infinie |
| `a_refused_description_names_its_resource` | `render_graph.footprint_refused`, la ressource nommée | l'erreur avalée |

**G6.12** **Critère de fin** : ces essais ; `a_form_with_a_transient_compiles_off_the_image` joué aussi sur Metal ;
`tools/check.sh --lot` ; le manuel ; relecture complète et conformité.

**G6.13** **Précisions du lot `gpu-empreinte`** (2026-12-21).

1. **Une texture qu'aucun shader ne lit ni n'écrit n'a pas de vue.** Le graphe faisait une vue pour chaque texture.
   Metal refuse la vue d'une texture sans usage de shader (`crates/t3dd_metal_bridge/src/memory.rs`). Une profondeur
   seulement testée était donc refusée, même avec sa vraie taille. L'indice d'une telle texture est celui de la texture
   neutre, comme pour une importation courante. Aucun usage n'est ajouté à la description.
2. **La description est une seule fonction**, `CardDesc::of` (`graphs.rs`), pour la texture et pour le tampon. Elle tient
   la place de `texture_desc` et de `buffer_desc` (G6.5) : la question et la création l'appellent toutes les deux.
3. **Une question par ressource que la forme crée.** Une transitoire qu'aucune passe gardée ne touche n'est pas créée :
   elle n'est pas demandée et ne pèse rien. Les couches d'un historique ont une seule description : une question.
   Essai : `a_transient_of_a_culled_pass_is_not_asked` ; sa faute : chaque ressource demandée.
4. **La compilation nomme la ressource.** La source rend le code de la carte ; la compilation, qui connaît le nom, en
   fait `render_graph.footprint_refused`.
5. **La fonction qui fait les sources** a un type public, `FootprintsOf`. `RenderGraphs::new` la reçoit.
6. **Fichiers ajoutés à G6.10** : `crates/t3dd_render_graph/Cargo.toml` et `Cargo.lock` (`t3dd_gpu_metal`, dépendance
   des essais seulement, sur macOS, pour jouer l'essai de G6.12 sur la carte) ; un commentaire de
   `crates/t3dd_render_graph/src/bind.rs`.
7. **`two_outputs_ask_their_own_device`** donne une taille de page à chaque appareil par la fonction de l'essai : la
   référence rend la même empreinte sur tous ses appareils.
8. **`neighbours_placed_by_their_footprint_keep_their_bytes`** est un cas de la suite de conformité : la référence et
   chaque réalisation le jouent. Sa faute se voit sur la carte seulement : la référence garde chaque ressource dans des
   octets à elle.
9. **Une texture importée suit la règle du point 1** (demande 97), fixe ou une par image en vol. Ses usages sont ceux
   que ses passes déclarent, avec l'usage de sortie, comme pour une texture du graphe (`card_usages`). Sans lecture
   ni écriture par un shader : pas de vue, l'indice de la texture neutre. Écrite par un shader : une vue qui écrit. La
   règle est une seule fonction, `index_for_shaders` (`graphs.rs`). Une passe qui lit une texture créée sans usage de
   lecture reste refusée par la carte : la faute se voit, elle ne lit pas la texture neutre en silence. Une importation
   courante n'a jamais de vue : rien ne change pour elle. Essais : `an_import_no_shader_touches_has_no_view`, sur la
   référence et sur Metal. Fichiers : `compile/memory.rs`, `compile/form.rs`, `graphs.rs`, `graphs_tests.rs`.
10. **Un tampon importé suit la même règle** (demande 104), par la même fonction. Lu par un shader, ou déclaré comme
    sommets ou indices (un shader les lit) : une vue. Écrit par un shader : une vue qui écrit. Seulement copié, ou lu
    comme arguments indirects : pas de vue, l'indice du tampon neutre. Les usages d'un tampon se lisent dans les mots de
    ceux d'une texture (`Use::card_usage`). Essai : `an_imported_buffer_no_shader_touches_has_no_view`, sur la
    référence et sur Metal. Une passe qui demande quand même l'indice d'une ressource sans vue reçoit celui
    de l'objet neutre, et ce refus est compté (`tokens_refused`), comme un jeton étranger. Essai :
    `an_index_asked_without_a_use_of_the_shaders_is_counted`.
11. **La carte refuse toujours une importation fausse**, avec ou sans vue (`index_of_import`). Lue et écrite par des
    shaders : la vue qui écrit ne vérifie que l'écriture. Une vue qui lit est donc demandée aussi, puis rendue aussitôt.
    Sans vue : une ressource détruite est refusée avec le même code qu'une vue. Un tampon pas encore résident est
    accepté : la carte saute les commandes qui le nomment. Une passe écartée ne demande rien à une importation. Essais :
    `an_import_asks_nothing_for_a_culled_pass`,
    `an_import_gone_is_refused_without_a_view` et, sur Metal, `an_import_read_without_its_use_is_refused_on_metal`.
    Fichiers ajoutés : `declare.rs`, `bind.rs`, `record.rs`, et
    `docs/help/en/rendering/render-graph.md`.
