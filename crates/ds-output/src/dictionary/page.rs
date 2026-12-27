//! The page of a dictionary. All names come from files or from people, so each one is escaped.

use super::{ColumnEntry, Dictionary, Maker, Origin, ReferenceEntry, STARTS, TableEntry};
use ds_recipe::check::ColumnType;
use ds_recipe::formula::Language;
use std::fmt::{Display, Formatter, Result, Write};

const STYLE: &str = include_str!("page.css");

/// A text that goes into the page as a text.
struct Escaped<'a>(&'a str);

impl Display for Escaped<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        for letter in self.0.chars() {
            match letter {
                '&' => out.write_str("&amp;")?,
                '<' => out.write_str("&lt;")?,
                '>' => out.write_str("&gt;")?,
                '"' => out.write_str("&quot;")?,
                '\'' => out.write_str("&#39;")?,
                // These turn the direction of the text around them, so a name could hide what follows it.
                '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => out.write_char('\u{fffd}')?,
                letter if letter.is_control() => out.write_char(' ')?,
                letter => out.write_char(letter)?,
            }
        }
        Ok(())
    }
}

/// The words of the page.
struct Words {
    code: &'static str,
    title: &'static str,
    made: &'static str,
    /// The heads of the columns.
    heads: [&'static str; 5],
    stored: &'static str,
    yes: &'static str,
    no: &'static str,
    /// Before the names of the files or the table that a table comes from.
    from: &'static str,
    /// Before the columns of the key, for one and for several.
    key: [&'static str; 2],
    no_key: &'static str,
    /// Between the columns and the table that they refer to.
    refers: [&'static str; 2],
    guarded: &'static str,
}

const ENGLISH: Words = Words {
    code: "en",
    title: "Dictionary of",
    made: "DataSmith writes this page again with each change, so do not edit it.",
    heads: [
        "Column",
        "Meaning",
        "Type",
        "Always has a value",
        "Comes from",
    ],
    stored: "Kept as",
    yes: "Yes",
    no: "No",
    from: "Comes from",
    key: [
        "Each row has its own",
        "Each row has its own combination of",
    ],
    no_key: "No column says which row is which.",
    refers: ["is a row of", "are a row of"],
    guarded: "Texts that start with ' so that a spreadsheet does not run them as formulas:",
};

const SPANISH: Words = Words {
    code: "es",
    title: "Diccionario de",
    made: "DataSmith escribe esta página de nuevo con cada cambio, así que no la edites.",
    heads: [
        "Columna",
        "Significado",
        "Tipo",
        "Siempre tiene valor",
        "Viene de",
    ],
    stored: "Se guarda como",
    yes: "Sí",
    no: "No",
    from: "Viene de",
    key: [
        "Cada fila tiene su propio valor en",
        "Cada fila tiene su propia combinación de",
    ],
    no_key: "Ninguna columna dice cuál fila es cuál.",
    refers: ["es una fila de", "son una fila de"],
    guarded: "Textos que empiezan con ' para que una hoja de cálculo no los ejecute como fórmulas:",
};

pub(super) fn page(dictionary: &Dictionary, language: Language) -> String {
    let mut out = String::new();
    // Writing to a text never fails.
    let _ = write(&mut out, dictionary, language);
    out
}

fn write(out: &mut String, dictionary: &Dictionary, language: Language) -> Result {
    let words = match language {
        Language::English => &ENGLISH,
        Language::Spanish => &SPANISH,
    };
    let name = Escaped(&dictionary.name);
    out.write_str(STARTS[0])?;
    writeln!(
        out,
        "<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">",
        words.code
    )?;
    // The page can load nothing, also when a name gets around the escapes.
    out.write_str(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n",
    )?;
    writeln!(out, "<title>{} {name}</title>", words.title)?;
    writeln!(out, "<style>\n{STYLE}</style>\n</head>\n<body>\n<main>")?;
    writeln!(
        out,
        "<h1>{} {name}</h1>\n<p>{}</p>",
        words.title, words.made
    )?;
    if dictionary.tables.len() > 1 {
        out.write_str("<nav>\n<ul>\n")?;
        for table in &dictionary.tables {
            writeln!(out, "<li>{}</li>", Link(&table.name))?;
        }
        out.write_str("</ul>\n</nav>\n")?;
    }
    for table in &dictionary.tables {
        write_table(out, table, words, language)?;
    }
    out.write_str("</main>\n</body>\n</html>\n")
}

/// A link to a table of the same page. The names of tables are plain letters, digits and underscores.
struct Link<'a>(&'a str);

impl Display for Link<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        let name = Escaped(self.0);
        write!(out, "<a href=\"#{name}\"><code>{name}</code></a>")
    }
}

/// Names of columns, one after the other.
struct Names<'a>(&'a [String]);

impl Display for Names<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        for (place, name) in self.0.iter().enumerate() {
            let between = if place == 0 { "" } else { ", " };
            write!(out, "{between}<code>{}</code>", Escaped(name))?;
        }
        Ok(())
    }
}

fn write_table(out: &mut String, table: &TableEntry, words: &Words, language: Language) -> Result {
    let name = Escaped(&table.name);
    writeln!(out, "<section>\n<h2 id=\"{name}\"><code>{name}</code></h2>")?;
    if table.title != table.name {
        writeln!(out, "<p>{}</p>", Escaped(&table.title))?;
    }
    if let Some(meaning) = &table.meaning {
        writeln!(out, "<p class=\"said\">{}</p>", Escaped(meaning))?;
    }
    if !table.from.is_empty() {
        write!(out, "<p>{} ", words.from)?;
        write_origins(out, &table.from, language)?;
        out.write_str("</p>\n")?;
    }
    match &*table.key {
        [] => writeln!(out, "<p>{}</p>", words.no_key)?,
        key => {
            let [one, several] = words.key;
            let start = if key.len() == 1 { one } else { several };
            writeln!(out, "<p>{start} {}.</p>", Names(key))?;
        }
    }
    for ReferenceEntry { columns, table, .. } in &table.references {
        let [one, several] = words.refers;
        let verb = if columns.len() == 1 { one } else { several };
        writeln!(out, "<p>{} {verb} {}.</p>", Names(columns), Link(table))?;
    }
    if table.guarded > 0 {
        writeln!(out, "<p>{} {}</p>", words.guarded, table.guarded)?;
    }
    let has_stored = table.columns.iter().any(|column| column.stored.is_some());
    let has_meaning = table
        .columns
        .iter()
        .any(|column| column.meaning.is_some() || column.title != column.name);
    out.write_str("<div class=\"scroll\">\n<table>\n<thead><tr>")?;
    let [column, meaning, kind, always, from] = words.heads;
    let heads = [
        Some(column),
        has_meaning.then_some(meaning),
        Some(kind),
        has_stored.then_some(words.stored),
        Some(always),
        Some(from),
    ];
    for head in heads.into_iter().flatten() {
        write!(out, "<th scope=\"col\">{head}</th>")?;
    }
    out.write_str("</tr></thead>\n<tbody>\n")?;
    for column in &table.columns {
        write_column(out, column, (has_meaning, has_stored), (words, language))?;
    }
    out.write_str("</tbody>\n</table>\n</div>\n</section>\n")
}

fn write_column(
    out: &mut String,
    column: &ColumnEntry,
    (has_meaning, has_stored): (bool, bool),
    (words, language): (&Words, Language),
) -> Result {
    write!(
        out,
        "<tr><th scope=\"row\"><code>{}</code></th>",
        Escaped(&column.name)
    )?;
    if has_meaning {
        out.write_str("<td class=\"said\">")?;
        let title = Some(&column.title).filter(|title| **title != column.name);
        let texts = title.into_iter().chain(&column.meaning);
        for (place, text) in texts.enumerate() {
            let between = if place == 0 { "" } else { "<br>" };
            write!(out, "{between}{}", Escaped(text))?;
        }
        out.write_str("</td>")?;
    }
    write!(out, "<td>{}</td>", kind(column.kind, language))?;
    if has_stored {
        let stored = column.stored.as_deref().unwrap_or_default();
        write!(
            out,
            "<td class=\"kept\"><code>{}</code></td>",
            Escaped(stored)
        )?;
    }
    let always = if column.required { words.yes } else { words.no };
    write!(out, "<td>{always}</td><td>")?;
    write_origins(out, &column.from, language)?;
    out.write_str("</td></tr>\n")
}

fn kind(kind: ColumnType, language: Language) -> String {
    let (english, spanish) = match kind {
        ColumnType::Raw | ColumnType::Text => ("Text", "Texto"),
        ColumnType::Integer => ("Whole number", "Número entero"),
        ColumnType::Decimal { scale } => {
            return match (language, scale) {
                (Language::English, 1) => "Number with 1 decimal".to_owned(),
                (Language::English, _) => format!("Number with {scale} decimals"),
                (Language::Spanish, 1) => "Número con 1 decimal".to_owned(),
                (Language::Spanish, _) => format!("Número con {scale} decimales"),
            };
        }
        ColumnType::Date => ("Date", "Fecha"),
        ColumnType::DateTime => ("Date and time", "Fecha y hora"),
        ColumnType::Time => ("Time", "Hora"),
        ColumnType::Boolean => ("Yes or no", "Sí o no"),
    };
    of(language, english, spanish).to_owned()
}

const fn of(language: Language, english: &'static str, spanish: &'static str) -> &'static str {
    match language {
        Language::English => english,
        Language::Spanish => spanish,
    }
}

fn write_origins(out: &mut String, origins: &[Origin], language: Language) -> Result {
    let say = |english, spanish| of(language, english, spanish);
    for (place, origin) in origins.iter().enumerate() {
        if place > 0 {
            out.write_str("; ")?;
        }
        match origin {
            Origin::File {
                source,
                sheet,
                header,
                column,
            } => {
                if let Some(header) = header {
                    write!(out, "“{}” {} ", Escaped(header), say("in", "en"))?;
                }
                if let Some(column) = column {
                    write!(
                        out,
                        "{} {column} {} ",
                        say("column", "columna"),
                        say("of", "de")
                    )?;
                }
                write!(out, "{}", Escaped(source))?;
                if let Some(sheet) = sheet {
                    write!(out, " ({})", Escaped(sheet))?;
                }
            }
            Origin::FileName { source } => {
                let text = say("the name of the file in", "el nombre del archivo en");
                write!(out, "{text} {}", Escaped(source))?;
            }
            Origin::Position { source } => {
                let text = say("the position of the row in", "la posición de la fila en");
                write!(out, "{text} {}", Escaped(source))?;
            }
            Origin::Table { table } => {
                write!(out, "{} {}", say("the table", "la tabla"), Escaped(table))?;
            }
            Origin::Step { step } => out.write_str(made(*step, language))?,
            Origin::Numbered {} => out.write_str(say(
                "DataSmith gives a number to each row",
                "DataSmith le da un número a cada fila",
            ))?,
        }
    }
    Ok(())
}

const fn made(step: Maker, language: Language) -> &'static str {
    let (english, spanish) = match step {
        Maker::Copy => ("a copy of another column", "una copia de otra columna"),
        Maker::Join => ("several columns together", "varias columnas juntas"),
        Maker::Formula => ("a formula", "una fórmula"),
        Maker::Cut => ("a part of another column", "una parte de otra columna"),
        Maker::Lookup => ("a value of another table", "un valor de otra tabla"),
        Maker::Unpivot => (
            "columns that became rows",
            "columnas que pasaron a ser filas",
        ),
        Maker::Group => (
            "a figure for each group of rows",
            "un cálculo de cada grupo de filas",
        ),
        Maker::Pivot => (
            "rows that became columns",
            "filas que pasaron a ser columnas",
        ),
        Maker::Other => ("a step", "un paso"),
    };
    of(language, english, spanish)
}
