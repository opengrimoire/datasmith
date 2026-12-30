//! Names that a developer can write without quotes: `Fecha de Venta` becomes `fecha_de_venta`.

use ds_recipe::words::words;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

/// Longest name, in bytes. Postgres cuts longer ones without an error.
const LONGEST: usize = 63;

/// Words with a meaning in SQLite or Postgres, columns that Postgres or SQLite have in every table, and the table of
/// records that a server has.
const RESERVED: &[&str] = &[
    "add",
    "all",
    "alter",
    "analyse",
    "analyze",
    "and",
    "any",
    "array",
    "as",
    "asc",
    "asymmetric",
    "authorization",
    "autoincrement",
    "between",
    "binary",
    "both",
    "case",
    "cast",
    "check",
    "cmax",
    "cmin",
    "collate",
    "collation",
    "column",
    "commit",
    "concurrently",
    "constraint",
    "create",
    "cross",
    "ctid",
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "datasmith_tables",
    "default",
    "deferrable",
    "delete",
    "desc",
    "distinct",
    "do",
    "drop",
    "else",
    "end",
    "escape",
    "except",
    "exists",
    "false",
    "fetch",
    "for",
    "foreign",
    "freeze",
    "from",
    "full",
    "grant",
    "group",
    "having",
    "ilike",
    "in",
    "index",
    "initially",
    "inner",
    "insert",
    "intersect",
    "into",
    "is",
    "isnull",
    "join",
    "lateral",
    "leading",
    "left",
    "like",
    "limit",
    "localtime",
    "localtimestamp",
    "natural",
    "not",
    "nothing",
    "notnull",
    "null",
    "offset",
    "oid",
    "on",
    "only",
    "or",
    "order",
    "outer",
    "overlaps",
    "placing",
    "primary",
    "references",
    "returning",
    "right",
    "rowid",
    "select",
    "session_user",
    "set",
    "similar",
    "some",
    "symmetric",
    "system_user",
    "table",
    "tableoid",
    "tablesample",
    "then",
    "to",
    "trailing",
    "transaction",
    "true",
    "union",
    "unique",
    "update",
    "user",
    "using",
    "values",
    "variadic",
    "verbose",
    "when",
    "where",
    "window",
    "with",
    "xmax",
    "xmin",
];

/// Names that Windows keeps for devices, also with an ending.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The words of a text. In Spanish `año` without its tilde is another word, so it becomes `anio`, as people write it.
fn plain_words(text: &str) -> Vec<String> {
    let has_tilde = text.nfc().any(|letter| matches!(letter, 'ñ' | 'Ñ'));
    let known = |word: String| match word.as_str() {
        "ano" if has_tilde => "anio".to_owned(),
        "anos" if has_tilde => "anios".to_owned(),
        _ => word,
    };
    words(text).into_iter().map(known).collect()
}

/// The start of a text that has at most this number of bytes.
fn start(text: &str, most: usize) -> &str {
    let mut end = most.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The name of a file, without its ending, for a name of [`names`]. Each system accepts it.
#[must_use]
pub fn file_stem(name: &str) -> String {
    // A word such as `order` gets a mark as the name of a table, but a file does not need it.
    let name = name.trim_end_matches('_');
    let is_port = |start: &str| {
        let number = name.strip_prefix(start);
        number.is_some_and(|number| number.len() == 1 && number.bytes().all(|b| b.is_ascii_digit()))
    };
    let is_device = DEVICES.contains(&name) || is_port("com") || is_port("lpt");
    format!("{}{name}", if is_device { "_" } else { "" })
}

/// Makes a name for each text, all of them different. `other` is the name of a text without letters.
#[must_use]
pub fn names<'a>(texts: impl IntoIterator<Item = &'a str>, other: &str) -> Vec<String> {
    let mut used = HashSet::new();
    let make = |text: &str| {
        let mut name: String = plain_words(text).join("_").nfc().collect();
        if name.is_empty() {
            other.clone_into(&mut name);
        }
        // Without this, `2024` would need quotes, and SQLite keeps the names with `sqlite_` for itself.
        if name.starts_with(|first: char| first.is_numeric()) || name.starts_with("sqlite_") {
            name.insert(0, '_');
        }
        if RESERVED.binary_search(&name.as_str()).is_ok() {
            name.push('_');
        }
        let base = start(&name, LONGEST).to_owned();
        let mut name = base.clone();
        let mut number = 1_u32;
        while !used.insert(name.clone()) {
            number += 1;
            let end = format!("_{number}");
            name = format!("{}{end}", start(&base, LONGEST - end.len()));
        }
        name
    };
    texts.into_iter().map(make).collect()
}

#[cfg(test)]
mod tests {
    use super::{LONGEST, RESERVED, names};

    #[test]
    fn the_list_of_words_is_in_order() {
        assert!(RESERVED.is_sorted());
    }

    #[test]
    fn a_name_needs_no_quotes() {
        let given = [
            "Fecha de Venta",
            "No. de Teléfono",
            "OrderID",
            "2024",
            "Order",
            "¿?",
            "sqlite_master",
            "Año",
            "한국어",
        ];
        let made = [
            "fecha_de_venta",
            "no_de_telefono",
            "order_id",
            "_2024",
            "order_",
            "column_1",
            "_sqlite_master",
            "anio",
            "한국어",
        ];
        assert_eq!(names(given, "column_1"), made);
    }

    #[test]
    fn equal_names_get_a_number() {
        assert_eq!(
            names(["Total", "TOTAL ", "total 2"], "c"),
            ["total", "total_2", "total_2_2"]
        );
        let long = "ñandú ".repeat(30);
        let both = names([long.as_str(), long.as_str()], "c");
        assert!(both[0] != both[1] && both.iter().all(|name| name.len() <= LONGEST));
        assert!(both[1].ends_with("_2"));
    }
}
