//! The command of the lab.
//!
//! - `ds-lab generate <folder> [seed]` writes the cases, and `generate-apart` writes the held-out ones.
//! - `ds-lab measure <folder>` measures cases, and `measure-apart` gives only the totals.
//! - `ds-lab check <empty folder>` writes and measures all cases, and fails when one is wrong in silence.
//! - `ds-lab look <file>` prints what the app guesses about a file.

use ds_lab::case::Case;
use ds_lab::measure::{Report, measure, measure_apart};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USE: &str =
    "use: ds-lab generate|generate-apart|measure|measure-apart|check|look <folder or file> [seed]";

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
        "check" => return check(&folder, seed),
        "look" => return ds_lab::look::look(&folder).map_err(|error| error.to_string()),
        "measure-apart" => {
            return totals(&folder).map(|report| report.to_string());
        }
        _ => return Err(USE.to_owned()),
    };
    write(&cases, &folder)?;
    Ok(format!("{} cases written", cases.len()))
}

fn write(cases: &[Case], folder: &Path) -> Result<(), String> {
    for case in cases {
        case.save(folder)
            .map_err(|error| format!("cannot write the case {}: {error}", case.truth.id))?;
    }
    Ok(())
}

/// The sums of a folder, without a word about one case.
fn totals(folder: &Path) -> Result<Report, String> {
    folders(folder)
        .and_then(|folders| measure_apart(&folders))
        .map_err(|_| "a case cannot be read".to_owned())
}

/// Writes and measures both sets of cases.
fn check(folder: &Path, seed: u64) -> Result<String, String> {
    let sets = [
        ("The messy files", ds_lab::cases::all(seed)),
        ("The messy files kept apart", ds_lab::apart::all(seed)),
    ];
    let mut wrong = 0;
    let mut missed = 0;
    for (number, (name, cases)) in sets.iter().enumerate() {
        let own = folder.join(number.to_string());
        write(cases, &own)?;
        let report = totals(&own)?;
        println!("{name}: {} cases\n{report}", cases.len());
        wrong += report.wrong_in_silence();
        missed += report.missed_about_people();
    }
    if wrong > 0 {
        return Err(format!("WRONG: {wrong} results are wrong in silence"));
    }
    if missed > 0 {
        return Err(format!(
            "WRONG: {missed} failures of protection are not found or not measured as calculated"
        ));
    }
    Ok("  ok  0 results are wrong in silence\n  ok  every planted failure of protection is found and measured as calculated".to_owned())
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
        if let Some(people) = &measured.people {
            println!(
                "{name}: people: the person in {} of {} tables, {} classes right, alone {} and {} by calculation",
                people.person.0, people.person.1, people.right, people.alone.0, people.alone.1
            );
            println!("    more careful: {}", people.careful.join(", "));
            println!("    more open: {}", people.open.join(", "));
            for (failure, is_found, is_proposed) in &people.failures {
                println!("    {failure}: found {is_found}, the right method {is_proposed}");
            }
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
