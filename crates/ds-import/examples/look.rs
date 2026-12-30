//! Prints how a file is read: `cargo run -p ds-import --example look -- <file>`.

use ds_import::{Limits, Source};
use std::ops::ControlFlow;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let limits = Limits::default();
    for path in std::env::args().skip(1) {
        println!("== {path}");
        let mut source = match Source::open(Path::new(&path), &limits) {
            Ok(source) => source,
            Err(error) => {
                println!("{error}");
                continue;
            }
        };
        for sheet in source.sheets() {
            println!(
                "-- {:?} hidden={} {:?}",
                sheet.name,
                sheet.hidden,
                source.merges(&sheet.name)?
            );
            let mut rows = Vec::new();
            source.read_rows(&sheet.name, &limits, |row| {
                let cells: Vec<String> = row
                    .cells
                    .iter()
                    .map(|cell| format!("{:?}:{}", cell.stored, cell.text))
                    .collect();
                let marks = format!(
                    "{}{}",
                    if row.hidden { "h" } else { "" },
                    if row.broken { "!" } else { "" }
                );
                rows.push(
                    format!("{}{marks} {}", row.number, cells.join(" | ")).replace("Text:", ""),
                );
                ControlFlow::Continue(())
            })?;
            for (place, row) in rows.iter().enumerate() {
                if place < 7 || place + 5 > rows.len() {
                    println!("{}", row.chars().take(230).collect::<String>());
                }
            }
        }
    }
    Ok(())
}
