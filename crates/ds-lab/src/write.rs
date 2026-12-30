//! Writers for the formats that offices use. They write the same bytes on every system.

pub mod ods;
pub mod sheet;
pub mod text;
pub mod xls;
pub mod xlsx;

use std::io::{Cursor, Write};

/// The largest part that is compressed. The compressor is slow, and one compressed part is enough to test a reader.
const COMPRESSED: usize = 2048;

/// Puts files in a ZIP archive, with a fixed time.
pub(crate) fn archive(files: &[(&str, String)], stored: &[&str]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        let method = if stored.contains(name) || content.len() > COMPRESSED {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(method)
            // This level uses a compressor whose result does not depend on the processor.
            .compression_level((method == zip::CompressionMethod::Deflated).then_some(10))
            // Without it, the archive says on which system it was made.
            .system(zip::System::Unix)
            .last_modified_time(zip::DateTime::default());
        // A writer in memory cannot fail, so an error here is a mistake in the lab.
        assert!(
            writer.start_file(*name, options).is_ok(),
            "the archive refuses {name}"
        );
        assert!(
            writer.write_all(content.as_bytes()).is_ok(),
            "the archive refuses the content of {name}"
        );
    }
    writer.finish().map(Cursor::into_inner).unwrap_or_default()
}

/// Writes text for XML.
pub(crate) fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => result += "&amp;",
            '<' => result += "&lt;",
            '>' => result += "&gt;",
            '"' => result += "&quot;",
            '\n' => result += "&#10;",
            other => result.push(other),
        }
    }
    result
}
