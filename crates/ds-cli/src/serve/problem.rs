//! Why the API does not do what a request asks. The answer has a fixed code for a program and a fixed sentence for
//! a person. It never repeats a word of the request, so it has no value of the data.

use ds_recipe::copies::Language;
use serde_json::{Value, json};

/// The reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The request has no token.
    NoToken,
    /// The folder does not know the token.
    WrongToken,
    /// The token does not allow this.
    NoRight,
    /// The request names another computer than this one.
    WrongHost,
    /// The request comes from a web page.
    OtherOrigin,
    /// Nothing is at this address.
    NotFound,
    /// The address does not take this method.
    Method,
    /// The database has no table with this name.
    NoTable,
    /// The table has no column with this name.
    NoColumn,
    /// A condition has a form that the API does not know.
    BadFilter,
    /// A value is not of the kind of its column.
    BadValue,
    /// The column has exact numbers that are too long to compare or to order.
    NoOrder,
    /// The page or its size is not a number that can be used.
    BadPage,
    /// The page is too far from the start.
    TooFar,
    /// The table has no key, so one row has no address.
    NoKey,
    /// The key does not have the parts of the key of the table.
    BadKey,
    /// No row has this key.
    NoRow,
    /// The sent file is too large.
    TooLarge,
    /// The sent file has no name, or a name that cannot be used.
    BadName,
    /// A file with this name is already there.
    Exists,
    /// The project has no folder for sent files, or the request must say which one.
    NoSource,
    /// The file must be the body of the request, not a form.
    Form,
    /// A run is working now.
    Working,
    /// No run has this number.
    NoRun,
    /// No run saved the database yet.
    NotSaved,
    /// The database cannot be read now.
    Unavailable,
}

impl Problem {
    /// The status of the answer.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::NoToken | Self::WrongToken => 401,
            Self::NoRight | Self::WrongHost | Self::OtherOrigin => 403,
            Self::NotFound | Self::NoTable | Self::NoRow | Self::NoRun => 404,
            Self::Method => 405,
            Self::Exists | Self::Working => 409,
            Self::TooLarge => 413,
            Self::Form => 415,
            Self::NotSaved | Self::Unavailable => 503,
            Self::NoColumn
            | Self::BadFilter
            | Self::BadValue
            | Self::NoOrder
            | Self::BadPage
            | Self::TooFar
            | Self::NoKey
            | Self::BadKey
            | Self::BadName
            | Self::NoSource => 400,
        }
    }

    /// The word for a program. It does not change with the language.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NoToken => "no_token",
            Self::WrongToken => "wrong_token",
            Self::NoRight => "no_right",
            Self::WrongHost => "wrong_host",
            Self::OtherOrigin => "other_origin",
            Self::NotFound => "not_found",
            Self::Method => "method",
            Self::NoTable => "no_table",
            Self::NoColumn => "no_column",
            Self::BadFilter => "bad_filter",
            Self::BadValue => "bad_value",
            Self::NoOrder => "no_order",
            Self::BadPage => "bad_page",
            Self::TooFar => "too_far",
            Self::NoKey => "no_key",
            Self::BadKey => "bad_key",
            Self::NoRow => "no_row",
            Self::TooLarge => "too_large",
            Self::BadName => "bad_name",
            Self::Exists => "exists",
            Self::NoSource => "no_source",
            Self::Form => "form",
            Self::Working => "working",
            Self::NoRun => "no_run",
            Self::NotSaved => "not_saved",
            Self::Unavailable => "unavailable",
        }
    }

    /// Every reason, for the description of the API and for tests.
    pub const ALL: [Self; 26] = [
        Self::NoToken,
        Self::WrongToken,
        Self::NoRight,
        Self::WrongHost,
        Self::OtherOrigin,
        Self::NotFound,
        Self::Method,
        Self::NoTable,
        Self::NoColumn,
        Self::BadFilter,
        Self::BadValue,
        Self::NoOrder,
        Self::BadPage,
        Self::TooFar,
        Self::NoKey,
        Self::BadKey,
        Self::NoRow,
        Self::TooLarge,
        Self::BadName,
        Self::Exists,
        Self::NoSource,
        Self::Form,
        Self::Working,
        Self::NoRun,
        Self::NotSaved,
        Self::Unavailable,
    ];

    /// The sentence for a person.
    #[must_use]
    pub const fn message(self, language: Language) -> &'static str {
        match language {
            Language::En => self.english(),
            Language::Es => self.spanish(),
        }
    }

    const fn english(self) -> &'static str {
        match self {
            Self::NoToken => "Send a token in the header: Authorization: Bearer <token>.",
            Self::WrongToken => "This folder does not know this token.",
            Self::NoRight => "This token can read, but it cannot start a run.",
            Self::WrongHost => {
                "The request names another computer. Use the address that the program showed, or add the name to hosts in settings.toml."
            }
            Self::OtherOrigin => "A web page cannot use this API.",
            Self::NotFound => "Nothing is at this address.",
            Self::Method => "This address does not take this method.",
            Self::NoTable => {
                "The database has no table with this name. GET /tables shows the names."
            }
            Self::NoColumn => {
                "The table has no column with this name. GET /tables shows the names."
            }
            Self::BadFilter => {
                "A condition is not known. Use column=value, or column.ne, .gt, .gte, .lt, .lte, .contains or .empty, and order=column or order=-column."
            }
            Self::BadValue => {
                "A value is not of the kind of its column. Dates are 2026-01-31, numbers have a point, and true or false are written like this."
            }
            Self::NoOrder => {
                "This column has exact numbers that are too long for SQLite to compare. It can only be equal or not equal, and it has no order."
            }
            Self::BadPage => "The page starts at 1, and a page has from 1 to 1,000 rows.",
            Self::TooFar => {
                "This page is too far from the start. Use a condition on the key, for example the key greater than the last one that you read."
            }
            Self::NoKey => "This table has no key, so one row has no address.",
            Self::BadKey => "The key does not have the parts of the key of this table.",
            Self::NoRow => "No row has this key.",
            Self::TooLarge => "The file is larger than the limit of this API.",
            Self::BadName => {
                "Say the name of the file with ?name=. It must be only a name, with an ending that Datasmith reads."
            }
            Self::Exists => "A file with this name is already in the folder.",
            Self::NoSource => {
                "The project has no folder that takes files, or it has several. Say which one with ?source=."
            }
            Self::Form => "Send the file as the body of the request, not as a form.",
            Self::Working => "A run is working now. Wait until it ends.",
            Self::NoRun => {
                "No run has this number. The numbers start again when the program starts."
            }
            Self::NotSaved => "No run saved the database yet.",
            Self::Unavailable => "The database cannot be read now.",
        }
    }

    const fn spanish(self) -> &'static str {
        match self {
            Self::NoToken => "Envía un token en el encabezado: Authorization: Bearer <token>.",
            Self::WrongToken => "Esta carpeta no conoce este token.",
            Self::NoRight => "Este token puede leer, pero no puede iniciar una ejecución.",
            Self::WrongHost => {
                "La solicitud nombra otra computadora. Usa la dirección que mostró el programa, o agrega el nombre a hosts en settings.toml."
            }
            Self::OtherOrigin => "Una página web no puede usar esta API.",
            Self::NotFound => "No hay nada en esta dirección.",
            Self::Method => "Esta dirección no acepta este método.",
            Self::NoTable => {
                "La base de datos no tiene una tabla con este nombre. GET /tables muestra los nombres."
            }
            Self::NoColumn => {
                "La tabla no tiene una columna con este nombre. GET /tables muestra los nombres."
            }
            Self::BadFilter => {
                "No se conoce una condición. Usa columna=valor, o columna.ne, .gt, .gte, .lt, .lte, .contains o .empty, y order=columna u order=-columna."
            }
            Self::BadValue => {
                "Un valor no es del tipo de su columna. Las fechas son 2026-01-31, los números llevan punto, y true o false se escriben así."
            }
            Self::NoOrder => {
                "Esta columna tiene números exactos demasiado largos para que SQLite los compare. Solo puede ser igual o distinta, y no tiene orden."
            }
            Self::BadPage => "La página empieza en 1, y una página tiene de 1 a 1,000 filas.",
            Self::TooFar => {
                "Esta página está demasiado lejos del inicio. Usa una condición sobre la clave, por ejemplo la clave mayor que la última que leíste."
            }
            Self::NoKey => "Esta tabla no tiene clave, así que una fila no tiene dirección.",
            Self::BadKey => "La clave no tiene las partes de la clave de esta tabla.",
            Self::NoRow => "Ninguna fila tiene esta clave.",
            Self::TooLarge => "El archivo es más grande que el límite de esta API.",
            Self::BadName => {
                "Di el nombre del archivo con ?name=. Debe ser solo un nombre, con una terminación que Datasmith lee."
            }
            Self::Exists => "Ya hay un archivo con este nombre en la carpeta.",
            Self::NoSource => {
                "El proyecto no tiene una carpeta que reciba archivos, o tiene varias. Di cuál con ?source=."
            }
            Self::Form => "Envía el archivo como el cuerpo de la solicitud, no como un formulario.",
            Self::Working => "Una ejecución está trabajando ahora. Espera a que termine.",
            Self::NoRun => {
                "Ninguna ejecución tiene este número. Los números empiezan de nuevo cuando el programa inicia."
            }
            Self::NotSaved => "Ninguna ejecución ha guardado la base de datos todavía.",
            Self::Unavailable => "La base de datos no se puede leer ahora.",
        }
    }

    /// The body of the answer.
    #[must_use]
    pub fn body(self, language: Language) -> Value {
        json!({ "code": self.code(), "message": self.message(language) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_reason_has_its_own_code_and_a_sentence_in_both_languages() {
        let codes: BTreeSet<&str> = Problem::ALL.iter().map(|problem| problem.code()).collect();
        assert_eq!(codes.len(), Problem::ALL.len());
        for problem in Problem::ALL {
            assert!((400..600).contains(&problem.status()), "{problem:?}");
            let (english, spanish) = (problem.message(Language::En), problem.message(Language::Es));
            assert!(
                !english.is_empty() && !spanish.is_empty() && english != spanish,
                "{problem:?}"
            );
        }
    }
}
