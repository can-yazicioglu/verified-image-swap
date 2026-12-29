//! The table of results: all cases, what the search has found in each, and the same as JSON.
use crate::case::{Case, Contract, Layout};
use crate::device::{library, Program};
use crate::due::Failure;
use crate::floor;
use crate::places::Places;
use crate::search::{Findings, Search, Work};
use crate::written::WrittenRun;

/// All cases in the order of the table, or only those with images of one sector.
pub fn cases(quick: bool) -> Vec<Case> {
    let largest = if quick { 1 } else { 3 };
    let mut cases = Vec::new();
    for contract in Contract::ALL {
        for layout in Layout::ALL {
            for image_sectors in 1..=largest {
                cases.extend(Case::of_size(layout, contract, image_sectors));
            }
        }
    }
    cases
}

/// A case and what the search has found.
pub struct Outcome {
    pub case: Case,
    pub findings: Findings,
    pub work: Work,
    /// The shortest run to a failure, if the case should hold.
    pub surprise: Option<WrittenRun>,
}

impl Outcome {
    /// The search with the library that is compiled for this computer.
    pub fn of(case: Case) -> Outcome {
        Outcome::with(case, library)
    }

    /// The same search with the program that this function gives for the places.
    pub fn with<'a>(case: Case, program: impl FnOnce(&Places) -> Box<dyn Program + 'a>) -> Outcome {
        let places = Places::new(case);
        let program = program(&places);
        let mut search = Search::new(&places, &*program);
        let findings = search.run();
        let work = search.work();
        let first = findings
            .failures
            .iter()
            .min_by_key(|(_, distance)| **distance);
        let surprise = first
            .filter(|_| case.should_hold())
            .and_then(|(&failure, _)| search.shortest_run(failure));
        Outcome {
            case,
            findings,
            work,
            surprise,
        }
    }

    pub fn is_as_expected(&self) -> bool {
        self.findings.holds() == self.case.should_hold() && !self.findings.has_misbehaved()
    }

    /// Whether both searches have found the same and have needed the same runs for it.
    pub fn is_same_as(&self, other: &Outcome) -> bool {
        (&self.case, &self.findings, &self.work) == (&other.case, &other.findings, &other.work)
    }

    fn verdict(&self) -> &'static str {
        match self.findings.holds() {
            true => "holds",
            false => "broken",
        }
    }

    /// States and cuts are counted for cases that hold. The search of a broken case stops early.
    fn counted(&self, number: u64) -> Option<u64> {
        self.findings.holds().then_some(number)
    }

    /// The smallest number of cuts until this failure.
    fn cuts_until(&self, failure: Failure) -> Option<u64> {
        let distance = self.findings.failures.get(&failure)?;
        Some(distance.cuts.into())
    }

    /// A failure of another kind, if there is no other reason why the case is broken, or if it is wrong
    /// on any flash.
    fn other_failure(&self) -> Option<String> {
        let (distance, fault) = self.findings.fault.as_ref()?;
        let counts = self.findings.failures.is_empty() || fault.is_always_wrong();
        counts.then(|| match distance.cuts {
            0 => format!("{fault}, without a cut"),
            1 => format!("{fault}, after 1 cut"),
            cuts => format!("{fault}, after {cuts} cuts"),
        })
    }

    /// One line of the table, and more if something is not as it should be.
    pub fn row(&self) -> String {
        let states = readable(self.counted(self.findings.states));
        let cuts = readable(self.counted(self.findings.cuts));
        let [step, order, lost] = Failure::ALL.map(|failure| match self.cuts_until(failure) {
            None if !self.findings.is_complete => "?".to_string(),
            cuts => readable(cuts),
        });
        let mut row = columns(
            &format!("{:?} under {:?}", self.case.layout, self.case.contract),
            [
                &self.case.image_sectors.to_string(),
                &self.case.units.to_string(),
                &states,
                &cuts,
            ],
            self.verdict(),
            [&step, &order, &lost],
        );
        if let Some(other) = self.other_failure() {
            row.push_str(&format!("\n    {other}"));
        }
        if !self.is_as_expected() {
            row.push_str("\n    THIS IS NOT AS EXPECTED.");
        }
        row
    }

    /// One object of the JSON file. What is not counted or not found is null.
    fn json(&self) -> String {
        let number = |number: Option<u64>| number.map_or("null".to_string(), |n| n.to_string());
        let string = |text: &str| {
            let plain = |c: char| (c == ' ' || c.is_ascii_graphic()) && c != '"' && c != '\\';
            format!("\"{}\"", text.replace(|c| !plain(c), "'"))
        };
        let findings = &self.findings;
        let fields = [
            ("layout", string(&format!("{:?}", self.case.layout))),
            ("contract", string(&format!("{:?}", self.case.contract))),
            ("n", self.case.image_sectors.to_string()),
            ("U", self.case.units.to_string()),
            ("verdict", string(self.verdict())),
            ("power_on_states", number(self.counted(findings.states))),
            ("cuts", number(self.counted(findings.cuts))),
            ("runs", number(self.counted(self.work.runs))),
            ("cut_runs", number(self.counted(self.work.cut_runs))),
            (
                "forbidden_step",
                number(self.cuts_until(Failure::ForbiddenStep)),
            ),
            ("wrong_order", number(self.cuts_until(Failure::WrongOrder))),
            ("image_lost", number(self.cuts_until(Failure::ImageLost))),
            (
                "other_failure",
                self.other_failure()
                    .map_or("null".to_string(), |text| string(&text)),
            ),
        ];
        let fields = fields.map(|(key, value)| format!("\"{key}\": {value}"));
        format!("{{{}}}", fields.join(", "))
    }
}

/// What stands above the rows.
pub fn head() -> String {
    let legend = "\
        Each row is a search through everything that power cuts can lead to, for images\n\
        of n sectors with U units each.\n\
        \n\
        states      what the flash can hold when the power comes on\n\
        cuts        all ways to cut the runs that start in these states, counted and\n\
        \x20           not made one by one\n\
        step        cuts until the library starts a step that is not allowed\n\
        order       cuts until a boot returns with the images in the wrong order\n\
        lost        cuts until a boot returns and an image is lost\n\
        -           cannot happen, or not counted because the case is broken\n";
    let titles = columns(
        "layout",
        ["n", "U", "states", "cuts"],
        "verdict",
        ["step", "order", "lost"],
    );
    format!("{legend}\n{titles}")
}

fn columns(name: &str, sizes: [&str; 4], verdict: &str, cuts: [&str; 3]) -> String {
    let [n, units, states, tried] = sizes;
    let [step, order, lost] = cuts;
    let sizes = format!("{n:>2}{units:>4}{states:>13}{tried:>19}");
    let cuts = format!("{step:>6}{order:>6}{lost:>6}");
    format!("{name:<14}{sizes}  {verdict:<7}{cuts}")
}

/// What stands below the rows: the verdicts of all sizes together.
pub fn summary(outcomes: &[Outcome]) -> String {
    let mut text = format!("\n{:5}{:>10}{:>10}{:>10}\n", "", "C1", "C2", "C3");
    for layout in Layout::ALL {
        let verdicts = Contract::ALL.map(|contract| {
            let mut sizes = outcomes
                .iter()
                .filter(|o| (o.case.layout, o.case.contract) == (layout, contract));
            match sizes.all(|outcome| outcome.findings.holds()) {
                true => "holds",
                false => "broken",
            }
        });
        let [c1, c2, c3] = verdicts;
        let name = format!("{layout:?}");
        text.push_str(&format!("{name:5}{c1:>10}{c2:>10}{c3:>10}\n"));
    }
    match outcomes
        .iter()
        .filter(|outcome| !outcome.is_as_expected())
        .count()
    {
        0 => text.push_str(
            "\n\
            What holds is proved as well, see `make verify`. For each one that is broken\n\
            there is a run in counterexamples/, and `make demo` tells one of them.\n",
        ),
        wrong => text.push_str(&format!("\n{wrong} cases are not as expected.\n")),
    }
    if let Some(run) = outcomes
        .iter()
        .find_map(|outcome| outcome.surprise.as_ref())
    {
        text.push_str(&format!(
            "The first of them, as a file for `replay` and `demo`:\n\n{run}"
        ));
    }
    text
}

/// All outcomes as JSON, one case per line.
pub fn json(outcomes: &[Outcome], versions: &[floor::Findings]) -> String {
    let list = |name: &str, lines: Vec<String>| {
        let lines: Vec<String> = lines.iter().map(|line| format!("    {line}")).collect();
        format!("  \"{name}\": [\n{}\n  ]", lines.join(",\n"))
    };
    let number = |number: Option<u64>| number.map_or("null".to_string(), |n| n.to_string());
    let version = |found: &floor::Findings| {
        let (states, cuts) = found.counted.unzip();
        let numbers = [
            ("power_on_states", states),
            ("cuts", cuts),
            ("goes_down", found.goes_down.map(u64::from)),
            ("too_high", found.too_high.map(u64::from)),
        ];
        let numbers = numbers.map(|(key, value)| format!("\"{key}\": {}", number(value)));
        let (contract, units, verdict) = (found.contract, found.units, found.verdict());
        let size = format!("\"contract\": \"{contract:?}\", \"U\": {units}");
        format!(
            "{{{size}, \"verdict\": \"{verdict}\", {}}}",
            numbers.join(", ")
        )
    };
    let lists = [
        list("cases", outcomes.iter().map(Outcome::json).collect()),
        list("lowest_version", versions.iter().map(version).collect()),
    ];
    format!("{{\n{}\n}}\n", lists.join(",\n"))
}

/// A number with commas, or a dash.
pub fn readable(number: Option<u64>) -> String {
    let Some(number) = number else {
        return "-".to_string();
    };
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
