//! The commands of the search for power cuts. See `USAGE`.
#![forbid(unsafe_code)]

use power_cuts::explore::{cases, head, json, summary, Outcome};
use power_cuts::replay::replay;
use power_cuts::written::WrittenRun;
use power_cuts::{cost, demo, files, floor, on_core};
use std::io::{self, ErrorKind, IsTerminal, Write};
use std::process::ExitCode;
use std::{env, fs};

const USAGE: &str = "\
Runs the compiled image swap on a simulated flash and cuts its power.

  power-cuts demo [FILE]             tell how one power cut loses an image
  power-cuts explore [--quick]       try every cut in every case
                     [--json FILE]   and write the results to a file as well
  power-cuts core [--sample]         do the quick search again with the library on a RISC-V
                  BENCH PROGRAM      core, see rtl/, and compare each case
  power-cuts replay FILE...          check counterexample files
  power-cuts cost                    count erases and program steps of an update
  power-cuts counterexamples DIR     search the shortest failures and write them
";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match words[..] {
        ["explore", ref options @ ..] => explore(options),
        ["core", bench, program] => on_core::compare(bench, program, false, say),
        ["core", "--sample", bench, program] => on_core::compare(bench, program, true, say),
        ["replay", ref names @ ..] if !names.is_empty() => replay_files(names),
        ["demo"] => tell(files::DEMO),
        ["demo", name] => read(name).and_then(|text| tell(&text)),
        ["cost"] => say(&cost::table()).map(|()| true),
        ["counterexamples", directory] => write_files(directory),
        ["help" | "--help" | "-h"] => say(USAGE).map(|()| true),
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Prints the table row by row. True if every case turns out as expected.
fn explore(options: &[&str]) -> Result<bool, String> {
    let (mut quick, mut file) = (false, None);
    let mut options = options.iter();
    while let Some(&option) = options.next() {
        match option {
            "--quick" => quick = true,
            "--json" => file = Some(*options.next().ok_or("--json needs the name of a file")?),
            _ => return Err(format!("explore does not know the option {option}")),
        }
    }
    say(&format!("{}\n", head()))?;
    let mut outcomes = Vec::new();
    for case in cases(quick) {
        let outcome = Outcome::of(case);
        say(&format!("{}\n", outcome.row()))?;
        outcomes.push(outcome);
    }
    say(&summary(&outcomes))?;
    say(&format!("{}\n", floor::head()))?;
    let versions = floor::search_all();
    for found in &versions {
        say(&format!("{}\n", found.row()))?;
    }
    if let Some(file) = file {
        let text = json(&outcomes, &versions);
        fs::write(file, text).map_err(|error| format!("{file}: {error}"))?;
    }
    let is_right = versions.iter().all(floor::Findings::is_as_expected);
    Ok(is_right && outcomes.iter().all(Outcome::is_as_expected))
}

/// One line for each file. True if all of them come true.
fn replay_files(names: &[&str]) -> Result<bool, String> {
    let mut all_good = true;
    for name in names {
        let result = read(name).and_then(|text| {
            let run = WrittenRun::parse(&text).and_then(|run| replay(&run).map(|_| run));
            run.map_err(|error| format!("{name}: DOES NOT HAPPEN. {error}"))
        });
        all_good &= result.is_ok();
        say(&match result {
            Ok(run) => {
                let (cuts, power_ons) = (run.cuts(), run.power_ons.len());
                let cuts = format!("{cuts} power cut{}", if cuts == 1 { "" } else { "s" });
                format!(
                    "{name}: {} after {cuts} and {power_ons} power-ons\n",
                    run.failure
                )
            }
            Err(error) => format!("{error}\n"),
        })?;
    }
    Ok(all_good)
}

fn tell(text: &str) -> Result<bool, String> {
    let colours = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none();
    say(&demo::tell(&WrittenRun::parse(text)?, colours)?)?;
    Ok(true)
}

fn write_files(directory: &str) -> Result<bool, String> {
    for (name, run) in files::write_all() {
        let name = format!("{directory}/{name}");
        fs::write(&name, run.to_string()).map_err(|error| format!("{name}: {error}"))?;
        say(&format!("{name}\n"))?;
    }
    Ok(true)
}

fn read(name: &str) -> Result<String, String> {
    fs::read_to_string(name).map_err(|error| format!("{name}: {error}"))
}

fn say(text: &str) -> Result<(), String> {
    let mut out = io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => Ok(()),
        // The reader has seen enough, for example `head`.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => std::process::exit(1),
        Err(error) => Err(format!("cannot write the output: {error}")),
    }
}
