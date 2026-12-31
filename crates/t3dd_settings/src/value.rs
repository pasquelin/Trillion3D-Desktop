//! The value of a setting, as the registry holds it: one enumeration of 24 bytes for every
//! admitted type, stored densely, compared exactly, never converted. A field of a set of
//! settings turns into a value and back through `SettingType`, which only the admitted types
//! implement: what the derivation refuses is any other type, a type with interior
//! mutability first (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.3).

use core::fmt;

use t3dd_alloc::settings::{ArenaRetention, HugePages, Prefault, ReleaseOn, TrimOnPressure};
use t3dd_alloc::{AllocatorChoice, PoolLayout, PoolOverflow};
use t3dd_base::{ColorSpace, NameKey, Placement, Rate};
use t3dd_collections::{NameId, name_text};
use t3dd_command::LatePolicy;
use t3dd_command::settings::{PersistSync, Stemming};
use t3dd_journal::JournalLevel;
use t3dd_math::{Vec3, Vec4};

/// A value of a setting. A scalar (every variant but `Text` and `List`) is copied without
/// allocation; a text or a list is allocated by the thread that reads it, off the frame.
#[derive(Clone, Debug, Default)]
pub enum SettingValue {
    /// The empty value of an optional setting: a true value, which beats the weaker sources,
    /// never the absence of an entry.
    #[default]
    Empty,
    /// A boolean.
    Bool(bool),
    /// A signed integer.
    Signed(i64),
    /// An unsigned integer.
    Unsigned(u64),
    /// A finite float.
    Float(f64),
    /// A closed choice: the rank of its variant. A known color space is one too.
    Choice(u16),
    /// A rational rate, compared exactly, never as a float.
    Rate(Rate),
    /// An interned name: the profile a selector chooses.
    Name(NameId),
    /// A small vector of the maths (`Vec3`, `Vec4`), its unused lanes at zero.
    Vector([f32; VECTOR_LANES]),
    /// A name key kept in place, without heap: a color space a project names
    /// (`named:<key>`). Its text is made only when a command reads it.
    Key(PackedKey),
    /// A name key of the foundation (`NameKey`), kept in place the same way: what names a stage or
    /// an output
    /// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 45 (b)).
    NameKey(PackedKey),
    /// A text.
    Text(Box<str>),
    /// A list of values of one kind.
    List(Box<[SettingValue]>),
}

/// The lanes a value of a vector holds: those of the widest vector admitted, as `t3dd_math`
/// publishes its dimensions.
pub(crate) const VECTOR_LANES: usize = t3dd_math::VEC4_AXES;

/// Fixed (structure): the most bytes of a value, the invariant of the dense stores, which hold
/// one per setting. Exactly this on a target of 64-bit pointers; less where pointers are
/// narrower (the browser).
pub(crate) const SETTING_VALUE_BYTES: usize = 24;

const _: () = assert!(core::mem::size_of::<SettingValue>() <= SETTING_VALUE_BYTES);

impl SettingValue {
    /// The bytes the value holds beyond its own size: those of its text or of its items.
    pub(crate) fn heap_bytes(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::List(items) => {
                size_of_val::<[Self]>(items) + items.iter().map(Self::heap_bytes).sum::<usize>()
            }
            _ => 0,
        }
    }
}

impl PartialEq for SettingValue {
    /// Exact: two floats are equal when their bits are, so that `0.0` and `-0.0`, whose
    /// texts differ, are two values.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, Self::Empty) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Signed(a), Self::Signed(b)) => a == b,
            (Self::Unsigned(a), Self::Unsigned(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits(),
            (Self::Choice(a), Self::Choice(b)) => a == b,
            (Self::Rate(a), Self::Rate(b)) => a == b,
            (Self::Name(a), Self::Name(b)) => a == b,
            (Self::Key(a), Self::Key(b)) | (Self::NameKey(a), Self::NameKey(b)) => a == b,
            (Self::Vector(a), Self::Vector(b)) => {
                a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
            }
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            _ => false,
        }
    }
}

impl SettingValue {
    /// Whether the value allocates nothing to copy.
    pub const fn is_scalar(&self) -> bool {
        !matches!(self, Self::Text(_) | Self::List(_))
    }

    /// The value as a signed integer, when it is an integer that fits one.
    pub fn as_signed(&self) -> Option<i64> {
        match *self {
            Self::Signed(value) => Some(value),
            Self::Unsigned(value) => i64::try_from(value).ok(),
            _ => None,
        }
    }

    /// The value as an unsigned integer, when it is an integer that fits one.
    pub fn as_unsigned(&self) -> Option<u64> {
        match *self {
            Self::Unsigned(value) => Some(value),
            Self::Signed(value) => u64::try_from(value).ok(),
            _ => None,
        }
    }

    /// The value as a float: a float, or an integer that a float of 64 bits holds exactly.
    pub fn as_float(&self) -> Option<f64> {
        match *self {
            Self::Float(value) => Some(value),
            Self::Signed(value) => exact_float_of_signed(value),
            Self::Unsigned(value) => exact_float_of_unsigned(value),
            _ => None,
        }
    }

    /// The value as a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Self::Bool(value) => Some(value),
            _ => None,
        }
    }

    /// The value as a text.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Orders two numbers of the same kind: integers, floats, rates. `None` across kinds.
    pub fn compare_number(&self, other: &Self) -> Option<core::cmp::Ordering> {
        match (self, other) {
            (Self::Rate(a), Self::Rate(b)) => Some(compare_rates(*a, *b)),
            (Self::Float(_), _) | (_, Self::Float(_)) => {
                self.as_float()?.partial_cmp(&other.as_float()?)
            }
            _ => Some(wide_integer(self)?.cmp(&wide_integer(other)?)),
        }
    }
}

/// An integer of either sign, widened for a comparison.
fn wide_integer(value: &SettingValue) -> Option<i128> {
    match *value {
        SettingValue::Signed(value) => Some(i128::from(value)),
        SettingValue::Unsigned(value) => Some(i128::from(value)),
        _ => None,
    }
}

/// Orders two rates exactly, by their cross products.
fn compare_rates(a: Rate, b: Rate) -> core::cmp::Ordering {
    let left = u64::from(a.num()) * u64::from(b.den());
    let right = u64::from(b.num()) * u64::from(a.den());
    left.cmp(&right)
}

/// Fixed (standard): the greatest integer a float of 64 bits holds exactly, 2⁵³ (IEEE 754
/// binary64): an integer past it is refused where a float would hold it. The bound of the
/// reflection, `t3dd_reflect::EXACT_JSON_INTEGER`, unsigned: the settings read it here, for
/// the values and for the facts of a file.
pub(crate) const EXACT_FLOAT_INTEGER: u64 = t3dd_reflect::EXACT_JSON_INTEGER.unsigned_abs();

/// `value` as a float, when the float holds it exactly.
fn exact_float_of_signed(value: i64) -> Option<f64> {
    exact_float_of_unsigned(value.unsigned_abs()).map(
        |float| {
            if value < 0 { -float } else { float }
        },
    )
}

/// `value` as a float, when the float holds it exactly.
fn exact_float_of_unsigned(value: u64) -> Option<f64> {
    // Within 2⁵³ the conversion is exact; past it, refused rather than rounded.
    (value <= EXACT_FLOAT_INTEGER).then_some(value as f64)
}

impl fmt::Display for SettingValue {
    /// The canonical text: `null`, `true`, decimals, the shortest float that reads back,
    /// `#<rank>` for a choice, the text form of a rate, a name, a quoted text, a list in
    /// brackets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("null"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Signed(value) => write!(f, "{value}"),
            Self::Unsigned(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value:?}"),
            Self::Choice(rank) => write!(f, "#{rank}"),
            Self::Rate(rate) => write!(f, "{rate}"),
            Self::Name(name) => f.write_str(name_text(*name)),
            Self::Key(key) => match key.unpack() {
                Some(key) => write!(f, "named:{key}"),
                None => f.write_str("named:?"),
            },
            Self::NameKey(key) => match key.unpack() {
                Some(key) => f.write_str(key.as_str()),
                None => f.write_str("?"),
            },
            Self::Vector([x, y, z, w]) => write!(f, "[{x:?}, {y:?}, {z:?}, {w:?}]"),
            Self::Text(text) => write!(f, "{text:?}"),
            Self::List(items) => {
                f.write_str("[")?;
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?;
                }
                f.write_str("]")
            }
        }
    }
}

/// A value of another kind than the field holds, or past the width of its type: never
/// converted, never written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KindMismatch;

impl fmt::Display for KindMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the value is not of the kind the setting holds")
    }
}

impl std::error::Error for KindMismatch {}

/// A type a field of a set of settings may have: the closed list of `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md`
/// §3.3. The derivation writes a field through it; no other type is admitted, a structure of
/// settings nested in a set neither (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 45 (a),
/// `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md` point 55 (e)).
///
/// A type that changes behind a shared reference is refused where the set is declared, even
/// when its implementations, written by hand, hide it: a read of a setting is a plain load of a
/// field.
///
/// The limit of that refusal: the compiler tells a cell held in the value itself, not one behind a
/// pointer (`Box`, `Arc`…), as its own `Freeze` trait does, "not through an indirection". An
/// implementation written by hand must hold none there.
///
/// ```compile_fail,E0492
/// use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
/// use t3dd_reflect::{Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor};
/// use t3dd_settings::{KindMismatch, SettingType, SettingValue, Settings};
///
/// #[derive(Debug)]
/// pub struct Hidden(AtomicBool);
/// impl Clone for Hidden {
///     fn clone(&self) -> Self {
///         Self(AtomicBool::new(self.0.load(Relaxed)))
///     }
/// }
/// impl PartialEq for Hidden {
///     fn eq(&self, other: &Self) -> bool {
///         self.0.load(Relaxed) == other.0.load(Relaxed)
///     }
/// }
/// impl Reflected for Hidden {
///     const VALUE_KIND: ValueKind = ValueKind::Bool;
///     const TYPE_DESC: &'static TypeDesc = <bool as Reflected>::TYPE_DESC;
/// }
/// impl Reflect for Hidden {
///     fn type_desc(&self) -> &'static TypeDesc {
///         Self::TYPE_DESC
///     }
///     fn field(&self, _: usize) -> Option<&dyn Reflect> {
///         None
///     }
///     fn field_mut(&mut self, _: usize) -> Option<&mut dyn Reflect> {
///         None
///     }
///     fn set_from(&mut self, _: &dyn Reflect) -> Result<(), ReflectError> {
///         Err(ReflectError::TypeMismatch)
///     }
///     fn visit(&self, visitor: &mut dyn ValueVisitor) {
///         self.0.load(Relaxed).visit(visitor);
///     }
/// }
/// impl SettingType for Hidden {
///     fn to_value(&self) -> SettingValue {
///         SettingValue::Bool(self.0.load(Relaxed))
///     }
///     fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
///         bool::from_value(value).map(|flag| Self(AtomicBool::new(flag)))
///     }
/// }
///
/// /// A set that holds it.
/// #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
/// #[reflect(name = "hidden.settings", version = 1, default)]
/// #[settings(domain = "hidden", group = none)]
/// pub struct HiddenSettings {
///     /// The value that changes.
///     #[setting(default = Hidden(AtomicBool::new(true)), machine = none,
///               origin = "reasoning: a test", sources = "project", writer = author)]
///     pub value: Hidden,
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a type a setting may have",
    label = "a field of a set of settings",
    note = "a setting is a number, a boolean, a text, a name, a choice, a list, a vector, a rate, \
            or one of these that may be empty; a group of settings of its own is a set apart, \
            with its own `#[derive(Settings)]`, gathered with the others in an ordinary structure",
    note = "a type whose value changes behind a shared reference (a cell, a lock, an atomic) is \
            none of them: a read of a setting is a plain load of a field"
)]
pub trait SettingType {
    /// The value of the field.
    fn to_value(&self) -> SettingValue;
    /// A field made from `value`, of its kind and within the width of the type.
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch>
    where
        Self: Sized;
    /// Whether `value` makes a field of this type, without making it (so without allocating
    /// for a text).
    fn fits(value: &SettingValue) -> bool
    where
        Self: Sized,
    {
        Self::from_value(value).is_ok()
    }
    /// Writes `value` into the field; refused, the field is left as it was.
    fn assign(&mut self, value: &SettingValue) -> Result<(), KindMismatch>
    where
        Self: Sized,
    {
        *self = Self::from_value(value)?;
        Ok(())
    }
    /// Takes the field out of `value`, leaving there an empty value of its kind: a text or a
    /// list moves, nothing is copied nor freed.
    fn take_value(value: &mut SettingValue) -> Result<Self, KindMismatch>
    where
        Self: Sized,
    {
        Self::from_value(value)
    }
    /// The field as a value, moved: a text or a list is neither copied nor freed.
    fn into_value(self) -> SettingValue
    where
        Self: Sized,
    {
        self.to_value()
    }
    /// Moves `value` into the field and leaves the former value in `value`: how a version is
    /// applied at step 1c, without allocation for a scalar or a text.
    fn swap_value(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch>
    where
        Self: Sized,
    {
        let fresh = Self::from_value(value)?;
        *value = core::mem::replace(self, fresh).to_value();
        Ok(())
    }
}

impl SettingType for bool {
    fn to_value(&self) -> SettingValue {
        SettingValue::Bool(*self)
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        value.as_bool().ok_or(KindMismatch)
    }
}

/// Implements `SettingType` for the integers: a value of either sign is admitted when the
/// type holds it; a float never is.
macro_rules! integer_setting {
    ($($ty:ty => $variant:ident, $wide:ty, $read:ident;)*) => {$(
        impl SettingType for $ty {
            fn to_value(&self) -> SettingValue {
                SettingValue::$variant(<$wide>::from(*self))
            }
            fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
                value.$read().and_then(|wide| <$ty>::try_from(wide).ok()).ok_or(KindMismatch)
            }
        }
    )*};
}

integer_setting! {
    i8 => Signed, i64, as_signed;
    i16 => Signed, i64, as_signed;
    i32 => Signed, i64, as_signed;
    i64 => Signed, i64, as_signed;
    u8 => Unsigned, u64, as_unsigned;
    u16 => Unsigned, u64, as_unsigned;
    u32 => Unsigned, u64, as_unsigned;
    u64 => Unsigned, u64, as_unsigned;
}

impl SettingType for f64 {
    fn to_value(&self) -> SettingValue {
        SettingValue::Float(*self)
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        value
            .as_float()
            .filter(|float| float.is_finite())
            .ok_or(KindMismatch)
    }
}

impl SettingType for f32 {
    fn to_value(&self) -> SettingValue {
        SettingValue::Float(f64::from(*self))
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        let wide = f64::from_value(value)?;
        // Rounded to the nearest 32-bit float, which is what the field keeps; past the
        // range of a 32-bit float, refused.
        let narrow = wide as f32;
        narrow.is_finite().then_some(narrow).ok_or(KindMismatch)
    }
}

impl SettingType for Rate {
    fn to_value(&self) -> SettingValue {
        SettingValue::Rate(*self)
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        match *value {
            SettingValue::Rate(rate) => Ok(rate),
            // A whole rate given as an integer (`120` is 120/1), never a float.
            SettingValue::Unsigned(_) | SettingValue::Signed(_) => value
                .as_unsigned()
                .and_then(|hz| u32::try_from(hz).ok())
                .and_then(|hz| Rate::new(hz, 1).ok())
                .ok_or(KindMismatch),
            _ => Err(KindMismatch),
        }
    }
}

impl SettingType for NameId {
    fn to_value(&self) -> SettingValue {
        SettingValue::Name(*self)
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        match *value {
            SettingValue::Name(name) => Ok(name),
            _ => Err(KindMismatch),
        }
    }
}

impl SettingType for NameKey {
    /// Kept in place, packed: never a text, never a heap.
    fn to_value(&self) -> SettingValue {
        SettingValue::NameKey(PackedKey::pack(*self))
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        match value {
            SettingValue::NameKey(key) => key.unpack().ok_or(KindMismatch),
            _ => Err(KindMismatch),
        }
    }
}

impl SettingType for ColorSpace {
    /// A known space is a choice, by its rank in `ColorSpace::KNOWN`; a space a project
    /// names is its key, kept in place: never a text, never a heap.
    fn to_value(&self) -> SettingValue {
        match self {
            Self::Named(key) => SettingValue::Key(PackedKey::pack(*key)),
            known => rank_value(&ColorSpace::KNOWN, known),
        }
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        match value {
            SettingValue::Choice(rank) => of_rank(&ColorSpace::KNOWN, *rank),
            SettingValue::Key(key) => key.unpack().map(ColorSpace::Named).ok_or(KindMismatch),
            _ => Err(KindMismatch),
        }
    }
}

/// A closed choice as the rank of its variant in `table`, the table that lists its variants
/// (`SettingValue::Choice`); `Empty` for a choice the table does not hold.
fn rank_value<T: PartialEq>(table: &[T], choice: &T) -> SettingValue {
    table
        .iter()
        .position(|listed| listed == choice)
        .map_or(SettingValue::Empty, choice_value)
}

/// The choice of `table` at `rank`; a rank past the table is refused.
fn of_rank<T: Copy>(table: &[T], rank: u16) -> Result<T, KindMismatch> {
    table.get(usize::from(rank)).copied().ok_or(KindMismatch)
}

/// Implements `SettingType` for the closed choices of the crates under the settings: the level
/// of the journal, the choices of the memory, the placement of the frame workers, the choices
/// of the commands. Each is its rank (`rank`, by `t3dd_base::define_choice_table!`,
/// `SettingValue::Choice`), read back by `from_rank`, as `#[derive(SettingChoice)]` writes for a
/// choice of a crate above; a rank past the table is refused. A setting holds the type of its
/// crate itself: none is copied variant by variant.
macro_rules! closed_choice_setting {
    ($($ty:ty),* $(,)?) => {
        $(
            impl SettingType for $ty {
                fn to_value(&self) -> SettingValue {
                    choice_value(self.rank())
                }
                fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
                    match value {
                        SettingValue::Choice(rank) => {
                            <$ty>::from_rank(usize::from(*rank)).ok_or(KindMismatch)
                        }
                        _ => Err(KindMismatch),
                    }
                }
            }
        )*
    };
}

closed_choice_setting!(
    JournalLevel,
    ArenaRetention,
    PoolOverflow,
    PoolLayout,
    TrimOnPressure,
    ReleaseOn,
    Prefault,
    HugePages,
    AllocatorChoice,
    Placement,
    PersistSync,
    Stemming,
    LatePolicy,
);

/// A `NameKey` packed in 22 bytes, so that a value stays within `SETTING_VALUE_BYTES`: its
/// length, then its letters as one number in base 37 (`a`–`z`, `0`–`9`, `_`), 31 of them at
/// most, which fits 21 bytes. Packed and unpacked without allocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PackedKey {
    len: u8,
    digits: [u8; PACKED_KEY_BYTES],
}

/// Fixed (structure): the bytes of the number of a packed key, the fewest that hold the
/// greatest: 37^31 < 2^168 (checked below).
const PACKED_KEY_BYTES: usize = 21;
/// Fixed (format): the letters of a key, in the order of their digits: those of a `NameKey`.
const KEY_LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
/// The base of the number: the count of letters.
const KEY_BASE: u128 = KEY_LETTERS.len() as u128;
/// The bytes of one limb of the number.
const LIMB_BYTES: usize = size_of::<u64>();
/// The limbs of the number of a packed key.
const LIMBS: usize = PACKED_KEY_BYTES.div_ceil(LIMB_BYTES);

/// Whether the greatest number of a key, 37^`NAME_KEY_MAX_BYTES` − 1, fits the bytes of a
/// packed key (more than 16 of them, the third limb holding the rest).
const fn packed_key_fits() -> bool {
    let mut limbs = [0_u64; LIMBS];
    limbs[0] = 1;
    let mut letters = 0;
    while letters < t3dd_base::NAME_KEY_MAX_BYTES {
        let mut carry: u128 = 0;
        let mut at = 0;
        while at < limbs.len() {
            let wide = limbs[at] as u128 * KEY_BASE + carry;
            // Truncation wanted: the limb keeps the low 64 bits, the high ones carry on.
            limbs[at] = wide as u64;
            carry = wide >> u64::BITS;
            at += 1;
        }
        if carry != 0 {
            return false;
        }
        letters += 1;
    }
    // The bits of the last limb the packed bytes keep.
    let high_bits = PACKED_KEY_BYTES * u8::BITS as usize - (LIMBS - 1) * u64::BITS as usize;
    high_bits < u64::BITS as usize && limbs[LIMBS - 1] < (1_u64 << high_bits)
}

// The longest key fits the packed bytes, past the first two limbs.
const _: () = assert!(PACKED_KEY_BYTES > size_of::<u128>() && packed_key_fits());

impl PackedKey {
    /// The key `key`, packed.
    pub fn pack(key: NameKey) -> Self {
        let text = key.as_str().as_bytes();
        let mut limbs = [0_u64; LIMBS];
        // The last letter first: the first letter is the lowest digit.
        for byte in text.iter().rev() {
            let digit = KEY_LETTERS
                .iter()
                .position(|letter| letter == byte)
                .and_then(|digit| u128::try_from(digit).ok())
                .unwrap_or_default();
            let mut carry = digit;
            for limb in &mut limbs {
                let wide = u128::from(*limb) * KEY_BASE + carry;
                let (low, high) = split(wide);
                *limb = low;
                carry = u128::from(high);
            }
        }
        let mut digits = [0_u8; PACKED_KEY_BYTES];
        for (at, byte) in limbs
            .iter()
            .flat_map(|limb| limb.to_le_bytes())
            .take(PACKED_KEY_BYTES)
            .enumerate()
        {
            digits[at] = byte;
        }
        Self {
            len: t3dd_base::saturated_u8(text.len()),
            digits,
        }
    }

    /// The key, unpacked; always one for a key packed by `pack`.
    pub fn unpack(self) -> Option<NameKey> {
        let mut limbs = [0_u64; LIMBS];
        for (at, chunk) in self.digits.chunks(LIMB_BYTES).enumerate() {
            let mut bytes = [0_u8; LIMB_BYTES];
            bytes[..chunk.len()].copy_from_slice(chunk);
            limbs[at] = u64::from_le_bytes(bytes);
        }
        let mut text = [0_u8; t3dd_base::NAME_KEY_MAX_BYTES];
        let len = usize::from(self.len).min(text.len());
        for letter in text.iter_mut().take(len) {
            let mut remainder = 0_u128;
            for limb in limbs.iter_mut().rev() {
                let wide = (remainder << u64::BITS) | u128::from(*limb);
                let (low, _) = split(wide / KEY_BASE);
                *limb = low;
                remainder = wide % KEY_BASE;
            }
            *letter = usize::try_from(remainder)
                .ok()
                .and_then(|digit| KEY_LETTERS.get(digit))
                .copied()
                .unwrap_or(b'_');
        }
        // Packed from a key: its letters make one again.
        core::str::from_utf8(&text[..len])
            .ok()
            .and_then(|text| NameKey::new(text).ok())
    }
}

impl core::fmt::Debug for PackedKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.unpack() {
            Some(key) => write!(f, "PackedKey({key})"),
            None => f.write_str("PackedKey(?)"),
        }
    }
}

/// The low and the high 64 bits of `wide`.
fn split(wide: u128) -> (u64, u64) {
    let bytes = wide.to_le_bytes();
    let mut low = [0_u8; LIMB_BYTES];
    let mut high = [0_u8; LIMB_BYTES];
    low.copy_from_slice(&bytes[..LIMB_BYTES]);
    high.copy_from_slice(&bytes[LIMB_BYTES..]);
    (u64::from_le_bytes(low), u64::from_le_bytes(high))
}

impl SettingType for String {
    fn to_value(&self) -> SettingValue {
        SettingValue::Text(Box::from(self.as_str()))
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        value.as_text().map(String::from).ok_or(KindMismatch)
    }
    fn fits(value: &SettingValue) -> bool {
        value.as_text().is_some()
    }
    fn take_value(value: &mut SettingValue) -> Result<Self, KindMismatch> {
        match value {
            SettingValue::Text(text) => Ok(core::mem::take(text).into_string()),
            _ => Err(KindMismatch),
        }
    }
    fn into_value(self) -> SettingValue {
        SettingValue::Text(self.into_boxed_str())
    }
    /// Swaps the text without allocating: the box of the value becomes the string of the
    /// field, and the former string the box of the value (a string made from a box has no
    /// spare capacity to shrink).
    fn swap_value(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch> {
        let SettingValue::Text(text) = value else {
            return Err(KindMismatch);
        };
        let fresh = core::mem::take(text).into_string();
        *text = core::mem::replace(self, fresh).into_boxed_str();
        Ok(())
    }
}

impl<T: SettingType> SettingType for Option<T> {
    fn to_value(&self) -> SettingValue {
        self.as_ref()
            .map_or(SettingValue::Empty, SettingType::to_value)
    }
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        match value {
            SettingValue::Empty => Ok(None),
            present => T::from_value(present).map(Some),
        }
    }
    fn fits(value: &SettingValue) -> bool {
        match value {
            SettingValue::Empty => true,
            present => T::fits(present),
        }
    }
    fn take_value(value: &mut SettingValue) -> Result<Self, KindMismatch> {
        match value {
            SettingValue::Empty => Ok(None),
            present => T::take_value(present).map(Some),
        }
    }
    fn into_value(self) -> SettingValue {
        self.map_or(SettingValue::Empty, SettingType::into_value)
    }
    /// The value inside moves as its type moves it, present on both sides or on one: from
    /// empty to present and back, a text or a list is neither copied nor freed.
    fn swap_value(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch> {
        let present = !matches!(value, SettingValue::Empty);
        match (self.as_mut(), present) {
            (Some(inner), true) => inner.swap_value(value),
            (None, false) => Ok(()),
            (None, true) => {
                *self = Some(T::take_value(value)?);
                // A text or a list taken leaves an empty box, a scalar holds no heap: the
                // value becomes empty, the former state of the field.
                *value = SettingValue::Empty;
                Ok(())
            }
            (Some(_), false) => {
                *value = self
                    .take()
                    .map_or(SettingValue::Empty, SettingType::into_value);
                Ok(())
            }
        }
    }
}

/// Implements `SettingType` for a small vector of the maths: its lanes, the unused ones at
/// zero; finite, never converted from anything else.
macro_rules! vector_setting {
    ($ty:ty, $lanes:expr) => {
        impl SettingType for $ty {
            fn to_value(&self) -> SettingValue {
                const LANES: usize = $lanes;
                let mut lanes = [0.0; VECTOR_LANES];
                lanes[..LANES].copy_from_slice(&self.to_array());
                SettingValue::Vector(lanes)
            }
            fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
                const LANES: usize = $lanes;
                let SettingValue::Vector(lanes) = value else {
                    return Err(KindMismatch);
                };
                let mut used = [0.0; LANES];
                used.copy_from_slice(&lanes[..LANES]);
                if used.iter().all(|lane| lane.is_finite()) {
                    Ok(<$ty>::from_array(used))
                } else {
                    Err(KindMismatch)
                }
            }
        }
    };
}

vector_setting!(Vec3, t3dd_math::AXES);
vector_setting!(Vec4, t3dd_math::VEC4_AXES);

/// The value of the closed choice of `rank`, the one the derivation `SettingChoice` writes
/// (`SettingValue::Choice`), for a choice written by hand and for a test; `Empty` past a rank
/// of 16 bits.
pub fn choice_value(rank: usize) -> SettingValue {
    u16::try_from(rank).map_or(SettingValue::Empty, SettingValue::Choice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_fit_or_are_refused() {
        assert_eq!(u8::from_value(&SettingValue::Unsigned(255)), Ok(255));
        assert_eq!(
            u8::from_value(&SettingValue::Unsigned(256)),
            Err(KindMismatch)
        );
        assert_eq!(i8::from_value(&SettingValue::Signed(-128)), Ok(-128));
        assert_eq!(
            u32::from_value(&SettingValue::Signed(-1)),
            Err(KindMismatch)
        );
        assert_eq!(u32::from_value(&SettingValue::Signed(7)), Ok(7));
        assert_eq!(
            u32::from_value(&SettingValue::Float(2.0)),
            Err(KindMismatch)
        );
        assert_eq!(
            u32::from_value(&SettingValue::Text("3".into())),
            Err(KindMismatch)
        );
    }

    #[test]
    fn floats_take_exact_integers_and_refuse_the_rest() {
        assert_eq!(f64::from_value(&SettingValue::Unsigned(3)), Ok(3.0));
        assert_eq!(f64::from_value(&SettingValue::Signed(-3)), Ok(-3.0));
        assert_eq!(
            f64::from_value(&SettingValue::Unsigned(u64::MAX)),
            Err(KindMismatch)
        );
        assert_eq!(
            f32::from_value(&SettingValue::Float(1e39)),
            Err(KindMismatch)
        );
        assert_eq!(
            f64::from_value(&SettingValue::Bool(true)),
            Err(KindMismatch)
        );
        assert_eq!(
            exact_float_of_unsigned(EXACT_FLOAT_INTEGER),
            Some(9_007_199_254_740_992.0)
        );
        assert_eq!(exact_float_of_unsigned(EXACT_FLOAT_INTEGER + 1), None);
    }

    #[test]
    fn floats_compare_by_their_bits() {
        assert_ne!(SettingValue::Float(0.0), SettingValue::Float(-0.0));
        assert_eq!(SettingValue::Float(1.5), SettingValue::Float(1.5));
        assert_ne!(SettingValue::Signed(1), SettingValue::Unsigned(1));
    }

    #[test]
    fn numbers_order_across_widths() {
        use core::cmp::Ordering::{Greater, Less};
        let rate = |num, den| SettingValue::Rate(Rate::new_const(num, den));
        assert_eq!(rate(24000, 1001).compare_number(&rate(24, 1)), Some(Less));
        assert_eq!(
            SettingValue::Signed(-1).compare_number(&SettingValue::Unsigned(0)),
            Some(Less)
        );
        assert_eq!(
            SettingValue::Float(2.5).compare_number(&SettingValue::Unsigned(2)),
            Some(Greater)
        );
        assert_eq!(
            SettingValue::Bool(true).compare_number(&SettingValue::Unsigned(2)),
            None
        );
    }

    #[test]
    fn rates_read_whole_integers_but_no_float() {
        assert_eq!(
            Rate::from_value(&SettingValue::Unsigned(120)),
            Ok(Rate::new_const(120, 1))
        );
        assert_eq!(
            Rate::from_value(&SettingValue::Float(120.0)),
            Err(KindMismatch)
        );
        assert_eq!(
            Rate::from_value(&SettingValue::Unsigned(0)),
            Err(KindMismatch)
        );
    }

    #[test]
    fn texts_swap_without_losing_either() {
        let mut field = String::from("old");
        let mut value = SettingValue::Text("new".into());
        assert_eq!(field.swap_value(&mut value), Ok(()));
        assert_eq!(field, "new");
        assert_eq!(value, SettingValue::Text("old".into()));
    }

    #[test]
    fn optional_values_are_empty_or_present() {
        let mut field: Option<Rate> = Some(Rate::new_const(60, 1));
        assert_eq!(field.assign(&SettingValue::Empty), Ok(()));
        assert_eq!(field, None);
        assert_eq!(field.to_value(), SettingValue::Empty);
        let rate = Rate::new_const(24000, 1001);
        assert_eq!(field.assign(&SettingValue::Rate(rate)), Ok(()));
        assert_eq!(field, Some(rate));
    }

    /// Each choice of `all` is the rank of its variant, and comes back from it; a rank past
    /// the table and a value of another kind are refused.
    fn ranks_round_trip<T: SettingType + Copy + PartialEq + fmt::Debug>(all: &[T]) {
        for (rank, choice) in all.iter().enumerate() {
            let value = choice.to_value();
            assert_eq!(value, choice_value(rank), "{choice:?}");
            assert_eq!(T::from_value(&value), Ok(*choice));
        }
        assert!(T::from_value(&choice_value(all.len())).is_err());
        assert!(T::from_value(&SettingValue::Unsigned(0)).is_err());
    }

    #[test]
    fn the_choices_of_the_crates_under_the_settings_are_their_ranks() {
        ranks_round_trip(&JournalLevel::ALL);
        ranks_round_trip(&ArenaRetention::ALL);
        ranks_round_trip(&PoolOverflow::ALL);
        ranks_round_trip(&PoolLayout::ALL);
        ranks_round_trip(&TrimOnPressure::ALL);
        ranks_round_trip(&ReleaseOn::ALL);
        ranks_round_trip(&Prefault::ALL);
        ranks_round_trip(&HugePages::ALL);
        ranks_round_trip(&AllocatorChoice::ALL);
        ranks_round_trip(&Placement::ALL);
        ranks_round_trip(&PersistSync::ALL);
        ranks_round_trip(&Stemming::ALL);
        ranks_round_trip(&LatePolicy::ALL);
    }

    #[test]
    fn color_spaces_are_choices_or_named_keys() {
        for (rank, space) in ColorSpace::KNOWN.iter().enumerate() {
            assert_eq!(space.to_value(), choice_value(rank));
            assert_eq!(ColorSpace::from_value(&choice_value(rank)), Ok(*space));
        }
        let key = t3dd_base::test_support::name_key("studio_log");
        // A name key is kept in place, its own kind: never taken for a named space.
        assert_eq!(NameKey::from_value(&key.to_value()), Ok(key));
        assert_eq!(key.to_value().to_string(), "studio_log");
        assert!(ColorSpace::from_value(&key.to_value()).is_err());
        assert!(NameKey::from_value(&SettingValue::Text("studio_log".into())).is_err());
        let named = ColorSpace::Named(key);
        assert_eq!(ColorSpace::from_value(&named.to_value()), Ok(named));
        assert!(named.to_value().is_scalar());
        assert_eq!(named.to_value().to_string(), "named:studio_log");
        assert_eq!(
            ColorSpace::from_value(&SettingValue::Text("studio_log".into())),
            Err(KindMismatch)
        );
        // Every letter, the longest key: packed and unpacked unchanged.
        for text in [
            "a",
            "z9_",
            "abcdefghijklmnopqrstuvwxyz01234",
            "a_________________________9999z",
        ] {
            let key = t3dd_base::test_support::name_key(text);
            assert_eq!(PackedKey::pack(key).unpack(), Some(key), "{text}");
        }
        assert_eq!(
            ColorSpace::from_value(&choice_value(ColorSpace::KNOWN.len())),
            Err(KindMismatch)
        );
    }

    #[test]
    fn canonical_texts() {
        let list = SettingValue::List(Box::new([
            SettingValue::Unsigned(1),
            SettingValue::Float(0.5),
        ]));
        assert_eq!(list.to_string(), "[1, 0.5]");
        assert_eq!(SettingValue::Empty.to_string(), "null");
        assert_eq!(SettingValue::Text("a\"b".into()).to_string(), "\"a\\\"b\"");
        assert_eq!(
            SettingValue::Rate(Rate::new_const(24000, 1001)).to_string(),
            "24000/1001"
        );
        assert_eq!(SettingValue::Choice(2).to_string(), "#2");
    }
}
