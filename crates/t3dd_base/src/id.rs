//! Identifiers: stable identities of the objects of a document, their source, the session
//! counters, asset identities and players.

use core::fmt;

use crate::error::BaseError;
use crate::text::{HEX_DIGITS_64, HEX_DIGITS_128, halves, parse_hex_lower, write_ascii, write_hex};

/// Fixed (format): the position of the dash in the text of a `StableId`, past the 16
/// hexadecimal digits of its session part.
const STABLE_ID_DASH_AT: usize = HEX_DIGITS_64;

/// Fixed (format): the length of the text of a `StableId`: 16 hexadecimal digits, a dash,
/// 16 digits.
pub const STABLE_ID_TEXT_BYTES: usize = STABLE_ID_DASH_AT + 1 + HEX_DIGITS_64;

/// Fixed (format): the length of the text of an `AssetId`: 32 hexadecimal digits.
pub const ASSET_ID_TEXT_BYTES: usize = HEX_DIGITS_128;

/// Fixed (structure): the bit of the session part that marks a derived identity (the
/// highest bit of the 128): 0 for a drawn identity, 1 for a derived one, so the two
/// families never meet.
const DERIVED_BIT: u128 = 1 << (u128::BITS - 1);

/// Fixed (structure): the same bit, in the 64 bits of a session seed.
const SEED_DERIVED_BIT: u64 = 1 << (u64::BITS - 1);

/// Fixed (format): the form named by `base.text_invalid` when a `StableId` cannot be read.
const STABLE_ID_TEXT_FORM: &str =
    "`<16 lowercase hexadecimal digits>-<16 lowercase hexadecimal digits>`";
/// Fixed (format): the form named when an `AssetId` cannot be read.
const ASSET_ID_TEXT_FORM: &str = "32 lowercase hexadecimal digits";

/// The stable identity of an object of a document: 64 bits of session seed, then 64 bits
/// of rank. Unique without coordination between machines, never reused. Creating one is
/// never on the path of a frame: running objects have handles.
///
/// Text form, stable from one version to the next: `<session part>-<rank>`, each 16
/// lowercase hexadecimal digits (`3f2a9c0d81e4b7a2-0000000000000017`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StableId(u128);

impl StableId {
    /// An identity from its 128 bits, as saved.
    #[inline]
    pub const fn from_bits(bits: u128) -> Self {
        Self(bits)
    }

    /// A derived identity (computed from other identities): the 128 bits with the
    /// derived bit set, whatever it was.
    #[inline]
    pub const fn derived_from_bits(bits: u128) -> Self {
        Self(bits | DERIVED_BIT)
    }

    /// The identity of rank `rank` in the session of `session`.
    #[inline]
    pub const fn from_parts(session: u64, rank: u64) -> Self {
        // Widening casts: exact.
        Self(((session as u128) << 64) | rank as u128)
    }

    /// The 128 bits.
    #[inline]
    pub const fn to_bits(self) -> u128 {
        self.0
    }

    /// The session part, high 64 bits.
    #[inline]
    pub const fn session_part(self) -> u64 {
        halves(self.0).0
    }

    /// The rank, low 64 bits.
    #[inline]
    pub const fn rank(self) -> u64 {
        halves(self.0).1
    }

    /// Whether the identity is derived from others (highest bit set) rather than drawn.
    #[inline]
    pub const fn is_derived(self) -> bool {
        self.0 & DERIVED_BIT != 0
    }

    /// Writes the 33 bytes of the text form.
    pub fn write_text(self, out: &mut [u8; STABLE_ID_TEXT_BYTES]) {
        let (session, rank) = halves(self.0);
        write_hex(&session.to_be_bytes(), &mut out[..STABLE_ID_DASH_AT]);
        out[STABLE_ID_DASH_AT] = b'-';
        write_hex(&rank.to_be_bytes(), &mut out[STABLE_ID_DASH_AT + 1..]);
    }

    /// Reads the text form; upper case is refused, as any other text.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: STABLE_ID_TEXT_FORM,
        };
        let bytes = text.as_bytes();
        if bytes.len() != STABLE_ID_TEXT_BYTES || bytes[STABLE_ID_DASH_AT] != b'-' {
            return Err(invalid);
        }
        let session = parse_hex_lower(&bytes[..STABLE_ID_DASH_AT]).ok_or(invalid)?;
        let rank = parse_hex_lower(&bytes[STABLE_ID_DASH_AT + 1..]).ok_or(invalid)?;
        Ok(Self((session << 64) | rank))
    }
}

impl fmt::Display for StableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; STABLE_ID_TEXT_BYTES];
        self.write_text(&mut out);
        write_ascii(&out, f)
    }
}

impl fmt::Debug for StableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "StableId({self})")
    }
}

/// The seed of the stable identities of a session, the session part of each. A drawn
/// seed has its highest bit at 0: the facade clears it on a seed drawn from entropy, and
/// the setting `id.session_seed`, the header of a script and `IdSource::new` refuse a seed
/// that has it.
///
/// Text form: 16 lowercase hexadecimal digits, as the session part of a `StableId`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SessionSeed(pub u64);

/// Fixed (format): the length of the text of a `SessionSeed`: 16 hexadecimal digits.
pub const SESSION_SEED_TEXT_BYTES: usize = HEX_DIGITS_64;

/// Fixed (format): the form named by `base.text_invalid` when a seed cannot be read.
const SESSION_SEED_TEXT_FORM: &str = "a session seed: 16 lowercase hexadecimal digits";

impl SessionSeed {
    /// A seed from drawn bits, the derived bit cleared.
    #[inline]
    pub const fn from_drawn_bits(bits: u64) -> Self {
        Self(bits & !SEED_DERIVED_BIT)
    }

    /// Whether the seed may be a drawn one: its highest bit is 0.
    #[inline]
    pub const fn is_drawn(self) -> bool {
        self.0 & SEED_DERIVED_BIT == 0
    }

    /// Writes the 16 bytes of the text form.
    pub fn write_text(self, out: &mut [u8; SESSION_SEED_TEXT_BYTES]) {
        write_hex(&self.0.to_be_bytes(), out);
    }

    /// Reads the text form: refused when unreadable (`base.text_invalid`), and when the
    /// seed is not a drawn one (`base.session_seed_not_drawn`).
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: SESSION_SEED_TEXT_FORM,
        };
        if text.len() != SESSION_SEED_TEXT_BYTES {
            return Err(invalid);
        }
        let bits = parse_hex_lower(text.as_bytes())
            .and_then(|bits| u64::try_from(bits).ok())
            .ok_or(invalid)?;
        let seed = Self(bits);
        if seed.is_drawn() {
            Ok(seed)
        } else {
            Err(BaseError::SessionSeedNotDrawn)
        }
    }
}

impl fmt::Display for SessionSeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; SESSION_SEED_TEXT_BYTES];
        self.write_text(&mut out);
        write_ascii(&out, f)
    }
}

/// A source of stable identities: a plain value, without atomics, that its owner moves
/// forward, saves and restores. It is not shared: two parallel creators each receive a
/// disjoint range (`split`), in an order fixed by the caller, never by the clock. It is
/// not `Clone`, since two copies would hand out the same identities.
#[derive(Debug, PartialEq, Eq)]
pub struct IdSource {
    seed: SessionSeed,
    next: u64,
    /// The first rank this source may not hand out.
    end: u64,
}

impl IdSource {
    /// A source that hands out ranks from `next` on, as restored from `state`. A seed that
    /// is not a drawn one is refused (`base.session_seed_not_drawn`): its identities would
    /// meet the derived ones.
    #[inline]
    pub const fn new(seed: SessionSeed, next: u64) -> Result<Self, BaseError> {
        if !seed.is_drawn() {
            return Err(BaseError::SessionSeedNotDrawn);
        }
        Ok(Self {
            seed,
            next,
            end: u64::MAX,
        })
    }

    /// The next identity.
    ///
    /// # Panics
    ///
    /// When the range of this source is used up. A source from `new` holds every rank up
    /// to `u64::MAX`, which no session reaches; a source from `split` holds the count its
    /// caller asked for, and asking for more is a defect of that caller.
    #[inline]
    pub const fn next(&mut self) -> StableId {
        assert!(
            self.next < self.end,
            "this source of stable ids has used up its range"
        );
        let id = StableId::from_parts(self.seed.0, self.next);
        self.next += 1;
        id
    }

    /// Hands a disjoint range of `count` ranks to another creator, and moves past it:
    /// deterministic, given the order of the calls.
    ///
    /// A part is not saved: it lives for the work it was handed to, and its creator saves
    /// the state of the source it came from, which has already moved past the part. A part
    /// saved by `state` and given back to `new` would lose its end, and hand out the
    /// identities of its source.
    ///
    /// # Panics
    ///
    /// When `count` is more than this source has left (`remaining`): asking for a range
    /// that does not exist is a defect of the caller, refused at once rather than met
    /// later as a shorter part.
    pub const fn split(&mut self, count: u64) -> IdSource {
        assert!(
            count <= self.remaining(),
            "this source of stable ids has not that many ranks left to split"
        );
        let part = IdSource {
            seed: self.seed,
            next: self.next,
            end: self.next + count,
        };
        self.next += count;
        part
    }

    /// How many identities this source can still hand out.
    #[inline]
    pub const fn remaining(&self) -> u64 {
        self.end - self.next
    }

    /// The seed and the next rank, saved with a session or a script and given back to
    /// `new` to resume the same sequence. Only a source made by `new` is saved this way:
    /// `new` gives back every rank up to `u64::MAX`, so the end of a part from `split` is
    /// not in its state, and a part is not saved (see `split`).
    #[inline]
    pub const fn state(&self) -> (SessionSeed, u64) {
        (self.seed, self.next)
    }
}

/// A monotonic counter with one owner (invocation numbers, numbers of the records of the
/// journal), without atomics: an owner whose number is read by other threads publishes it
/// itself. It is not `Clone`, since two copies would issue the same numbers.
#[derive(Debug, PartialEq, Eq)]
pub struct SessionCounter {
    next: u64,
}

impl SessionCounter {
    /// A counter whose first number is `first`.
    #[inline]
    pub const fn starting_at(first: u64) -> Self {
        Self { next: first }
    }

    /// Issues the next number.
    ///
    /// # Panics
    ///
    /// When asked past `u64::MAX − 1`, its last number, which takes centuries at a billion
    /// numbers a second: the counter never wraps to a number it already issued.
    #[inline]
    pub const fn issue(&mut self) -> u64 {
        let issued = self.next;
        self.next = match self.next.checked_add(1) {
            Some(next) => next,
            None => panic!(
                "a session counter issues numbers up to u64::MAX - 1, and has issued them all"
            ),
        };
        issued
    }

    /// The number the next `issue` returns, below `u64::MAX`. `u64::MAX` means the counter
    /// is used up: it is never issued, and the next `issue` panics.
    #[inline]
    pub const fn peek(&self) -> u64 {
        self.next
    }
}

/// The identity of an asset, independent of its path: 128 random bits, without date or
/// rank. Moving or renaming an asset breaks no link. Drawn by the tools (never in a
/// frame); re-exported by the identity module of the ECS.
///
/// Text form: 32 lowercase hexadecimal digits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetId(u128);

impl AssetId {
    /// An identity from its 128 bits.
    #[inline]
    pub const fn from_bits(bits: u128) -> Self {
        Self(bits)
    }

    /// The 128 bits.
    #[inline]
    pub const fn to_bits(self) -> u128 {
        self.0
    }

    /// Writes the 32 bytes of the text form.
    pub fn write_text(self, out: &mut [u8; ASSET_ID_TEXT_BYTES]) {
        write_hex(&self.0.to_be_bytes(), out);
    }

    /// Reads the text form; upper case is refused, as any other text.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        let invalid = BaseError::TextInvalid {
            expected: ASSET_ID_TEXT_FORM,
        };
        if text.len() != ASSET_ID_TEXT_BYTES {
            return Err(invalid);
        }
        parse_hex_lower(text.as_bytes()).map(Self).ok_or(invalid)
    }
}

impl fmt::Display for AssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = [0u8; ASSET_ID_TEXT_BYTES];
        self.write_text(&mut out);
        write_ascii(&out, f)
    }
}

impl fmt::Debug for AssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AssetId({self})")
    }
}

/// A display, by the native identity the system gives it, compared as it is: shared by the
/// presentation (the displays it reads) and the graphics card (the displays an adapter drives).
/// It has no sense but equality: no order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DisplayKey(pub u64);

/// A player, 32 bits. A number is never reused in a world; the commands of the game carry
/// one. Two values are reserved: `WORLD`, a command sent by a system, and `FIRST_LOCAL`,
/// the player of a solo game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct PlayerId(u32);

impl PlayerId {
    /// Fixed (format): a command sent by a system, not by a player: the highest number, out
    /// of the range that the table of players hands out from zero.
    pub const WORLD: Self = Self(u32::MAX);

    /// Fixed (format): the player of a solo game, the first one of a machine.
    pub const FIRST_LOCAL: Self = Self(0);

    /// A player from its number, as handed out by the table of players.
    #[inline]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// The number of the player.
    #[inline]
    pub const fn to_raw(self) -> u32 {
        self.0
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HasErrorCode;
    use crate::error::codes;
    use crate::test_support::Outcome;

    #[test]
    fn stable_id_text_roundtrip() {
        assert_eq!(STABLE_ID_DASH_AT, 16);
        assert_eq!((DERIVED_BIT, SEED_DERIVED_BIT), (1 << 127, 1 << 63));
        let id = StableId::from_parts(0x3f2a_9c0d_81e4_b7a2, 0x17);
        let mut out = [0u8; STABLE_ID_TEXT_BYTES];
        id.write_text(&mut out);
        assert_eq!(&out, b"3f2a9c0d81e4b7a2-0000000000000017");
        assert_eq!(StableId::parse("3f2a9c0d81e4b7a2-0000000000000017"), Ok(id));
        assert_eq!(id.to_string(), "3f2a9c0d81e4b7a2-0000000000000017");
        assert_eq!(
            (id.session_part(), id.rank()),
            (0x3f2a_9c0d_81e4_b7a2, 0x17)
        );
        assert!(!id.is_derived());
        let derived = StableId::derived_from_bits(id.to_bits());
        assert!(derived.is_derived());
        assert_eq!(StableId::parse(&derived.to_string()), Ok(derived));
        for text in [
            "",
            "3F2A9C0D81E4B7A2-0000000000000017",
            "3f2a9c0d81e4b7a2_0000000000000017",
            "3f2a9c0d81e4b7a2-000000000000017",
            "3f2a9c0d81e4b7a20000000000000017",
            "3f2a9c0d81e4b7a2-00000000000000g7",
        ] {
            assert_eq!(
                StableId::parse(text).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{text}"
            );
        }
    }

    #[test]
    fn id_source_replays_and_splits_disjoint() -> Outcome {
        let seed = SessionSeed::from_drawn_bits(u64::MAX);
        assert!(seed.is_drawn());
        assert!(!SessionSeed(u64::MAX).is_drawn());
        assert_eq!(
            IdSource::new(SessionSeed(u64::MAX), 0),
            Err(BaseError::SessionSeedNotDrawn)
        );

        let mut source = IdSource::new(seed, 5)?;
        let first = source.next();
        assert_eq!(first, StableId::from_parts(seed.0, 5));
        let saved = source.state();
        let mut part = source.split(3);
        assert_eq!(part.remaining(), 3);
        let after_split = source.next();
        assert_eq!(after_split.rank(), 9);
        let handed: [StableId; 3] = [part.next(), part.next(), part.next()];
        assert_eq!(handed.map(StableId::rank), [6, 7, 8]);
        assert_eq!(part.remaining(), 0);

        let mut replay = IdSource::new(saved.0, saved.1)?;
        let mut replay_part = replay.split(3);
        assert_eq!(
            [replay_part.next(), replay_part.next(), replay_part.next()],
            handed
        );
        assert_eq!(replay.next(), after_split);
        Ok(())
    }

    #[test]
    fn session_seed_text_roundtrip() -> Outcome {
        let seed = SessionSeed(0x3f2a_9c0d_81e4_b7a2);
        let mut out = [0u8; SESSION_SEED_TEXT_BYTES];
        seed.write_text(&mut out);
        assert_eq!(&out, b"3f2a9c0d81e4b7a2");
        assert_eq!(SessionSeed::parse("3f2a9c0d81e4b7a2")?, seed);
        assert_eq!(seed.to_string(), "3f2a9c0d81e4b7a2");
        // The session part of a stable identity of the seed reads the same.
        let id = StableId::from_parts(seed.0, 1).to_string();
        assert_eq!(
            id.split_once('-').map(|(session, _)| session),
            Some("3f2a9c0d81e4b7a2")
        );
        // A seed with its highest bit set is the seed of derived identities: refused.
        assert_eq!(
            SessionSeed::parse("8000000000000000"),
            Err(BaseError::SessionSeedNotDrawn)
        );
        for text in [
            "",
            "3f2a9c0d81e4b7a",
            "3F2A9C0D81E4B7A2",
            "3f2a9c0d81e4b7a20",
            "3f2a9c0d81e4b7g2",
        ] {
            assert_eq!(
                SessionSeed::parse(text).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{text}"
            );
        }
        Ok(())
    }

    #[test]
    #[should_panic(expected = "used up its range")]
    fn split_source_refuses_past_its_range() {
        // A drawn seed: the source is made, so the panic expected is the range's.
        let mut source = match IdSource::new(SessionSeed(1), 0) {
            Ok(source) => source,
            Err(error) => panic!("a drawn seed refused: {error}"),
        };
        let mut part = source.split(1);
        let _ = part.next();
        let _ = part.next();
    }

    #[test]
    #[should_panic(expected = "not that many ranks left")]
    fn split_refuses_more_than_remains() {
        let mut source = match IdSource::new(SessionSeed(1), u64::MAX - 2) {
            Ok(source) => source,
            Err(error) => panic!("a drawn seed refused: {error}"),
        };
        let mut part = source.split(2);
        assert_eq!(part.remaining(), 2);
        let _ = part.next();
        let _ = source.split(1);
    }

    #[test]
    fn session_counter_issues_in_order() {
        let mut counter = SessionCounter::starting_at(41);
        assert_eq!(counter.issue(), 41);
        assert_eq!(counter.issue(), 42);
        assert_eq!(counter.peek(), 43);
        // The last number is `u64::MAX − 1`.
        let mut last = SessionCounter::starting_at(u64::MAX - 1);
        assert_eq!(last.issue(), u64::MAX - 1);
        assert_eq!(last.peek(), u64::MAX);
    }

    #[test]
    #[should_panic(expected = "up to u64::MAX - 1")]
    fn session_counter_refuses_past_its_last_number() {
        let mut counter = SessionCounter::starting_at(u64::MAX);
        let _ = counter.issue();
    }

    #[test]
    fn asset_id_text_roundtrip() -> Outcome {
        for bits in [0, 1, u128::MAX, 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210] {
            let id = AssetId::from_bits(bits);
            let mut out = [0u8; ASSET_ID_TEXT_BYTES];
            id.write_text(&mut out);
            let text = core::str::from_utf8(&out)?;
            assert_eq!(AssetId::parse(text), Ok(id));
            assert_eq!(id.to_string(), text);
            assert_eq!(id.to_bits(), bits);
        }
        assert_eq!(
            AssetId::from_bits(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210).to_string(),
            "0123456789abcdeffedcba9876543210"
        );
        for text in [
            "",
            "0123456789abcdeffedcba987654321",
            "0123456789abcdeffedcba98765432100",
            "0123456789ABCDEFFEDCBA9876543210",
            "0123456789abcdef-edcba9876543210",
        ] {
            assert_eq!(
                AssetId::parse(text).map_err(|error| error.code()),
                Err(codes::TEXT_INVALID),
                "{text}"
            );
        }
        Ok(())
    }

    #[test]
    fn player_ids_reserved() {
        assert_eq!(PlayerId::FIRST_LOCAL.to_raw(), 0);
        assert_ne!(PlayerId::WORLD, PlayerId::FIRST_LOCAL);
        assert_eq!(PlayerId::from_raw(7).to_string(), "7");
    }
}
