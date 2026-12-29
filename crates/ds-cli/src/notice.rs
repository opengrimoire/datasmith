//! A notification of the system, for a run that nobody watches. It never has a value of the data: the title is
//! the name of the project, and the text is a fixed sentence.
//!
//! The text never becomes a part of a script or of a command line that a shell reads.

/// The name that the system shows as the sender, and the title of a project without a name.
const APP: &str = "DataSmith";

/// The longest title, in letters.
const LONGEST: usize = 60;

/// The title of a notification for a project: its name, short and without signs that change a screen.
#[must_use]
pub fn title(project: &str) -> String {
    let clean = project.chars().filter(|sign| !sign.is_control());
    let title: String = clean.take(LONGEST).collect();
    match title.trim() {
        "" => APP.to_owned(),
        title => title.to_owned(),
    }
}

/// Shows a notification to this user. When the system has no way to show one, nothing happens: the folder still
/// has the question, and the app shows it.
pub fn send(title: &str, text: &str) {
    system::send(title, text);
}

/// Waits a short time for a program that shows a notification. The scheduler of the system can stop the
/// programs that a run leaves behind, so the run does not end before it.
#[cfg(any(target_os = "linux", windows))]
fn wait(mut child: std::process::Child) {
    use std::time::{Duration, Instant};

    const LONGEST: Duration = Duration::from_secs(10);
    const STEP: Duration = Duration::from_millis(50);
    let start = Instant::now();
    while start.elapsed() < LONGEST {
        match child.try_wait() {
            Ok(None) => std::thread::sleep(STEP),
            Ok(Some(_)) | Err(_) => return,
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::{APP, wait};
    use std::process::{Command, Stdio};

    /// The program of the desktop that shows a notification. Many desktops have it, and a server has none.
    const PROGRAM: &str = "notify-send";

    pub(super) fn send(title: &str, text: &str) {
        let mut command = Command::new(PROGRAM);
        // The words after `--` are never options.
        command.args(["--app-name", APP, "--", title, text]);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(child) = command.spawn() {
            wait(child);
        }
    }
}

#[cfg(windows)]
mod system {
    use super::wait;
    use std::env;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    /// The variables that carry the title and the text to the script.
    const TITLE: &str = "DATASMITH_NOTICE_TITLE";
    const TEXT: &str = "DATASMITH_NOTICE_TEXT";

    /// A fixed script for the shell of the system. It reads the title and the text from the environment, so no
    /// text of a person is a part of the script. The system shows the notification under the name of its shell.
    const SCRIPT: &str = "\
$manager = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, \
ContentType = WindowsRuntime]; \
$kind = [Windows.UI.Notifications.ToastTemplateType, Windows.UI.Notifications, \
ContentType = WindowsRuntime]::ToastText02; \
$page = $manager::GetTemplateContent($kind); \
$lines = $page.GetElementsByTagName('text'); \
[void]$lines.Item(0).AppendChild($page.CreateTextNode($env:DATASMITH_NOTICE_TITLE)); \
[void]$lines.Item(1).AppendChild($page.CreateTextNode($env:DATASMITH_NOTICE_TEXT)); \
$toast = [Windows.UI.Notifications.ToastNotification, Windows.UI.Notifications, \
ContentType = WindowsRuntime]::new($page); \
$sender = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe'; \
$manager::CreateToastNotifier($sender).Show($toast)";

    pub(super) fn send(title: &str, text: &str) {
        // The complete path, so that no other program with this name starts.
        let Some(root) = env::var_os("SystemRoot").map(PathBuf::from) else {
            return;
        };
        let shell = root
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        let mut command = Command::new(shell);
        command.args(["-NoLogo", "-NoProfile", "-NonInteractive"]);
        command.args(["-WindowStyle", "Hidden", "-Command", SCRIPT]);
        command.env(TITLE, title).env(TEXT, text);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(child) = command.spawn() {
            wait(child);
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    pub(super) fn send(_title: &str, _text: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_short_and_has_no_sign_that_changes_a_screen() {
        assert_eq!(title("Ventas 2026"), "Ventas 2026");
        assert_eq!(title(""), "DataSmith");
        assert_eq!(title(" \u{1b}\n "), "DataSmith");
        assert_eq!(title("a\u{1b}[31mb\nc"), "a[31mbc");
        assert_eq!(title(&"ñ".repeat(200)).chars().count(), 60);
    }
}
