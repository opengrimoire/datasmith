//! The words of the command, in English and in Spanish. No sentence has a value of the data.

use crate::job::Refused;
use crate::told::{Answer, Kind, Notice, Part};
use ds_project::pipeline::{Pipeline, PipelineError, Thing};
use ds_project::runs::Cause;
use ds_recipe::copies::Language;
use std::path::Path;

/// What `datasmith help` shows.
#[must_use]
pub const fn help(language: Language) -> &'static str {
    match language {
        Language::En => {
            "datasmith runs a pipeline folder without the app.

Commands:
  datasmith check           Read the files and say what a run would do. Nothing changes.
  datasmith run             Read the files and save the result.
  datasmith watch           Wait for new files, and run each time that one is complete.
  datasmith answer          Show the open question.
  datasmith answer <word>   Answer the open question with one of its words.
  datasmith serve           Answer other programs of this computer: the tables, and new runs.
  datasmith token read      Make a token that can read the tables. It is shown one time.
  datasmith token run       Make a token that can read the tables and start runs.
  datasmith token remove    Remove all tokens.
  datasmith help            Show this text.
  datasmith version         Show the version.

Options:
  --folder <path>   The pipeline folder. Without it: this folder, or the folder of the program.
  --json            Write the result as JSON.
  --notify          With run and watch: show a notification of the system when a run needs a person.
  --wait <seconds>  With watch: a file is complete when it stays the same for this time. Usually 5.
  --question <mark> With answer: use the answer only when the open question has this mark. --json shows the mark.

Exit codes:
  0   Saved, or nothing was new.
  1   Something failed, or the run was stopped.
  2   A person must decide. The part that stopped did not change.
  3   A rule of the project stopped the run. The part that stopped did not change.

In a terminal in the pipeline folder on Linux, write `./datasmith` in place of `datasmith`.
"
        }
        Language::Es => {
            "datasmith ejecuta una carpeta de proceso sin la aplicación.

Comandos:
  datasmith check           Lee los archivos y dice qué haría una ejecución. Nada cambia.
  datasmith run             Lee los archivos y guarda el resultado.
  datasmith watch           Espera archivos nuevos, y ejecuta cada vez que uno está completo.
  datasmith answer          Muestra la pregunta abierta.
  datasmith answer <word>   Responde la pregunta abierta con una de sus palabras.
  datasmith serve           Responde a otros programas de esta computadora: las tablas, y ejecuciones nuevas.
  datasmith token read      Crea un token que puede leer las tablas. Se muestra una sola vez.
  datasmith token run       Crea un token que puede leer las tablas e iniciar ejecuciones.
  datasmith token remove    Elimina todos los tokens.
  datasmith help            Muestra este texto.
  datasmith version         Muestra la versión.

Opciones:
  --folder <ruta>   La carpeta de proceso. Sin ella: esta carpeta, o la carpeta del programa.
  --json            Escribe el resultado como JSON.
  --notify          Con run y watch: muestra una notificación del sistema cuando una ejecución necesita a una persona.
  --wait <segundos> Con watch: un archivo está completo cuando no cambia durante este tiempo. Normalmente 5.
  --question <marca> Con answer: usa la respuesta solo cuando la pregunta abierta tiene esta marca. --json la muestra.

Códigos de salida:
  0   Se guardó, o no había nada nuevo.
  1   Algo falló, o la ejecución se detuvo.
  2   Una persona debe decidir. La parte que se detuvo no cambió.
  3   Una regla del proyecto detuvo la ejecución. La parte que se detuvo no cambió.

En una terminal en la carpeta de proceso en Linux, escribe `./datasmith` en lugar de `datasmith`.
"
        }
    }
}

/// A sentence for words of the command that the program does not understand.
#[must_use]
pub fn wrong(wrong: &crate::args::Wrong, language: Language) -> String {
    use crate::args::Wrong;
    let es = language == Language::Es;
    match wrong {
        Wrong::Nothing if es => {
            "Falta el comando. Escribe `datasmith help` para ver la lista.".to_owned()
        }
        Wrong::Nothing => {
            "The command is missing. Write `datasmith help` to see the list.".to_owned()
        }
        Wrong::Unknown(word) if es => {
            format!("No conozco `{word}`. Escribe `datasmith help` para ver la lista.")
        }
        Wrong::Unknown(word) => {
            format!("`{word}` is not known. Write `datasmith help` to see the list.")
        }
        Wrong::NoValue(option) if es => format!("Falta el valor de `{option}`."),
        Wrong::NoValue(option) => format!("The value of `{option}` is missing."),
        Wrong::BadValue(option) if es => {
            format!(
                "El valor de `{option}` no sirve. Escribe `datasmith help` para ver cuál acepta."
            )
        }
        Wrong::BadValue(option) => {
            format!(
                "The value of `{option}` cannot be used. Write `datasmith help` to see what it takes."
            )
        }
        Wrong::TooMany if es => {
            "Hay demasiadas palabras. Escribe `datasmith help` para ver la lista.".to_owned()
        }
        Wrong::TooMany => {
            "There are too many words. Write `datasmith help` to see the list.".to_owned()
        }
    }
}

/// What a part of the settings is called in a sentence.
fn thing(thing: Thing, language: Language) -> String {
    match (thing, language) {
        (Thing::Source(id), Language::En) => format!("the source [sources.{id}]"),
        (Thing::Source(id), Language::Es) => format!("la fuente [sources.{id}]"),
        (Thing::Destination, Language::En) => "the destination [destination]".to_owned(),
        (Thing::Destination, Language::Es) => "el destino [destination]".to_owned(),
        (Thing::Copy(id), Language::En) => format!("the protected copy [copies.{id}]"),
        (Thing::Copy(id), Language::Es) => format!("la copia protegida [copies.{id}]"),
    }
}

/// How a person starts the program in a terminal that is in the folder.
pub const PROGRAM: &str = if cfg!(windows) {
    "datasmith"
} else {
    "./datasmith"
};

/// A sentence for a problem of the folder, with the file or the variable of the secret that it is about.
#[must_use]
pub fn folder_problem_in(pipeline: &Pipeline, error: &PipelineError, language: Language) -> String {
    let sentence = folder_problem(error, language);
    let Some(secret) = pipeline.secret_of(error) else {
        return sentence;
    };
    let es = language == Language::Es;
    let file = secret.file.as_deref().map(Path::display);
    let more = match (error, file, secret.variable) {
        (PipelineError::Readable(_), Some(file), _) if es => {
            format!("Ciérralo con `chmod 600 {file}`.")
        }
        (PipelineError::Readable(_), Some(file), _) => format!("Close it with `chmod 600 {file}`."),
        (_, Some(file), _) if es => format!("Es el archivo `{file}` de esta carpeta."),
        (_, Some(file), _) => format!("It is the file `{file}` of this folder."),
        (_, None, Some(variable)) if es => format!("Es la variable de entorno `{variable}`."),
        (_, None, Some(variable)) => format!("It is the variable `{variable}` of the environment."),
        (_, None, None) => return sentence,
    };
    format!("{sentence} {more}")
}

/// A sentence for a problem of the folder.
#[must_use]
pub fn folder_problem(error: &PipelineError, language: Language) -> String {
    let es = language == Language::Es;
    let named = |one: Thing| thing(one, language);
    match error {
        PipelineError::NotAPipeline if es => {
            "Esta carpeta no es una carpeta de proceso: no tiene `pipeline.json`. Usa `--folder`."
                .to_owned()
        }
        PipelineError::NotAPipeline => {
            "This folder is not a pipeline folder: it has no `pipeline.json`. Use `--folder`."
                .to_owned()
        }
        PipelineError::Damaged(_) if es => {
            "Un archivo de la carpeta está dañado. Exporta la carpeta otra vez desde la aplicación."
                .to_owned()
        }
        PipelineError::Damaged(_) => {
            "A file of the folder is damaged. Export the folder again from the app.".to_owned()
        }
        PipelineError::Settings(Some(line)) if es => {
            format!("`settings.toml` tiene un error en la línea {line}.")
        }
        PipelineError::Settings(Some(line)) => {
            format!("`settings.toml` has a mistake in line {line}.")
        }
        PipelineError::Settings(None) if es => "`settings.toml` no se puede leer.".to_owned(),
        PipelineError::Settings(None) => "`settings.toml` cannot be read.".to_owned(),
        PipelineError::Newer if es => {
            "Una versión más nueva de Datasmith hizo esta carpeta. Usa el programa de esa versión."
                .to_owned()
        }
        PipelineError::Newer => {
            "A newer version of Datasmith made this folder. Use the program of that version."
                .to_owned()
        }
        PipelineError::Faults if es => {
            "La receta de la carpeta no es válida. Exporta la carpeta otra vez desde la aplicación."
                .to_owned()
        }
        PipelineError::Faults => {
            "The recipe of the folder is not valid. Export the folder again from the app."
                .to_owned()
        }
        PipelineError::NoPlace(one) if es => {
            format!("Falta el lugar de {} en `settings.toml`.", named(*one))
        }
        PipelineError::NoPlace(one) => {
            format!(
                "The place of {} is missing in `settings.toml`.",
                named(*one)
            )
        }
        PipelineError::Place(one) if es => {
            format!(
                "El lugar de {} en `settings.toml` no sirve para este proyecto.",
                named(*one)
            )
        }
        PipelineError::Place(one) => {
            format!(
                "The place of {} in `settings.toml` does not fit this project.",
                named(*one)
            )
        }
        PipelineError::NoSecret(one) if es => format!(
            "Falta la contraseña o la clave de {}. `settings.toml` dice en qué archivo o variable debe estar.",
            named(*one)
        ),
        PipelineError::NoSecret(one) => format!(
            "The password or the key of {} is missing. `settings.toml` says in which file or variable it must be.",
            named(*one)
        ),
        PipelineError::NotASecret(one) if es => format!(
            "El archivo de la clave de {} no tiene una clave. Debe tener 64 signos de 0 a 9 y de a a f.",
            named(*one)
        ),
        PipelineError::NotASecret(one) => format!(
            "The key file of {} has no key. It must have 64 signs from 0 to 9 and from a to f.",
            named(*one)
        ),
        PipelineError::Readable(one) if es => format!(
            "Otras personas de esta computadora pueden leer el archivo secreto de {}. Solo tu usuario debe poder leerlo.",
            named(*one)
        ),
        PipelineError::Readable(one) => format!(
            "Other people of this computer can read the secret file of {}. Only your user must be able to read it.",
            named(*one)
        ),
        PipelineError::OtherKey(one) if es => format!(
            "La clave de {} no es la clave que hizo sus copias hasta ahora. Con ella, la misma persona recibiría otros códigos. Pon ahí otra vez la clave anterior. La aplicación del proyecto la tiene.",
            named(*one)
        ),
        PipelineError::OtherKey(one) => format!(
            "The key of {} is not the key that made its copies until now. With it, the same person would get other tokens. Put the key from before back there. The app of the project has it.",
            named(*one)
        ),
        PipelineError::NoFolder(one) if es => format!(
            "La carpeta donde va el archivo de {} no existe. Crea la carpeta, o corrige la ruta en `settings.toml`.",
            named(*one)
        ),
        PipelineError::NoFolder(one) => format!(
            "The folder where the file of {} goes is not there. Create the folder, or correct the path in `settings.toml`.",
            named(*one)
        ),
        PipelineError::InUse if es => "Otra ejecución usa esta carpeta en este momento.".to_owned(),
        PipelineError::InUse => "Another run uses this folder at this moment.".to_owned(),
        PipelineError::Full if es => "El disco está lleno.".to_owned(),
        PipelineError::Full => "The disk is full.".to_owned(),
        PipelineError::NotEmpty
        | PipelineError::OtherProject
        | PipelineError::Answered
        | PipelineError::Storage
            if es =>
        {
            "La carpeta no se puede leer o escribir.".to_owned()
        }
        PipelineError::NotEmpty
        | PipelineError::OtherProject
        | PipelineError::Answered
        | PipelineError::Storage => "The folder cannot be read or written.".to_owned(),
    }
}

/// A sentence for a run that failed.
#[must_use]
pub const fn failure(cause: Cause, language: Language) -> &'static str {
    let es = matches!(language, Language::Es);
    match cause {
        Cause::File if es => "Un archivo no se pudo leer.",
        Cause::File => "A file could not be read.",
        Cause::Server if es => "El servidor no respondió como se necesita.",
        Cause::Server => "The server did not answer as needed.",
        Cause::Write | Cause::Destination | Cause::Workbook if es => {
            "El destino no se pudo escribir. Quedó como estaba."
        }
        Cause::Write | Cause::Destination | Cause::Workbook => {
            "The destination could not be written. It is as it was."
        }
        Cause::Unsure if es => {
            "El servidor no dijo si guardó las tablas. Revisa el destino antes de ejecutar otra vez."
        }
        Cause::Unsure => {
            "The server did not say if it saved the tables. Look at the destination before the next run."
        }
        Cause::Questions
        | Cause::Shape
        | Cause::Misfits
        | Cause::Rule
        | Cause::Key
        | Cause::Tables
        | Cause::Step
            if es =>
        {
            "La receta y los archivos no coinciden. Abre el proyecto en la aplicación."
        }
        Cause::Questions
        | Cause::Shape
        | Cause::Misfits
        | Cause::Rule
        | Cause::Key
        | Cause::Tables
        | Cause::Step => "The recipe and the files do not match. Open the project in the app.",
        Cause::Protection if es => "La copia protegida no se pudo hacer.",
        Cause::Protection => "The protected copy could not be made.",
        Cause::Program if es => "El programa cometió un error. Nada cambió en el destino.",
        Cause::Program => "The program made a mistake. Nothing changed in the destination.",
    }
}

/// Short sentences of the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The run was stopped by a person or by the system.
    Stopped,
    /// The working data cannot be opened.
    Work,
    /// No question is open.
    NoQuestion,
    /// The answer was taken.
    Answered,
    /// The question is another one now.
    OtherQuestion,
    /// The question has no answer for the terminal.
    NeedsApp,
    /// The title of the list of answers.
    Answers,
    /// A part that the folder does not let work.
    CannotStart,
    /// No part of the work started.
    NotStarted,
    /// What a person does when no answer of the list is right.
    NoneRight,
    /// The destination of the project.
    Destination,
    /// Nothing was new.
    NothingNew,
    /// A check found nothing that stops a run.
    Ready,
    /// Something was saved.
    Saved,
    /// The project has no destination and no copy with a place.
    Nothing,
    /// A person must decide.
    Waits,
    /// A copy was not written.
    Refused,
    /// The work failed.
    Failed,
    /// The work was stopped.
    StoppedShort,
    /// The word is not an answer of the question.
    NotAnAnswer,
    /// The app does not find the program that a folder needs.
    NoProgram,
    /// The app does not have a password or a key that the folder needs.
    NotKept,
    /// What a watch says when it starts.
    Watching,
    /// A watch has no file and no folder to look at.
    NothingToWatch,
    /// The notification of a run that waits for a person.
    NeedsPerson,
    /// The notification of a run that a rule stopped.
    StoppedByRule,
    /// The notification of a watch whose runs fail again and again.
    KeepsFailing,
    /// The computer has no scheduler that the app can use.
    NoScheduler,
    /// The system did not take a schedule.
    ScheduleRefused,
    /// The path of the folder cannot be in a schedule.
    SchedulePath,
    /// A file of a schedule could not be written or removed.
    ScheduleStorage,
}

/// A short sentence of the command.
#[must_use]
pub const fn line(line: Line, language: Language) -> &'static str {
    let es = matches!(language, Language::Es);
    match line {
        Line::Stopped if es => "La ejecución se detuvo. El destino quedó como estaba.",
        Line::Stopped => "The run was stopped. The destination is as it was.",
        Line::Work if es => "Los datos de trabajo en `state/work` no se pueden abrir.",
        Line::Work => "The working data in `state/work` cannot be opened.",
        Line::NoQuestion if es => {
            "No hay ninguna pregunta abierta. Cuando una ejecución se detuvo por otra razón, sus últimas líneas \
             dicen qué falta o qué no es correcto."
        }
        Line::NoQuestion => {
            "No question is open. When a run stopped for another reason, its last lines say what is missing or not right."
        }
        Line::Answered if es => "Respuesta guardada. Inicia la ejecución otra vez.",
        Line::Answered => "The answer is saved. Start the run again.",
        Line::OtherQuestion if es => "La pregunta cambió, así que la respuesta no se usó.",
        Line::OtherQuestion => "The question changed, so the answer was not used.",
        Line::NeedsApp if es => {
            "Esta pregunta no tiene respuesta aquí. Corrige lo que nombra e inicia la ejecución otra vez, o abre \
             el proyecto en la aplicación."
        }
        Line::NeedsApp => {
            "This question has no answer here. Correct what it names and start the run again, or open the project \
             in the app."
        }
        Line::Answers if es => "Respuestas:",
        Line::Answers => "Answers:",
        Line::NoneRight if es => {
            "Cuando ninguna respuesta es correcta, no respondas. Corrige el archivo e inicia la ejecución otra \
             vez, o abre el proyecto en la aplicación."
        }
        Line::NoneRight => {
            "When no answer is right, do not answer. Correct the file and start the run again, or open the project \
             in the app."
        }
        Line::Destination if es => "Destino",
        Line::Destination => "Destination",
        Line::NothingNew if es => "nada nuevo",
        Line::NothingNew => "nothing new",
        Line::Ready if es => "listo para guardar",
        Line::Ready => "ready to save",
        Line::Saved if es => "guardado",
        Line::Saved => "saved",
        Line::Nothing if es => "El proyecto no tiene un destino con lugar en `settings.toml`.",
        Line::Nothing => "The project has no destination with a place in `settings.toml`.",
        Line::Waits if es => "una persona debe decidir",
        Line::Waits => "a person must decide",
        Line::Refused if es => "no se escribió",
        Line::Refused => "not written",
        Line::NotStarted if es => {
            "Ninguna parte empezó. La base de datos y las copias protegidas están como estaban."
        }
        Line::NotStarted => {
            "No part started. The database and the protected copies are as they were."
        }
        Line::CannotStart if es => "no puede empezar",
        Line::CannotStart => "cannot start",
        Line::Failed if es => "falló",
        Line::Failed => "failed",
        Line::StoppedShort if es => "detenido",
        Line::StoppedShort => "stopped",
        Line::NotAnAnswer if es => "Esa palabra no es una respuesta de esta pregunta.",
        Line::NotAnAnswer => "That word is not an answer of this question.",
        Line::NoProgram if es => {
            "El programa `datasmith` no está junto a la aplicación, así que la carpeta no se puede crear. \
             Instala la aplicación de nuevo."
        }
        Line::NoProgram => {
            "The program `datasmith` is not beside the app, so the folder cannot be made. Install the app again."
        }
        Line::NotKept if es => {
            "La aplicación no tiene todas las contraseñas y claves. Escribe en la carpeta las que faltan."
        }
        Line::NotKept => {
            "The app does not have all passwords and keys. Write the missing ones into the folder."
        }
        Line::Watching if es => "Esperando archivos nuevos. Detén con Ctrl+C.",
        Line::Watching => "Waiting for new files. Stop with Ctrl+C.",
        Line::NothingToWatch if es => {
            "Ninguna fuente de este proceso es un archivo o una carpeta, así que no hay nada que esperar."
        }
        Line::NothingToWatch => {
            "No source of this pipeline is a file or a folder, so there is nothing to wait for."
        }
        Line::NeedsPerson if es => {
            "Una ejecución se detuvo y te necesita. Abre el proyecto en Datasmith para ver qué pregunta."
        }
        Line::NeedsPerson => {
            "A run stopped and needs you. Open the project in Datasmith to see what it asks."
        }
        Line::StoppedByRule if es => {
            "Una regla del proyecto detuvo una ejecución. Abre el proyecto en Datasmith para ver cuál."
        }
        Line::StoppedByRule => {
            "A rule of the project stopped a run. Open the project in Datasmith to see which one."
        }
        Line::KeepsFailing if es => {
            "Las ejecuciones fallan una y otra vez. Se intentan de nuevo, cada vez más tarde. Abre el proyecto en \
             Datasmith para ver por qué."
        }
        Line::KeepsFailing => {
            "The runs fail again and again. They are tried again, each time later. Open the project in Datasmith \
             to see why."
        }
        Line::NoScheduler if es => {
            "Esta computadora no tiene un programador de tareas que la aplicación pueda usar. La página de la \
             carpeta dice cómo iniciar una ejecución de otra manera."
        }
        Line::NoScheduler => {
            "This computer has no scheduler that the app can use. The page of the folder says how to start a run \
             in another way."
        }
        Line::ScheduleRefused if es => "El sistema no aceptó el horario. No se instaló nada.",
        Line::ScheduleRefused => "The system did not accept the schedule. Nothing was installed.",
        Line::SchedulePath if es => {
            "La ruta de la carpeta tiene un signo que un horario del sistema no admite, como unas comillas. Crea \
             la carpeta de nuevo con un nombre más sencillo."
        }
        Line::SchedulePath => {
            "The path of the folder has a sign that a schedule of the system cannot have, such as a quotation \
             mark. Create the folder again with a simpler name."
        }
        Line::ScheduleStorage if es => "Un archivo del horario no se pudo escribir o quitar.",
        Line::ScheduleStorage => "A file of the schedule could not be written or removed.",
    }
}

/// The word `rows` after a count.
#[must_use]
pub fn rows(count: u64, language: Language) -> String {
    match (language, count) {
        (Language::En, 1) => "1 row".to_owned(),
        (Language::En, _) => format!("{count} rows"),
        (Language::Es, 1) => "1 fila".to_owned(),
        (Language::Es, _) => format!("{count} filas"),
    }
}

/// The name of a protected copy in a line of the result.
#[must_use]
pub fn copy(name: &str, language: Language) -> String {
    match language {
        Language::En => format!("Protected copy {name}"),
        Language::Es => format!("Copia protegida {name}"),
    }
}

/// A sentence for a copy that was not written.
#[must_use]
pub fn refused(refused: Refused, language: Language) -> String {
    let es = language == Language::Es;
    match refused {
        Refused::Blocks(count) if es => format!(
            "La copia no se escribió: {count} cosas la detienen, por ejemplo una columna nueva o sin confirmar. Abre el proyecto en la aplicación."
        ),
        Refused::Blocks(count) => format!(
            "The copy was not written: {count} things stop it, for example a new column or one that nobody confirmed. Open the project in the app."
        ),
        Refused::NotAccepted if es => {
            "La copia no se escribió: nadie aceptó todavía en la aplicación lo que queda de riesgo.".to_owned()
        }
        Refused::NotAccepted => {
            "The copy was not written: nobody accepted in the app the risk that remains.".to_owned()
        }
        Refused::Worse if es => {
            "La copia no se escribió: con estos datos quedaría más riesgo que el límite aceptado. La copia anterior sigue ahí. Abre el proyecto en la aplicación.".to_owned()
        }
        Refused::Worse => {
            "The copy was not written: with these data more risk would remain than the accepted limit. The old copy is still there. Open the project in the app.".to_owned()
        }
        Refused::Original if es => {
            "La copia no se escribió: su lugar es el del original. Cambia el lugar en `settings.toml`.".to_owned()
        }
        Refused::Original => {
            "The copy was not written: its place is the one of the original. Change the place in `settings.toml`.".to_owned()
        }
        Refused::Shared if es => {
            "La copia no se escribió: su lugar tiene cosas que esta copia no hizo. Cambia el lugar en `settings.toml`.".to_owned()
        }
        Refused::Shared => {
            "The copy was not written: its place has things that this copy did not make. Change the place in `settings.toml`.".to_owned()
        }
    }
}

fn part(part: Option<Part>) -> String {
    match part {
        Some(Part {
            count,
            of: Some(of),
        }) => format!("{count} / {of}"),
        Some(Part { count, of: None }) => count.to_string(),
        None => "?".to_owned(),
    }
}

/// The source of a notice with its sheet and its file.
fn place(notice: &Notice, language: Language) -> String {
    let source = notice.source.as_deref().unwrap_or("?");
    let mut text = match &notice.file {
        Some(file) if language == Language::Es => format!("{file} (en {source})"),
        Some(file) => format!("{file} (in {source})"),
        None => source.to_owned(),
    };
    if let Some(sheet) = &notice.sheet {
        let word = if language == Language::Es {
            "hoja"
        } else {
            "sheet"
        };
        text = format!("{text}, {word} {sheet}");
    }
    text
}

fn detail(notice: &Notice, language: Language) -> &'static str {
    let es = language == Language::Es;
    let word = notice.details.first().map_or("", String::as_str);
    match (notice.kind, word) {
        (Kind::File, "gone") if es => "el archivo no está",
        (Kind::File, "gone") => "the file is not there",
        (Kind::File, "locked") if es => "otro programa lo tiene abierto",
        (Kind::File, "locked") => "another program has it open",
        (Kind::File, "changed") if es => "cambió mientras se leía",
        (Kind::File, "changed") => "it changed while it was read",
        (Kind::File, "noTable") if es => "no tiene ninguna tabla",
        (Kind::File, "noTable") => "it has no table",
        (Kind::File, "broken") if es => "el archivo está dañado",
        (Kind::File, "broken") => "the file is damaged",
        (Kind::File, "tooLarge" | "tooMany") if es => "es demasiado grande",
        (Kind::File, "tooLarge" | "tooMany") => "it is too large",
        (Kind::File, "password") if es => "necesita una contraseña",
        (Kind::File, "password") => "it needs a password",
        (Kind::File, "unsupported") if es => "este tipo de archivo no se puede leer",
        (Kind::File, "unsupported") => "this kind of file cannot be read",
        (Kind::File, _) if es => "no se puede abrir",
        (Kind::File, _) => "it cannot be opened",
        (Kind::Server, "refused") if es => {
            "no aceptó la conexión; revisa la dirección, el usuario y la contraseña en `settings.toml`"
        }
        (Kind::Server, "refused") => {
            "it did not accept the connection; look at the address, the user and the password in `settings.toml`"
        }
        (Kind::Server, "lost") if es => "la conexión se perdió",
        (Kind::Server, "lost") => "the connection was lost",
        (Kind::Server, "denied") if es => "el usuario no tiene permiso",
        (Kind::Server, "denied") => "the user has no permission",
        (Kind::Server, "inUse") if es => "otro programa usa las tablas",
        (Kind::Server, "inUse") => "another program uses the tables",
        (Kind::Server, "full") if es => "el servidor no tiene espacio",
        (Kind::Server, "full") => "the server has no space",
        (Kind::Server, "changed") if es => "las tablas cambiaron mientras se leían",
        (Kind::Server, "changed") => "the tables changed while they were read",
        (Kind::Server, _) if es => "el servidor dio un error",
        (Kind::Server, _) => "the server gave an error",
        _ => "",
    }
}

fn kinds_of_rows(notice: &Notice, language: Language) -> String {
    let es = language == Language::Es;
    let words = notice.details.iter().map(|word| match word.as_str() {
        "hiddenRows" if es => "filas ocultas",
        "hiddenRows" => "hidden rows",
        "doubtfulTotals" if es => "filas que parecen totales",
        "doubtfulTotals" => "rows that look like totals",
        "singleCells" if es => "filas con un solo valor",
        "singleCells" => "rows with only one value",
        "letters" if es => "filas con letras dañadas",
        "letters" => "rows with damaged letters",
        _ if es => "nombres de columnas que no son claros",
        _ => "names of columns that are not clear",
    });
    words.collect::<Vec<_>>().join(", ")
}

/// The sentence of a question in English.
#[allow(
    clippy::too_many_lines,
    reason = "one sentence for each kind of question"
)]
fn question_en(notice: &Notice) -> String {
    let language = Language::En;
    let src = place(notice, language);
    let table = notice.table.as_deref().unwrap_or("?");
    let other = notice.other.as_deref().unwrap_or("?");
    let columns = notice.columns.join(", ");
    let names = notice.names.join(", ");
    let rows = notice.rows.unwrap_or(0);
    let step = notice
        .step
        .map_or_else(String::new, |step| format!(" (step {step})"));
    let (before, now) = (part(notice.before), part(notice.now));
    let has = |word: &str| notice.details.iter().any(|detail| detail == word);
    match notice.kind {
        Kind::Questions => format!("The project has {rows} open questions. Answer them in the app, and export the folder again."),
        Kind::File => format!("{src} cannot be read: {}.", detail(notice, language)),
        Kind::Server => format!("The server of {src} did not give its tables: {}.", detail(notice, language)),
        Kind::Letters if has("damaged") => format!("Some letters of {src} are damaged, so names can be wrong."),
        Kind::Letters => format!("{src} uses other letters than the last time, so names with accents can be wrong."),
        Kind::NoTable => format!("The table is not in {src} anymore."),
        Kind::Unclear => format!("{src} has more than one table that can be the one of this project. Open the project in the app to choose one."),
        Kind::NoColumns => format!("These columns are not in {src} anymore: {columns}."),
        Kind::SameColumn => format!("The column {columns} is not in {src}. The column {other} has the same kind of values. Is it the same column?"),
        Kind::NewColumns => format!("These columns are new in {src}: {columns}. A step turns {other} and others like it into rows. Do the new ones belong with them?"),
        Kind::FewRows => format!("{src} has only {now} rows. The last time it had {before}."),
        Kind::RowsOutside => format!("{src} has {now} rows outside its tables, and the last time it had {before}. They are not saved."),
        Kind::MoreTables => format!("{src} has {now} tables, and the last time it had {before}. The new ones are not saved."),
        Kind::MoreSheets => format!("{src} has new sheets: {names}. They are not saved."),
        Kind::OtherWay => format!("In {src}, some values of a column of {table}{step} only make sense when they are read the other way (the day and the month, or the decimal mark), so the rest can be wrong too."),
        Kind::Rows => format!("{src} has rows of a kind that it did not have the last time: {}.", kinds_of_rows(notice, language)),
        Kind::FilesGone => format!("The content of these files is not in {src} anymore, so their rows would go from the result: {names}."),
        Kind::NoFit => format!("In {src}, {now} rows do not fit a step of {table}{step}. The last time it was {before}."),
        Kind::OtherLook => {
            let what = match notice.details.first().map_or("", String::as_str) {
                "zerosGone" => "had zeros at the start, and now they have none",
                "zerosNew" => "had no zeros at the start, and now they have them",
                "noMark" => "had decimals, and now none has them",
                "dates" => "are dates that can all be read in two ways now (the day and the month)",
                "years" => "are dates, and their years are far from the years until now",
                "size" => "are numbers, and now they are at least ten times larger or smaller",
                "words" => "always were one of a few words, and now none of them comes again",
                "empty" => "were there in most rows, and now most rows have none",
                "lost" => "had numbers below zero, a time of day or letters with accents, and now none has that",
                "broken" => "have damaged letters now",
                _ => "are written in another way than until now",
            };
            format!("In {src}, the values of {columns} look different: until now they {what}.")
        }
        Kind::FewSaved => format!("Only {now} rows of {table} would be saved. The last time it was {before}."),
        Kind::Misfits => format!("{rows} rows of {table} have values that do not fit{step}."),
        Kind::Rule => format!("{rows} rows of {table} break a rule of the project{step}."),
        Kind::Key => format!("{rows} rows of {table} have no key, or the same key as another row."),
        Kind::NotUnique => format!("A step of {table}{step} looks in another table, and {rows} rows of that table have a repeated key."),
        Kind::Several => format!("In {table}{step}, {rows} rows have a value for the same cell."),
        Kind::Conflicts => format!("In {table}{step}, {rows} rows say different things about the same key."),
        Kind::NoPartner => format!("{rows} rows of {table} have a value in {columns} that is not in {other}."),
        Kind::FewPartners => format!("In {table}, {now} rows have a value in {columns} that is not in {other}. The last time it was {before}."),
        Kind::TooLarge => format!("A step of {table}{step} would make too many rows."),
        Kind::LongNumbers => format!("Some numbers of {columns} in {table} have more than 15 digits now. The database can only keep them exact as text, so a program that reads the database can notice it."),
        Kind::Structure => "The tables or the columns of the destination are not the ones of this project now. Saving makes them again, and the rows that only the destination has go away.".to_owned(),
        Kind::OtherValues => format!("In {table}, {rows} rows have other values in the files than in the database. Open the project in the app to choose."),
        Kind::BlankValues => format!("In {table}, {rows} rows have an empty cell in the files where the database has a value. Open the project in the app to choose."),
        Kind::Overwrites => format!("Somebody changed the database after the last time. Saving gives other values to {rows} rows of {table}."),
        Kind::RowsThere if has("loadedBefore") => format!("{src} gives other rows than the last time. {table} already has {now} of the {rows}, and the old ones stay there."),
        Kind::RowsThere => format!("{table} already has {now} of the {rows} rows of {src}. Nothing says if they are the same ones, or others with equal values."),
        Kind::NeedsKey => format!("A step of {table} puts rows of several files together. To add to the database, the project must say which columns name each row. Choose them in the app."),
        Kind::Others => {
            let stays = if names.is_empty() { String::new() } else { format!(" This stays, but does not work as before: {names}.") };
            let lost = if notice.lost.is_empty() { String::new() } else { format!(" This is removed: {}.", notice.lost.join(", ")) };
            format!("The new tables do not fit everything that other people made in the database.{stays}{lost}")
        }
        Kind::NameTaken => format!("This project needs the name {names} in the database, and other people already use it there for something else."),
        Kind::InTheWay => format!("The columns changed, so the tables must be made again. Other people made something that depends on them: {names}. Remove it there first, or choose another schema."),
        Kind::RowsInUse => format!("The table {names}, which this project did not make, needs rows that the files do not have anymore. Nothing was removed."),
        Kind::ZeroByte => format!("{columns} in {table} has a hidden character that Postgres cannot keep. Clean the hidden characters of this column in the app."),
        Kind::NotInExcel => format!("{table} cannot be a sheet of Excel. Open the project in the app to see why."),
        Kind::StrangeFile => format!("The folder of the destination has {names}, which this project did not make. The runner does not remove it. Choose another folder, or move it to another place."),
        Kind::Destination if has("changed") && has("othersStay") => "Somebody changed the destination after the last time. Saving makes the tables of this project again, without those changes. Everything else stays.".to_owned(),
        Kind::Destination if has("changed") => "Somebody changed the destination after the last time. Saving replaces those changes.".to_owned(),
        Kind::Destination => "The destination is already there, and this project did not make it. Saving replaces everything in it.".to_owned(),
    }
}

/// The sentence of a question in Spanish.
#[allow(
    clippy::too_many_lines,
    reason = "one sentence for each kind of question"
)]
fn question_es(notice: &Notice) -> String {
    let language = Language::Es;
    let src = place(notice, language);
    let table = notice.table.as_deref().unwrap_or("?");
    let other = notice.other.as_deref().unwrap_or("?");
    let columns = notice.columns.join(", ");
    let names = notice.names.join(", ");
    let rows = notice.rows.unwrap_or(0);
    let step = notice
        .step
        .map_or_else(String::new, |step| format!(" (paso {step})"));
    let (before, now) = (part(notice.before), part(notice.now));
    let has = |word: &str| notice.details.iter().any(|detail| detail == word);
    match notice.kind {
        Kind::Questions => format!("El proyecto tiene {rows} preguntas abiertas. Respóndelas en la aplicación y exporta la carpeta otra vez."),
        Kind::File => format!("{src} no se puede leer: {}.", detail(notice, language)),
        Kind::Server => format!("El servidor de {src} no dio sus tablas: {}.", detail(notice, language)),
        Kind::Letters if has("damaged") => format!("Algunas letras de {src} están dañadas, así que los nombres pueden estar mal."),
        Kind::Letters => format!("{src} usa otras letras que la última vez, así que los nombres con acentos pueden estar mal."),
        Kind::NoTable => format!("La tabla ya no está en {src}."),
        Kind::Unclear => format!("{src} tiene más de una tabla que puede ser la de este proyecto. Abre el proyecto en la aplicación para elegir una."),
        Kind::NoColumns => format!("Estas columnas ya no están en {src}: {columns}."),
        Kind::SameColumn => format!("La columna {columns} no está en {src}. La columna {other} tiene el mismo tipo de valores. ¿Es la misma columna?"),
        Kind::NewColumns => format!("Estas columnas son nuevas en {src}: {columns}. Un paso convierte {other} y otras parecidas en filas. ¿Las nuevas van con ellas?"),
        Kind::FewRows => format!("{src} solo tiene {now} filas. La última vez tenía {before}."),
        Kind::RowsOutside => format!("{src} tiene {now} filas fuera de sus tablas, y la última vez tenía {before}. No se guardan."),
        Kind::MoreTables => format!("{src} tiene {now} tablas, y la última vez tenía {before}. Las nuevas no se guardan."),
        Kind::MoreSheets => format!("{src} tiene hojas nuevas: {names}. No se guardan."),
        Kind::OtherWay => format!("En {src}, algunos valores de una columna de {table}{step} solo tienen sentido si se leen al revés (el día y el mes, o la marca decimal), así que el resto también puede estar mal."),
        Kind::Rows => format!("{src} tiene filas de un tipo que no tenía la última vez: {}.", kinds_of_rows(notice, language)),
        Kind::FilesGone => format!("El contenido de estos archivos ya no está en {src}, así que sus filas saldrían del resultado: {names}."),
        Kind::NoFit => format!("En {src}, {now} filas no encajan con un paso de {table}{step}. La última vez fueron {before}."),
        Kind::OtherLook => {
            let what = match notice.details.first().map_or("", String::as_str) {
                "zerosGone" => "tenían ceros al inicio, y ahora no tienen",
                "zerosNew" => "no tenían ceros al inicio, y ahora los tienen",
                "noMark" => "tenían decimales, y ahora ninguno los tiene",
                "dates" => "son fechas que ahora se pueden leer todas de dos maneras (el día y el mes)",
                "years" => "son fechas, y sus años están lejos de los años de antes",
                "size" => "son números, y ahora son al menos diez veces más grandes o más pequeños",
                "words" => "siempre eran una de pocas palabras, y ahora ninguna de ellas aparece",
                "empty" => "estaban en casi todas las filas, y ahora casi ninguna fila tiene uno",
                "lost" => "tenían números menores que cero, una hora del día o letras con acento, y ahora ninguno lo tiene",
                "broken" => "tienen ahora letras dañadas",
                _ => "están escritos de otra manera que antes",
            };
            format!("En {src}, los valores de {columns} se ven distintos: hasta ahora {what}.")
        }
        Kind::FewSaved => format!("Solo se guardarían {now} filas de {table}. La última vez fueron {before}."),
        Kind::Misfits => format!("{rows} filas de {table} tienen valores que no encajan{step}."),
        Kind::Rule => format!("{rows} filas de {table} rompen una regla del proyecto{step}."),
        Kind::Key => format!("{rows} filas de {table} no tienen clave, o tienen la misma clave que otra fila."),
        Kind::NotUnique => format!("Un paso de {table}{step} busca en otra tabla, y {rows} filas de esa tabla tienen una clave repetida."),
        Kind::Several => format!("En {table}{step}, {rows} filas tienen un valor para la misma celda."),
        Kind::Conflicts => format!("En {table}{step}, {rows} filas dicen cosas distintas sobre la misma clave."),
        Kind::NoPartner => format!("{rows} filas de {table} tienen en {columns} un valor que no está en {other}."),
        Kind::FewPartners => format!("En {table}, {now} filas tienen en {columns} un valor que no está en {other}. La última vez fueron {before}."),
        Kind::TooLarge => format!("Un paso de {table}{step} haría demasiadas filas."),
        Kind::LongNumbers => format!("Algunos números de {columns} en {table} tienen ahora más de 15 dígitos. La base de datos solo puede guardarlos exactos como texto, así que un programa que lee la base de datos puede notarlo."),
        Kind::Structure => "Las tablas o las columnas del destino ya no son las de este proyecto. Guardar las hace otra vez, y las filas que solo tiene el destino se pierden.".to_owned(),
        Kind::OtherValues => format!("En {table}, {rows} filas tienen otros valores en los archivos que en la base de datos. Abre el proyecto en la aplicación para elegir."),
        Kind::BlankValues => format!("En {table}, {rows} filas tienen una celda vacía en los archivos donde la base de datos tiene un valor. Abre el proyecto en la aplicación para elegir."),
        Kind::Overwrites => format!("Alguien cambió la base de datos después de la última vez. Guardar da otros valores a {rows} filas de {table}."),
        Kind::RowsThere if has("loadedBefore") => format!("{src} da otras filas que la última vez. {table} ya tiene {now} de las {rows}, y las anteriores se quedan ahí."),
        Kind::RowsThere => format!("{table} ya tiene {now} de las {rows} filas de {src}. Nada dice si son las mismas, u otras con valores iguales."),
        Kind::NeedsKey => format!("Un paso de {table} junta filas de varios archivos. Para agregar a la base de datos, el proyecto debe decir qué columnas nombran cada fila. Elígelas en la aplicación."),
        Kind::Others => {
            let stays = if names.is_empty() { String::new() } else { format!(" Esto se queda, pero no funciona como antes: {names}.") };
            let lost = if notice.lost.is_empty() { String::new() } else { format!(" Esto se quita: {}.", notice.lost.join(", ")) };
            format!("Las tablas nuevas no encajan con todo lo que otras personas hicieron en la base de datos.{stays}{lost}")
        }
        Kind::NameTaken => format!("Este proyecto necesita el nombre {names} en la base de datos, y otras personas ya lo usan ahí para otra cosa."),
        Kind::InTheWay => format!("Las columnas cambiaron, así que las tablas se deben hacer otra vez. Otras personas hicieron algo que depende de ellas: {names}. Quítalo ahí primero, o elige otro esquema."),
        Kind::RowsInUse => format!("La tabla {names}, que este proyecto no hizo, necesita filas que los archivos ya no tienen. No se quitó nada."),
        Kind::ZeroByte => format!("{columns} en {table} tiene un carácter oculto que Postgres no puede guardar. Limpia los caracteres ocultos de esta columna en la aplicación."),
        Kind::NotInExcel => format!("{table} no puede ser una hoja de Excel. Abre el proyecto en la aplicación para ver por qué."),
        Kind::StrangeFile => format!("La carpeta del destino tiene {names}, que este proyecto no hizo. El programa no lo quita. Elige otra carpeta, o muévelo a otro lugar."),
        Kind::Destination if has("changed") && has("othersStay") => "Alguien cambió el destino después de la última vez. Guardar hace otra vez las tablas de este proyecto, sin esos cambios. Todo lo demás se queda.".to_owned(),
        Kind::Destination if has("changed") => "Alguien cambió el destino después de la última vez. Guardar reemplaza esos cambios.".to_owned(),
        Kind::Destination => "El destino ya existe, y este proyecto no lo hizo. Guardar reemplaza todo lo que tiene.".to_owned(),
    }
}

/// The sentence of a question.
#[must_use]
pub fn question(notice: &Notice, language: Language) -> String {
    match language {
        Language::En => question_en(notice),
        Language::Es => question_es(notice),
    }
}

/// What an answer does for a question.
#[must_use]
pub const fn answer(
    kind: Kind,
    in_folder: bool,
    answer: Answer,
    language: Language,
) -> &'static str {
    let es = matches!(language, Language::Es);
    match (answer, kind) {
        (Answer::Accept, Kind::Destination | Kind::Structure) if es => "Reemplazarlo",
        (Answer::Accept, Kind::Destination | Kind::Structure) => "Replace it",
        (Answer::Accept, Kind::RowsThere) if es => "Agregar todas las filas",
        (Answer::Accept, Kind::RowsThere) => "Add all rows",
        (Answer::Accept, Kind::NoColumns) if es => "Seguir sin estas columnas",
        (Answer::Accept, Kind::NoColumns) => "Go on without these columns",
        (Answer::Accept, Kind::FewRows) if es => {
            "Guardar de todos modos, solo para este contenido. Las filas que el archivo no tiene pueden salir \
             de la base de datos"
        }
        (Answer::Accept, Kind::FewRows) => {
            "Save anyway, only for this content. Rows that the file does not have can leave the database"
        }
        (Answer::Accept, _) if es => "Guardar de todos modos, solo para este contenido",
        (Answer::Accept, _) => "Save anyway, only for this content",
        (Answer::Without, Kind::RowsThere) if !in_folder && es => {
            "Agregar solo las filas que no están"
        }
        (Answer::Without, Kind::RowsThere) if !in_folder => "Add only the rows that are not there",
        (Answer::Without, _) if es => "Seguir sin este archivo",
        (Answer::Without, _) => "Go on without this file",
        (Answer::Yes, Kind::SameColumn) if es => "Sí, es la misma columna, siempre",
        (Answer::Yes, Kind::SameColumn) => "Yes, it is the same column, always",
        (Answer::Yes, Kind::NewColumns) if es => "Sí, convertirlas también en filas",
        (Answer::Yes, Kind::NewColumns) => "Yes, turn them into rows too",
        (Answer::Yes, Kind::NoFit) if es => "Leer también estos valores desde ahora",
        (Answer::Yes, Kind::NoFit) => "Read these values too from now on",
        (Answer::Yes, _) if es => "Leer la columna al revés desde ahora",
        (Answer::Yes, _) => "Read the column the other way from now on",
        (Answer::No, Kind::NewColumns) if es => "No, no leerlas nunca",
        (Answer::No, Kind::NewColumns) => "No, never read them",
        (Answer::No, _) if es => "No, seguir sin la columna",
        (Answer::No, _) => "No, go on without the column",
    }
}

/// The rows that a table set aside, after its count.
#[must_use]
pub fn set_aside(count: u64, language: Language) -> String {
    match language {
        Language::En => format!("{count} set aside"),
        Language::Es => format!("{count} apartadas"),
    }
}
