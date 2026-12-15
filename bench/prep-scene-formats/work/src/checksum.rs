//! The reference receiver's sum: the same work for every candidate (README.md, « Le récepteur
//! de référence »). Every number is decoded in the type of its field, every text is seen; the
//! sums must be equal between candidates, or the measure is wrong.

use crate::fields;
use serde_json::{Value, json};

/// The field whose numbers are double precision; every other float is single precision.
const WIDE_FLOAT_KEY: &str = "position";
/// The field whose integers are `u32`.
const U32_KEY: &str = "flags";
/// The field whose integers are `i32`.
const I32_KEY: &str = "lives";

/// What a key says of the numbers under it, resolved once when the key is read (as a reader of
/// values resolves a field name to a field).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum KeyClass {
    /// Floats read as `f64`.
    Wide,
    /// Integers read as `u32`.
    U32,
    /// Integers read as `i32`.
    I32,
    /// Floats read as `f32`; integers refused.
    #[default]
    Other,
}

impl KeyClass {
    pub fn of(key: &str) -> Self {
        match key {
            WIDE_FLOAT_KEY => Self::Wide,
            U32_KEY => Self::U32,
            I32_KEY => Self::I32,
            _ => Self::Other,
        }
    }
}

/// The sums of one reading. Two readings of the same content are equal field by field.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Checksum {
    pub objects: u64,
    pub blocks: u64,
    pub numbers: u64,
    /// Wrapping sum of the bits of every number, in the type of its field.
    pub number_bits: u64,
    pub texts: u64,
    pub text_bytes: u64,
    /// Values that did not decode in the type of their field, and syntax errors: zero for a
    /// right reading.
    pub errors: u64,
}

impl Checksum {
    pub fn float(&mut self, class: KeyClass, value: f64) {
        match class {
            KeyClass::Wide => self.f64(value),
            KeyClass::Other => {
                // The decimal text of an f32 decoded as f64, then rounded, as serde_json, toml,
                // kdl and the readings by events do; RON reads the f32 directly.
                // `data::robust_f32` makes the two ways agree on every value of the data set.
                self.f32(value as f32);
            }
            KeyClass::U32 | KeyClass::I32 => self.errors += 1,
        }
    }

    pub fn f64(&mut self, value: f64) {
        self.number(value.to_bits());
    }

    pub fn f32(&mut self, value: f32) {
        self.number(u64::from(value.to_bits()));
    }

    pub fn int(&mut self, class: KeyClass, value: i64) {
        match class {
            KeyClass::U32 => match u32::try_from(value) {
                Ok(v) => self.u32(v),
                Err(_) => self.errors += 1,
            },
            KeyClass::I32 => match i32::try_from(value) {
                Ok(v) => self.i32(v),
                Err(_) => self.errors += 1,
            },
            KeyClass::Wide | KeyClass::Other => self.errors += 1,
        }
    }

    pub fn u32(&mut self, value: u32) {
        self.number(u64::from(value));
    }

    pub fn i32(&mut self, value: i32) {
        // The bits of the i64 the value widens to: the same in every reader.
        self.number(i64::from(value).cast_unsigned());
    }

    fn number(&mut self, bits: u64) {
        self.numbers += 1;
        self.number_bits = self.number_bits.wrapping_add(bits);
    }

    pub fn text(&mut self, text: &str) {
        self.text_of_length(text.len());
    }

    /// A text seen, known by its length alone.
    pub fn text_of_length(&mut self, length: usize) {
        self.texts += 1;
        self.text_bytes += length as u64;
    }

    pub fn add(&mut self, other: &Checksum) {
        self.objects += other.objects;
        self.blocks += other.blocks;
        self.numbers += other.numbers;
        self.number_bits = self.number_bits.wrapping_add(other.number_bits);
        self.texts += other.texts;
        self.text_bytes += other.text_bytes;
        self.errors += other.errors;
    }

    pub fn to_json(self) -> Value {
        json!({
            fields::OBJECTS: self.objects,
            fields::BLOCKS: self.blocks,
            "numbers": self.numbers,
            // As text: a JSON number past 2^53 loses digits in many readers.
            "number_bits": self.number_bits.to_string(),
            "texts": self.texts,
            "text_bytes": self.text_bytes,
            "errors": self.errors,
        })
    }

    /// The message of a reading that differs from the expected one, or `None`.
    pub fn differs(&self, expected: &Checksum, what: &str) -> Option<String> {
        (self != expected).then(|| {
            format!(
                "{what}: checksum {} differs from the expected {}",
                self.to_json(),
                expected.to_json()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_take_the_type_of_their_key() {
        let mut a = Checksum::default();
        a.float(KeyClass::of("position"), 0.1);
        a.float(KeyClass::of("mass"), 0.1);
        let mut b = Checksum::default();
        b.f64(0.1);
        b.f32(0.1);
        assert_eq!(a, b);
        a.int(KeyClass::of("flags"), -1);
        assert_eq!(a.errors, 1);
        a.int(KeyClass::of("lives"), -1);
        b.i32(-1);
        b.errors = 1;
        assert_eq!(a, b);
    }
}
