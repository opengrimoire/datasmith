//! Names of working tables that say their content.
//!
//! The name is a hash of everything that decides the content, so a table with the right name is always right, and a
//! changed decision never finds an old table.

use sha2::{Digest, Sha256};

/// A number that changes when the same decisions give another content, for example after a fix of a conversion.
const VERSION: u8 = 3;

/// Characters of the hash in a name.
const LENGTH: usize = 32;

/// The name of a table with this content.
#[must_use]
pub fn name(prefix: &str, parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    hash.update([VERSION]);
    for part in parts {
        // The length keeps ("ab", "c") and ("a", "bc") apart.
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    let mut name = format!("{prefix}_");
    for byte in hash.finalize() {
        for half in [byte >> 4, byte & 15] {
            name.push(char::from_digit(u32::from(half), 16).unwrap_or('0'));
        }
    }
    name.truncate(prefix.len() + 1 + LENGTH);
    name
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn a_name_changes_with_each_part() {
        let first = name("v", &[b"ab", b"c"]);
        assert_eq!(first.len(), 34);
        assert_eq!(first, name("v", &[b"ab", b"c"]));
        assert_ne!(first, name("v", &[b"a", b"bc"]));
        assert_ne!(first, name("v", &[b"abc"]));
    }
}
