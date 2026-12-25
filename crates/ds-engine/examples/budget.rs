//! Measures the engine with invented rows: `cargo run -p ds-engine --example budget -- <folder> <rows> [memory in MB]`.

use ds_engine::duckdb::{Connection, appender_params_from_iter};
use ds_engine::{Resources, open};
use std::path::Path;
use std::time::Instant;

const COLUMNS: usize = 20;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().ok_or("a folder is missing")?;
    let rows: u64 = arguments
        .next()
        .ok_or("the number of rows is missing")?
        .parse()?;
    let memory_mb = arguments.next().map_or(Ok(1024), |text| text.parse())?;
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    let file = "budget.duckdb";
    if folder.join(file).exists() {
        std::fs::remove_file(folder.join(file))?;
    }
    let connection = open(
        folder,
        file,
        Resources {
            memory_mb,
            threads: 4,
            disk_mb: 8192,
        },
    )?;

    let names: Vec<String> = (0..COLUMNS)
        .map(|column| format!("c{column} VARCHAR"))
        .collect();
    measure("append as text", || {
        connection.execute_batch(&format!(
            "CREATE TABLE raw (row_id BIGINT, {})",
            names.join(", ")
        ))?;
        let mut appender = connection.appender("raw")?;
        for row in 0..rows {
            let mut cells = Vec::with_capacity(COLUMNS + 1);
            cells.push(row.to_string());
            cells.extend((0..COLUMNS).map(|column| cell(row, column)));
            appender.append_row(appender_params_from_iter(cells))?;
        }
        appender.flush()?;
        Ok(())
    })?;
    let typed = "CREATE TABLE typed AS SELECT row_id, c0 AS code, try_cast(c1 AS DECIMAL(18,2)) AS amount,
        try_strptime(c2, '%d/%m/%Y')::DATE AS day, strip_accents(lower(trim(c3))) AS city, c4 AS customer FROM raw";
    measure("convert five columns", || {
        Ok(connection.execute_batch(typed)?)
    })?;
    query(
        &connection,
        "count and sum",
        "SELECT count(*) || ' ' || sum(amount) FROM typed",
    )?;
    query(
        &connection,
        "groups",
        "SELECT count(*) || '' FROM (SELECT customer, sum(amount) FROM typed GROUP BY ALL)",
    )?;
    query(
        &connection,
        "duplicates",
        "SELECT count(*) || '' FROM (SELECT DISTINCT * EXCLUDE (row_id) FROM raw)",
    )?;
    query(
        &connection,
        "join",
        "SELECT count(*) || '' FROM typed a JOIN (SELECT DISTINCT customer FROM typed) b USING (customer)",
    )?;
    query(
        &connection,
        "sorted page in the middle",
        &format!(
            "SELECT max(row_id) || '' FROM (SELECT row_id, amount FROM typed ORDER BY amount, row_id LIMIT 100 OFFSET {})",
            rows / 2
        ),
    )?;
    query(
        &connection,
        "first page after a step",
        "SELECT max(c3) FROM (SELECT * REPLACE (strip_accents(lower(trim(c3))) AS c3) FROM raw ORDER BY row_id LIMIT 100)",
    )?;
    query(
        &connection,
        "profile of twenty columns",
        &format!(
            "SELECT {} FROM raw",
            (0..COLUMNS)
                .map(|column| format!("approx_count_distinct(c{column})"))
                .collect::<Vec<_>>()
                .join(" || ' ' || ")
        ),
    )?;
    println!(
        "file of the working data: {} MB",
        std::fs::metadata(folder.join(file))?.len() / 1_000_000
    );
    Ok(())
}

/// An invented cell. The columns have codes, amounts, dates, cities and customers, and then repeat.
fn cell(row: u64, column: usize) -> String {
    let mixed = row
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .rotate_left(u32::try_from(column).unwrap_or(0))
        >> 20;
    match column % 5 {
        0 => format!("{row:08}"),
        1 => format!("{}.{:02}", mixed % 100_000, mixed % 100),
        2 => format!(
            "{:02}/{:02}/{}",
            mixed % 28 + 1,
            mixed % 12 + 1,
            2020 + mixed % 6
        ),
        3 => ["Mérida", " Oaxaca", "PUEBLA", "Saltillo "]
            .get(usize::try_from(mixed % 4).unwrap_or(0))
            .map_or_else(String::new, |city| (*city).to_owned()),
        _ => format!("C-{:05}", mixed % 50_000),
    }
}

fn query(connection: &Connection, name: &str, sql: &str) -> Result<(), Box<dyn std::error::Error>> {
    measure(name, || {
        let result: String = connection.query_row(sql, [], |row| row.get(0))?;
        println!("    {result}");
        Ok(())
    })
}

fn measure(
    name: &str,
    work: impl FnOnce() -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    work()?;
    println!(
        "{name}: {:.2} s, highest memory {} MB",
        start.elapsed().as_secs_f64(),
        highest_memory()
    );
    Ok(())
}

/// The highest memory of this program until now, on Linux.
fn highest_memory() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    line.and_then(|line| line.trim().trim_end_matches(" kB").parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}
