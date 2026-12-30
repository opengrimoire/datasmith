//! The `datasmith` command: runs a pipeline folder without the app.

use ds_cli::job::Stop;
use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    ds_run::run::hide_messages();
    let stop = Arc::new(Stop::default());
    ds_cli::signals::listen(&stop);
    let mut out = std::io::stdout().lock();
    let code = ds_cli::start(std::env::args_os().skip(1), &stop, &mut out);
    ExitCode::from(code)
}
