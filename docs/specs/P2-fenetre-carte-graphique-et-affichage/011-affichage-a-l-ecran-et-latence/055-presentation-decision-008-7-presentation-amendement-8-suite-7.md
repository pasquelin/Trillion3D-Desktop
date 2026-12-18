# presentation — amendement 8, suite 7
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**Bloc du point 16 de l'amendement 8** (§4, `t3dd_input`, en entier pour ce qui change) :

```rust
// --- t3dd_input (module `input`) --- amendment 8: these lines replace their namesakes of §4
pub const BUTTON_CODES: u16 = 512;      // Fixed (format): the codes of the buttons, common to every kind of device
pub const AXIS_CODES: u16 = 16;         // Fixed (format): the codes of the absolute axes
pub const TEXT_PIECE_BYTES: usize = 35; // Fixed (format): the bytes of text one record carries
#[repr(C, align(64))]
pub struct InputRecord { pub at_ns: u64, pub(crate) seq: u32, pub device: u32, pub window: u32, pub kind: InputKind, pub flags: RecordFlags,
                         pub code: u16, pub payload: [u8; 36], _reserved: u32 }             // 64 bytes: a format; payload by kind (§3.9)
impl InputRecord { pub fn text(&self) -> Option<&str>; }                                     // a piece of text, read in the payload
impl RecordFlags { pub const TEXT_CONTINUES: RecordFlags; }   // bit 5: every piece of a text but its last
pub enum ProducerKind { Window, GameController, Pads, Raw, Injection, Platform(u8) }       // numbers 0 to 4, then 5 + n, n below the makers the host gives (ProducerKind::platform(n) -> Option<ProducerKind>): the order of equal times
pub enum InputPath { WindowEvents, RawInput, Gilrs, XInput, GameInput, GameController, Injection, Platform }   // GameInput: amendment 12
pub enum Written { Pushed, Overflowed, StaleDevice, UnknownCode, TouchPointsFull, UnknownFinger }        // every refusal counted per producer
pub struct Released { pub released: u32, pub overflowed: u32, pub accepts_presses: bool }
pub struct ProducerRing { /* SpscRing<InputRecord> of core.md, one writer; its attached slots, its finger places, the time of its last record */ }
impl ProducerRing {
    pub fn served_natively(&self, kind: InputKind) -> bool;                                 // one atomic load
    pub fn attach(&mut self, kind: DeviceKind, path: InputPath, name: NameId, window: u32, time: EventTime) -> Result<AttachedDevice, DeviceRefusal>;
    pub fn front(&mut self, device: AttachedDevice, window: u32, kind: InputKind, code: u16, down: bool, time: EventTime) -> Written;
    pub fn key_repeat(&mut self, device: AttachedDevice, window: u32, code: u16, time: EventTime) -> Written;
    pub fn axis(&mut self, device: AttachedDevice, window: u32, axis: u16, value: f32, time: EventTime) -> Written;
    pub fn motion(&mut self, device: AttachedDevice, window: u32, kind: InputKind, delta: [f64; 2], time: EventTime) -> Written;
    pub fn touch(&mut self, device: AttachedDevice, window: u32, finger: u64, phase: TouchPhase, position: [f64; 2],
                 pressure: Option<f32>, time: EventTime) -> Written;                         // finger: the system's id, given a place
    pub fn text(&mut self, device: AttachedDevice, window: u32, text: &str, time: EventTime) -> Written;   // in pieces; whole or counted
    pub fn detach(&mut self, device: AttachedDevice, button_kind: InputKind, time: EventTime) -> Written;
    pub fn focus_lost(&mut self, window: u32, time: EventTime) -> Released;               // never writes the focus word, returns it; releases, rests the axes and cancels the fingers of this ring unless input.focus_loss.release is false
    pub fn set_process_focus(&mut self, focused: bool) -> bool;   // ring of Window only, main thread: the one writer of the focus bit; returns whether presses are accepted
    pub fn accepts_presses(&self) -> bool;   // one relaxed load; for a producer off the main thread (gilrs, a kit)
}
pub trait InputProducer: Send { fn run(&mut self, out: &mut ProducerRing, stop: &DedicatedContext); }   // gilrs, raw input, a console kit; its ring lent for this life (§3.20)
pub trait InputProducerMaker: Send + Sync { fn make(&self) -> Box<dyn InputProducer>; fn path_name(&self) -> &'static str; }   // cold; given by the host
/// XInput on Windows (rusty-xinput): made and used on t3dd-input-raw only, never shared; its one reader.
pub trait PadPoller { fn poll(&mut self, out: &mut ProducerRing, now: Nanos) -> PollReport; }   // never waits on anything but the system call
// --- t3dd_input: the module, a kit's producers, the codes of refusal (amendment 8 point 73) ---
pub struct InputModule { /* private: the makers of a console kit's producers */ }
impl InputModule { pub const fn new(platform: &'static [&'static dyn InputProducerMaker]) -> Self; }   // a console host makes its own static module
impl t3dd_module::ModuleDefinition for InputModule {}
pub static MODULE: InputModule;   // InputModule::new(&[]): the module a game's generated list names
pub const WINDOW_RING: &str = "window_ring";   // the offer the module window takes
impl ProducerKind { pub const fn platform(n: usize) -> Option<ProducerKind>; }   // None from n = 251 on: the number 5 + n fits a byte
// pub mod codes: the codes of refusal, one declaration each, and ALL
t3dd_base::error_code!(pub RING_FULL = "input.ring_full");
t3dd_base::error_code!(pub UNKNOWN_CODE = "input.unknown_code");
t3dd_base::error_code!(pub DEVICE_TABLE_FULL = "input.device_table_full");
t3dd_base::error_code!(pub UNKNOWN_DEVICE = "input.unknown_device");
t3dd_base::error_code!(pub KIND_NOT_INJECTABLE = "input.kind_not_injectable");
t3dd_base::error_code!(pub MISSING_ARGUMENT = "input.missing_argument");
t3dd_base::error_code!(pub TEXT_TOO_LONG = "input.text_too_long");
t3dd_base::error_code!(pub TOO_MANY_PLATFORM_PRODUCERS = "input.too_many_platform_producers");
t3dd_base::error_code!(pub TIME_OUT_OF_RANGE = "input.time_out_of_range");
t3dd_base::error_code!(pub VALUE_OUT_OF_RANGE = "input.value_out_of_range");
pub static ALL: &[&ErrorCode];   // the ten above, declared by the module (amendment 8, point 79 and point 82)
// --- t3dd_input, internal to the crate (amendment 8, points 79 to 84) ---
pub(crate) const INJECT_MAX_EVENTS_MOST: u32 = 65_536;   // Setting bound (input.inject.max_events): its declared top, read by its range and by TEXT_ARG_MAX_BYTES
pub(crate) const TEXT_ARG_MAX_BYTES: u32;                 // INJECT_MAX_EVENTS_MOST × TEXT_PIECE_BYTES (2 293 760), computed and checked at compile time: no call carries a longer text
pub(crate) const AXIS_VALUE_MOST: f64 = 1.0;              // Fixed (format): an absolute axis on the board lies within −1 to 1, the range of the common path (gilrs)
pub struct InputInjectSettings { pub max_events: u32, pub devices: u16, pub time_window_ms: u32, pub max_motion: u32 }   // two settings more, read at the next service point
impl InputShared { pub fn producer_status(&self, kind: ProducerKind) -> ProducerStatus; }   // off the frame; for the injection queue, its own sources: the door open, capacity − len, accepted, not taken for a full queue, times raised (amendment 8, points 80 and 95); public until entrees-L2, like InputShared (point 76)
pub(crate) struct InjectionCall<'a> { /* the door, the next number of the call, the last one reserved */ }
impl InjectionCall<'_> {
    pub(crate) fn write(&mut self, checked: &CheckedInjection, queued: impl FnOnce()) -> Result<InjectionId, QueueFull>;   // queue, accepted + 1, slot; only a full queue stops it
    pub(crate) fn not_injected(self, events: usize);   // the queue full: one relaxed add to the overflows of the injection, then the end of the call
}
impl Drop for InjectionCall<'_> { fn drop(&mut self); }   // in flight − 1, whatever way the call ends
```

**Ce que paie chaque chemin touché par l'amendement 8** (aucun chiffre mesuré) :

| Chemin | Avant | Après |
|--------|-------|-------|
| écrire un événement (fil du producteur) | §3.9 et le rapport de l'auteur | plus une comparaison et une écriture locale (l'heure qui ne recule pas, point 4) ; un toucher : au plus `input.touch.max_points` comparaisons locales (point 6) ; un texte : moins qu'avant, sans anneau d'octets (point 5) |
| frontière, sans injection | une tentative sur la file, un regard par anneau | un regard par anneau, et une lecture en acquisition de `injections_accepted`, comparée au compte de la frontière : aucun `pop`, aucune barrière `SeqCst` (point 81) |
| frontière, par enregistrement injecté | la remise | plus une comparaison (point 4 b) ; un `pop` par enregistrement compté, jamais un `pop` qui trouve la file vide (point 81) ; à un pas qui a pris une injection, deux lectures et la comparaison des cases injectées (point 8), et au plus une écriture relâchée du compte des heures relevées (point 80) |
| injecter (fil d'une commande, hors de l'image) | vérification, compteur, file, case | par appel, deux opérations atomiques sur `injections_in_flight` et une sur les numéros (point 84) ; par injection, une sur `injections_accepted` (point 8) ; par événement, une comparaison de l'heure donnée et au plus deux de la valeur (points 79, 82) ; deux lectures pour l'appareil nommé (point 10) ; à la file pleine, une addition atomique par appel (point 80) |
| perte du focus | rien d'écrit | à l'avis seulement : les cases de l'anneau, un « et » et une écriture par bouton tenu (point 1) |
| démarrage ou fin d'un fil de producteur | ouvrir un anneau | deux opérations de la file d'une place (point 13) |

Aucune allocation, aucun verrou et aucune attente ne s'ajoutent sur aucun de ces chemins. Aucun chiffre n'est mesuré : B6 et `bench/latence` les chiffreront.

**Lignes de lot du §14 : ce que l'amendement 8 y change** (l'agent qui conduit accorde le tableau du §14 à la fusion de chaque lot ; d'ici là ceci fait foi) :

**`entrees-L1`**
- *Contenu*, en entier : module `input` (déclaration, `prepare`, `install`, `stop`) ; `InputRecord` (charge par genre, texte en morceaux, `BUTTON_CODES`, `AXIS_CODES`) ; anneaux par producteur (heure qui ne recule jamais, places des doigts, cases branchées, `focus_lost`, `served_natively`) ; file d'injection (`input.inject.devices` appareils injectés, toucher et texte injectés, correction des cases injectées à la frontière) ; `InputStateBoard` (sommes à `MOTION_SUM_SCALE`, lectures bornées, case d'un appareil injecté par opérations à plusieurs écrivains) ; table des appareils et leur cycle de vie ; injection par commande ; `InputProducer` (sur `&DedicatedContext`, son anneau prêté à chaque vie du fil) ; `InputProducerMaker` et les places `Platform(n)` du kit d'une console ; jeu d'essais de conformité des producteurs ; les cinq commandes `input.status`, `input.device.list`, `input.device.get`, `input.state.get`, `input.event.simulate`, sans ce qu'elles lisent d'autres lots (point 64) ; amendement 8 points 1 à 15.
- *Fichiers possédés* : ceux du §14, plus `crates/t3dd_input/src/{test_support,module/tests,inject/tests,producer/tests}.rs`, `docs/help/en/gpu-and-display/input.md` et sa ligne de `docs/help/en/README.md` (point 68).
- *Critère de fin*, en entier : `input_off_costs_nothing` (sans gilrs), `device_slot_reused_with_new_generation`, `ring_overflow_resyncs_held_buttons`, `stamp_rejected_on_skew`, `board_read_is_bounded`, `input_path_allocates_nothing`, `input_conformance`, `focus_loss_releases_every_held_button`, `producer_time_never_goes_back`, `text_cut_in_pieces_at_char_boundaries`, `touch_fingers_bounded_and_counted`, `concurrent_injections_agree_within_one_step`, `injected_touch_and_text_take_the_real_path`, `unknown_device_refused_by_name`, `ring_lent_to_each_life_of_its_thread`, `platform_producer_plugs_in_without_engine_change` ; aux corrections du second tour (points 79 à 86) : `injected_time_outside_the_window_is_refused`, `status_tells_the_injection_queue`, `uncounted_injection_waits_for_its_count`, `injected_values_are_bounded`, `text_argument_bound_reads_its_two_bounds`, `one_flight_per_call_defers_the_correction`, `conformance_refuses_main_thread_producers` ; aux corrections du troisième tour (points 93, 94 et 97) : `a_refusal_of_the_preparation_keeps_the_text_of_its_cause`, `simulate_declares_every_code_it_returns`, `rules_changed_in_operation_take_effect_at_the_service_point`, `preparation_reads_the_inject_settings`, `background_keep_writes_presses_after_focus_loss` ; au troisième temps, après `modules-garde` (point 65) : `ring_overflow_reported_once_per_interval`, `device_events_follow_attach_and_detach` (avec l'arrivée perdue du point 106) ; au quatrième temps, après la fusion du troisième (points 103 et 108) : `a_deferred_overflow_is_told_at_its_due`, `no_overflow_waiting_no_due`, `window_ring_opened_only_when_taken`, et les essais de `core.md` amendement 25 points 287 et 288 ; `tools/check.sh`.

**`fenetre-L1`**
- *Contenu* : « perte du focus » devient « perte du focus par `ProducerRing::focus_lost` (amendement 8 point 1), les touches synthétiques de winit ignorées (point 2) ».
- *Dépend de*, en entier : `entrees-L1`, dès son premier temps et ses retouches (amendement 8 points 1 à 7, 9, 15 : l'interface de `ProducerRing` qu'il appelle ; DEC-258, amendement 3) ; l'anneau du producteur `Window`, remis par le module `input` au module `window` (`core.md` amendement 25 points 131 et 132 ; amendement 7 point 1 de ce design) ; l'amendement « remise du fil principal » de `core.md`, **codé** dans la façade (§13.6).
- *Critère de fin* : ajouter `winit_synthetic_keys_are_ignored`.

**`entrees-L2`**
- *Contenu*, ajouter à la fin : « ; le texte lu dans la charge (`InputRecord::text`, amendement 8 point 5) ; les codes de la table des éléments sous `BUTTON_CODES` et `AXIS_CODES` (point 9) ; les deux sources de `two_local_players_two_sources` sont deux appareils injectés (`input.inject.devices`, point 10) ».
- *Critère de fin* : ajouter `element_codes_fit_the_board`.

**`entrees-L3`**
- *Contenu*, ajouter : « ; le producteur de gilrs fait par son `InputProducerMaker` à chaque vie du fil, son anneau prêté à chaque vie (amendement 8 point 13) ; `run` reçoit `&DedicatedContext` (point 3) ».

**`entrees-L4`**
- *Contenu*, ajouter : « ; la bascule d'un genre écrit ses relâchés par la remise à zéro de `focus_lost`, interne à la crate et sans condition (amendement 8 point 1) ; l'écrivain de GameController, sur le fil principal, appelle `focus_lost` à la perte du focus ; `PadPoller::poll` sans le tableau (point 16) ».
- *Critère de fin* : ajouter `game_controller_releases_on_focus_loss` (point 86) ; les axes de XInput et de GameController ramenés dans −1 à 1 avant leur anneau (point 82 (a)).

