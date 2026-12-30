//! The page of instructions of a pipeline folder, and its start files.
//!
//! The page is one file without scripts and without anything from a network. Names of the project are text of a
//! person, so they are escaped.

use ds_recipe::copies::Language;
use std::fmt::Write as _;

/// The name of the page in a language.
#[must_use]
pub const fn page_name(language: Language) -> &'static str {
    match language {
        Language::En => "README.html",
        Language::Es => "LEEME.html",
    }
}

/// The start file for Linux.
pub const RUN_SH: &str = "run.sh";
/// The start file for Windows.
pub const RUN_CMD: &str = "run.cmd";

/// The name of the program in a pipeline folder on this system.
pub const PROGRAM: &str = if cfg!(windows) {
    "datasmith.exe"
} else {
    "datasmith"
};

/// Starts a run from any folder, and gives its exit code to the one who started it.
pub const RUN_SH_TEXT: &str = "#!/bin/sh\n\
# Starts one run of this pipeline folder. The exit code says how it ended:\n\
# 0 saved or nothing new, 1 a failure, 2 a person must decide, 3 a rule stopped it.\n\
cd \"$(dirname \"$0\")\" || exit 1\n\
exec ./datasmith run \"$@\"\n";

/// The same for Windows.
pub const RUN_CMD_TEXT: &str = "@echo off\r\n\
rem Starts one run of this pipeline folder. The exit code says how it ended:\r\n\
rem 0 saved or nothing new, 1 a failure, 2 a person must decide, 3 a rule stopped it.\r\n\
cd /d \"%~dp0\"\r\n\
datasmith.exe run %*\r\n\
exit /b %ERRORLEVEL%\r\n";

/// The file that builds a container image with the program of the folder. A folder made on Linux has it.
pub const CONTAINER: &str = "Containerfile";

/// An image with the program and nothing else of the folder: no shell, no package manager, and a user that is not
/// root. The folder with its settings, secrets and state is given at the start, so the image has no data.
pub const CONTAINER_TEXT: &str = "# An image with the program of this pipeline folder, without a shell and without root.\n\
# The image has no data, no settings and no secret: give the folder when you start it.\n\
#\n\
#   podman build -t datasmith-run .\n\
#   podman run --rm --userns=keep-id:uid=65532,gid=65532 -v \"$PWD\":/pipeline datasmith-run\n\
#\n\
# The last word is the command: run (the usual one), check, answer, watch or serve.\n\
# Every path of settings.toml must be a place that the container sees.\n\
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd\n\
COPY --chmod=0555 datasmith /datasmith\n\
USER 65532:65532\n\
WORKDIR /pipeline\n\
ENTRYPOINT [\"/datasmith\", \"--folder\", \"/pipeline\"]\n\
CMD [\"run\"]\n";

/// A secret that the folder needs before it can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secret {
    /// The name of the source, the destination or the copy, as the person wrote it.
    pub of: String,
    /// The file of the folder that has it, as the settings name it.
    pub file: String,
    /// True for the key of a protected copy, false for a password.
    pub is_key: bool,
}

/// What the page says about one folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// The name of the project.
    pub project: String,
    /// The secrets that the settings name.
    pub secrets: Vec<Secret>,
    /// The files of the schedule that the folder has.
    pub schedule: Option<Schedule>,
}

/// The files of a schedule in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// The name of the schedule in the system. The files for systemd have it.
    pub name: String,
    /// True when the files are for Windows.
    pub is_windows: bool,
    /// True when the schedule waits for new files, and false when it starts at fixed moments.
    pub is_watch: bool,
}

/// The place of the name of a schedule in a sentence of [`Timed`].
const NAME: &str = "{name}";

/// What the page says about a schedule. The paragraphs are as in a [`Part`], with [`NAME`] for the name.
struct Timed {
    title: &'static str,
    app: &'static str,
    systemd: &'static [&'static str],
    windows: &'static [&'static str],
    watch_systemd: &'static [&'static str],
    watch_windows: &'static [&'static str],
    moved: &'static str,
}

const TIMED_EN: Timed = Timed {
    title: "At fixed moments, or when a new file arrives",
    app: "The app can start this folder at fixed moments, or each time a new file arrives: open the project, go \
          to the screen Run and choose. The app installs the schedule for your user, shows it, and removes it \
          completely.",
    systemd: &[
        "To do it by hand, the folder <code>schedule</code> has the files, with the paths of this folder and the \
         moment that the app had. With systemd, a run that the computer missed starts later, one time:",
        "$ mkdir -p ~/.config/systemd/user\n\
         cp schedule/{name}.service schedule/{name}.timer ~/.config/systemd/user/\n\
         systemctl --user daemon-reload\n\
         systemctl --user enable --now {name}.timer",
        "To remove it:",
        "$ systemctl --user disable --now {name}.timer\n\
         rm ~/.config/systemd/user/{name}.service ~/.config/systemd/user/{name}.timer\n\
         systemctl --user daemon-reload",
        "These timers work while your user is logged in. An administrator can let them work always, with \
         <code>loginctl enable-linger</code> and your user name.",
        "Without systemd, write <code>crontab -e</code> and add the line of <code>schedule/cron.txt</code>. Cron \
         does not start a run that the computer missed.",
        "A run of a schedule shows a notification when it needs you, on a desktop that has the program \
         <code>notify-send</code>. The notification says only that a run stopped, and never a value of your data.",
    ],
    windows: &[
        "To do it by hand, <code>schedule\\task.xml</code> is a task for the Task Scheduler, with the paths of \
         this folder and the moment that the app had. A run that the computer missed starts later, one time. In \
         a terminal in this folder:",
        "$ schtasks /Create /TN {name} /XML schedule\\task.xml",
        "To remove it:",
        "$ schtasks /Delete /TN {name} /F",
        "The task works while your user is logged on. A run of a schedule shows a notification of Windows when \
         it needs you. The notification says only that a run stopped, and never a value of your data.",
    ],
    watch_systemd: &[
        "To do it by hand, the folder <code>schedule</code> has the files, with the paths of this folder. The \
         service waits for new files of your sources, and runs when a file is complete. It never moves or \
         deletes your files:",
        "$ mkdir -p ~/.config/systemd/user\n\
         cp schedule/{name}.service ~/.config/systemd/user/\n\
         systemctl --user daemon-reload\n\
         systemctl --user enable --now {name}.service",
        "To remove it:",
        "$ systemctl --user disable --now {name}.service\n\
         rm ~/.config/systemd/user/{name}.service\n\
         systemctl --user daemon-reload",
        "The service works while your user is logged in. An administrator can let it work always, with \
         <code>loginctl enable-linger</code> and your user name.",
        "Without systemd, write <code>crontab -e</code> and add the line of <code>schedule/cron.txt</code>. It \
         starts to wait when the computer starts.",
        "A run shows a notification when it needs you, on a desktop that has the program \
         <code>notify-send</code>. The notification says only that a run stopped, and never a value of your data.",
    ],
    watch_windows: &[
        "To do it by hand, <code>schedule\\task.xml</code> is a task for the Task Scheduler, with the paths of \
         this folder. It waits for new files of your sources, and runs when a file is complete. It never moves \
         or deletes your files. Windows looks every five minutes whether it still waits, and starts it again \
         when it does not. In a terminal in this folder:",
        "$ schtasks /Create /TN {name} /XML schedule\\task.xml\n\
         schtasks /Run /TN {name}",
        "To remove it:",
        "$ schtasks /End /TN {name}\n\
         schtasks /Delete /TN {name} /F",
        "The task works while your user is logged on. A run shows a notification of Windows when it needs you. \
         The notification says only that a run stopped, and never a value of your data.",
    ],
    moved: "When this folder moves, the paths in these files are old. Create the folder again from the app, or \
            correct the paths, and install the schedule again.",
};

const TIMED_ES: Timed = Timed {
    title: "En momentos fijos, o cuando llega un archivo nuevo",
    app: "La aplicación puede iniciar esta carpeta en momentos fijos, o cada vez que llega un archivo nuevo: abre \
          el proyecto, ve a la pantalla Ejecutar y elige. La aplicación instala el horario para tu usuario, lo \
          muestra y lo quita por completo.",
    systemd: &[
        "Para hacerlo a mano, la carpeta <code>schedule</code> tiene los archivos, con las rutas de esta carpeta \
         y el momento que la aplicación tenía. Con systemd, una ejecución que la computadora no pudo hacer \
         empieza después, una vez:",
        "$ mkdir -p ~/.config/systemd/user\n\
         cp schedule/{name}.service schedule/{name}.timer ~/.config/systemd/user/\n\
         systemctl --user daemon-reload\n\
         systemctl --user enable --now {name}.timer",
        "Para quitarlo:",
        "$ systemctl --user disable --now {name}.timer\n\
         rm ~/.config/systemd/user/{name}.service ~/.config/systemd/user/{name}.timer\n\
         systemctl --user daemon-reload",
        "Estos temporizadores trabajan mientras tu usuario tiene una sesión abierta. Un administrador puede \
         dejarlos trabajar siempre, con <code>loginctl enable-linger</code> y tu nombre de usuario.",
        "Sin systemd, escribe <code>crontab -e</code> y agrega la línea de <code>schedule/cron.txt</code>. Cron no \
         inicia una ejecución que la computadora no pudo hacer.",
        "Una ejecución de un horario muestra una notificación cuando te necesita, en un escritorio que tiene el \
         programa <code>notify-send</code>. La notificación solo dice que una ejecución se detuvo, y nunca un \
         valor de tus datos.",
    ],
    windows: &[
        "Para hacerlo a mano, <code>schedule\\task.xml</code> es una tarea para el Programador de tareas, con las \
         rutas de esta carpeta y el momento que la aplicación tenía. Una ejecución que la computadora no pudo \
         hacer empieza después, una vez. En una terminal en esta carpeta:",
        "$ schtasks /Create /TN {name} /XML schedule\\task.xml",
        "Para quitarla:",
        "$ schtasks /Delete /TN {name} /F",
        "La tarea trabaja mientras tu usuario tiene una sesión abierta. Una ejecución de un horario muestra una \
         notificación de Windows cuando te necesita. La notificación solo dice que una ejecución se detuvo, y \
         nunca un valor de tus datos.",
    ],
    watch_systemd: &[
        "Para hacerlo a mano, la carpeta <code>schedule</code> tiene los archivos, con las rutas de esta \
         carpeta. El servicio espera archivos nuevos de tus fuentes y ejecuta cuando un archivo está completo. \
         Nunca mueve ni borra tus archivos:",
        "$ mkdir -p ~/.config/systemd/user\n\
         cp schedule/{name}.service ~/.config/systemd/user/\n\
         systemctl --user daemon-reload\n\
         systemctl --user enable --now {name}.service",
        "Para quitarlo:",
        "$ systemctl --user disable --now {name}.service\n\
         rm ~/.config/systemd/user/{name}.service\n\
         systemctl --user daemon-reload",
        "El servicio trabaja mientras tu usuario tiene una sesión abierta. Un administrador puede dejarlo \
         trabajar siempre, con <code>loginctl enable-linger</code> y tu nombre de usuario.",
        "Sin systemd, escribe <code>crontab -e</code> y agrega la línea de <code>schedule/cron.txt</code>. \
         Empieza a esperar cuando la computadora inicia.",
        "Una ejecución muestra una notificación cuando te necesita, en un escritorio que tiene el programa \
         <code>notify-send</code>. La notificación solo dice que una ejecución se detuvo, y nunca un valor de \
         tus datos.",
    ],
    watch_windows: &[
        "Para hacerlo a mano, <code>schedule\\task.xml</code> es una tarea para el Programador de tareas, con las \
         rutas de esta carpeta. Espera archivos nuevos de tus fuentes y ejecuta cuando un archivo está completo. \
         Nunca mueve ni borra tus archivos. Windows revisa cada cinco minutos si todavía espera, y la inicia otra \
         vez cuando no. En una terminal en esta carpeta:",
        "$ schtasks /Create /TN {name} /XML schedule\\task.xml\n\
         schtasks /Run /TN {name}",
        "Para quitarla:",
        "$ schtasks /End /TN {name}\n\
         schtasks /Delete /TN {name} /F",
        "La tarea trabaja mientras tu usuario tiene una sesión abierta. Una ejecución muestra una notificación \
         de Windows cuando te necesita. La notificación solo dice que una ejecución se detuvo, y nunca un valor \
         de tus datos.",
    ],
    moved: "Cuando esta carpeta se mueve, las rutas de estos archivos son viejas. Crea la carpeta otra vez desde \
            la aplicación, o corrige las rutas, e instala el horario de nuevo.",
};

/// Writes one paragraph of a part: a command, a table or a sentence.
fn paragraph(page: &mut String, text: &str) {
    let _ = match text.strip_prefix("$ ") {
        Some(command) => writeln!(page, "<pre>{command}</pre>"),
        None if text.starts_with("<table>") => writeln!(page, "{text}"),
        None => writeln!(page, "<p>{text}</p>"),
    };
}

/// Writes the part about the schedule.
fn timed(page: &mut String, words: &Timed, schedule: &Schedule) {
    let name = escaped(&schedule.name);
    let _ = writeln!(page, "<h2>{}</h2>", words.title);
    paragraph(page, words.app);
    let by_hand = match (schedule.is_windows, schedule.is_watch) {
        (true, false) => words.windows,
        (false, false) => words.systemd,
        (true, true) => words.watch_windows,
        (false, true) => words.watch_systemd,
    };
    for text in by_hand {
        paragraph(page, &text.replace(NAME, &name));
    }
    paragraph(page, words.moved);
}

/// Writes a text of a person into a page.
fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#39;"),
            letter if letter.is_control() => safe.push(' '),
            letter => safe.push(letter),
        }
    }
    safe
}

const STYLE: &str = "body{font:16px/1.55 system-ui,sans-serif;max-width:46rem;margin:2rem auto;padding:0 1rem;\
color:CanvasText;background:Canvas;color-scheme:light dark}\
h1{font-size:1.5rem}h2{font-size:1.15rem;margin-top:2rem}\
code,pre{font:0.92em ui-monospace,monospace}\
pre{padding:.7rem .9rem;border:1px solid GrayText;border-radius:6px;overflow-x:auto}\
table{border-collapse:collapse}td,th{text-align:left;padding:.3rem .9rem .3rem 0;vertical-align:top}\
th{font-weight:600}";

/// One part of the page: a title and its paragraphs. A paragraph that starts with `$ ` is a command.
type Part = (&'static str, &'static [&'static str]);

const EN: &[Part] = &[
    (
        "Start a run",
        &[
            "On Linux, open a terminal in this folder and write:",
            "$ ./run.sh",
            "On Windows, open this folder, write <code>cmd</code> in the address bar, press Enter, and write:",
            "$ run.cmd",
            "On Windows, write <code>datasmith</code> in place of <code>./datasmith</code> in the other commands \
             of this page.",
            "A run reads the files that <code>settings.toml</code> names. It never changes, moves or deletes \
             them. First it checks that every place, password and key of the settings is there. When one is \
             missing or not right, no part starts. Then it works on the database, and after it on each \
             protected copy. Each of them changes only when all its checks passed.",
            "Beside the database, a run writes a dictionary that describes its tables. Beside a protected copy, \
             it writes the dictionary and the report of the copy.",
        ],
    ),
    (
        "Look first, without any change",
        &[
            "$ ./datasmith check",
            "A check reads the files and says what a run would do. It writes nothing in the database. Some \
             questions appear only in a run, because only the writing finds them, for example rows that somebody \
             changed in the database by hand.",
        ],
    ),
    (
        "How a run ends",
        &[
            "<table><tr><th>Code</th><th>What it means</th></tr>\
             <tr><td>0</td><td>The run saved, or nothing was new.</td></tr>\
             <tr><td>1</td><td>Something failed: a disk, a server, a mistake in <code>settings.toml</code>, or \
             another run that uses this folder at the same moment.</td></tr>\
             <tr><td>2</td><td>A person must decide or correct something. A file changed its shape, a file, a \
             folder, a password or a key is missing or not right, or the database is different.</td></tr>\
             <tr><td>3</td><td>A rule stopped the run: values that do not fit, a key that repeats, or a protected \
             copy that would tell more than the accepted limit.</td></tr></table>",
            "The lines of a run name each part and say how it ended. The database is the part with the name \
             <q>Destination</q>. The part that stopped did not change, and its last good result is still there. \
             A part before it that says <q>saved</q> is saved: for example, the database can be new while a rule \
             stopped a protected copy.",
            "Add <code>--json</code> to any command to get the same result for another program.",
        ],
    ),
    (
        "When a person must decide",
        &[
            "A run that has a question writes it, without any value of your data, and stops. Read it again with:",
            "$ ./datasmith answer",
            "The question can have a list of answers. When one of them is right, write its word after the \
             command, for example <code>./datasmith answer yes</code>. Then start the run again.",
            "When no answer is right, do not answer. A file that is too short, or that is not there, is a mistake \
             that you correct: put the right file in its place and start the run again. An answer that no run \
             needed is forgotten when a run ends well.",
            "When the question has no list of answers, or you need another choice, open the project in the app, \
             read the new file there, decide, and make this folder again from the screen Run. The settings, the \
             state and the answers of this folder stay.",
            "When a run stopped and no question is open, the last lines of the run say what is missing or not \
             right, for example a key or a folder.",
        ],
    ),
    (
        "Where things are",
        &[
            "<code>settings.toml</code> names every file, folder and server. Change it with a text editor when \
             something moves. A path that does not start at the root starts at this folder.",
            "Passwords and keys are never in <code>settings.toml</code>. Each one is in its own small file, or in \
             a variable of the environment (<code>password_env</code>, <code>key_env</code>). On Linux, only your \
             user must be able to read such a file:",
            "$ chmod 600 secrets/*",
        ],
    ),
    (
        "On another computer",
        &[
            "Copy the complete folder, with <code>secrets</code> and <code>state</code>. Then correct every path \
             in <code>settings.toml</code>: each source, the database and each protected copy has its own. A path \
             that you do not correct still names the old place. The folders where the database and the copies go \
             must be there, because a run does not create folders. The first run in the new places writes the \
             complete database and the complete copies there.",
            "The program <code>datasmith</code> of this folder works on one system only: the one of the app that \
             made the folder. The folder needs no app, no account and no network, except the servers that \
             <code>settings.toml</code> names.",
            "The folder <code>state</code> remembers which files were loaded. Without it, the first run reads \
             every file again.",
        ],
    ),
    (
        "In a container",
        &[
            "A folder that was made on Linux has a <code>Containerfile</code>. It builds an image with the program \
             only: no shell, and a user that is not root. The image has no data, no settings and no secret. You \
             give it this folder at each start:",
            "$ podman build -t datasmith-run .",
            "$ podman run --rm --userns=keep-id:uid=65532,gid=65532 -v \"$PWD\":/pipeline datasmith-run",
            "The container sees only what you give it. Every path of <code>settings.toml</code> must be inside \
             this folder, or inside another folder that you add with <code>-v</code>. The exit code is the one of \
             the run. For another command, write it at the end, for example <code>check</code>.",
        ],
    ),
    (
        "For other programs",
        &[
            "A program on this computer can read the tables and start a run through a local API. First make a \
             token. It is shown one time, and the folder keeps only its hash:",
            "$ ./datasmith token read",
            "$ ./datasmith serve",
            "The program sends the token with each request:",
            "$ curl -H \"Authorization: Bearer ds_...\" 127.0.0.1:8737/tables",
            "<code>/openapi.json</code> describes every address. Data can only be read: no address takes SQL, a \
             path or a recipe. A token made with <code>token run</code> can also start a run, and send a new file \
             into the folder of a source. <code>token remove</code> removes all tokens.",
            "The API serves one thing: the database, or one protected copy. When the project has protected \
             copies, say which one in <code>settings.toml</code>. The same part can change the port and the \
             largest file that a program can send, in megabytes:",
            "$ [api]\nserves = \"original\"\nport = 8737\nupload_mb = 100",
            "Only programs of this computer can ask. For other computers, write <code>listen</code> with an \
             address of this computer and <code>hosts</code> with the names that they use. The API has no TLS, \
             so put a proxy with TLS in front of it. Everybody who has a token can read everything that is \
             served.",
        ],
    ),
    (
        "The files of this folder",
        &["<table>\
             <tr><td><code>datasmith</code></td><td>The program</td></tr>\
             <tr><td><code>Containerfile</code></td><td>Builds a container image with the program</td></tr>\
             <tr><td><code>run.sh</code>, <code>run.cmd</code></td><td>Start a run</td></tr>\
             <tr><td><code>settings.toml</code></td><td>Where things are. Yours to change.</td></tr>\
             <tr><td><code>recipe.datasmith.json</code>, <code>private.json</code>, <code>pipeline.json</code></td>\
             <td>The project. The app writes them. <code>private.json</code> can have values of your data, so \
             share it only with people who can see the data.</td></tr>\
             <tr><td><code>secrets</code></td><td>Passwords and keys. Never share them.</td></tr>\
             <tr><td><code>schedule</code></td><td>The files of a schedule, for this computer</td></tr>\
             <tr><td><code>state</code></td><td>What the runs learned, their records, and an open question</td></tr>\
             </table>"],
    ),
];

const ES: &[Part] = &[
    (
        "Iniciar una ejecución",
        &[
            "En Linux, abre una terminal en esta carpeta y escribe:",
            "$ ./run.sh",
            "En Windows, abre esta carpeta, escribe <code>cmd</code> en la barra de direcciones, presiona Enter y \
             escribe:",
            "$ run.cmd",
            "En Windows, escribe <code>datasmith</code> en lugar de <code>./datasmith</code> en los otros comandos \
             de esta página.",
            "Una ejecución lee los archivos que <code>settings.toml</code> nombra. Nunca los cambia, mueve ni \
             borra. Primero revisa que cada lugar, contraseña y clave de la configuración esté ahí. Cuando algo \
             falta o no es correcto, ninguna parte empieza. Después trabaja en la base de datos, y luego en cada \
             copia protegida. Cada una cambia solo cuando todas sus revisiones pasaron.",
            "Junto a la base de datos, una ejecución escribe un diccionario que describe sus tablas. Junto a una \
             copia protegida, escribe el diccionario y el informe de la copia.",
        ],
    ),
    (
        "Revisar primero, sin ningún cambio",
        &[
            "$ ./datasmith check",
            "Una revisión lee los archivos y dice qué haría una ejecución. No escribe nada en la base de datos. \
             Algunas preguntas aparecen solo en una ejecución, porque solo la escritura las encuentra, por ejemplo \
             filas que alguien cambió a mano en la base de datos.",
        ],
    ),
    (
        "Cómo termina una ejecución",
        &[
            "<table><tr><th>Código</th><th>Qué significa</th></tr>\
             <tr><td>0</td><td>La ejecución guardó, o no había nada nuevo.</td></tr>\
             <tr><td>1</td><td>Algo falló: un disco, un servidor, un error en <code>settings.toml</code>, u otra \
             ejecución que usa esta carpeta en el mismo momento.</td></tr>\
             <tr><td>2</td><td>Una persona debe decidir o corregir algo. Un archivo cambió de forma, un archivo, \
             una carpeta, una contraseña o una clave falta o no es correcto, o la base de datos es \
             diferente.</td></tr>\
             <tr><td>3</td><td>Una regla detuvo la ejecución: valores que no encajan, una clave que se repite, o \
             una copia protegida que diría más que el límite aceptado.</td></tr></table>",
            "Las líneas de una ejecución nombran cada parte y dicen cómo terminó. La base de datos es la parte \
             con el nombre <q>Destino</q>. La parte que se detuvo no cambió, y su último resultado bueno sigue \
             ahí. Una parte anterior que dice <q>guardado</q> está guardada: por ejemplo, la base de datos puede \
             ser nueva mientras una regla detuvo una copia protegida.",
            "Agrega <code>--json</code> a cualquier comando para obtener el mismo resultado para otro programa.",
        ],
    ),
    (
        "Cuando una persona debe decidir",
        &[
            "Una ejecución que tiene una pregunta la escribe, sin ningún valor de tus datos, y se detiene. Léela \
             otra vez con:",
            "$ ./datasmith answer",
            "La pregunta puede tener una lista de respuestas. Cuando una de ellas es correcta, escribe su palabra \
             después del comando, por ejemplo <code>./datasmith answer yes</code>. Después inicia la ejecución \
             otra vez.",
            "Cuando ninguna respuesta es correcta, no respondas. Un archivo demasiado corto, o que no está, es un \
             error que tú corriges: pon el archivo correcto en su lugar e inicia la ejecución otra vez. Una \
             respuesta que ninguna ejecución necesitó se olvida cuando una ejecución termina bien.",
            "Cuando la pregunta no tiene lista de respuestas, o necesitas otra opción, abre el proyecto en la \
             aplicación, lee ahí el archivo nuevo, decide, y crea esta carpeta otra vez desde la pantalla \
             Ejecutar. La configuración, el estado y las respuestas de esta carpeta se conservan.",
            "Cuando una ejecución se detuvo y no hay ninguna pregunta abierta, las últimas líneas de la ejecución \
             dicen qué falta o qué no es correcto, por ejemplo una clave o una carpeta.",
        ],
    ),
    (
        "Dónde están las cosas",
        &[
            "<code>settings.toml</code> nombra cada archivo, carpeta y servidor. Cámbialo con un editor de texto \
             cuando algo se mueva. Una ruta que no empieza en la raíz empieza en esta carpeta.",
            "Las contraseñas y las claves nunca están en <code>settings.toml</code>. Cada una está en su propio \
             archivo pequeño, o en una variable de entorno (<code>password_env</code>, <code>key_env</code>). En \
             Linux, solo tu usuario debe poder leer un archivo así:",
            "$ chmod 600 secrets/*",
        ],
    ),
    (
        "En otra computadora",
        &[
            "Copia la carpeta completa, con <code>secrets</code> y <code>state</code>. Después corrige cada ruta \
             en <code>settings.toml</code>: cada fuente, la base de datos y cada copia protegida tiene la suya. \
             Una ruta que no corriges sigue nombrando el lugar anterior. Las carpetas donde van la base de datos \
             y las copias deben existir, porque una ejecución no crea carpetas. La primera ejecución en los \
             lugares nuevos escribe ahí la base de datos completa y las copias completas.",
            "El programa <code>datasmith</code> de esta carpeta funciona en un solo sistema: el de la aplicación \
             que creó la carpeta. La carpeta no necesita la aplicación, una cuenta ni una red, excepto los \
             servidores que <code>settings.toml</code> nombra.",
            "La carpeta <code>state</code> recuerda qué archivos se cargaron. Sin ella, la primera ejecución lee \
             todos los archivos otra vez.",
        ],
    ),
    (
        "En un contenedor",
        &[
            "Una carpeta creada en Linux tiene un <code>Containerfile</code>. Construye una imagen solo con el \
             programa: sin shell, y con un usuario que no es root. La imagen no tiene datos, ni ajustes, ni \
             secretos. Le das esta carpeta en cada inicio:",
            "$ podman build -t datasmith-run .",
            "$ podman run --rm --userns=keep-id:uid=65532,gid=65532 -v \"$PWD\":/pipeline datasmith-run",
            "El contenedor solo ve lo que le das. Cada ruta de <code>settings.toml</code> debe estar dentro de \
             esta carpeta, o dentro de otra carpeta que agregues con <code>-v</code>. El código de salida es el \
             de la ejecución. Para otro comando, escríbelo al final, por ejemplo <code>check</code>.",
        ],
    ),
    (
        "Para otros programas",
        &[
            "Un programa de esta computadora puede leer las tablas e iniciar una ejecución con una API local. \
             Primero crea un token. Se muestra una sola vez, y la carpeta solo guarda su hash:",
            "$ ./datasmith token read",
            "$ ./datasmith serve",
            "El programa envía el token con cada solicitud:",
            "$ curl -H \"Authorization: Bearer ds_...\" 127.0.0.1:8737/tables",
            "<code>/openapi.json</code> describe cada dirección. Los datos solo se pueden leer: ninguna dirección \
             acepta SQL, una ruta o una receta. Un token creado con <code>token run</code> también puede iniciar \
             una ejecución, y enviar un archivo nuevo a la carpeta de una fuente. <code>token remove</code> \
             elimina todos los tokens.",
            "La API sirve una sola cosa: la base de datos, o una copia protegida. Cuando el proyecto tiene copias \
             protegidas, di cuál en <code>settings.toml</code>. La misma parte puede cambiar el puerto y el \
             archivo más grande que un programa puede enviar, en megabytes:",
            "$ [api]\nserves = \"original\"\nport = 8737\nupload_mb = 100",
            "Solo los programas de esta computadora pueden preguntar. Para otras computadoras, escribe \
             <code>listen</code> con una dirección de esta computadora y <code>hosts</code> con los nombres que \
             usan. La API no tiene TLS, así que pon delante un proxy con TLS. Quien tiene un token puede leer \
             todo lo que se sirve.",
        ],
    ),
    (
        "Los archivos de esta carpeta",
        &["<table>\
             <tr><td><code>datasmith</code></td><td>El programa</td></tr>\
             <tr><td><code>Containerfile</code></td><td>Construye una imagen de contenedor con el programa</td></tr>\
             <tr><td><code>run.sh</code>, <code>run.cmd</code></td><td>Inician una ejecución</td></tr>\
             <tr><td><code>settings.toml</code></td><td>Dónde están las cosas. Tú lo cambias.</td></tr>\
             <tr><td><code>recipe.datasmith.json</code>, <code>private.json</code>, <code>pipeline.json</code></td>\
             <td>El proyecto. La aplicación los escribe. <code>private.json</code> puede tener valores de tus \
             datos, así que compártelo solo con personas que pueden ver los datos.</td></tr>\
             <tr><td><code>secrets</code></td><td>Contraseñas y claves. Nunca las compartas.</td></tr>\
             <tr><td><code>schedule</code></td><td>Los archivos de un horario, para esta computadora</td></tr>\
             <tr><td><code>state</code></td><td>Lo que las ejecuciones aprendieron, sus registros y una pregunta \
             abierta</td></tr>\
             </table>"],
    ),
];

/// The sentences that have a name of the project or of a secret in them.
struct Words {
    title: &'static str,
    lead: &'static str,
    secrets: &'static str,
    needs: &'static str,
    password: &'static str,
    key: &'static str,
    key_note: &'static str,
}

const WORDS_EN: Words = Words {
    title: "Run without the app",
    lead: "This folder does the work of the project without the app. It reads new files, and it updates the \
           database and the protected copies.",
    secrets: "Before the first run",
    needs: "This folder needs these files. The app can write them from the screen Run. When somebody gave you \
            such a file, copy it to the place of this list and give the copy exactly this name. You can also \
            write one with a text editor: the file has only the password or the key, and nothing else. On Linux, \
            only your user must be able to read these files, so close them with <code>chmod 600</code> and the \
            name of the file.",
    password: "the password of",
    key: "the key of the protected copy",
    key_note: "A key must be the one of the app. With another key, the same person gets other tokens, and the \
               copies do not fit together anymore. A run refuses a key that is not the one of the app, so keep \
               the file of a key that worked.",
};

const WORDS_ES: Words = Words {
    title: "Ejecutar sin la aplicación",
    lead: "Esta carpeta hace el trabajo del proyecto sin la aplicación. Lee archivos nuevos, y actualiza la base \
           de datos y las copias protegidas.",
    secrets: "Antes de la primera ejecución",
    needs: "Esta carpeta necesita estos archivos. La aplicación puede escribirlos desde la pantalla Ejecutar. \
            Cuando alguien te dio un archivo así, cópialo al lugar de esta lista y da a la copia este nombre \
            exacto. También \
            puedes escribir uno con un editor de texto: el archivo tiene solo la contraseña o la clave, y nada \
            más. En Linux, solo tu usuario debe poder leer estos archivos, así que ciérralos con \
            <code>chmod 600</code> y el nombre del archivo.",
    password: "la contraseña de",
    key: "la clave de la copia protegida",
    key_note: "Una clave debe ser la de la aplicación. Con otra clave, la misma persona recibe otros códigos, y \
               las copias ya no encajan entre sí. Una ejecución rechaza una clave que no es la de la aplicación, \
               así que conserva el archivo de una clave que funcionó.",
};

/// The page of instructions of a folder.
#[must_use]
pub fn page(language: Language, facts: &Facts) -> String {
    let (code, parts, words, moments) = match language {
        Language::En => ("en", EN, &WORDS_EN, &TIMED_EN),
        Language::Es => ("es", ES, &WORDS_ES, &TIMED_ES),
    };
    let project = escaped(&facts.project);
    let mut page = format!(
        "<!doctype html>\n<html lang=\"{code}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{project}: {title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n\
         <h1>{project}: {title}</h1>\n<p>{lead}</p>\n",
        title = words.title,
        lead = words.lead,
    );
    if !facts.secrets.is_empty() {
        let _ = writeln!(
            page,
            "<h2>{}</h2>\n<p>{}</p>\n<table>",
            words.secrets, words.needs
        );
        for secret in &facts.secrets {
            let what = if secret.is_key {
                words.key
            } else {
                words.password
            };
            let _ = writeln!(
                page,
                "<tr><td><code>{}</code></td><td>{what} {}</td></tr>",
                escaped(&secret.file),
                escaped(&secret.of),
            );
        }
        page.push_str("</table>\n");
        if facts.secrets.iter().any(|secret| secret.is_key) {
            let _ = writeln!(page, "<p>{}</p>", words.key_note);
        }
    }
    for (place, (title, paragraphs)) in parts.iter().enumerate() {
        let _ = writeln!(page, "<h2>{title}</h2>");
        for text in *paragraphs {
            paragraph(&mut page, text);
        }
        // The schedule comes after the part that says how to start a run by hand, which is the first one.
        if let (0, Some(schedule)) = (place, &facts.schedule) {
            timed(&mut page, moments, schedule);
        }
    }
    page.push_str("</body>\n</html>\n");
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            project: "Ventas <script>alert(1)</script> & \"más\"".to_owned(),
            secrets: vec![
                Secret {
                    of: "Almacén <b>".to_owned(),
                    file: "secrets/destination.password".to_owned(),
                    is_key: false,
                },
                Secret {
                    of: "Para la universidad".to_owned(),
                    file: "secrets/k51.key".to_owned(),
                    is_key: true,
                },
            ],
            schedule: None,
        }
    }

    fn scheduled(is_windows: bool) -> Facts {
        Facts {
            schedule: Some(Schedule {
                name: "datasmith-d00000000000000a1".to_owned(),
                is_windows,
                is_watch: false,
            }),
            ..Facts::default()
        }
    }

    fn watched(is_windows: bool) -> Facts {
        let mut facts = scheduled(is_windows);
        if let Some(schedule) = &mut facts.schedule {
            schedule.is_watch = true;
        }
        facts
    }

    #[test]
    fn the_page_of_a_watch_installs_a_service_or_a_task_that_waits_and_never_a_timer() {
        for (language, words) in [(Language::En, &TIMED_EN), (Language::Es, &TIMED_ES)] {
            let linux = page(language, &watched(false));
            assert!(linux.contains(words.title));
            assert!(
                linux.contains("systemctl --user enable --now datasmith-d00000000000000a1.service")
            );
            assert!(
                linux
                    .contains("systemctl --user disable --now datasmith-d00000000000000a1.service")
            );
            assert!(!linux.contains(".timer") && !linux.contains(NAME));
            assert!(!linux.contains("schtasks"));

            let windows = page(language, &watched(true));
            assert!(windows.contains("schtasks /Run /TN datasmith-d00000000000000a1"));
            assert!(windows.contains("schtasks /End /TN datasmith-d00000000000000a1"));
            assert!(windows.contains("schtasks /Delete /TN datasmith-d00000000000000a1 /F"));
            assert!(!windows.contains("systemctl") && !windows.contains(NAME));
        }
        assert_eq!(TIMED_EN.watch_systemd.len(), TIMED_ES.watch_systemd.len());
        assert_eq!(TIMED_EN.watch_windows.len(), TIMED_ES.watch_windows.len());
    }

    #[test]
    fn the_page_says_how_to_install_and_remove_the_schedule_of_its_system() {
        for (language, words) in [(Language::En, &TIMED_EN), (Language::Es, &TIMED_ES)] {
            let without = page(language, &Facts::default());
            assert!(!without.contains(words.title));

            let linux = page(language, &scheduled(false));
            assert!(linux.contains(words.title));
            assert!(
                linux.contains("systemctl --user enable --now datasmith-d00000000000000a1.timer")
            );
            assert!(
                linux.contains("systemctl --user disable --now datasmith-d00000000000000a1.timer")
            );
            assert!(linux.contains("schedule/cron.txt") && linux.contains("enable-linger"));
            assert!(!linux.contains("schtasks") && !linux.contains(NAME));

            let windows = page(language, &scheduled(true));
            assert!(windows.contains(
                "schtasks /Create /TN datasmith-d00000000000000a1 /XML schedule\\task.xml"
            ));
            assert!(windows.contains("schtasks /Delete /TN datasmith-d00000000000000a1 /F"));
            assert!(!windows.contains("systemctl") && !windows.contains(NAME));
        }
        assert_eq!(TIMED_EN.systemd.len(), TIMED_ES.systemd.len());
        assert_eq!(TIMED_EN.windows.len(), TIMED_ES.windows.len());
    }

    #[test]
    fn a_name_of_a_person_is_only_text_in_the_page() {
        for language in [Language::En, Language::Es] {
            let page = page(language, &facts());
            assert!(!page.contains("<script"), "{page}");
            assert!(!page.contains("<b>"), "{page}");
            assert!(
                page.contains("Ventas &lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;más&quot;")
            );
            assert!(page.contains("secrets/k51.key"));
        }
    }

    #[test]
    fn the_page_needs_nothing_from_a_network_and_runs_nothing() {
        for language in [Language::En, Language::Es] {
            let page = page(language, &Facts::default());
            for refused in [
                "http:", "https:", "src=", "href=", "<script", "onload", "@import", "url(",
            ] {
                assert!(!page.contains(refused), "{refused}");
            }
        }
    }

    #[test]
    fn both_languages_say_the_same_commands_and_codes() {
        let english = page(Language::En, &facts());
        let spanish = page(Language::Es, &facts());
        assert_ne!(english, spanish);
        let commands = |page: &str| {
            let lines = page.lines().filter(|line| line.starts_with("<pre>"));
            lines.map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(commands(&english), commands(&spanish));
        assert_eq!(commands(&english).len(), 11);
        for code in ["<td>0</td>", "<td>1</td>", "<td>2</td>", "<td>3</td>"] {
            assert!(english.contains(code) && spanish.contains(code), "{code}");
        }
        assert_eq!(EN.len(), ES.len());
    }

    #[test]
    fn a_folder_without_secrets_has_no_part_about_them() {
        let page = page(Language::En, &Facts::default());
        assert!(!page.contains(WORDS_EN.secrets));
    }

    #[test]
    fn the_container_has_only_the_program_and_a_user_that_is_not_root() {
        let lines: Vec<&str> = CONTAINER_TEXT.lines().collect();
        let orders = lines.iter().filter(|line| !line.starts_with('#'));
        let orders: Vec<&str> = orders.copied().collect();
        // The base is fixed by its digest, and it has no shell.
        assert!(orders[0].starts_with("FROM gcr.io/distroless/") && orders[0].contains("@sha256:"));
        let copies = orders.iter().filter(|line| line.starts_with("COPY"));
        assert_eq!(
            copies.collect::<Vec<_>>(),
            [&"COPY --chmod=0555 datasmith /datasmith"]
        );
        assert!(orders.contains(&"USER 65532:65532"));
        // No order needs a shell: there is no RUN, and the start is a list of words.
        assert!(orders.iter().all(|line| !line.starts_with("RUN")));
        assert!(orders.contains(&"ENTRYPOINT [\"/datasmith\", \"--folder\", \"/pipeline\"]"));
        for language in [Language::En, Language::Es] {
            let page = page(language, &Facts::default());
            let said = lines.iter().filter_map(|line| line.strip_prefix("#   "));
            for command in said {
                assert!(page.contains(&format!("<pre>{command}</pre>")), "{command}");
            }
        }
    }

    #[test]
    fn the_start_files_give_the_exit_code_of_the_run() {
        assert!(RUN_SH_TEXT.starts_with("#!/bin/sh\n"));
        assert!(RUN_SH_TEXT.contains("exec ./datasmith run \"$@\""));
        assert!(RUN_CMD_TEXT.contains("exit /b %ERRORLEVEL%"));
        assert!(RUN_CMD_TEXT.lines().all(|line| !line.contains('\n')));
    }
}
