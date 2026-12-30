//! Where a program is on this computer, and which variables it gets.

use crate::Refusal;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Folders below the folder of the person where the installers of these programs put them. An app that starts from
/// the menu of the system often does not have them in its `PATH`.
const HOME_FOLDERS: [&str; 6] = [
    ".local/bin",
    "bin",
    ".npm-global/bin",
    ".bun/bin",
    ".cargo/bin",
    ".volta/bin",
];
/// More folders of a system of the Unix family.
#[cfg(unix)]
const SYSTEM_FOLDERS: [&str; 2] = ["/usr/local/bin", "/opt/homebrew/bin"];
/// The variables that a program gets, when they exist. Keys of services are not in the list, so a program uses
/// the account that the person signed in to.
#[cfg(unix)]
const VARIABLES: [&str; 22] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
];
/// See the list of the Unix family.
#[cfg(windows)]
const VARIABLES: [&str; 20] = [
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "TEMP",
    "TMP",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "SSL_CERT_FILE",
    "NODE_EXTRA_CA_CERTS",
];

/// What a file is for the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A program that the app can start.
    Program,
    /// A script of the system. The app does not start it, because its arguments go through another program.
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "only Windows has such scripts")
    )]
    Script,
    /// Nothing that the app starts.
    Nothing,
}

/// The folder of the person.
fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// The folders where a program is looked for: the complete ones of `PATH`, then the usual ones of installers.
pub(super) fn folders() -> Vec<PathBuf> {
    let listed = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&listed)
        .filter(|folder| folder.is_absolute())
        .collect();
    if let Some(home) = home() {
        folders.extend(HOME_FOLDERS.iter().map(|folder| home.join(folder)));
    }
    #[cfg(unix)]
    folders.extend(SYSTEM_FOLDERS.iter().map(PathBuf::from));
    let mut seen = Vec::new();
    folders.retain(|folder| {
        let is_new = !seen.contains(folder);
        if is_new {
            seen.push(folder.clone());
        }
        is_new
    });
    folders
}

/// What a file of a system of the Unix family is. A file or a folder that everybody can change is not started,
/// because another account could have put it there.
#[cfg(unix)]
fn kind(path: &Path) -> Kind {
    use std::os::unix::fs::PermissionsExt;
    const EVERYBODY_WRITES: u32 = 0o002;
    const SOMEBODY_RUNS: u32 = 0o111;
    let mode = |path: &Path| std::fs::metadata(path).map(|found| found.permissions().mode());
    let Ok(found) = std::fs::metadata(path) else {
        return Kind::Nothing;
    };
    let file = found.permissions().mode();
    let folder = path.parent().map(mode);
    let is_safe = file & EVERYBODY_WRITES == 0
        && matches!(folder, Some(Ok(folder)) if folder & EVERYBODY_WRITES == 0);
    if found.is_file() && file & SOMEBODY_RUNS != 0 && is_safe {
        Kind::Program
    } else {
        Kind::Nothing
    }
}

/// What a file of Windows is.
#[cfg(windows)]
fn kind(path: &Path) -> Kind {
    if !path.is_file() {
        return Kind::Nothing;
    }
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("exe") => Kind::Program,
        Some("cmd" | "bat" | "ps1") => Kind::Script,
        _ => Kind::Nothing,
    }
}

/// The names of the files that a command can be in a folder.
fn names(command: &str) -> Vec<String> {
    if cfg!(windows) && Path::new(command).extension().is_none() {
        ["exe", "cmd", "bat", "ps1"]
            .iter()
            .map(|extension| format!("{command}.{extension}"))
            .collect()
    } else {
        vec![command.to_owned()]
    }
}

/// The program of a command that is a name or a complete path.
pub(super) fn find(command: &str) -> Result<PathBuf, Refusal> {
    let given = Path::new(command);
    let candidates: Vec<PathBuf> = if given.is_absolute() {
        vec![given.to_path_buf()]
    } else {
        let names = names(command);
        folders()
            .iter()
            .flat_map(|folder| names.iter().map(|name| folder.join(name)))
            .collect()
    };
    let mut has_script = false;
    for candidate in candidates {
        match kind(&candidate) {
            Kind::Program => return Ok(candidate),
            Kind::Script => has_script = true,
            Kind::Nothing => {}
        }
    }
    Err(if has_script {
        Refusal::Script
    } else {
        Refusal::NoProgram
    })
}

/// The variables of a program: the ones of the list that exist, and a `PATH` with the folder of the program first,
/// so that a program that needs another one beside it finds it.
pub(super) fn variables(
    program: &Path,
    present: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let is_listed = |name: &OsStr| {
        VARIABLES.iter().any(|listed| {
            if cfg!(windows) {
                name.eq_ignore_ascii_case(listed)
            } else {
                name == *listed
            }
        })
    };
    let mut variables: Vec<(OsString, OsString)> =
        present.filter(|(name, _)| is_listed(name)).collect();
    let mut path: Vec<PathBuf> = program
        .parent()
        .map(Path::to_path_buf)
        .into_iter()
        .collect();
    path.extend(folders());
    if let Ok(joined) = std::env::join_paths(path) {
        variables.push(("PATH".into(), joined));
    }
    variables
}
