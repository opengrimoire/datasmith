//! Writes a wide table with invented rows: `cargo run -p ds-engine --example wide -- <folder> <rows> <columns>`.

use ds_engine::pages::{POSITION, column};
use ds_engine::{Resources, open};
use std::path::Path;

/// Rows of one statement.
const RANGE: usize = 122_880;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("a folder is missing")?;
    let rows: u64 = arguments.next().ok_or("the rows are missing")?.parse()?;
    let columns: usize = arguments.next().ok_or("the columns are missing")?.parse()?;
    std::fs::create_dir_all(&folder)?;
    let resources = Resources {
        memory_mb: 512,
        threads: 2,
        disk_mb: 8192,
    };
    let connection = open(Path::new(&folder), "work.duckdb", resources)?;
    let cells: Vec<String> = (0..columns)
        .map(|index| {
            let name = column(index);
            match index % 5 {
                0 => format!("printf('C-%07d', i * {} % 9999991) AS {name}", index + 7),
                1 => format!("CAST(CAST(hash(i + {index}) % 10000000 AS DECIMAL(18, 2)) / 100 AS VARCHAR) AS {name}"),
                2 => format!("CAST(DATE '2020-01-01' + CAST(hash(i + {index}) % 2000 AS INTEGER) AS VARCHAR) AS {name}"),
                3 => format!("['Mérida', 'Puebla', 'Oaxaca', NULL][CAST(hash(i + {index}) % 4 AS BIGINT) + 1] AS {name}"),
                _ => format!("'Row ' || i || ', column {}' AS {name}", index + 1),
            }
        })
        .collect();
    let cells = cells.join(", ");
    let select = |from: u64, to: u64| {
        format!("SELECT i AS {POSITION}, {cells} FROM range({from}, {to}) t(i)")
    };
    connection.execute_batch(&format!("CREATE TABLE wide AS {}", select(0, 0)))?;
    // One range after the other needs little memory and keeps the order.
    for from in (0..rows).step_by(RANGE) {
        let to = rows.min(from + RANGE as u64);
        connection.execute_batch(&format!("INSERT INTO wide {}", select(from, to)))?;
    }
    connection.execute_batch("CHECKPOINT")?;
    println!("{rows} rows, {columns} columns");
    Ok(())
}
