//! The table of the devices, attached and detached while the engine runs.
//!
//! A slot is free, attached or detached. A producer that sees a device arrive takes a free
//! slot (attached); when it sees it leave, it writes its releases and its detach record, and
//! marks the slot detached; the boundary that reads the detach record confirms it, and the
//! slot comes back free at its next generation. A detached slot is never taken again before
//! that confirmation: a record still in a ring cannot be given to the next device.
//!
//! Each slot is one atomic word (its state and generation) and one word of description:
//! several producers attach from their own threads without a lock.

use core::num::{NonZeroU16, NonZeroU32};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use t3dd_base::{RawHandle, define_handle};
use t3dd_collections::NameId;

use crate::producer::ProducerKind;

define_handle! {
    /// A device attached to the table of the devices: its slot in the table and the generation
    /// of the slot. A slot taken again has a new generation, so an old handle is refused.
    pub struct AttachedDevice;
}

/// Fixed (format): the bits of the slot in the compact form of a device (the field `device`
/// of a record); the generation takes the others. The bound of `input.devices.max`, 4 096,
/// fits in them.
pub(crate) const COMPACT_SLOT_BITS: u32 = 16;

/// Fixed (format): the mask of the slot in the compact form.
const COMPACT_SLOT_MASK: u32 = (1 << COMPACT_SLOT_BITS) - 1;

impl AttachedDevice {
    /// The compact form a record carries: the slot in the low bits, the low bits of the
    /// generation above. A slot is never taken again while one of its records may be in a
    /// ring, so the bits of the generation kept tell an old record from a new one.
    #[inline]
    pub fn compact(self) -> u32 {
        let raw = self.raw();
        (raw.index() & COMPACT_SLOT_MASK) | (raw.generation().get() << COMPACT_SLOT_BITS)
    }

    /// The slot of a compact form.
    #[inline]
    pub fn slot_of_compact(compact: u32) -> usize {
        // A u32 masked to 16 bits always fits a usize.
        usize::try_from(compact & COMPACT_SLOT_MASK).unwrap_or(usize::MAX)
    }

    /// The slot of this device.
    #[inline]
    pub fn slot(self) -> usize {
        usize::try_from(self.raw().index()).unwrap_or(usize::MAX)
    }
}

/// Fixed (format): what a device is; its rank is written in the description of a slot.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeviceKind {
    /// A keyboard.
    Keyboard,
    /// A mouse or a touchpad that moves a pointer.
    Mouse,
    /// A gamepad.
    Gamepad,
    /// A touch surface.
    Touch,
    /// A device of the injection by command: it plays any kind.
    Injected,
}

t3dd_base::define_choice_table!(pub(crate) DeviceKind {
    Keyboard,
    Mouse,
    Gamepad,
    Touch,
    Injected
} read);

/// Fixed (format): the path a device is read by; its rank is written in the description of a
/// slot.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InputPath {
    /// The events of the window system, on the main thread.
    WindowEvents,
    /// The raw input of the system, on its own thread.
    RawInput,
    /// gilrs, on the thread of the gamepads.
    Gilrs,
    /// XInput, read by the thread of the raw input.
    XInput,
    /// GameInput, the gamepads of Windows, read by the thread of the raw input.
    GameInput,
    /// GameController, through its handlers on the main queue.
    GameController,
    /// The injection by command.
    Injection,
    /// The kit of a console: the name of its path is the one its producer's maker gives.
    Platform,
}

t3dd_base::define_choice_table!(pub(crate) InputPath {
    WindowEvents,
    RawInput,
    Gilrs,
    XInput,
    GameInput,
    GameController,
    Injection,
    Platform
} read);

/// What is said of a device when it is attached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeviceDescription {
    /// What it is.
    pub kind: DeviceKind,
    /// The path it is read by.
    pub path: InputPath,
    /// The producer whose ring carries its records.
    pub producer: ProducerKind,
    /// Its name, interned.
    pub name: NameId,
}

/// Fixed (format): the byte of the word of a description where the name starts; the kind,
/// the path and the producer take the bytes 0, 1 and 2 before it.
const NAME_AT: usize = 4;

/// Fixed (math): the bytes of a word of description.
const DESCRIPTION_BYTES: usize = core::mem::size_of::<u64>();

impl DeviceDescription {
    fn to_word(self) -> u64 {
        let mut bytes = [0; DESCRIPTION_BYTES];
        // Every rank fits a byte (`t3dd_base::CHOICE_RANKS`).
        bytes[0] = self.kind.rank() as u8;
        bytes[1] = self.path.rank() as u8;
        bytes[2] = self.producer.number();
        bytes[NAME_AT..].copy_from_slice(&self.name.raw().to_le_bytes());
        u64::from_le_bytes(bytes)
    }

    fn from_word(word: u64) -> Option<Self> {
        let bytes = word.to_le_bytes();
        let mut name = [0; DESCRIPTION_BYTES - NAME_AT];
        name.copy_from_slice(&bytes[NAME_AT..]);
        Some(Self {
            kind: DeviceKind::from_rank(usize::from(bytes[0]))?,
            path: InputPath::from_rank(usize::from(bytes[1]))?,
            producer: ProducerKind::from_number(bytes[2]),
            name: NameId::from_raw(u32::from_le_bytes(name))?,
        })
    }
}

/// Fixed (format): the state of a slot; its rank is written in the word of the slot.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeviceState {
    /// No device: a producer may take it.
    Free,
    /// Taken by a producer that writes its description; not yet present.
    Claiming,
    /// A device present: counted.
    Attached,
    /// Its producer saw it leave and wrote its detach record; waits for the boundary.
    Detached,
}

t3dd_base::define_choice_table!(pub(crate) DeviceState {
    Free,
    Claiming,
    Attached,
    Detached
} read);

/// Fixed (format): the bits of the state in the word of a slot; the generation is above.
const STATE_BITS: u32 = 8;

/// A word of a slot: its state and its generation.
fn slot_word(state: DeviceState, generation: NonZeroU32) -> u64 {
    // Every rank fits a byte (`t3dd_base::CHOICE_RANKS`), the bits of the state.
    state.rank() as u64 | (u64::from(generation.get()) << STATE_BITS)
}

/// The state and the generation of a word of a slot.
fn split_word(word: u64) -> (DeviceState, NonZeroU32) {
    let generation = u32::try_from(word >> STATE_BITS).unwrap_or(1);
    (
        usize::try_from(word & ((1 << STATE_BITS) - 1))
            .ok()
            .and_then(DeviceState::from_rank)
            .unwrap_or(DeviceState::Free),
        NonZeroU32::new(generation).unwrap_or(NonZeroU32::MIN),
    )
}

/// The generation after `generation`, never zero.
fn next_generation(generation: NonZeroU32) -> NonZeroU32 {
    generation.checked_add(1).unwrap_or(NonZeroU32::MIN)
}

/// A device seen by a reader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeviceView {
    /// The device.
    pub id: AttachedDevice,
    /// Its state: attached or detached.
    pub state: DeviceState,
    /// What it is.
    pub description: DeviceDescription,
}

/// Why the table refused a device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeviceRefusal {
    /// Every slot is taken (`input.device_table_full`): the device is not read, and counted.
    TableFull,
    /// The handle names no device of this generation.
    Stale,
}

/// One slot.
struct DeviceSlot {
    word: AtomicU64,
    description: AtomicU64,
    /// Whether the detach record of the device did not fit its ring: the boundary that
    /// resynchronises its producer then confirms the detach in its place.
    detach_lost: AtomicBool,
    /// Whether the attach record of the device did not fit its ring: the boundary says the
    /// attach in its place, at the resynchronisation of its producer or before its detach.
    attach_lost: AtomicBool,
}

/// The table of the devices: `input.devices.max` slots, reserved when the module starts.
pub struct DeviceTable {
    slots: Box<[DeviceSlot]>,
    present: AtomicU32,
    full_refusals: AtomicU64,
}

impl DeviceTable {
    /// A table of `slots` slots, all free at their first generation.
    pub fn new(slots: NonZeroU16) -> Self {
        let first = slot_word(DeviceState::Free, NonZeroU32::MIN);
        Self {
            slots: (0..slots.get())
                .map(|_| DeviceSlot {
                    word: AtomicU64::new(first),
                    description: AtomicU64::new(0),
                    detach_lost: AtomicBool::new(false),
                    attach_lost: AtomicBool::new(false),
                })
                .collect(),
            present: AtomicU32::new(0),
            full_refusals: AtomicU64::new(0),
        }
    }

    /// The slots of the table.
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// The devices present now.
    pub fn present(&self) -> u32 {
        self.present.load(Ordering::Relaxed)
    }

    /// The devices refused because every slot was taken (`input.device_table_full`).
    pub fn full_refusals(&self) -> u64 {
        self.full_refusals.load(Ordering::Relaxed)
    }

    /// Takes a free slot for a device seen arriving. Off the frame: a producer calls it on
    /// its thread, a scan of the slots at most.
    ///
    /// # Errors
    ///
    /// `DeviceRefusal::TableFull` when no slot is free: counted.
    pub(crate) fn attach(
        &self,
        description: DeviceDescription,
    ) -> Result<AttachedDevice, DeviceRefusal> {
        for (at, slot) in self.slots.iter().enumerate() {
            let word = slot.word.load(Ordering::Acquire);
            let (state, generation) = split_word(word);
            if state != DeviceState::Free {
                continue;
            }
            if slot
                .word
                .compare_exchange(
                    word,
                    slot_word(DeviceState::Claiming, generation),
                    Ordering::AcqRel,
                    Ordering::Relaxed,
                )
                .is_err()
            {
                continue;
            }
            // Relaxed: published with the word attached below, before any record of the device.
            slot.attach_lost.store(false, Ordering::Relaxed);
            // Release: a reader that sees this description sees the claim before it, so its
            // second look at the word tells a slot taken again from the one it first read.
            slot.description
                .store(description.to_word(), Ordering::Release);
            slot.word.store(
                slot_word(DeviceState::Attached, generation),
                Ordering::Release,
            );
            self.present.fetch_add(1, Ordering::Relaxed);
            let index = t3dd_base::noise::saturated_u32(at);
            return Ok(AttachedDevice::from_raw(RawHandle::new(index, generation)));
        }
        self.full_refusals.fetch_add(1, Ordering::Relaxed);
        Err(DeviceRefusal::TableFull)
    }

    /// Marks an attached device detached: called by its producer after it wrote its
    /// releases and before its detach record.
    ///
    /// # Errors
    ///
    /// `DeviceRefusal::Stale` when the handle names no attached device.
    pub(crate) fn mark_detached(&self, id: AttachedDevice) -> Result<(), DeviceRefusal> {
        let slot = self.slots.get(id.slot()).ok_or(DeviceRefusal::Stale)?;
        let generation = id.raw().generation();
        slot.word
            .compare_exchange(
                slot_word(DeviceState::Attached, generation),
                slot_word(DeviceState::Detached, generation),
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .map_err(|_| DeviceRefusal::Stale)?;
        self.present.fetch_sub(1, Ordering::Relaxed);
        Ok(())
    }

    /// Confirms the detach of the slot `slot` whose compact generation is `compact`: called by
    /// the boundary that read its detach record. The slot comes back free at its next
    /// generation. Returns the device freed; `None` when the slot was not detached at that
    /// generation (an old record).
    pub(crate) fn confirm_detached(&self, compact: u32) -> Option<AttachedDevice> {
        let at = AttachedDevice::slot_of_compact(compact);
        let slot = self.slots.get(at)?;
        let word = slot.word.load(Ordering::Acquire);
        let (state, generation) = split_word(word);
        if state != DeviceState::Detached || !same_compact_generation(generation, compact) {
            return None;
        }
        // Cleared while the slot is still detached, which only the boundary changes: once it is
        // free, a producer may take it, detach it and set the mark again.
        slot.detach_lost.store(false, Ordering::Release);
        slot.word
            .compare_exchange(
                word,
                slot_word(DeviceState::Free, next_generation(generation)),
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .ok()?;
        let index = t3dd_base::noise::saturated_u32(at);
        Some(AttachedDevice::from_raw(RawHandle::new(index, generation)))
    }

    /// Notes that the detach record of `id`, detached, did not fit its ring.
    pub(crate) fn note_detach_lost(&self, id: AttachedDevice) {
        if let Some(slot) = self.slots.get(id.slot()) {
            slot.detach_lost.store(true, Ordering::Release);
        }
    }

    /// Notes that the attach record of `id`, attached, did not fit its ring.
    pub(crate) fn note_attach_lost(&self, id: AttachedDevice) {
        if let Some(slot) = self.slots.get(id.slot()) {
            slot.attach_lost.store(true, Ordering::Release);
        }
    }

    /// Takes the mark of an attach lost from slot `at`: whether the attach record of its device
    /// did not fit its ring and was not said yet. One load, and an exchange only for a mark
    /// set, by the boundary only.
    pub(crate) fn take_attach_lost(&self, at: usize) -> bool {
        // Relaxed, and nothing lost: the producer sets the mark before it counts the overflow
        // and before it writes the detach record. A mark set before the count or the record the
        // boundary acquired is seen here; one set after is followed by its own count, which the
        // next boundary sees move: its resynchronisation takes the mark then.
        self.slots.get(at).is_some_and(|slot| {
            slot.attach_lost.load(Ordering::Relaxed)
                && slot.attach_lost.swap(false, Ordering::AcqRel)
        })
    }

    /// Whether the detach record of the device of slot `at` did not fit its ring.
    pub(crate) fn detach_lost(&self, at: usize) -> bool {
        self.slots
            .get(at)
            .is_some_and(|slot| slot.detach_lost.load(Ordering::Acquire))
    }

    /// The device of slot `at` now, attached or detached; `None` when free, or when the slot
    /// was freed and taken again while it was read: a view never mixes the handle of a device
    /// with the description of the next. Three loads, off the frame.
    pub fn view_slot(&self, at: usize) -> Option<DeviceView> {
        let slot = self.slots.get(at)?;
        let (state, generation) = split_word(slot.word.load(Ordering::Acquire));
        if !matches!(state, DeviceState::Attached | DeviceState::Detached) {
            return None;
        }
        // Acquire: a description written for a later generation brings the claim of that
        // generation with it, which the second look at the word then sees.
        let description = slot.description.load(Ordering::Acquire);
        let again = slot.word.load(Ordering::Relaxed);
        view_of(at, (state, generation), description, again)
    }

    /// The device `id`, while its slot holds its generation.
    ///
    /// # Errors
    ///
    /// `DeviceRefusal::Stale` when the slot is free or at another generation.
    pub fn view(&self, id: AttachedDevice) -> Result<DeviceView, DeviceRefusal> {
        self.view_slot(id.slot())
            .filter(|view| view.id == id)
            .ok_or(DeviceRefusal::Stale)
    }

    /// Whether `id` is attached at its whole generation: the check of a producer before it
    /// writes for a device, one load of the word of the slot. A detached device is refused,
    /// unlike `holds_compact`, which the boundary keeps for the records still in a ring.
    /// Relaxed: the producer wrote the word itself when it attached and detached the device,
    /// and reads nothing that the word publishes.
    #[inline]
    pub(crate) fn is_attached(&self, id: AttachedDevice) -> bool {
        self.slots.get(id.slot()).is_some_and(|slot| {
            slot.word.load(Ordering::Relaxed)
                == slot_word(DeviceState::Attached, id.raw().generation())
        })
    }

    /// Whether a record of compact device `compact` belongs to the device that holds its
    /// slot now, attached or detached: one load of the word of the slot.
    ///
    /// Relaxed: a record reaches its reader through its ring or the injection queue, after
    /// its producer wrote the word attached, so the load sees that word or a later one; the
    /// reader reads nothing the word publishes, and the boundary writes the slot free itself.
    #[inline]
    pub fn holds_compact(&self, compact: u32) -> bool {
        self.holder_of_compact(compact).is_some()
    }

    /// The device that holds the slot of the compact device `compact` now, attached or
    /// detached, with its whole generation, when a record of `compact` belongs to it: the same
    /// one load as `holds_compact`, for the boundary, which names the device it hands over.
    #[inline]
    pub(crate) fn holder_of_compact(&self, compact: u32) -> Option<AttachedDevice> {
        let at = AttachedDevice::slot_of_compact(compact);
        let slot = self.slots.get(at)?;
        let (state, generation) = split_word(slot.word.load(Ordering::Relaxed));
        let holds = matches!(state, DeviceState::Attached | DeviceState::Detached)
            && same_compact_generation(generation, compact);
        // A slot of the table, below its 2^16 slots, always fits a u32.
        let index = u32::try_from(at).ok()?;
        holds.then(|| AttachedDevice::from_raw(RawHandle::new(index, generation)))
    }
}

/// The view of slot `at` from what a reader loaded: the state and generation of its word, the
/// word of its description, then the word again. `None` when the generation moved between the
/// two looks: the description may be the next device's. A description lives a whole
/// generation, so a state that moved from attached to detached keeps the view.
fn view_of(
    at: usize,
    (state, generation): (DeviceState, NonZeroU32),
    description: u64,
    again: u64,
) -> Option<DeviceView> {
    if split_word(again).1 != generation {
        return None;
    }
    let index = t3dd_base::noise::saturated_u32(at);
    Some(DeviceView {
        id: AttachedDevice::from_raw(RawHandle::new(index, generation)),
        state,
        description: DeviceDescription::from_word(description)?,
    })
}

/// Whether the low bits of `generation` are those a compact form carries.
fn same_compact_generation(generation: NonZeroU32, compact: u32) -> bool {
    generation.get() & (u32::MAX >> COMPACT_SLOT_BITS) == compact >> COMPACT_SLOT_BITS
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU16;
    use t3dd_base::test_support::Outcome;

    use t3dd_collections::intern;

    use core::num::NonZeroU32;

    use super::{
        DeviceDescription, DeviceKind, DeviceRefusal, DeviceState, DeviceTable, InputPath,
        next_generation, slot_word, split_word, view_of,
    };
    use crate::producer::ProducerKind;

    fn pad() -> Outcome<DeviceDescription> {
        Ok(DeviceDescription {
            kind: DeviceKind::Gamepad,
            path: InputPath::Gilrs,
            producer: ProducerKind::Pads,
            name: intern("test pad")?,
        })
    }

    #[test]
    fn device_slot_reused_with_new_generation() -> Outcome {
        let table = DeviceTable::new(NonZeroU16::MIN);
        let first = table
            .attach(pad()?)
            .map_err(|refusal| format!("{refusal:?}"))?;
        assert_eq!(table.present(), 1);
        assert_eq!(table.attach(pad()?), Err(DeviceRefusal::TableFull));
        assert_eq!(table.full_refusals(), 1);
        table
            .mark_detached(first)
            .map_err(|refusal| format!("{refusal:?}"))?;
        assert_eq!(table.present(), 0);
        // Detached and not yet confirmed: the slot is not taken again.
        assert_eq!(table.attach(pad()?), Err(DeviceRefusal::TableFull));
        assert_eq!(
            table.view(first).map(|view| view.state),
            Ok(DeviceState::Detached)
        );
        assert!(table.holds_compact(first.compact()));
        assert_eq!(table.confirm_detached(first.compact()), Some(first));
        // A second confirmation of the same record frees nothing.
        assert_eq!(table.confirm_detached(first.compact()), None);
        let second = table
            .attach(pad()?)
            .map_err(|refusal| format!("{refusal:?}"))?;
        assert_eq!(second.slot(), first.slot());
        assert_ne!(second, first);
        assert_ne!(second.compact(), first.compact());
        assert_eq!(table.view(first), Err(DeviceRefusal::Stale));
        assert!(!table.holds_compact(first.compact()));
        assert!(table.holds_compact(second.compact()));
        assert_eq!(table.mark_detached(first), Err(DeviceRefusal::Stale));
        Ok(())
    }

    /// The numbers of a kind of device in a description and of a state in the word of a slot,
    /// formats: written out, and read back.
    #[test]
    fn every_kind_and_state_keeps_its_number() {
        let kinds = [
            (DeviceKind::Keyboard, 0),
            (DeviceKind::Mouse, 1),
            (DeviceKind::Gamepad, 2),
            (DeviceKind::Touch, 3),
            (DeviceKind::Injected, 4),
        ];
        for (kind, number) in kinds {
            assert_eq!(kind.rank(), number);
            assert_eq!(DeviceKind::from_rank(number), Some(kind));
        }
        assert_eq!(DeviceKind::from_rank(kinds.len()), None);
        let states = [
            (DeviceState::Free, 0),
            (DeviceState::Claiming, 1),
            (DeviceState::Attached, 2),
            (DeviceState::Detached, 3),
        ];
        for (state, number) in states {
            assert_eq!(state.rank(), number);
            assert_eq!(split_word(slot_word(state, NonZeroU32::MIN)).0, state);
        }
        // A byte no state has reads as a free slot.
        assert_eq!(split_word(0xFF).0, DeviceState::Free);
    }

    #[test]
    fn every_path_keeps_its_number_in_a_description() -> Outcome {
        // The order of the design (§4): the number of a path is its place in it.
        let paths = [
            InputPath::WindowEvents,
            InputPath::RawInput,
            InputPath::Gilrs,
            InputPath::XInput,
            InputPath::GameInput,
            InputPath::GameController,
            InputPath::Injection,
            InputPath::Platform,
        ];
        for (number, path) in (0_usize..).zip(paths) {
            assert_eq!(path.rank(), number);
            assert_eq!(InputPath::from_rank(number), Some(path));
            let description = DeviceDescription { path, ..pad()? };
            assert_eq!(
                DeviceDescription::from_word(description.to_word()),
                Some(description)
            );
        }
        assert_eq!(InputPath::from_rank(paths.len()), None);
        Ok(())
    }

    #[test]
    fn a_view_never_mixes_a_device_with_the_next() -> Outcome {
        let description = pad()?.to_word();
        let first = NonZeroU32::MIN;
        let read = (DeviceState::Attached, first);
        // The slot freed and taken again between the two looks: no view.
        let taken_again = slot_word(DeviceState::Claiming, next_generation(first));
        assert_eq!(view_of(0, read, description, taken_again), None);
        let freed = slot_word(DeviceState::Free, next_generation(first));
        assert_eq!(view_of(0, read, description, freed), None);
        // Detached between the two looks: the same device, its description still its own.
        let detached = slot_word(DeviceState::Detached, first);
        let view = view_of(0, read, description, detached).ok_or("the same generation")?;
        assert_eq!(view.description, pad()?);
        assert_eq!(view.id.raw().generation(), first);
        Ok(())
    }
}
