//! Writes a wide table with invented rows: `cargo run -p ds-engine --example wide -- <folder> <rows> <columns>`.

use ds_engine::pages::{POSITION, column};
use ds_engine::{Resources, open};
use std::path::Path;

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
                3 => format!("['Mérida', 'Puebla', 'Oaxaca', NULL][hash(i + {index}) % 4 + 1] AS {name}"),
                _ => format!("'Row ' || i || ', column {}' AS {name}", index + 1),
            }
        })
        .collect();
    connection.execute_batch(&format!(
        "CREATE TABLE wide AS SELECT i AS {POSITION}, {} FROM range({rows}) t(i) ORDER BY i",
        cells.join(", ")
    ))?;
    connection.execute_batch("CHECKPOINT")?;
    println!("{rows} rows, {columns} columns");
    Ok(())
}
