//! The program as somebody runs it.
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs, process};

fn run(arguments: &[&str]) -> Output {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut command = Command::new(env!("CARGO_BIN_EXE_power-cuts"));
    command
        .args(arguments)
        .current_dir(directory)
        .output()
        .unwrap()
}

fn text(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

#[test]
fn the_demo_is_plain_text_for_eighty_columns() {
    let output = run(&["demo"]);
    assert!(output.status.success());
    let story = text(&output);
    assert!(story.lines().all(|line| line.len() <= 80));
    // The output is not a terminal, so it has no colours.
    assert!(story.is_ascii() && !story.contains('\x1b'));
    for part in [
        "THE POWER FAILS while it sets M[1].",
        "M [# ! .]",
        "THE FLASH DOES NOT ALLOW THIS.",
        "No slot holds a complete image Y any more.",
    ] {
        assert!(story.contains(part), "{part}");
    }
    let same = run(&["demo", "counterexamples/L1_C2_image-lost.txt"]);
    assert_eq!(output.stdout, same.stdout);
}

#[test]
fn a_replay_gives_one_line_per_file_and_fails_if_one_does_not_come_true() {
    let good = "counterexamples/L3_C3_image-lost.txt";
    let other = "counterexamples/L1_C2_forbidden-step.txt";
    let output = run(&["replay", good, other]);
    assert!(output.status.success());
    let expected = [
        format!("{good}: image-lost after 1 power cut and 4 power-ons\n"),
        format!("{other}: forbidden-step after 1 power cut and 3 power-ons\n"),
    ];
    assert_eq!(text(&output), expected.concat());

    let output = run(&["replay", "no/such/file", good]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output).lines().count(), 2);
}

#[test]
fn the_quick_exploration_is_the_same_every_time() {
    let file = env::temp_dir().join(format!("power-cuts-{}.json", process::id()));
    let name = file.to_str().unwrap();
    let first = run(&["explore", "--quick", "--json", name]);
    let first_json = fs::read_to_string(&file).unwrap();
    let second = run(&["explore", "--json", name, "--quick"]);
    let second_json = fs::read_to_string(&file).unwrap();
    fs::remove_file(&file).unwrap();
    assert!(first.status.success());
    assert_eq!(first.stdout, second.stdout);
    assert_eq!(first_json, second_json);
    assert!(text(&first).lines().all(|line| line.len() <= 80));
    let line = "    {\"layout\": \"L1\", \"contract\": \"C2\", \"n\": 1, \"U\": 3, \
                \"verdict\": \"broken\", \"power_on_states\": null, \"cuts\": null, \
                \"runs\": null, \"cut_runs\": null, \"forbidden_step\": 1, \
                \"wrong_order\": 1, \"image_lost\": 1, \"other_failure\": null},";
    assert!(
        first_json.lines().any(|found| found == line),
        "{first_json}"
    );
}

#[test]
fn the_costs_are_those_of_the_layouts() {
    let output = run(&["cost"]);
    assert!(output.status.success());
    assert!(text(&output).lines().all(|line| line.len() <= 80));
    // Erases and program steps on data sectors, then on mark sectors.
    let numbers: Vec<Vec<&str>> = text(&output)
        .lines()
        .filter(|line| {
            line.contains("  one update ")
                || line.starts_with("    a boot")
                || line.starts_with("    if")
        })
        .map(|line| line.split_whitespace().rev().take(4).collect::<Vec<_>>())
        .map(|mut numbers| {
            numbers.reverse();
            numbers
        })
        .collect();
    let expected = [
        // Every swap makes 96 copies. A request erases M and F and sets the flag.
        ["96", "24,576", "2", "97"],
        ["1", "256", "0", "1"],
        // One erase and one record for the request and for each copy.
        ["96", "24,576", "97", "97"],
        ["1", "256", "1", "1"],
        // The request and the boot open a log each: two erases, a base, and once the pointer.
        ["96", "24,576", "4", "99"],
        ["1", "256", "2", "3"],
        // The confirmation opens one more log.
        ["96", "24,576", "6", "100"],
        ["1", "256", "2", "3"],
        // Going back is a second swap, and it sets its marks in a log of its own.
        ["192", "49,152", "6", "196"],
    ];
    assert_eq!(numbers, expected);
}

#[test]
fn anything_else_shows_how_it_is_used() {
    for arguments in [&[][..], &["swap"], &["replay"], &["demo", "a", "b"]] {
        let output = run(arguments);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("power-cuts demo [FILE]"));
    }
    assert!(run(&["help"]).status.success());
    assert_eq!(run(&["explore", "--slow"]).status.code(), Some(1));
}
