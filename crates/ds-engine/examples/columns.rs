//! Measures time and memory of typed columns whose values are all different.
//!
//! `cargo run --release -p ds-engine --example columns -- <folder> <rows> <columns> <memory in MB>`

use ds_engine::column::{SourceColumn, convert};
use ds_engine::inputs::Made;
use ds_engine::source::{Shape, SourceRow, SourceWriter};
use ds_engine::{Resources, Work};
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::private::Private;
use ds_recipe::program::Program;
use ds_recipe::reading::Stored;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{Action, Misfits, Step, TypeChoice};
use ds_recipe::rows::RowKind;
use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

/// The highest memory of this process in megabytes, where the system says it.
fn peak() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kilobytes: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kilobytes / 1024)
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, rows, columns, memory] = arguments.as_slice() else {
        return Err("usage: columns <folder> <rows> <columns> <memory in MB>".into());
    };
    let folder = PathBuf::from(folder);
    let (rows, columns): (u64, usize) = (rows.parse()?, columns.parse()?);
    std::fs::create_dir_all(&folder)?;
    let resources = Resources {
        memory_mb: memory.parse()?,
        threads: 4,
        disk_mb: 8000,
    };
    let work = Work::open(&folder, "work.duckdb", resources)?;
    let shape = Shape {
        columns,
        with_stored: false,
    };
    let start = Instant::now();
    let mut writer = SourceWriter::new(&work, "s_1", shape)?;
    let mut cells = vec![String::new(); columns];
    for line in 0..rows {
        for (place, cell) in (0_u64..).zip(&mut cells) {
            // A step that shares no factor with a million, so the values have no order.
            let number = (line * 7919 + place * 104_729) % 1_000_003;
            *cell = format!("{},{:02}", number + place * 1_000_003, line % 100);
        }
        let row = SourceRow {
            line: line + 2,
            kind: RowKind::Data,
            hidden: false,
            extra: None,
        };
        writer.add(row, cells.iter().map(|cell| (cell.as_str(), Stored::Text)))?;
    }
    writer.finish()?;
    println!(
        "source written: {:?}, highest memory {:?} MB",
        start.elapsed(),
        peak()
    );
    let column = ColumnId(1);
    let step = Step {
        id: StepId(2),
        off: false,
        open: false,
        action: Action::SetType {
            column,
            to: TypeChoice::Decimal {
                mark: Mark::Comma,
                scale: 2,
                unit: None,
            },
            misfits: Misfits::SetAside,
        },
    };
    let program = Program::of(&[step], column, &Default::default(), &Private::default())
        .map_err(|_| "the program needs values")?;
    let start = Instant::now();
    for index in 0..columns {
        let source = SourceColumn {
            table: "s_1",
            shape,
            index,
        };
        let made = Made::of_column(source, program.clone(), &format!("v_{index}"));
        convert(&work, &made)?;
    }
    println!(
        "columns converted: {:?}, highest memory {:?} MB",
        start.elapsed(),
        peak()
    );
    let joined: String = (0..columns)
        .map(|index| format!(" POSITIONAL JOIN v_{index}"))
        .collect();
    let values: String = (0..columns)
        .map(|index| format!(", TRY_CAST(v_{index}.value AS DECIMAL(38, 2)) AS c{index}"))
        .collect();
    let start = Instant::now();
    work.connection().execute_batch(&format!(
        "CREATE OR REPLACE TABLE t_1 AS SELECT s_1.position{values} FROM s_1{joined}"
    ))?;
    let sql = "SELECT count(*) FROM t_1 WHERE c0 IS NOT NULL";
    let saved: u64 = work.connection().query_row(sql, [], |row| row.get(0))?;
    println!(
        "final table with {saved} rows: {:?}, highest memory {:?} MB",
        start.elapsed(),
        peak()
    );
    Ok(())
}
