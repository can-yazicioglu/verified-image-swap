//! The program as somebody runs it.
use std::path::Path;
use std::process::{Command, Output};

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
fn a_replay_gives_one_line_per_file_and_fails_if_one_does_not_come_true() {
    let good = "counterexamples/L3_C3_image-lost.txt";
    let other = "counterexamples/L1_C2_forbidden-step.txt";
    let output = run(&["replay", good, other]);
    assert!(output.status.success());
    let expected = [
        format!("{good}: image-lost after 2 power cuts and 3 power-ons\n"),
        format!("{other}: forbidden-step after 1 power cut and 2 power-ons\n"),
    ];
    assert_eq!(text(&output), expected.concat());

    let output = run(&["replay", "no/such/file", good]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output).lines().count(), 2);
}

#[test]
fn anything_else_shows_how_it_is_used() {
    for arguments in [&[][..], &["swap"], &["replay"]] {
        let output = run(arguments);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("power-cuts replay FILE..."));
    }
    assert!(run(&["help"]).status.success());
}
