# gpu — amendement 16, suite 5
Index : [gpu.md](001-gpu-sommaire-et-validation.md) · [amendements](../../P2/010-gpu/README.md)

**Réponse du mainteneur au questionnaire (2026-12-03)**, sur le point 14 (h). Question : « On déplace « dessiner directement » au lot suivant ? », posée ainsi : la première fenêtre n'a besoin que de la copie ; « dessiner directement » (le chemin `compose` sous Metal) passerait à `metal-L2` ; rien n'est retiré, seulement déplacé. Réponse, ses mots exacts : « Le déplacer au lot suivant (Recommandé) ». Appliquée aux points 14 (h) et (i) et aux lignes 15 et 16 : `compose` sous Metal passe à `metal-L2` ; `metal-L1` n'attend plus `gpu-L4b` ; `metal-pont-surface` reste avant `metal-L1`, avec ce dont la copie a besoin seulement (le nombre d'images que `presentation-L1` pose, le mode, les réserves, la forme de la sortie) ; la part `compose` de la frontière passe à `metal-pont-image-cible`, avant `metal-L2` (M2 de la troisième conformité).

**Esquisse du §4, bloc « surfaces », qui remplace l'actuel à la validation** (amendement 16) :

```rust
// surfaces (policy: presentation.md); gpu-L4, src/surface/{mod,present,times,table}.rs
pub struct GpuSurface { /* Box<dyn SurfaceBackend>, then its SurfaceTarget (dropped after it); Arc<SurfaceTable>, its rank and generation there; Arc<SurfaceMarks>; its surface id and device mark; a BatchList of one place; Send, not Sync */ }
pub trait SurfaceWindow: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + Send + Sync {}   // no blanket impl: the window type of presentation.md implements it
pub enum SurfaceTarget { Window(Box<dyn SurfaceWindow>), Runtime(RuntimeImages), Offscreen }   // owned by the surface, lent to the realization
pub struct RuntimeImages(Box<dyn core::any::Any + Send + Sync>);   // made and read by a realization only
pub struct SurfaceDesc { pub name: NameId, pub extent: [u32; EXTENT_AXES], pub format: TextureFormat, pub color_space: SurfaceColorSpace,
                         pub extended_range: bool, pub opaque: bool, pub wants: FinalPath,
                         pub images: Option<NonZeroU32>, pub present_mode: Option<PresentMode> }   // None: the realization chooses; amendment 16 line 5
pub enum FinalPath { Compose, Copy, Direct }               // gpu.surface.final_copy chooses; wants only under auto
pub enum WindowKind { NoWindow, AppKit, UiKit, Win32, Xlib, Xcb, Wayland, AndroidNdk, Other }   // #[repr(u8)]; its byte in the surface's record
pub enum SurfaceColorSpace { Srgb, DisplayP3, ExtendedSrgb, ExtendedLinearSrgb, Pq, Hlg }
pub struct SurfaceFormat { pub format: TextureFormat, pub color_space: SurfaceColorSpace }
pub enum PresentMode { Fifo, FifoLatestReady, Mailbox, Immediate }
pub enum HdrMetadata { Hdr10 { min_nits: f32, max_nits: f32, optical_output_scale: f32, max_content_nits: Option<f32>, max_frame_average_nits: Option<f32> }, Hlg }
pub struct SurfaceImage { /* surface id, ChainImage, Arc<SurfaceMarks> (AtomicU64 words), armed; its TextureId (gpu-L4b; None on copy); dropped armed: held, given back by the next turn */ }
impl SurfaceImage { pub fn target(&self) -> Option<TextureId>; }   // gpu-L4b (amendment 16 line 15): the acquired image as a texture; None on copy
pub struct PresentTicket { pub frame: FrameIndex, pub point: TimelinePoint, pub target: TargetTime }
pub enum TargetTime { NotGiven, Kept, Ignored }
pub struct PresentedTime { pub frame: FrameIndex, pub at: Nanos, pub kind: PresentedKind }
pub enum PresentedKind { Displayed, Replaced, Estimated }
pub struct SurfaceCounters { pub missed_acquisitions: u64, pub expired_acquisitions: u64, pub last_acquire_wait: NanoDuration, pub rejected_presents: u64,
                             pub skipped_presents: u64, pub lost: u64, pub past_target_times: u64, pub link_replaced: u64, pub delegate_off_main: u64,
                             pub replaced_images: u64, pub overwritten_times: u64, pub estimated_times: u64, pub occluded: u64, pub fresh_images: u64 }
pub struct MainThreadToken { /* PhantomData<Rc<()>>: Copy, neither Send nor Sync */ }
impl MainThreadToken { pub fn new(device: &GpuDevice) -> Option<MainThreadToken>; }   // asks DeviceSurfaceBackend::on_main_thread
impl GpuDevice { pub fn create_surface(&self, target: SurfaceTarget, desc: &SurfaceDesc) -> Result<GpuSurface, GpuError>; }   // gpu.table_full (gpu.surface.max); gpu.invalid_description
impl GpuSurface {
    pub fn formats(&self) -> &[SurfaceFormat];  pub fn present_modes(&self) -> &[PresentMode];
    pub fn extent(&self) -> [u32; EXTENT_AXES];  pub fn path(&self) -> FinalPath;
    pub fn acquire(&mut self, device: &GpuDevice, timeout: NanoDuration) -> Result<Option<SurfaceImage>, GpuError>;   // gpu.wrong_device; gpu.wait_in_frame on a thread of the image; Metal: timeout ignored and said
    pub fn present(&mut self, device: &GpuDevice, frame: FrameIndex, output: TextureId, image: SurfaceImage,
                   compose: Option<&CommandTape>, target: Option<Nanos>) -> Result<PresentTicket, GpuError>;   // amendment 16 line 2
    pub fn configure(&mut self, device: &GpuDevice, desc: &SurfaceDesc) -> Result<(), GpuError>;   // gpu.wrong_device
    pub fn set_hdr_metadata(&mut self, metadata: &HdrMetadata) -> Result<(), GpuError>;
    pub fn recreate(&mut self, device: &GpuDevice, extent: [u32; EXTENT_AXES]) -> Result<(), GpuError>;   // gpu.wrong_device; Metal: the size resize_layer set
    pub fn resize_layer(&mut self, extent: [u32; EXTENT_AXES], main: MainThreadToken) -> Result<(), GpuError>;   // Apple; elsewhere does nothing
    pub fn wait_frame_latency(&mut self, timeout: NanoDuration) -> Result<bool, GpuError>;   // DXGI; gpu.path_blocked elsewhere
    pub fn set_present_mode(&mut self, mode: PresentMode) -> Result<(), GpuError>;   // among present_modes(); gpu.path_blocked where the API changes no mode
    pub fn presented_times(&self) -> &[PresentedTime];  pub fn counters(&self) -> SurfaceCounters;
    pub fn display_link(&mut self, desc: &DisplayLinkDesc, sink: DisplayLinkSink, main: MainThreadToken) -> Result<DisplayLinkControl, GpuError>;   // gpu.path_blocked off Metal
    pub fn link_update(&mut self) -> Option<LinkUpdate>;
}
pub struct LinkUpdate { pub render_deadline: Nanos, pub target_display: Nanos }
pub struct DisplayLinkControl { /* Box<dyn DisplayLinkBackend>: Send + Sync by the bound of the trait, no mark */ }
impl DisplayLinkControl {   // main thread only; the realization checks again
    pub fn set_paused(&self, paused: bool, main: MainThreadToken) -> Result<(), GpuError>;
    pub fn set_latency(&self, frames: u8, main: MainThreadToken) -> Result<(), GpuError>;
    pub fn set_rate_range(&self, range: FrameRateRange, main: MainThreadToken) -> Result<(), GpuError>;
}
// DisplayLinkDesc, FrameRateRange, DisplayLinkSink: unchanged

// backend contract, src/backend/surface.rs (gpu-L4): no default body (amendment 10 lines 2 and 35)
pub struct SurfaceMaking { pub history_images: NonZeroU32, pub clock: MonotonicClock, pub presented: PresentedTimes,
                           pub present_reserves: NonZeroU32 }   // the clock of the engine, from GpuSystem; reserves added to the main family
pub enum PresentedTimes { Keep, Estimate }                 // gpu.metal.presented_times; ignored off Metal
pub struct ChainImage { pub case: u32, pub generation: u32 }   // Copy; case < case_bound()
pub trait DeviceSurfaceBackend: Send + Sync {
    fn create_surface(&self, target: &SurfaceTarget, desc: &SurfaceDesc, path: FinalPath, making: SurfaceMaking) -> Result<Box<dyn SurfaceBackend>, GpuError>;
    fn on_main_thread(&self) -> bool;
}
pub trait SurfaceBackend: Send {   // `lent`: the target the surface keeps, lent to each call that may reach the native surface
    fn formats(&self) -> &[SurfaceFormat];  fn present_modes(&self) -> &[PresentMode];  fn extent(&self) -> [u32; EXTENT_AXES];
    fn window_kind(&self) -> WindowKind;  fn takes_acquire_timeout(&self) -> bool;  fn case_bound(&self) -> u32;
    fn acquire(&mut self, lent: &SurfaceTarget, timeout: NanoDuration) -> Result<Option<ChainImage>, GpuError>;   // a held image first
    fn abandon(&mut self, image: ChainImage);                                            // held; of a chain passed: retired
    fn present(&mut self, lent: &SurfaceTarget, batch: &mut NativeBatch, frame: FrameIndex, image: ChainImage, output: Option<NativeSlot>,   // Some on copy only
               target: Option<Nanos>) -> Result<TargetTime, GpuError>;                   // refused: held by the realization, but image_stale (let go) and a chain passed (retired)
    fn configure(&mut self, lent: &SurfaceTarget, desc: &SurfaceDesc, path: FinalPath) -> Result<(), GpuError>;
    fn set_hdr_metadata(&mut self, lent: &SurfaceTarget, metadata: &HdrMetadata) -> Result<(), GpuError>;
    fn recreate(&mut self, lent: &SurfaceTarget, extent: [u32; EXTENT_AXES]) -> Result<(), GpuError>;
    fn resize_layer(&mut self, lent: &SurfaceTarget, extent: [u32; EXTENT_AXES]) -> Result<(), GpuError>;
    fn presented_times(&self) -> &[PresentedTime];  fn counters(&self) -> SurfaceCounters;
    fn display_link(&mut self, lent: &SurfaceTarget, desc: &DisplayLinkDesc, sink: DisplayLinkSink) -> Result<Box<dyn DisplayLinkBackend>, GpuError>;
    fn link_update(&mut self) -> Option<LinkUpdate>;
    fn wait_frame_latency(&mut self, lent: &SurfaceTarget, timeout: NanoDuration) -> Result<bool, GpuError>;
    fn set_present_mode(&mut self, lent: &SurfaceTarget, mode: PresentMode) -> Result<(), GpuError>;
    fn image_slot(&mut self, image: ChainImage) -> Result<ImageSlot, GpuError>;   // gpu-L4b (amendment 16 line 15): a texture that comes back keeps its place
}
pub struct ImageSlot { pub place: u32, pub slot: NativeSlot, pub fresh: bool }   // gpu-L4b; place < case_bound(); fresh: inscribed now
pub trait DisplayLinkBackend: Send + Sync {
    fn set_paused(&self, paused: bool) -> Result<(), GpuError>;
    fn set_latency(&self, frames: u8) -> Result<(), GpuError>;
    fn set_rate_range(&self, range: FrameRateRange) -> Result<(), GpuError>;
}
```

