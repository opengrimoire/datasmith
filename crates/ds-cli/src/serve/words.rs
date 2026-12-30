//! What `datasmith serve` and `datasmith token` say to a person.

use super::reader::{Label, Unserved};
use super::tokens::{MOST, Right, TokenError};
use ds_recipe::copies::Language;
use std::net::SocketAddr;

/// The first lines of the server: what it serves and where. With `open`, other computers can ask.
pub fn serving(label: &Label, address: SocketAddr, open: bool, language: Language) -> String {
    let is_spanish = language == Language::Es;
    let what = match (label, is_spanish) {
        (Label::Original, false) => "the database of the project".to_owned(),
        (Label::Original, true) => "la base de datos del proyecto".to_owned(),
        (Label::Copy(name), false) => format!("the protected copy \"{name}\""),
        (Label::Copy(name), true) => format!("la copia protegida \"{name}\""),
    };
    let mut text = if is_spanish {
        format!("La API sirve {what} en http://{address}\nPara detenerla, presiona Ctrl+C.\n")
    } else {
        format!("The API serves {what} at http://{address}\nTo stop it, press Ctrl+C.\n")
    };
    if open {
        text.push_str(if is_spanish {
            "Otras computadoras pueden preguntar. La API no tiene TLS: pon delante un proxy con TLS.\n"
        } else {
            "Other computers can ask. The API has no TLS: put a proxy with TLS in front of it.\n"
        });
    }
    text
}

/// Why the folder has nothing to serve. The reasons of the folder itself have their own sentences.
pub const fn unserved(why: &Unserved, language: Language) -> &'static str {
    match (why, language) {
        (Unserved::Choose, Language::En) => {
            "The project has protected copies, so the API must know what to serve. Write in settings.toml:\n[api]\nserves = \"original\"\nor the name of a protected copy in the place of original.\n"
        }
        (Unserved::Choose, Language::Es) => {
            "El proyecto tiene copias protegidas, así que la API debe saber qué servir. Escribe en settings.toml:\n[api]\nserves = \"original\"\no el nombre de una copia protegida en lugar de original.\n"
        }
        (Unserved::Unknown, Language::En) => {
            "settings.toml says to serve something that is not \"original\" and not the name of exactly one protected copy.\n"
        }
        (Unserved::Unknown, Language::Es) => {
            "settings.toml dice que se sirva algo que no es \"original\" ni el nombre de exactamente una copia protegida.\n"
        }
        (Unserved::Files | Unserved::Folder(_), Language::En) => {
            "The API serves a database, and the destination of this project is files.\n"
        }
        (Unserved::Files | Unserved::Folder(_), Language::Es) => {
            "La API sirve una base de datos, y el destino de este proyecto son archivos.\n"
        }
    }
}

/// The folder has no token.
pub const fn no_token(language: Language) -> &'static str {
    match language {
        Language::En => {
            "The API needs a token, and this folder has none. Make one with:\n  datasmith token read\n"
        }
        Language::Es => {
            "La API necesita un token, y esta carpeta no tiene ninguno. Crea uno con:\n  datasmith token read\n"
        }
    }
}

/// The address cannot be used.
pub const fn no_address(language: Language) -> &'static str {
    match language {
        Language::En => {
            "The API cannot listen on its address. Another program may use the port. Write another one in settings.toml:\n[api]\nport = 8738\n"
        }
        Language::Es => {
            "La API no puede escuchar en su dirección. Puede que otro programa use el puerto. Escribe otro en settings.toml:\n[api]\nport = 8738\n"
        }
    }
}

/// The server ended because of a problem of the system.
pub const fn ended(language: Language) -> &'static str {
    match language {
        Language::En => "The API stopped because of a problem of the system.\n",
        Language::Es => "La API se detuvo por un problema del sistema.\n",
    }
}

/// A new token. It is the only time that somebody sees it.
pub fn made(token: &str, right: Right, language: Language) -> String {
    let can = match (right, language) {
        (Right::Read, Language::En) => "It can read the tables.",
        (Right::Run, Language::En) => "It can read the tables and start runs.",
        (Right::Read, Language::Es) => "Puede leer las tablas.",
        (Right::Run, Language::Es) => "Puede leer las tablas e iniciar ejecuciones.",
    };
    match language {
        Language::En => format!(
            "{token}\n{can} Keep it now: it is not shown again, and the folder keeps only its hash.\n"
        ),
        Language::Es => format!(
            "{token}\n{can} Guárdalo ahora: no se muestra otra vez, y la carpeta solo guarda su hash.\n"
        ),
    }
}

/// How many tokens were removed.
pub fn removed(count: usize, language: Language) -> String {
    match language {
        Language::En => format!(
            "Tokens removed: {count}. No program can use the API until you make a new one.\n"
        ),
        Language::Es => format!(
            "Tokens eliminados: {count}. Ningún programa puede usar la API hasta que crees uno nuevo.\n"
        ),
    }
}

/// The word after `token` is missing or is not known.
pub const fn which_token(language: Language) -> &'static str {
    match language {
        Language::En => {
            "Say what to do:\n  datasmith token read     A new token that can read the tables.\n  datasmith token run      A new token that can read and start runs.\n  datasmith token remove   Remove all tokens.\n"
        }
        Language::Es => {
            "Di qué hacer:\n  datasmith token read     Un token nuevo que puede leer las tablas.\n  datasmith token run      Un token nuevo que puede leer e iniciar ejecuciones.\n  datasmith token remove   Eliminar todos los tokens.\n"
        }
    }
}

/// Why a token was not made. The reasons of the folder itself have their own sentences.
pub fn not_made(why: &TokenError, language: Language) -> String {
    match (why, language) {
        (TokenError::TooMany, Language::En) => format!(
            "The folder already has {MOST} tokens. Remove them with: datasmith token remove\n"
        ),
        (TokenError::TooMany, Language::Es) => {
            format!("La carpeta ya tiene {MOST} tokens. Elimínalos con: datasmith token remove\n")
        }
        (_, Language::En) => {
            "The system gave no random numbers, so no token was made.\n".to_owned()
        }
        (_, Language::Es) => {
            "El sistema no dio números aleatorios, así que no se creó ningún token.\n".to_owned()
        }
    }
}
