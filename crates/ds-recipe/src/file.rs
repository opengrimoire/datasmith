//! The text of a recipe file. The same recipe always gives the same text, so that a comparison of two versions only
//! shows real changes.

use crate::check::{Checked, Fault, check, limits};
use crate::recipe::{FORMAT, Recipe};
use serde::Deserialize;

/// Why a recipe file cannot be opened. It never has a part of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The file is larger than any recipe.
    TooLarge,
    /// The text is not a recipe, or it was damaged.
    NotARecipe,
    /// A newer version of the app wrote it.
    Newer,
    /// It is a recipe, but its parts do not fit together.
    Faults(Vec<Fault>),
}

/// Reads a recipe from the bytes of a file, and checks it.
///
/// # Errors
///
/// When the file is not a recipe that this version can use.
pub fn read(bytes: &[u8]) -> Result<(Recipe, Checked), OpenError> {
    /// The only part that never changes between formats.
    #[derive(Deserialize)]
    struct Header {
        format: u32,
    }
    if bytes.len() > limits::FILE {
        return Err(OpenError::TooLarge);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let header: Header = serde_json::from_slice(bytes).map_err(|_| OpenError::NotARecipe)?;
    if header.format > FORMAT {
        return Err(OpenError::Newer);
    }
    let recipe: Recipe = serde_json::from_slice(bytes).map_err(|_| OpenError::NotARecipe)?;
    let checked = check(&recipe).map_err(OpenError::Faults)?;
    Ok((recipe, checked))
}

/// The text of a recipe.
///
/// # Errors
///
/// Never for a recipe that passed its check. The type of the library has an error for other data.
pub fn write(recipe: &Recipe) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(recipe)?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::{OpenError, read, write};
    use crate::check::{Fault, Place, Reason, tests::orders};

    #[test]
    fn a_recipe_is_the_same_after_writing_and_reading() {
        let text = write(&orders()).expect("the recipe has a text");
        let (recipe, _) = read(text.as_bytes()).expect("the text is a recipe");
        assert_eq!(recipe, orders());
        assert_eq!(write(&recipe).ok(), Some(text));
    }

    #[test]
    fn other_files_are_refused() {
        let text = write(&orders()).expect("the recipe has a text");
        let changed = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            read(text.replacen(from, to, 1).as_bytes()).err()
        };
        assert_eq!(read(b"").err(), Some(OpenError::NotARecipe));
        assert_eq!(read(b"[]").err(), Some(OpenError::NotARecipe));
        // A newer format can have parts that this version does not know.
        assert_eq!(
            changed("\"format\": 1,", "\"format\": 2, \"new\": 1,"),
            Some(OpenError::Newer)
        );
        assert_eq!(
            changed("\"format\": 1,", "\"format\": 0,"),
            Some(OpenError::Faults(vec![Fault {
                place: Place::Recipe,
                reason: Reason::Format
            }]))
        );
        for (from, to) in [
            ("\"name\"", "\"names\""),
            ("\"type\": \"book\"", "\"type\": \"book\", \"path\": \"/x\""),
            ("\"type\": \"split\"", "\"type\": \"sql\""),
            ("\"scale\": 2", "\"scale\": 2, \"run\": \"x\""),
            ("\"scale\": 2", "\"scale\": 300"),
            ("\"c12\"", "\"c012\""),
        ] {
            assert_eq!(changed(from, to), Some(OpenError::NotARecipe), "{to}");
        }
    }
}
