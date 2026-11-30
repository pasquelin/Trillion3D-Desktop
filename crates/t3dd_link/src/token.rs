//! The token of a session (docs/design/commandes.md §3.9.1): 32 random bytes of the system,
//! drawn when the endpoint opens, written in a file of the private folder that only the user
//! reads, always asked of a connection, compared in constant time. It is never written in the
//! journal nor in a message of error: its `Debug` says nothing of it.

use std::fmt;

/// Fixed (format): the length of the token, in bytes; a shorter one would be a defect (§9.4).
pub const TOKEN_BYTES: usize = 32;

/// Fixed (math): the digits of base 16 that write one byte.
const DIGITS_PER_BYTE: usize = 2;

/// Fixed (format): the digits of the token as text.
pub const TOKEN_TEXT_BYTES: usize = DIGITS_PER_BYTE * TOKEN_BYTES;

/// Fixed (format): the digits of the text of the token, in the order of their values.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Fixed (math): the bits of one digit of base 16.
const DIGIT_BITS: u32 = 4;

/// Fixed (math): the mask of the low digit of a byte.
const LOW_DIGIT: u8 = 0x0f;

/// The token of a session, kept as its text: the digits its file holds and a client sends,
/// written once, so that a greeting is compared without a copy. It offers no `==`: a
/// comparison goes through [`SessionToken::matches`], in constant time.
#[derive(Clone)]
pub struct SessionToken([u8; TOKEN_TEXT_BYTES]);

/// The system gave no random bytes: the endpoint cannot open without a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRandom;

impl fmt::Display for NoRandom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the system gave no random bytes")
    }
}

impl std::error::Error for NoRandom {}

impl SessionToken {
    /// A token drawn from the random bytes of the system.
    pub fn draw() -> Result<Self, NoRandom> {
        let mut bytes = [0_u8; TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| NoRandom)?;
        Ok(Self::from_bytes(bytes))
    }

    /// The token of `bytes`: their digits of base 16, the high one first, in small letters.
    fn from_bytes(bytes: [u8; TOKEN_BYTES]) -> Self {
        let mut text = [0_u8; TOKEN_TEXT_BYTES];
        for ([high, low], byte) in text
            .as_chunks_mut::<DIGITS_PER_BYTE>()
            .0
            .iter_mut()
            .zip(bytes)
        {
            *high = HEX_DIGITS[usize::from(byte >> DIGIT_BITS)];
            *low = HEX_DIGITS[usize::from(byte & LOW_DIGIT)];
        }
        Self(text)
    }

    /// The token of `text`, its 64 digits of base 16 in small letters; `None` for any other
    /// text, which never says what it read.
    pub fn from_text(text: &str) -> Option<Self> {
        let digits: [u8; TOKEN_TEXT_BYTES] = text.as_bytes().try_into().ok()?;
        digits
            .iter()
            .all(|digit| HEX_DIGITS.contains(digit))
            .then_some(Self(digits))
    }

    /// The text of the token: what its file holds and what a client sends.
    pub fn to_text(&self) -> String {
        self.0.iter().copied().map(char::from).collect()
    }

    /// Whether `text` is this token, in a time that does not depend on where they differ:
    /// every digit is read, whatever the first difference.
    pub fn matches(&self, text: &[u8]) -> bool {
        if text.len() != self.0.len() {
            return false;
        }
        let differ = self
            .0
            .iter()
            .zip(text)
            .fold(0_u8, |differ, (a, b)| differ | (a ^ b));
        core::hint::black_box(differ) == 0
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_reads_back_and_hides_in_debug() -> Result<(), NoRandom> {
        let token = SessionToken::draw()?;
        let text = token.to_text();
        assert_eq!(text.len(), TOKEN_TEXT_BYTES);
        assert!(SessionToken::from_text(&text).is_some_and(|read| read.matches(text.as_bytes())));
        assert!(token.matches(text.as_bytes()));
        assert!(!format!("{token:?}").contains(&text[..8]));
        // One digit changed, a shorter text, a capital letter: refused.
        let mut other = text.clone().into_bytes();
        other[TOKEN_TEXT_BYTES - 1] = if other[TOKEN_TEXT_BYTES - 1] == b'0' {
            b'1'
        } else {
            b'0'
        };
        assert!(!token.matches(&other));
        assert!(!token.matches(&text.as_bytes()[1..]));
        assert!(SessionToken::from_text(&text.to_uppercase()).is_none());
        assert!(!token.matches(SessionToken::draw()?.to_text().as_bytes()));
        Ok(())
    }

    /// Fixed (structure): bytes known to the test, every digit of base 16 among them.
    const KNOWN: [u8; TOKEN_BYTES] = [
        0x00, 0x01, 0x0f, 0x10, 0x7f, 0x80, 0xab, 0xff, 0x23, 0x45, 0x67, 0x89, 0xcd, 0xef, 0x9a,
        0xbc, 0xde, 0xf0, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf1, 0x02, 0x13, 0x24, 0x35,
        0x46, 0x57,
    ];

    /// Fixed (structure): the text of `KNOWN`, written out.
    const KNOWN_TEXT: &str = "00010f107f80abff23456789cdef9abcdef0123456789abcdef1021324354657";

    /// Fixed (structure): the draws compared at each place: the chance that all of them write
    /// the same digit at one of the 64 places is 64 times one in 16 to the 15th, about 5e-17.
    const DRAWS: usize = 16;

    #[test]
    fn a_token_is_the_hex_of_its_bytes() -> Result<(), NoRandom> {
        let token = SessionToken::from_bytes(KNOWN);
        assert_eq!(token.to_text(), KNOWN_TEXT);
        assert!(token.matches(KNOWN_TEXT.as_bytes()));
        // Other bytes of the same length: refused.
        let mut other = KNOWN;
        other[TOKEN_BYTES - 1] ^= LOW_DIGIT;
        assert!(!token.matches(SessionToken::from_bytes(other).to_text().as_bytes()));
        // Each byte drawn reaches the text: at each place, the draws do not all agree.
        let draws = (0..DRAWS)
            .map(|_| SessionToken::draw().map(|token| token.to_text().into_bytes()))
            .collect::<Result<Vec<_>, _>>()?;
        for place in 0..TOKEN_TEXT_BYTES {
            assert!(
                draws.iter().any(|draw| draw[place] != draws[0][place]),
                "every draw writes the same digit at {place}"
            );
        }
        Ok(())
    }
}
