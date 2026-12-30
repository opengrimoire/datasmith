//! Writes a large file with invented rows: `cargo run -p ds-engine --example wide -- <file.csv> <rows> <columns>`.

use std::fs::File;
use std::io::{BufWriter, Write};

/// Mixes the bits of a number, so that the values look like values of a person.
const fn mix(value: u64) -> u64 {
    let value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let file = arguments.next().ok_or("a file is missing")?;
    let rows: u64 = arguments.next().ok_or("the rows are missing")?.parse()?;
    let columns: u64 = arguments.next().ok_or("the columns are missing")?.parse()?;
    let mut out = BufWriter::new(File::create_new(file)?);
    let names = ["Code", "Amount", "Date", "City", "Note"];
    for column in 0..columns {
        let name = names[usize::try_from(column % 5)?];
        let end = if column + 1 == columns { "\n" } else { "," };
        write!(out, "{name} {}{end}", column + 1)?;
    }
    for row in 0..rows {
        for column in 0..columns {
            let value = mix(row * columns + column);
            match column % 5 {
                0 => write!(out, "C-{:07}", row * (column + 7) % 9_999_991)?,
                1 => write!(out, "{}.{:02}", value % 100_000, value / 100_000 % 100)?,
                2 => {
                    let (year, month, day) = (value % 6, value / 6 % 12, value / 72 % 28);
                    write!(out, "{}-{:02}-{:02}", 2020 + year, month + 1, day + 1)?;
                }
                3 => {
                    let cities = ["Mérida", "Puebla", "Oaxaca", ""];
                    out.write_all(cities[usize::try_from(value % 4)?].as_bytes())?;
                }
                _ => write!(out, "Row {row} column {}", column + 1)?,
            }
            out.write_all(if column + 1 == columns { b"\n" } else { b"," })?;
        }
    }
    out.flush()?;
    println!("{rows} rows, {columns} columns");
    Ok(())
}
