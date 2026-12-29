//! The files in `counterexamples/`: they come true on the compiled library, all but one are what the
//! search finds, and a wrong line does not go unnoticed.
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::demo;
use power_cuts::device::library;
use power_cuts::due::Failure;
use power_cuts::files;
use power_cuts::places::Places;
use power_cuts::replay::replay;
use power_cuts::search::Search;
use power_cuts::written::WrittenRun;
use std::fs;
use std::path::Path;

/// This run is longer than the search needs. It shows what the loss of an image can do to a device.
const MIXTURE: &str = "L1_C2_mixture.txt";

/// Name and text of every file, in the order of the names. The page that explains them is no run.
fn all_files() -> Vec<(String, String)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../counterexamples");
    let entries = fs::read_dir(directory).unwrap().map(|entry| entry.unwrap());
    let mut files: Vec<(String, String)> = entries
        .map(|entry| {
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read_to_string(entry.path()).unwrap())
        })
        .filter(|(name, _)| name != "README.md")
        .collect();
    files.sort();
    files
}

/// The example of the specification.
const EXAMPLE: &str = "\
# One power cut breaks L1 when a unit gets only one attempt.
layout L1
contract C2
n 1
U 3
failure forbidden-step

power on
  boot returns NOTHING_TO_DO
  ask returns ASKED
power on
  boot is cut during step 5, program M[0] ZEROS, leaves ONES
power on
  boot starts step 5, program M[0] ZEROS, not allowed
";

#[test]
fn every_file_comes_true() {
    let files = all_files();
    assert_eq!(files.len(), 8);
    for (name, text) in files {
        let run = WrittenRun::parse(&text).unwrap_or_else(|error| panic!("{name}: {error}"));
        let Case {
            layout, contract, ..
        } = run.case;
        if name != MIXTURE {
            assert_eq!(name, format!("{layout:?}_{contract:?}_{}.txt", run.failure));
        }
        assert!(!run.comment.is_empty(), "{name}");
        replay(&run).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

/// After one cut the new image runs once. At the next boot slot A gets a part of each image.
#[test]
fn slot_a_can_hold_a_mixture_of_both_images() {
    let mut files = all_files().into_iter();
    let (_, text) = files.find(|(name, _)| name == MIXTURE).unwrap();
    let run = WrittenRun::parse(&text).unwrap();
    assert_eq!((run.cuts(), run.failure), (1, Failure::ImageLost));
    let story = demo::tell(&run, false).unwrap();
    let slot_a = story.lines().filter(|line| line.contains("A[0] ["));
    let slot_a: Vec<&str> = slot_a.map(|line| &line[4..45]).collect();
    let x_x = "A[0] [X X X X X X]    A[1] [X X X X X X] ";
    let y_y = "A[0] [Y Y Y Y Y Y]    A[1] [Y Y Y Y Y Y] ";
    let y_x = "A[0] [Y Y Y Y Y Y]    A[1] [X X X X X X] ";
    assert_eq!(slot_a, [x_x, x_x, y_y, y_y, y_x]);
}

#[test]
fn the_example_of_the_specification_comes_true() {
    let specification = include_str!("../../docs/specification.md");
    assert!(specification.contains(&format!("```\n{EXAMPLE}```\n")));
    let run = WrittenRun::parse(EXAMPLE).unwrap();
    assert_eq!(run.to_string(), EXAMPLE);
    assert_eq!(replay(&run).map(|power_ons| power_ons.len()), Ok(3));
}

/// The last copy is cut in its last unit. The right content stands there, but under C3 it is not there to
/// stay. A boot that finds nothing to do then leaves an image that is not complete.
#[test]
fn an_image_with_a_shaky_unit_is_not_complete() {
    let text = "\
        layout L1\n\
        contract C3\n\
        n 1\n\
        U 3\n\
        failure image-lost\n\
        \n\
        power on\n\
        boot returns NOTHING_TO_DO\n\
        ask is cut during step 3, program F[0] ZEROS, leaves ZEROS\n\
        power on\n\
        read 1 of boot, F[0], shows ZEROS\n\
        boot is cut during step 14, program B[0][2] X[0][2], leaves X[0][2]\n\
        power on\n\
        read 1 of boot, F[0], shows ONES\n\
        boot returns NOTHING_TO_DO\n\
        lost B[0]\n";
    let run = WrittenRun::parse(text).unwrap();
    assert_eq!(replay(&run).map(|power_ons| power_ons.len()), Ok(3));
}

/// Files from other systems can have a carriage return before each line feed. Nothing else ends a line.
#[test]
fn only_a_line_feed_ends_a_line() {
    let text = EXAMPLE.replace('\n', " \t\r\n");
    assert_eq!(WrittenRun::parse(&text).unwrap().to_string(), EXAMPLE);
    for other in ['\r', '\u{b}', '\u{c}', '\u{1c}', '\u{85}', '\u{2028}'] {
        let text = EXAMPLE.replacen("power on\n", &format!("power on{other}"), 1);
        assert!(WrittenRun::parse(&text).is_err(), "{other:?}");
    }
}

#[test]
fn a_file_that_is_read_and_printed_is_the_same() {
    for (name, text) in all_files() {
        assert_eq!(
            WrittenRun::parse(&text).unwrap().to_string(),
            text,
            "{name}"
        );
    }
}

/// The other files are the shortest runs, and the search finds the same ones every time.
#[test]
fn the_search_writes_the_same_files_again() {
    let mut written: Vec<(String, String)> = files::write_all()
        .into_iter()
        .map(|(name, run)| (name, run.to_string()))
        .collect();
    written.sort();
    let mut files = all_files();
    files.retain(|(name, _)| name != MIXTURE);
    assert_eq!(written, files);
}

/// All kinds of failure at all sizes, also those that have no file.
#[test]
fn every_shortest_run_comes_true_and_can_be_told() {
    for (layout, contract) in [
        (Layout::L1, Contract::C2),
        (Layout::L1, Contract::C3),
        (Layout::L2, Contract::C3),
        (Layout::L3, Contract::C3),
    ] {
        let mut cases = Case::of_size(layout, contract, 1);
        if layout != Layout::L2 {
            cases.extend(Case::of_size(layout, contract, 2));
        }
        for case in cases {
            let places = Places::new(case);
            let program = library(&places);
            let mut search = Search::new(&places, &*program);
            let findings = search.run();
            for failure in Failure::ALL {
                let run = search.shortest_run(failure);
                assert_eq!(run.is_some(), findings.failures.contains_key(&failure));
                let Some(run) = run else {
                    continue;
                };
                assert_eq!(WrittenRun::parse(&run.to_string()), Ok(run.clone()));
                let distance = findings.failures[&failure];
                assert_eq!(run.cuts() as u32, distance.cuts);
                let power_ons = replay(&run).unwrap_or_else(|error| panic!("{error}\n{run}"));
                assert_eq!(power_ons.len() as u32, distance.power_ons);
                let story = demo::tell(&run, false).unwrap();
                let widest = story.lines().map(str::len).max();
                assert!(story.is_ascii() && widest <= Some(80), "{story}");
                for sign in ["!", "~"] {
                    let explained = story.matches(&format!("\n    {sign}    ")).count();
                    let used = story.matches(sign).count() - explained;
                    assert_eq!(explained > 0, used > 0, "{sign}\n{story}");
                }
            }
        }
    }
}

/// Two images never have the same letter, however many the application writes.
#[test]
fn a_new_image_gets_a_letter_that_no_other_image_has() {
    let boot = "power on\n  boot returns NOTHING_TO_DO\n  new image in B\n";
    let first_swap = "  ask returns ASKED\npower on\n  boot returns SWAPPED\n  new image in B\n";
    let before = format!("{boot}{first_swap}{}power on\n", boot.repeat(3));
    let text = EXAMPLE.replacen("power on\n", &before, 1);
    let story = demo::tell(&WrittenRun::parse(&text).unwrap(), false).unwrap();
    let written = story.split("The application writes a new image, ").skip(1);
    let letters: String = written.filter_map(|rest| rest.chars().next()).collect();
    assert_eq!(letters, "ZVWUV", "{story}");
}

/// The power fails at all kinds of places. None of these cuts does any harm, only the last one.
#[test]
fn the_story_says_where_the_power_fails() {
    let cuts = [
        ("before step 1, erase T", "just before it erases T"),
        (
            "during step 1, erase T, leaves ONES ONES ONES",
            "while it erases T",
        ),
        ("after step 1, erase T", "right after it erases T"),
        (
            "before step 2, program T[0] X[0][0]",
            "while it copies A to T",
        ),
        (
            "during step 3, program T[1] X[0][1], leaves GARBAGE",
            "while it copies A to T",
        ),
        (
            "after step 3, program T[1] X[0][1]",
            "while it copies A to T",
        ),
        (
            "after step 4, program T[2] X[0][2]",
            "right after it copies A to T",
        ),
        (
            "before step 5, program M[0] ZEROS",
            "just before it sets M[0]",
        ),
        (
            "during step 5, program M[0] ZEROS, leaves ONES",
            "while it sets M[0]",
        ),
    ];
    let lines = cuts.map(|(cut, _)| format!("power on\n  boot is cut {cut}\n"));
    let place = "power on\n  boot is cut during step 5, program M[0] ZEROS, leaves ONES\n";
    let run = WrittenRun::parse(&EXAMPLE.replace(place, &lines.concat())).unwrap();
    assert_eq!(run.cuts(), cuts.len());
    let story = demo::tell(&run, false).unwrap();
    let told = story
        .lines()
        .filter_map(|line| line.trim().strip_prefix("THE POWER FAILS "));
    assert!(told.eq(cuts.map(|(_, told)| format!("{told}."))), "{story}");

    // With two sectors the story does not guess which copy was about to begin.
    let two = EXAMPLE
        .replace("n 1\nU 3", "n 2\nU 6")
        .replace("step 5", "step 8");
    let two = two.replace(
        "leaves ONES\n",
        "leaves ONES\npower on\n  boot is cut before step 1, erase T\n",
    );
    let story = demo::tell(&WrittenRun::parse(&two).unwrap(), false).unwrap();
    assert!(story.contains("A swap is due.\n"), "{story}");
    assert!(story.contains("copies A[0] to T\n"), "{story}");
}

/// Each of these changes makes the replay fail, and the error says where.
#[test]
fn a_wrong_line_does_not_come_true() {
    let changes = [
        // Another result, another step, another operation.
        ("ask returns ASKED", "ask returns ALREADY_DUE", "power on 1"),
        (
            "boot returns NOTHING_TO_DO",
            "boot returns SWAPPED",
            "power on 1",
        ),
        (
            "during step 5, program M[0]",
            "during step 6, program M[0]",
            "power on 2",
        ),
        (
            "during step 5, program M[0]",
            "during step 5, program M[1]",
            "step 5 is program M[0]",
        ),
        (
            "starts step 5",
            "starts step 4",
            "step 4 is program T[2] X[0][2]",
        ),
        (
            "starts step 5",
            "starts step 500",
            "the file does not say so",
        ),
        // After this cut the mark is set, and no forbidden step follows.
        ("leaves ONES", "leaves GARBAGE", "power on 3"),
        // Something happens that the file does not mention.
        (
            "  boot starts step 5, program M[0] ZEROS, not allowed\n",
            "",
            "does not say so",
        ),
        ("  ask returns ASKED\n", "", "power on 2"),
        // A step that is not allowed can be cut, but not be complete.
        (
            "  boot starts step 5, program M[0] ZEROS, not allowed\n",
            "  boot is cut after step 5, program M[0] ZEROS\n  boot starts step 5, program M[0] ZEROS, not allowed\n",
            "so it is never complete",
        ),
        // Another failure than the file promises.
        (
            "failure forbidden-step",
            "failure image-lost",
            "does not end with the failure",
        ),
        (
            "failure forbidden-step",
            "failure wrong-order",
            "does not end with the failure",
        ),
        // The contract allows this step.
        ("contract C2", "contract C1", "power on 3"),
        // Such a file ends with the first step that is not allowed.
        (
            "boot starts step 5, program M[0] ZEROS, not allowed",
            "boot goes on after step 5, program M[0] ZEROS, not allowed, leaves ONES",
            "stands after the failure",
        ),
    ];
    for (old, new, expected) in changes {
        let text = EXAMPLE.replacen(old, new, 1);
        assert_ne!(text, EXAMPLE, "{old}");
        let error = replay(&WrittenRun::parse(&text).unwrap())
            .map(|_| ())
            .unwrap_err();
        assert!(error.contains(expected), "`{new}` gives: {error}");
    }

    let (_, lost) = all_files()
        .into_iter()
        .find(|f| f.0 == "L1_C2_image-lost.txt")
        .unwrap();
    for (old, new, expected) in [
        ("lost A[0]", "lost B[0]", "B[0] is as it should be"),
        ("  lost A[0]\n", "", "does not say which sector is lost"),
        // With this content the second attempt has worked, and nothing goes wrong.
        (
            "not allowed, leaves ONES",
            "not allowed, leaves ZEROS",
            "power on 4",
        ),
        (
            "failure image-lost",
            "failure wrong-order",
            "does not end with the failure",
        ),
    ] {
        let text = lost.replacen(old, new, 1);
        assert_ne!(text, lost, "{old}");
        let error = replay(&WrittenRun::parse(&text).unwrap())
            .map(|_| ())
            .unwrap_err();
        assert!(error.contains(expected), "`{new}` gives: {error}");
    }

    let (_, shaky) = all_files()
        .into_iter()
        .find(|f| f.0 == "L2_C3_image-lost.txt")
        .unwrap();
    for (old, new, expected) in [
        (
            "  read 5 of ask, R[1][0], shows 1\n",
            "",
            "read 5 is of R[1][0]",
        ),
        (
            "read 5 of ask, R[1][0]",
            "read 4 of ask, R[0][0]",
            "read 5 is of R[1][0]",
        ),
        (
            "read 5 of ask, R[1][0], shows 1",
            "read 5 of ask, R[1][0], shows GARBAGE",
            "power on 3",
        ),
        (
            "  lost B[0]\n",
            "power on\n  boot returns NOTHING_TO_DO\n  lost B[0]\n",
            "power on 3: the file goes on after the failure",
        ),
    ] {
        let text = shaky.replacen(old, new, 1);
        assert_ne!(text, shaky, "{old}");
        let error = replay(&WrittenRun::parse(&text).unwrap())
            .map(|_| ())
            .unwrap_err();
        assert!(error.contains(expected), "`{new}` gives: {error}");
    }
}

/// The application writes a new image after a boot that has left two complete images, and once.
#[test]
fn a_new_image_in_a_wrong_place_is_noticed() {
    let (_, renewed) = all_files()
        .into_iter()
        .find(|f| f.0 == "L3_C3_image-lost.txt")
        .unwrap();
    let line = "  new image in B\n";
    let boot = "  boot returns NOTHING_TO_DO\n";
    let after_ask = format!("  ask returns ASKED\n{line}");
    let lost = "  boot returns SWAPPED\n  lost B[0]\n";
    let after_loss = format!("  boot returns SWAPPED\n{line}power on\n{boot}  lost B[0]\n");
    let does_not_happen = "`new image in B` does not happen";
    for (old, new, expected) in [
        // Without the new image the last copy is made twice, which does no harm.
        (line, "", "does not end with the failure"),
        (line, &line.repeat(2), does_not_happen),
        ("  ask returns ASKED\n", &after_ask, does_not_happen),
        (boot, &format!("{line}{boot}"), "the file does not say so"),
        (
            lost,
            &after_loss,
            "power on 4: the file goes on after the failure",
        ),
    ] {
        let text = renewed.replacen(old, new, 1);
        assert_ne!(text, renewed, "{old}");
        let error = replay(&WrittenRun::parse(&text).unwrap())
            .map(|_| ())
            .unwrap_err();
        assert!(error.contains(expected), "`{new}` gives: {error}");
    }
    let text = renewed.replacen("in B", "in A", 1);
    let error = WrittenRun::parse(&text).unwrap_err();
    assert!(error.contains("cannot read `new image in A`"), "{error}");
}

/// The largest sectors that the format allows. A boot that copies them is long, but it ends.
#[test]
fn a_run_with_large_sectors_comes_true() {
    let text = "\
        layout L1\n\
        contract C2\n\
        n 3\n\
        U 65536\n\
        failure forbidden-step\n\
        \n\
        power on\n\
        boot returns NOTHING_TO_DO\n\
        ask returns ASKED\n\
        power on\n\
        boot returns SWAPPED\n\
        ask returns ASKED\n\
        power on\n\
        boot is cut during step 65538, program M[0] ZEROS, leaves ONES\n\
        power on\n\
        boot starts step 65538, program M[0] ZEROS, not allowed\n";
    assert_eq!(
        replay(&WrittenRun::parse(text).unwrap()).map(|power_ons| power_ons.len()),
        Ok(4)
    );
}

#[test]
fn text_that_is_no_run_is_refused_with_the_number_of_the_line() {
    for (old, new, expected) in [
        ("layout L1", "layout L4", "line 2: cannot read `layout L4`"),
        ("n 1\n", "n 1\nn 1\n", "line 5: cannot read `n 1`"),
        ("n 1\n", "n +1\n", "line 4: cannot read `n +1`"),
        ("during step 5", "during step 05", "line 12: cannot read"),
        (
            "program M[0] ZEROS, leaves",
            "program M[+0] ZEROS, leaves",
            "line 12: cannot read",
        ),
        ("U 3", "U 2", "line 8: n or U is too small or too large"),
        ("U 3", "U 65537", "line 8: n or U is too small or too large"),
        ("n 1\n", "n 0\n", "line 8: n or U is too small or too large"),
        (
            "n 1\n",
            "n 4294967295\n",
            "line 8: n or U is too small or too large",
        ),
        ("n 1\n", "", "line 7: the line `n ..` is missing"),
        (
            "failure forbidden-step\n",
            "",
            "the line `failure ..` is missing",
        ),
        (
            "program M[0] ZEROS, leaves",
            "program M[3] ZEROS, leaves",
            "line 12: cannot read",
        ),
        (
            "program M[0] ZEROS, leaves",
            "program G[0][0] 0, leaves",
            "line 12: cannot read",
        ),
        ("leaves ONES", "leaves NOTHING", "line 12: cannot read"),
        ("leaves ONES", "leaves 4", "line 12: cannot read"),
        ("leaves ONES", "leaves X[1][0]", "line 12: cannot read"),
        ("leaves ONES", "leaves Y[0][3]", "line 12: cannot read"),
        ("leaves ONES", "leaves X[256][0]", "line 12: cannot read"),
        ("leaves ONES", "leaves ONES ONES", "should list 1 contents"),
        ("boot returns", "boots return", "line 9: cannot read"),
        ("is cut during", "is cut while", "line 12: cannot read"),
    ] {
        let text = EXAMPLE.replacen(old, new, 1);
        assert_ne!(text, EXAMPLE, "{old}");
        let error = WrittenRun::parse(&text).unwrap_err();
        assert!(error.contains(expected), "`{new}` gives: {error}");
    }
}
