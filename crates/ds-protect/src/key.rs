//! The secret of a protected copy, and everything that is calculated from it.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::fmt;
use zeroize::Zeroizing;

/// Bytes of a key.
pub const BYTES: usize = 32;

/// 32 signs without E, I, L and O: nobody mixes them up, and no program reads the result as a number such as `12E5`.
const SIGNS: &[u8; 32] = b"0123456789ABCDFGHJKMNPQRSTUVWXYZ";

/// What a calculation is for. Two purposes never give related results, so a token says nothing about an offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// The token of an identifier.
    Token,
    /// The choice of an invented value.
    Invented,
    /// The days that the dates of a person move.
    Days,
    /// The factor of the amounts of a person.
    Factor,
    /// The place of a row in the copy.
    Order,
    /// The number of a person while a copy is made.
    Person,
    /// The mark that says which key this is.
    Mark,
}

impl Purpose {
    const fn word(self) -> &'static [u8] {
        match self {
            Self::Token => b"token",
            Self::Invented => b"invented",
            Self::Days => b"days",
            Self::Factor => b"factor",
            Self::Order => b"order",
            Self::Person => b"person",
            Self::Mark => b"mark",
        }
    }
}

/// The secret of a copy. It has no way to be printed.
#[derive(Clone)]
pub struct Key {
    bytes: Zeroizing<[u8; BYTES]>,
    start: Hmac<Sha256>,
}

impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Key")
    }
}

impl Key {
    /// A new random key, or `None` when the system gives no random bytes.
    #[must_use]
    pub fn random() -> Option<Self> {
        let mut bytes = Zeroizing::new([0; BYTES]);
        getrandom::fill(bytes.as_mut_slice()).ok()?;
        Self::new(bytes.as_slice())
    }

    /// The key with these bytes, or `None` when they are not a complete key.
    #[must_use]
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let bytes = Zeroizing::new(<[u8; BYTES]>::try_from(bytes).ok()?);
        let start = Hmac::new_from_slice(bytes.as_slice()).ok()?;
        Some(Self { bytes, start })
    }

    /// The bytes, only to keep them in the place of the keys.
    #[must_use]
    pub fn reveal(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// The secret number of some parts. Each part goes in with its length, so `ab` and `c` are not `a` and `bc`.
    #[must_use]
    pub fn number(&self, purpose: Purpose, parts: &[&str]) -> [u8; 32] {
        let mut code = self.start.clone();
        code.update(purpose.word());
        for part in parts {
            code.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
            code.update(part.as_bytes());
        }
        code.finalize().into_bytes().into()
    }

    /// A mark that only this key gives. Somebody who has the mark can see whether a key is this one, and learns
    /// nothing about the key or about a token, because the mark has its own purpose.
    #[must_use]
    pub fn mark(&self) -> String {
        signs(&self.number(Purpose::Mark, &[]), TOKEN)
    }

    /// The first 64 bits of the number.
    #[must_use]
    pub fn short(&self, purpose: Purpose, parts: &[&str]) -> u64 {
        let number = self.number(purpose, parts);
        number
            .iter()
            .take(8)
            .fold(0, |all, &byte| (all << 8) | u64::from(byte))
    }
}

/// Signs of a token: 80 bits.
pub const TOKEN: usize = 16;

/// The first bits of a number as signs, 5 bits each.
#[must_use]
pub fn signs(number: &[u8; 32], count: usize) -> String {
    let bit = |place: usize| {
        number
            .get(place / 8)
            .is_some_and(|byte| byte & (0x80 >> (place % 8)) != 0)
    };
    (0..count)
        .filter_map(|sign| {
            let value = (0..5).fold(0, |all, step| {
                (all << 1) | usize::from(bit(sign * 5 + step))
            });
            SIGNS.get(value).copied().map(char::from)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> Key {
        Key::new(&[byte; BYTES]).unwrap()
    }

    #[test]
    fn the_calculation_is_hmac_with_sha_256() {
        // RFC 4231 has no key of 32 bytes, so the expected value comes from another program (Python, hmac).
        let expected = "de33aed9b123be2dc6497f525ea7bce539f525b9fc4f97733039af46c9c05057";
        let number = key(7).number(Purpose::Token, &["email", "ana@example.org"]);
        let text: String = number.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(text, expected);
    }

    #[test]
    fn another_key_purpose_or_part_gives_another_number() {
        let one = key(1).number(Purpose::Token, &["ab", "c"]);
        assert_eq!(one, key(1).number(Purpose::Token, &["ab", "c"]));
        assert_ne!(one, key(2).number(Purpose::Token, &["ab", "c"]));
        assert_ne!(one, key(1).number(Purpose::Days, &["ab", "c"]));
        assert_ne!(one, key(1).number(Purpose::Token, &["a", "bc"]));
    }

    #[test]
    fn a_mark_tells_one_key_from_another_and_is_no_token() {
        assert_eq!(key(1).mark(), key(1).mark());
        assert_ne!(key(1).mark(), key(2).mark());
        assert_eq!(key(1).mark().len(), TOKEN);
        let token = signs(&key(1).number(Purpose::Token, &[]), TOKEN);
        assert_ne!(key(1).mark(), token);
    }

    #[test]
    fn a_key_is_never_printed() {
        assert_eq!(format!("{:?}", key(200)), "Key");
        assert!(Key::new(&[1; 31]).is_none());
        assert_ne!(
            Key::random().unwrap().reveal(),
            Key::random().unwrap().reveal()
        );
    }

    #[test]
    fn signs_use_all_bits_and_look_like_no_number() {
        assert_eq!(signs(&[0; 32], 4), "0000");
        assert_eq!(signs(&[255; 32], TOKEN), "Z".repeat(16));
        assert_eq!(signs(&[0b0000_1000; 32], 2), "10");
        assert!(!SIGNS.contains(&b'E'));
    }
}
