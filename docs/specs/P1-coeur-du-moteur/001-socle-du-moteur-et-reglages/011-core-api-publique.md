# core — 4. API publique
Index : [core.md](001-core-sommaire-et-validation.md)

## 4. API publique

Esquisses. Les génériques des API publiques se limitent aux **conteneurs** (`Pool<T>`,
`FrameBuffer<T>`, `RetainedVec<T>`, `FastMap<K, V>`, `SeededMap<K, V>`, `BoundedQueue<T>`, `SpscRing<T>`,
`SequencedRing<R>`, `InlineVec<T, N>`) et à l'allocation typée dans une arène : un conteneur
est générique par nature ; ils sont petits et leur coût de compilation se lit dans la
mesure « socle » (§12). C'est la justification que demande D14.

```rust
// t3dd_base (std, and quanta for the stopwatch of one thread: Q-D1)
pub struct RawHandle { /* index: u32, generation: NonZeroU32 */ }
impl RawHandle { pub fn write_text(self, out: &mut [u8; 21]) -> usize; pub fn parse(text: &str) -> Result<Self, BaseError>; }
#[macro_export] macro_rules! define_handle { ($vis:vis struct $name:ident;) => { /* newtype over RawHandle */ } }
pub struct StableId(u128);
impl StableId { pub fn write_text(self, out: &mut [u8; 33]); pub fn parse(text: &str) -> Result<Self, BaseError>; pub fn is_derived(self) -> bool; }
pub struct SessionSeed(pub u64);
impl SessionSeed {                                                     // its text form, 16 hexadecimal digits
    pub fn write_text(self, out: &mut [u8; SESSION_SEED_TEXT_BYTES]);
    pub fn parse(text: &str) -> Result<Self, BaseError>;               // refuses a seed whose high bit is set: `base.session_seed_not_drawn`
}
pub const SESSION_SEED_TEXT_BYTES: usize = 16;
pub struct IdSource { /* seed, next: plain values */ }
impl IdSource {
    pub const fn new(seed: SessionSeed, next: u64) -> Result<Self, BaseError>; // refuses a seed that is not drawn (high bit set), `base.session_seed_not_drawn`
    pub fn next(&mut self) -> StableId;
    pub fn split(&mut self, count: u64) -> IdSource;                  // disjoint range, deterministic
    pub fn state(&self) -> (SessionSeed, u64);                        // saved with a session or a script
}
pub struct SessionCounter { /* single owner, no atomics */ }
pub struct Nanos(pub u64);  pub struct NanoDuration(pub u64);
pub struct FrameIndex(pub u64);  pub struct TickIndex(pub u64);
pub struct TrackId(u16);                                               // meaning and allocation: 002-boucle-d-image/001-frame-sommaire-et-validation.md
pub struct UtcTime(pub i64);                                           // audit only, never for ordering, never in a frame
pub struct UtcClock;  impl UtcClock { pub fn now() -> UtcTime; }
// second pass, DEC-181 (§3.13)
pub struct Rate { num: u32, den: NonZeroU32 }                          // always reduced; "120" or "24000/1001"
impl Rate {
    pub fn new(num: u32, den: u32) -> Result<Self, BaseError>;         // reduces; zero and a period under 1 ns refused
    pub const fn whole(hz: u32) -> Self;                               // den = 1: the integer path, unchanged cost; hz above 1e9 fails a const assertion
    pub fn instant_ns(self, index: u64) -> u128;                       // floor(index * 1e9 * den / num), exact
    pub fn index_at_ns(self, ns: u64) -> u64;                          // last image starting at or before ns: floor(((ns + 1) * num - 1) / (1e9 * den))
    pub fn write_text(self, out: &mut [u8; 21]) -> usize; pub fn parse(text: &str) -> Result<Self, BaseError>; // decimals refused, hint given
}
pub struct RationalTime { pub value: i64, pub rate: Rate }               // compared across rates exactly (i128 cross product)
pub enum Rounding { Floor, Nearest, Ceil }
impl RationalTime { pub fn rescale(self, to: Rate, rounding: Rounding) -> RationalTime; pub fn to_ns_floor(self) -> i128; }
pub struct TimecodeFormat { pub rate: Rate, pub drop_frame: bool }      // drop_frame only at 30000/1001 and 60000/1001
pub struct Timecode { pub hours: u8, pub minutes: u8, pub seconds: u8, pub frames: u16 }
impl Timecode {
    pub fn from_index(index: u64, format: TimecodeFormat) -> Result<(Timecode, u32 /* days */), BaseError>;
    pub fn to_index(self, format: TimecodeFormat) -> Result<u64, BaseError>;   // skipped numbers refused
    pub fn check_text_form(self) -> Result<(), BaseError>;   // its text reads back, as `parse` reads it
}
pub enum TimeScale { Utc, Tai }
pub enum WallSource { System, Ptp, Timecode, Given }
pub struct WallTime { pub since_unix_ns: i64, pub scale: TimeScale, pub source: WallSource, pub uncertainty_ns: u32, pub at: Nanos }
pub struct WallClock;  impl WallClock { pub fn sample(clock: &MonotonicClock) -> WallTime; }   // never in a frame
impl WallTime { pub fn utc(self) -> Option<UtcTime>; }
pub enum ColorSpace { Srgb, LinearSrgb, DisplayP3, LinearDisplayP3, Rec2020Linear, Rec2100Pq, Rec2100Hlg, AcesCg, Aces20651, CieXyzD65, Named(NameKey) } // labels, no math
// third pass (DEC-209, §3.16 point 7): editor extensions
pub struct ExtensionApiVersion { pub major: u16, pub minor: u16 }
pub struct ExtensionApiRange { /* privé : bâtie par new ou parse, jamais vide */ }   // avec min() et max_exclusive() ; text: `1.4..2.0`
pub enum ExtensionTrust { TrustedRust, IsolatedWasm }                  // rights of an isolated one: 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md access levels per effect class
pub struct AssetId(u128);  impl AssetId { pub fn write_text(self, out: &mut [u8; 32]); pub fn parse(text: &str) -> Result<Self, BaseError>; }   // re-exported by t3dd_ecs::identity
pub enum PhotometricUnit { LuminousFlux /* lm */, LuminousIntensity /* cd */, Illuminance /* lx */, Luminance /* nit */, Exposure /* ev100 */ }
pub struct NameKey { len: u8, bytes: [u8; 31] }   // 32 bytes; [a-z][a-z0-9_]*, 1..=31 bytes; refused otherwise (base.name_key_invalid)
impl NameKey { pub fn new(text: &str) -> Result<Self, BaseError>; pub fn as_str(&self) -> &str; }
// (DEC-228, §3.3): two clocks
pub struct MonotonicClock { origin: std::time::Instant }               // Copy, Send, Sync; quanta's page clock under cfg(all(wasm32, target_os = "unknown")) only (§3.16 point 8)
impl MonotonicClock { pub fn start() -> Self; pub fn now(&self) -> Nanos; }   // Nanos since `origin`; never lower than a reading published earlier by any thread; ~17 ns
pub struct ThreadStopwatch { started: quanta::Instant, _one_thread: PhantomData<Rc<()>> }   // neither Send nor Sync: its readings never meet another thread's
impl ThreadStopwatch {
    pub fn calibrate();                                                // quanta's one calibration per process; a task of service of the facade (§3.3), never in a frame
    pub fn calibrated() -> bool;                                       // the counter is calibrated: the next stopwatches read it
    pub fn start() -> Self;                                            // one counter reading, ~1.3 ns
    pub fn elapsed(&self) -> NanoDuration;                             // since `start` or the last `lap`; saturates at zero; never an instant
    pub fn lap(&mut self) -> NanoDuration;                             // `elapsed`, then restarts from this same reading
}
pub struct ErrorCode(&'static str);                                    // snake_case, domain-prefixed
#[macro_export] macro_rules! error_code { ($name:ident = $text:literal) => { /* static ErrorCode */ } }
impl CodeList { pub fn number_of(&self, code: ErrorCode) -> u64; }      // in an event: rank + 1; 0: a code of another list
pub fn say(line: fmt::Arguments<'_>);                                  // `say!`: standard output; never waits once held; a closed stream loses the line
pub fn say_error(line: fmt::Arguments<'_>);                            // `say_error!`: stream of errors; never waits once held
pub fn hold_errors() -> Option<(HeldStream, StreamWriter)>;            // once in a program: HeldStream::close(most), StreamWriter::run()
pub fn hold_output() -> Option<(HeldStream, StreamWriter)>;            // the same for the standard output, with a thread of its own
pub fn settle_lines(most: Duration);                                   // before an end by force: waits for the lines of both
pub trait HasErrorCode: Copy { fn code(&self) -> ErrorCode; }        // hot-path errors: no allocation
// (§3.3): encoded arguments, messages, the engine error, the field path
pub struct EncodedArgs { kinds: u64, slots: [u8; 96] }                 // 104 bytes, 12 slots of 8 bytes, a 4-bit kind per slot; the log's
pub struct MessageArgs { kinds: u32, slots: [u8; 48] }                 // 52 bytes, 6 slots; an error's
pub enum ArgKind { Empty, Unsigned, Signed, Float, Bool, Handle, Name, Wide, Duration, Instant, Tick, Text, Continuation, StableId, Float32 } // StableId (13), Float32 (14); Wide is written as an AssetId
pub struct ArgWriter<'a> { /* over the kinds and slots of either buffer; never allocates */ }
impl ArgWriter<'_> {
    pub fn unsigned(&mut self, v: u64); pub fn signed(&mut self, v: i64); pub fn float(&mut self, v: f64);
    pub fn bool(&mut self, v: bool); pub fn handle(&mut self, v: RawHandle); pub fn name(&mut self, raw: u32);
    pub fn wide(&mut self, v: u128); pub fn duration(&mut self, v: NanoDuration); pub fn instant(&mut self, v: Nanos);
    pub fn tick(&mut self, v: TickIndex);
    pub fn float32(&mut self, v: f32); pub fn stable_id(&mut self, v: StableId);
    pub fn text(&mut self, v: &str);                                   // copied; cut at a char boundary, marked truncated; leaves a slot to each value after it
    pub fn write_all(&mut self, values: &[&dyn EncodeArg]);            // the one writer of a message's values; a value encoded as zero or several is dropped; after a dropped value nothing is written
}
pub trait EncodeArg {                                                  // implemented by each crate for its own types
    fn encode(&self, out: &mut ArgWriter<'_>);                         // exactly one value per call
    fn slots(&self) -> usize { … }                                     // Par défaut, la valeur est encodée à part et ses places sont comptées. Un type qui enveloppe un identifiant n'a rien à dire.
}
pub struct ArgsView<'a> { /* kinds + slots, read-only, no reference inside */ }
pub enum ArgValue<'a> { Unsigned(u64), Signed(i64), Float(f64), Bool(bool), Handle(RawHandle), Name(u32), Wide(u128),
                        Duration(NanoDuration), Instant(Nanos), Tick(TickIndex), Text { text: &'a str, truncated: bool } }
impl<'a> ArgsView<'a> { pub fn values(&self) -> impl Iterator<Item = ArgValue<'a>>; }
pub trait NameLookup { fn name_text(&self, raw: u32) -> Option<&str>; }          // given by the surface (t3dd_collections behind it)
pub fn write_formatted(template: &str, names: &[&str], args: ArgsView<'_>, lookup: &dyn NameLookup,
                       out: &mut dyn core::fmt::Write) -> core::fmt::Result;     // `{}` positional (log) or `{name}` (messages)
pub struct MessageTemplate {                                            // a `static`, made by `message!`
    pub text: &'static str, pub names: &'static [&'static str],         // names checked against `text` by a const assertion
    pub hint: Option<&'static str>, pub hint_command: Option<&'static str>,
}
#[macro_export] macro_rules! message { ($text:literal $(, $name:ident = $value:expr)* $(; hint = $hint:literal)? $(; hint_command = $cmd:literal)?) => { /* ErrorMessage::Encoded */ } }
pub enum ErrorMessage {
    Encoded { template: &'static MessageTemplate, args: MessageArgs }, // no allocation: anywhere, the frame included
    Built(Box<BuiltMessage>),                                          // off the frame only: a text already made
}
pub struct BuiltMessage { pub template: &'static MessageTemplate, pub text: String,
                          pub details: Vec<(&'static str, BuiltDetail)> }   // e.g. the near names of an unknown command
pub enum BuiltDetail { Unsigned(u64), Signed(i64), Float(f64), Bool(bool), Text(String), Texts(Vec<String>) }
pub struct EngineError { pub code: ErrorCode, pub message: ErrorMessage, pub field: FieldPath, pub retryable: bool }
// size_of::<EngineError>() <= 120 (clippy's large-error threshold is 128): test engine_error_fits_under_the_large_error_threshold
// details = the named values of the message (or BuiltMessage::details); hint, hint_command = those of its template
pub const FIELD_PATH_BYTES: usize = 31;                                 // structural invariant (rule 4): the size of a type
pub struct FieldPath { len_and_truncated: u8, bytes: [u8; FIELD_PATH_BYTES] }   // 32 bytes; ranks as variable-length integers
impl FieldPath {
    pub const EMPTY: Self;                                              // no field: the value as a whole
    pub fn push(&mut self, rank: u32) -> Result<(), FieldPathFull>;    // at least 6 ranks of any size, up to 31 under 128
    pub fn pop(&mut self) -> Option<u32>; pub fn steps(&self) -> impl Iterator<Item = u32> + '_;
    pub fn is_truncated(&self) -> bool; pub fn write_ranks(&self, out: &mut dyn core::fmt::Write) -> core::fmt::Result;   // `#2/0/5`
}                                                                       // meaning of each rank: t3dd_reflect (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.14), which re-exports it
pub enum TransferCurve { Linear, Srgb, Pq, Hlg }                        // the only name of the curves; maths in t3dd_math::color::TransferMath

// t3dd_math (no library type in any public signature)
#[repr(C)] pub struct Vec3 { pub x: f32, pub y: f32, pub z: f32 }      // stored form: components, documents
#[repr(C)] pub struct Quat { pub x: f32, pub y: f32, pub z: f32, pub w: f32 }
#[repr(transparent)] pub struct Vec3A(/* private: the library's aligned vector */);   // operation form
#[repr(transparent)] pub struct Affine(/* private */);
impl Vec3 { pub fn to_aligned(self) -> Vec3A; }                         // #[inline]
impl Vec3A { pub fn dot(self, other: Self) -> f32; pub fn store(self) -> Vec3; /* grows on demand */ }
pub struct WorldPosition(/* private: f64 x3 */);
impl WorldPosition {
    pub fn from_array(xyz: [f64; 3]) -> Self;  pub fn to_array(self) -> [f64; 3];   // reflection, scene (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md)
    pub fn relative_to(self, origin: WorldPosition) -> Vec3;
    pub fn offset_rotated(self, rotation: Quat, local: Vec3) -> WorldPosition;      // propagation, in f64 (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md)
}
impl Vec3 { pub fn from_array(v: [f32; 3]) -> Self; pub fn to_array(self) -> [f32; 3]; }   // public fields too
impl Quat { pub fn from_array(v: [f32; 4]) -> Self; pub fn to_array(self) -> [f32; 4]; }
#[repr(C)] pub struct Mat3 { pub x_axis: Vec3, pub y_axis: Vec3, pub z_axis: Vec3 }   // f32: rotation, scale and shear (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md)
impl Mat3 { pub fn from_cols_array(m: [f32; 9]) -> Self; pub fn to_cols_array(self) -> [f32; 9]; }
impl WorldPosition { pub fn offset_linear(self, linear: Mat3, local: Vec3) -> WorldPosition; }   // affine placement, sum in f64
// third pass (T-MON-2): CPU-side matrices in double, one reduction to f32 (§3.16, point 1)
pub struct WorldAffine { /* private: f64 3x3 linear part + WorldPosition origin */ }
impl WorldAffine { pub fn from_parts(linear: [f64; 9], origin: WorldPosition) -> Self; pub fn then(&self, next: &WorldAffine) -> WorldAffine; }
pub fn camera_relative(world: &WorldAffine, camera: WorldPosition) -> Affine;   // the only exit from f64 world space to f32
// third pass (T-ECS-6, T-MON-7, T-EFX-25): the one counter-based generator (§3.16, point 2)
pub mod draw {
    pub fn block(key: u64, counter: u128) -> [u32; 4];                  // Philox 4x32, 10 rounds: integer ops only, same bits everywhere
    pub fn word(key: u64, stream: u64, index: u64) -> u64;               // block(key, (stream << 64) | index), two words
    pub fn unit_f32(bits: u32) -> f32;  pub fn unit_f64(bits: u64) -> f64;   // exact: top 24 / 53 bits to [0, 1)
    pub fn child_key(parent: u64, index: u64) -> u64;                    // T-EFX-25; mixed by one Philox block, no overlap
    pub fn key_from_seed(seed: u128) -> u64;                             // block(seed >> 64, seed & lo) words 0..2: once per world, never stored
}
pub struct Aabb { pub min: Vec3, pub max: Vec3 }  pub struct Sphere;  pub struct Ray;  pub struct Plane;  pub struct Frustum;
pub mod lanes { pub fn transform_points(m: &Affine, points: &[Vec3], out: &mut [Vec3]); /* one entry per hot loop family */ }
pub mod projection { pub fn perspective_infinite_reverse(fov_y: f32, aspect: f32, near: f32) -> Mat4; }   // right-handed, y up, looking to -z, depth 1 (near) to 0 (infinity), §3.11.2. Hors de son domaine, la matrice est nulle.
pub mod color {                                                         // the name is t3dd_base's
    pub use t3dd_base::TransferCurve;
    pub trait TransferMath { fn encode(self, linear: f32) -> f32; fn decode(self, encoded: f32) -> f32; }   // implemented for TransferCurve
}
// under the option `deterministic`: transcendental functions through the `libm` crate (glam's `libm` option, and direct calls)
// no `exact` module: bit-equality with the web engine is handled at export (§3.11.4)

// t3dd_alloc
#[macro_export] macro_rules! install_engine_allocator { ($choice:ident) => { /* auto | mimalloc | mimalloc_v2 | system: #[global_allocator] static …; auto: cfg(target_os); and const ENGINE_ALLOCATOR: the choice */ } }
pub fn say_installed_choice(choice: AllocatorChoice);                  // the program says ENGINE_ALLOCATOR, once (EngineBuilder::allocator)
pub fn installed_choice() -> AllocatorChoice;                          // what it said, `system` for a program without the line
// second pass, DEC-153: install_engine_allocator!(auto | mimalloc | mimalloc_v2 | system): the generated module list passes
// the project's `memory.allocator` choice for the target; `auto` expands to a cfg(target_os) choice:
// the system allocator on iOS, iPadOS and Android, mimalloc elsewhere (§6.7);
// mimalloc_v2 (DEC-223, point C-M3): the same crate with its `v2` option, through the option
// `mimalloc-v2` of t3dd_alloc that the generated list turns on; one allocator per process
pub struct DirectBuffer<T: bytemuck::Pod> { /* memmap2::MmapMut, anonymous; returned to the system on drop or trim (§6.7) */ }
impl<T: bytemuck::Pod> DirectBuffer<T> { pub fn new(account: MemoryAccount, len: usize) -> std::io::Result<Self>; pub fn as_mut_slice(&mut self) -> &mut [T]; }
pub struct MemoryAccount(u16);                                         // a declared memory tag
pub struct TaskScratch<'t> { /* a borrow of the arena of the worker running the task */ }
impl<'t> TaskScratch<'t> {
    pub fn alloc<T>(&self, value: T) -> &'t mut T;                    // valid for the task only
    pub fn alloc_slice_fill_copy<T: Copy>(&self, len: usize, value: T) -> &'t mut [T];
    pub fn vec<T>(&self) -> ScratchVec<'t, T>;
}
pub struct WorkerArena { /* owned by a worker loop: bumpalo::Bump + its tag and high-water mark */ }
impl WorkerArena {
    pub fn new(account: MemoryAccount, initial_bytes: usize) -> Self;
    pub fn lend(&self) -> TaskScratch<'_>;
    pub fn end_stage(&mut self, trim: Option<TrimScope>) -> ArenaStageReport;   // reset, &mut: no borrow alive
}
pub struct FrameBuffer<T> { /* Vec<T>, capacity kept */ }
impl<T> FrameBuffer<T> {
    pub fn new(account: MemoryAccount, reserved: usize) -> Self;
    pub fn push(&mut self, value: T);                                 // grows only past the high-water mark
    pub fn recycle(&mut self);                                        // len = 0, capacity kept: the only "empty"
    pub fn release_capacity(&mut self, keep: usize) -> usize;         // called by a module's `trim` step only
}
pub type RetainedVec<T> = FrameBuffer<T>;                              // same contract, durable owner
pub struct Pool<T> { /* Blocks: fixed-size blocks of slots, a small table of blocks that only grows; Flat: one array, capacity fixed at creation */ }
pub struct PoolLimits { pub layout: PoolLayout, pub slots_per_block: u32, pub initial_blocks: u32, pub max_blocks: u32, pub overflow: PoolOverflow }   // from the owner's settings
pub enum PoolLayout { Blocks, Flat }                                   // Flat: capacity = initial_blocks × slots_per_block, reserved at creation, Refuse only (Q-C2)
impl<T> Pool<T> {
    pub fn new(account: MemoryAccount, limits: PoolLimits) -> Result<Self, PoolLimitsError>;   // Flat with GrowAndReport: `memory.pool_layout_needs_refuse`, never corrected silently
    pub fn set_limits(&mut self, max_blocks: u32, overflow: PoolOverflow) -> Result<(), PoolLimitsError>;   // at `settings_changed`; never shrinks below live blocks; Flat with GrowAndReport: `memory.pool_layout_needs_refuse`, the limits unchanged
    pub fn insert(&mut self, value: T) -> Result<RawHandle, PoolFull>;
    pub fn get(&self, handle: RawHandle) -> Option<&T>;
    pub fn get_mut(&mut self, handle: RawHandle) -> Option<&mut T>;
    pub fn remove(&mut self, handle: RawHandle) -> Option<T>;
    pub fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)>;
    pub fn release_free_blocks(&mut self) -> usize;                   // `trim` step only; generations kept
}
pub enum PoolOverflow { Refuse, GrowAndReport }                        // Refuse: never grows after creation; GrowAndReport: grows up to max_blocks
pub struct CacheAligned<T>(pub T);                                     // #[repr(align(128))]
pub enum MemoryPressure { Normal, Warning, Critical }
pub enum TrimScope { Arenas, Pools, Buffers, All, Allocator }          // Allocator: the nudge (question 11 (a), DEC-129), written by L3; refused (`memory.release_unavailable`) while `memory.release.on = never` (the default until the measure, point C-M4) or where memory never returns to the system
pub fn pressure() -> MemoryPressure;                                   // one relaxed atomic load: simulated if set, else read
pub fn simulate_pressure(level: Option<MemoryPressure>);              // the single override; both commands of §9 land here
pub fn trim_requested_epoch() -> u64;                                  // read once per stage by each worker
pub struct MemoryStatus { /* resident, allocator report, per tag, arenas, pools; footprint: unavailable (§6.4) */ }
pub struct MachineMemoryFacts {
    pub page_bytes: u32, pub cache_line_bytes: u32, pub total_bytes: u64, pub allowed_bytes: u64,
    pub how_read: FactOrigins,                                          // read, fallback (and why) or given, per fact
}
pub fn read_machine_memory_facts() -> MachineMemoryFacts;            // once, at start; passed to read_topology
pub fn read_memory_allowance() -> u64;                                // re-read at the pressure interval, service task
#[cfg(feature = "counting")] pub mod counting { /* install_counting_allocator!, AllocationWindow */ }

// t3dd_collections
pub type FastMap<K, V> = hashbrown::HashMap<K, V, FastHash>;           // FastHash = rustc_hash::FxBuildHasher (Q-F1)
pub type SeededMap<K, V> = hashbrown::HashMap<K, V, SeededHash>;       // SeededHash = foldhash with an explicit seed: keys chosen outside the process
pub fn table_bytes(count: usize, entry_size: usize, entry_align: usize) -> usize; // block bytes of a table of `count` entries (0 if none), no table made; the ECS asks it before remaking one smaller
// (the group of control bytes it counts follows the target: A71.13 of the frame-loop spec, 002/012)
pub fn install_hash_seed(seed: u64);                                   // once, by the facade at start, from system entropy (getrandom)
// tables facing an attacker on the network: std's SipHash RandomState (§3.4)
pub struct NameId(u32);
pub fn intern(text: &str) -> Result<NameId, NameError>;                // never in a frame
pub fn name_text(id: NameId) -> &'static str;                         // lock-free read
pub fn find_name(text: &str) -> Option<NameId>;                       // lookup without interning (`name.get`)
pub struct NewNames { /* the new names one source may still give */ } // one per source, from its own setting; never in a frame
impl NewNames {
    pub const fn at_most(limit: u32) -> Self;
    pub fn name(&mut self, text: &str) -> Result<NameId, NewNameError>; // a known name is not counted, nor a text the table refuses
}
pub enum NewNameError { NoneLeft, Refused(NameError) }                 // NoneLeft: the text was not interned
pub struct BoundedQueue<T> { /* crossbeam ArrayQueue */ }
pub struct SpscRing<T> { /* rtrb: the pushing end */ }               // SpscRing::new(capacity) -> (SpscRing<T>, SpscConsumer<T>)
pub struct SpscConsumer<T> { /* rtrb: the receiving end */ }        // each end goes to its own thread, no unsafe
pub trait FixedRecord: Copy { const WORDS: usize; type Words; const EMPTY_WORDS: Self::Words; fn to_words(&self, out: &mut [u64]); fn from_words(words: &[u64]) -> Self; }   // a record carries its buffer; SequencedRing::new refuses at compile time a buffer that has not WORDS words. `type Words` : un tableau `[u64; N]`, et rien d'autre.
pub struct SequencedRing<R: FixedRecord> { /* one writer, lock-free numbered reads */ }
impl<R: FixedRecord> SequencedRing<R> {
    pub fn push(&mut self, record: R) -> u64;                         // returns its sequence number
    pub fn reader(&self) -> RingReader<R>;                            // shares the ring's memory by an Arc made once; Clone + Send, any thread reads after a number
}
pub struct BitSet { /* words in a Vec: a durable container */ }  // set operations; iter() -> Ones
pub struct ContentHash(pub [u8; 32]);
pub struct ContentHasher { /* incremental, no allocation */ }
impl ContentHasher { pub fn new() -> Self; pub fn update(&mut self, piece: &[u8]); pub fn finish(self) -> ContentHash; }

// t3dd_journal
#[macro_export] macro_rules! journal { ($level:ident, $channel:expr, $fmt:literal $(, $arg:expr)*) => { /* level check first; args evaluated only if kept */ } }
pub fn register_current_thread() -> Result<(), JournalError>;             // at thread creation, outside frames
pub fn hold_idle_waker(holder: &'static str) -> Result<IdleWakerHold, JournalError>;   pub struct IdleWakerHold;   impl IdleWakerHold { pub fn set_waker(&self, waker: std::task::Waker); pub fn holder(&self) -> &'static str; }   // taken at the first step of each host's start; the waker given once the loop exists, built from 002-boucle-d-image/001-frame-sommaire-et-validation.md's WakeHandle; released at drop (stop, a failed start, a panic): the generation moves, the waker leaves its place
pub fn set_clock(clock: MonotonicClock) -> Result<(), JournalError>;       // once, by the facade's first step; refused (journal.clock_already_set) after a first write
pub fn arm_idle_wake();  pub fn disarm_idle_wake();                        // by the conductor, through the facade's ServiceHooks
pub fn read_after(sequence: u64, filter: &JournalFilter, out: &mut dyn JournalSink); // formats on the reader side
// second pass: `journal!(level, channel, subject = handle, tick = tick, fmt, args)`; a marks bit says a subject is there (§3.5)
// a site is a `static JournalSite { level, channel, format, file, line, rank: AtomicU32 }`; the writer's record
// holds `&'static JournalSite` + EncodedArgs (128 bytes, in its SpscRing); the service, sole writer of the history, gives the
// site its rank on first sight (append-only table, boxcar) and stores 16 words: instant, rank and thread, marks, kinds, 12 slots

// t3dd_base (consistency pass, 2026-11-19): plain data shapes, no behaviour, so that t3dd_command and
// t3dd_settings (named by t3dd_module) receive them without depending on t3dd_module or on the facade
pub struct ModuleName(pub &'static str);   // the name of a module, as in the directory and the descriptors
pub enum HostKind { Game, Editor, Tool, Server }                          // what the program is built for (§3.12)
pub enum HostProfile { Development, ShippedGame, Headless }               // the launch profile; picks each module's initial state
pub struct HostSet(u8);                                                   // a bit per HostKind; `hosts` of a manifest
impl HostSet { pub const fn contains(self, host: HostKind) -> bool; pub const fn of(hosts: &[HostKind]) -> Self; }
pub struct KnownModule { pub name: ModuleName, pub extra_domains: &'static [&'static str], pub hosts: HostSet }   // one entry of the directory
// the directory of every engine module is `&'static [KnownModule]`, its only name

// t3dd_module
pub struct PresentModule {                                              // one per module linked into this game
    pub name: ModuleName, pub extra_domains: &'static [&'static str], pub requires: &'static [&'static str],
    pub hosts: HostSet, pub switch_needs_admin: bool, pub module: &'static dyn ModuleDefinition,
}
pub struct BuildMark(pub &'static str);                                // `t3dd.build_mark.v1`: modules, options, target, graph hash
pub trait ModuleDefinition: Send + Sync {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError>;      // pure: returns a private value
    fn prepare(&self, context: &PrepareContext<'_>) -> Result<Box<dyn PreparedModule>, EngineError>;  // background task, no world
}
pub trait PreparedModule: Send {
    fn install(self: Box<Self>, ctx: &mut ServiceContext<'_>, output: &mut StartOutput)
        -> Result<Box<dyn RunningModule>, EngineError>;                // exclusive node S3 of the service batch; budget: a share of the batch's budget
}
pub struct ModuleDeclarations { /* private value merged in sort order */ }
impl ModuleDeclarations {
    pub fn commands(&mut self, set: &'static CommandSet);              // 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md: the module's command sets
    pub fn settings(&mut self, set: &'static SettingSetDecl);          // 163-reglages-sommaire-et-validation.md
    pub fn components(&mut self, set: &'static ComponentSet);          // 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md
    pub fn memory_account(&mut self, name: &'static str) -> MemoryAccount;
    pub fn journal_channel(&mut self, name: &'static str, default_level: JournalLevel);
}
pub struct PrepareContext<'a> { /* &SettingsRegistry (frozen, read), &Scheduler (own tasks: spawn_fixed, open_lane, arm_timer), facts; never the world */ }
pub struct StartOutput { /* systems (&'static SystemDecl), graph nodes, resources, deferred world changes, published setting sets */ }
pub struct StopContext<'a> { /* remove own systems, resources, runtime components; close lanes; disarm timers */ }
pub struct ServiceContext<'a> { /* what an exclusive node of the service batch receives: &mut of the batch's owned input (worlds of the tracks at home, lent modules) */ }
pub trait RunningModule: Send {
    fn trim(&mut self, scope: TrimScope, report: &mut TrimReport, gone: &mut RoomToFree); // S5's exclusive node, module after module: own possessions only, never the world; frees nothing itself: each block it gives up goes whole into `gone` (t3dd_ecs), freed by a worker of the background after the batch (issue 51)
    fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
                        values: &dyn SettingSetValue, ctx: &mut ServiceContext<'_>) {}           // 163-reglages-sommaire-et-validation.md; optional
    fn stop(self: Box<Self>, context: &mut StopContext<'_>);
}
// third pass (T-JEU-3, T-JEU-6, §3.16 point 5): the load fingerprint and the stop ledger
pub struct LoadFingerprint { pub toolchain: [u8; 16], pub build_options: [u8; 16], pub api_catalog: [u8; 16] }   // computed by the generated module list
pub fn check_load_fingerprint(expected: &LoadFingerprint, found: &LoadFingerprint) -> Result<(), EngineError>;   // module.fingerprint_mismatch {field}
// PresentModule gains `reloadable: bool` and `fingerprint: LoadFingerprint`; the host keeps, per module, the ledger of what
// `install` registered and empties it after `stop` (module.stop_left_over {kind, count} for what it had to remove itself)
pub enum ModuleState { Absent, Off, On, Starting, Stopping, Blocked { capability: &'static str } }   // Blocked: second pass, DEC-142 (§3.2)
pub enum EngineRole { Solo, LocalPair, Host, Join, Server, ScriptedPlayer }   // engine.role: which tracks the facade creates (§3.12)
// the handover of the main thread: the loop of `window` reaches the facade through the door
pub trait MainThreadLoop: Send { fn run(self: Box<Self>, end: &dyn EngineEnd) -> Result<(), EngineError>; }
pub trait LoopLeave: Send + Sync { fn leave(&self); }                  // a request received before the loop runs is kept
pub trait EngineEnd { fn ask_stop(&self); fn stop_and_wait(&self); }  // stop_and_wait: the exit callback of iOS and the Web only
pub type MainThreadPost = Box<dyn Fn(Box<dyn MainThreadLoop>) -> bool + Send + Sync>;
pub struct MainThreadDoor;                                              // published with the commands, only when the conductor leaves
impl MainThreadDoor {
    pub fn new(post: MainThreadPost) -> (MainThreadDoor, LeaveAsker);
    pub fn give(&self, run: Box<dyn MainThreadLoop>, leave: Arc<dyn LoopLeave>) -> Result<(), EngineError>;  // module.main_thread_given, module.main_thread_gone
}
#[derive(Clone)] pub struct LeaveAsker; impl LeaveAsker { pub fn ask(&self); }
// t3dd_base: pub struct PlayerId(u32); impl PlayerId { pub const WORLD: Self; pub const FIRST_LOCAL: Self; }  (§3.12)
// t3dd_base: ModuleName (above) lets a lower crate (t3dd_ecs: BatchOrigin::Service) name a module without
//            depending on t3dd_module; HostKind, HostProfile, HostSet, KnownModule likewise (above)

// t3dd_engine
pub struct EngineBuilder;
impl EngineBuilder {
    pub fn new(host: HostKind, profile: HostProfile) -> Self;
    pub fn modules(self, present: &'static [&'static PresentModule], directory: &'static [KnownModule], mark: BuildMark) -> Self;
    pub fn allocator(self, choice: AllocatorChoice) -> Self;          // ENGINE_ALLOCATOR, written by install_engine_allocator!; shown by memory.allocator
    pub fn session_seed(self, seed: SessionSeed) -> Self;              // tests, replays; else `id.session_seed`, else entropy
    pub fn start(self) -> Result<Engine, EngineError>;
}
pub struct Engine;
impl Engine { pub fn run(&mut self) -> Result<ExitReport, EngineError>; pub fn stop(self) -> ExitReport; }
pub enum ExitCause { Asked, StoppedOnPanic, LoopFailed }               // LoopFailed: a failure exit code
// engine.conductor_panicked (code), engine.conductor_stack_bytes (setting)

// t3dd_project (tool only, never in a host) — second pass, DEC-145 (§3.15)
pub trait VersionProvider {                                             // git first, other tools later (P3b, P8)
    fn status(&self, root: &std::path::Path) -> Result<VcsStatus, EngineError>;
    fn prepare(&self, root: &std::path::Path, plan: &VcsPlan, dry_run: bool) -> Result<VcsReport, EngineError>; // idempotent
}
pub struct GitProgram { /* the system's `git`, run by std::process::Command; `project.vcs.program` */ }
```

`PrepareContext` donne des lectures des registres gelés et l'accès à l'ordonnanceur pour ses
propres tâches ; `StartOutput` et `StopContext` portent ce qu'un module inscrit ou retire.
Leurs types de détail viennent des designs concernés (ordonnanceur, ECS, commandes,
réglages) ; ce design fixe leur existence, leur place et leurs droits (§3.7).

