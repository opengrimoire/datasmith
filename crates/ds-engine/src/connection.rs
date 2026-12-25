//! Opening the engine, closed down before it sees data.

use crate::{EngineError, quote};
use duckdb::{Config, Connection};
use std::path::{Component, Path};

/// What the engine can use of the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resources {
    /// Memory in megabytes. More data than this goes to the disk.
    pub memory_mb: u64,
    /// Number of threads.
    pub threads: usize,
    /// Space for temporary files in megabytes.
    pub disk_mb: u64,
}

/// Opens the working data in a folder and closes the connection down.
///
/// The engine can only touch files in this folder. It loads no extension, keeps no secret, and nobody can change its
/// settings later. This is a second line of defense: the first one is that no text of a person becomes SQL.
///
/// # Errors
///
/// When the file cannot be opened, or when a setting is not accepted. A connection is never returned half closed.
pub fn open(folder: &Path, file: &str, resources: Resources) -> Result<Connection, EngineError> {
    if !is_file_name(file) {
        return Err(EngineError::Query);
    }
    Ok(connect(folder, file, resources)?)
}

/// True for one name, so that a file of the engine is never outside of its folder.
fn is_file_name(file: &str) -> bool {
    let mut parts = Path::new(file).components();
    matches!(parts.next(), Some(Component::Normal(name)) if name == file) && parts.next().is_none()
}

fn connect(folder: &Path, file: &str, resources: Resources) -> Result<Connection, duckdb::Error> {
    let config = Config::default()
        .with("autoinstall_known_extensions", "false")?
        .with("autoload_known_extensions", "false")?
        .with("allow_community_extensions", "false")?
        .with("allow_unsigned_extensions", "false")?
        .with("allow_persistent_secrets", "false")?
        .with("memory_limit", format!("{}MB", resources.memory_mb))?
        .with("threads", resources.threads.to_string())?;
    let connection = Connection::open_with_flags(folder.join(file), config)?;
    let folder_text = folder.to_string_lossy();
    let temporary = folder.join("temporary");
    connection.execute_batch(&format!(
        "SET temp_directory = {};
         SET max_temp_directory_size = '{}MB';
         SET preserve_insertion_order = true;
         SET allowed_directories = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        quote::text(&temporary.to_string_lossy()),
        resources.disk_mb,
        quote::text(&folder_text),
    ))?;
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use super::{Resources, is_file_name, open};
    use duckdb::Connection;
    use std::path::PathBuf;

    #[test]
    fn a_file_of_the_engine_stays_in_its_folder() {
        assert!(is_file_name("work.duckdb"));
        for file in ["", ".", "..", "../x", "/x", "a/b", "a/", ":memory:/../x"] {
            assert!(!is_file_name(file), "{file}");
        }
    }

    const SMALL: Resources = Resources {
        memory_mb: 256,
        threads: 2,
        disk_mb: 256,
    };

    /// A folder with a quote in its name, because a person can have one.
    fn folder(test: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("datasmith-{}-{test}'s", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn fails(connection: &Connection, sql: &str) {
        assert!(connection.execute_batch(sql).is_err(), "{sql}");
    }

    #[test]
    fn a_connection_cannot_leave_its_folder() {
        let folder = folder("lock");
        let outside =
            std::env::temp_dir().join(format!("datasmith-{}-outside.csv", std::process::id()));
        std::fs::write(&outside, "a\n1\n").unwrap();
        let connection = open(&folder, "work.duckdb", SMALL).unwrap();
        let outside_text = outside.to_string_lossy();
        for sql in [
            format!("SELECT * FROM read_csv('{outside_text}')"),
            format!("SELECT * FROM read_text('{outside_text}')"),
            format!("SELECT * FROM '{outside_text}'"),
            format!("COPY (SELECT 1) TO '{outside_text}'"),
            format!("ATTACH '{outside_text}.duckdb'"),
            "SELECT * FROM glob('/etc/*')".to_owned(),
            "INSTALL sqlite".to_owned(),
            "LOAD sqlite".to_owned(),
            "INSTALL httpfs FROM community".to_owned(),
            "SELECT * FROM read_csv('https://example.com/a.csv')".to_owned(),
            "SET enable_external_access = true".to_owned(),
            "SET lock_configuration = false".to_owned(),
            "SET memory_limit = '10GB'".to_owned(),
            "RESET allowed_directories".to_owned(),
            "SET allowed_directories = ['/']".to_owned(),
        ] {
            fails(&connection, &sql);
        }
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "a\n1\n");
        drop(connection);
        std::fs::remove_file(outside).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn everything_the_steps_need_works_without_an_extension() {
        let folder = folder("needs");
        let connection = open(&folder, "work.duckdb", SMALL).unwrap();
        let text = |sql: &str| {
            connection
                .query_row(sql, [], |row| row.get::<_, String>(0))
                .unwrap()
        };
        assert_eq!(
            text(
                "SELECT CAST(sum(CAST(x AS DECIMAL(18,2))) AS VARCHAR) FROM (VALUES ('0.10'), ('0.20')) t(x)"
            ),
            "0.30"
        );
        assert_eq!(
            text("SELECT regexp_replace(strip_accents(lower('  JOSÉ  Ñ ')), '\\s+', ' ', 'g')"),
            " jose n "
        );
        assert_eq!(
            text("SELECT json_extract_string('{\"a\":\"b\"}', '$.a')"),
            "b"
        );
        assert_eq!(
            text("SELECT CAST(try_cast('2026-02-30' AS DATE) IS NULL AS VARCHAR)"),
            "true"
        );
        assert_eq!(
            text("SELECT CAST(jaro_winkler_similarity('Mérida', 'Merida') > 0.8 AS VARCHAR)"),
            "true"
        );
        let file = folder.join("part.parquet");
        let file = file.to_string_lossy().replace('\'', "''");
        connection
            .execute_batch(&format!(
                "COPY (SELECT 7 AS a) TO '{file}' (FORMAT parquet)"
            ))
            .unwrap();
        assert_eq!(
            text(&format!(
                "SELECT CAST(a AS VARCHAR) FROM read_parquet('{file}')"
            )),
            "7"
        );
        drop(connection);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
