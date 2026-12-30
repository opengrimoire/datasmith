//! The licenses of the packages inside the app. The package of the app brings them as one file of text.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::App;
use crate::problem::Problem;
use crate::projects::Nothing;

/// The name of the file with the licenses.
pub const FILE: &str = "licenses.txt";

/// The folder of the file on Linux, seen from the folder above the folder of the program.
const SHARED: &str = "share/datasmith";

/// Largest text that the app shows.
const LARGEST: u64 = 8 * 1024 * 1024;

/// The licenses, as the settings show them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LicensesView {
    /// The text of the licenses. A program that was not installed from a package has none.
    pub text: Option<String>,
}

/// The file with the licenses of an installed app: beside the program on Windows, in the shared folder on Linux.
pub(crate) fn installed() -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?;
    let folder = app.parent()?;
    let places = [
        Some(folder.join(FILE)),
        folder.parent().map(|above| above.join(SHARED).join(FILE)),
    ];
    places.into_iter().flatten().find(|place| place.is_file())
}

/// The text of a file, when it is text and not larger than the limit.
fn text(file: &Path) -> Option<String> {
    let mut content = String::new();
    let file = std::fs::File::open(file).ok()?;
    let read = file.take(LARGEST + 1).read_to_string(&mut content).ok()?;
    (u64::try_from(read).ok()? <= LARGEST).then_some(content)
}

impl App {
    pub(crate) fn licenses(&self, _: Nothing) -> Result<LicensesView, Problem> {
        Ok(LicensesView {
            text: self.licenses.as_deref().and_then(text),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_not_text_or_too_large_is_not_shown() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        std::fs::write(&file, "MIT License").unwrap();
        assert_eq!(text(&file).as_deref(), Some("MIT License"));
        std::fs::write(&file, [0xff, 0xfe]).unwrap();
        assert_eq!(text(&file), None);
        let large = std::fs::File::create(&file).unwrap();
        large.set_len(LARGEST + 1).unwrap();
        assert_eq!(text(&file), None);
        assert_eq!(text(&folder.path().join("missing")), None);
    }
}
