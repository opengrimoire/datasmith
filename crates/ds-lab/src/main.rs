//! The command of the lab.
//!
//! - `ds-lab generate <folder> [seed]` writes the cases, and `generate-apart` writes the held-out ones.
//! - `ds-lab measure <folder>` measures cases, and `measure-apart` gives only the totals.
//! - `ds-lab look <file>` prints what the app guesses about a file.

use ds_lab::measure::{Report, measure, measure_apart};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USE: &str =
    "use: ds-lab generate|generate-apart|measure|measure-apart|look <folder or file> [seed]";

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<String, String> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let (command, folder, seed) = match words.as_slice() {
        [command, folder] => (*command, PathBuf::from(folder), ds_lab::SEED),
        [command, folder, seed] => (
            *command,
            PathBuf::from(folder),
            seed.parse()
                .map_err(|_| "the seed is a whole number".to_owned())?,
        ),
        _ => return Err(USE.to_owned()),
    };
    let cases = match command {
        "generate" => ds_lab::cases::all(seed),
        "generate-apart" => ds_lab::apart::all(seed),
        "measure" => return measure_all(&folder).map_err(|error| error.to_string()),
        "look" => return ds_lab::look::look(&folder).map_err(|error| error.to_string()),
        "measure-apart" => {
            let report = folders(&folder)
                .and_then(|folders| measure_apart(&folders))
                .map_err(|_| "a held-out case cannot be read".to_owned())?;
            return Ok(report.to_string());
        }
        _ => return Err(USE.to_owned()),
    };
    for case in &cases {
        case.save(&folder)
            .map_err(|error| format!("cannot write the case {}: {error}", case.truth.id))?;
    }
    Ok(format!("{} cases written", cases.len()))
}

fn folders(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.join("truth.json").is_file() {
            folders.push(path);
        }
    }
    folders.sort();
    Ok(folders)
}

fn measure_all(folder: &Path) -> std::io::Result<String> {
    let mut report = Report::default();
    for folder in folders(folder)? {
        let measured = measure(&folder)?;
        let name = folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !measured.wrong.is_empty() {
            println!(
                "{name}: types that are not right: {}",
                measured.wrong.join(", ")
            );
        }
        if let Some(score) = &measured.score {
            println!("{name}: {:?}, {} questions", score.verdict, score.questions);
            for reason in &score.reasons {
                println!("    {reason}");
            }
        }
        if let Some(score) = &measured.database {
            println!(
                "{name}: database {:?}, {} questions",
                score.verdict, score.questions
            );
            for reason in &score.reasons {
                println!("    {reason}");
            }
        }
        for table in &measured.proposals.0 {
            println!("{name}: a table inside without an exception: {table}");
        }
        for table in &measured.proposals.1 {
            println!("{name}: a table inside with exceptions: {table}");
        }
        for (_, score) in &measured.next {
            println!(
                "{}: {:?}, {} questions",
                score.id, score.verdict, score.questions
            );
            for reason in &score.reasons {
                println!("    {reason}");
            }
        }
        let found = &measured.suggestions;
        for cleaning in &found.right {
            println!("{name}: offered {cleaning:?}");
        }
        for cleaning in &found.missing {
            println!("{name}: wanted and not offered {cleaning:?}");
        }
        for cleaning in &found.extra {
            println!("{name}: offered and not wanted {cleaning:?}");
        }
        if let Some(structure) = &measured.structure {
            println!("{name}: {} of {} found", structure.found, structure.all);
            for missed in &structure.missed {
                println!("    missed: {missed}");
            }
            for extra in &structure.extra {
                println!("    not in the truth: {extra}");
            }
        }
        report.add(measured);
    }
    Ok(report.to_string())
}
