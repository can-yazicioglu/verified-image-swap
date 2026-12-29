//! The search on the small sizes, with exact numbers. A change of the library, of the simulated
//! flash or of the search that changes a single state shows up here.
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::device::library;
use power_cuts::due::Failure;
use power_cuts::explore::{cases, Outcome};
use power_cuts::places::Places;
use power_cuts::search::{Findings, Search};

fn case(layout: Layout, contract: Contract, image_sectors: u32, units: u32) -> Case {
    Case {
        layout,
        contract,
        image_sectors,
        units,
    }
}

/// Power-on states of the cases that hold, and all ways to cut the runs that start there.
const COUNTED: [(Layout, Contract, u32, u32, u64, u64); 17] = [
    (Layout::L1, Contract::C1, 1, 3, 2_140, 154_832),
    (Layout::L2, Contract::C1, 1, 1, 732, 55_944),
    (Layout::L2, Contract::C1, 1, 2, 9_384, 841_968),
    (Layout::L3, Contract::C1, 1, 2, 18_549, 2_430_150),
    (Layout::L3, Contract::C1, 1, 3, 48_569, 7_881_358),
    (Layout::L3, Contract::C1, 1, 4, 106_175, 24_724_846),
    (Layout::L2, Contract::C2, 1, 1, 522, 39_204),
    (Layout::L2, Contract::C2, 1, 2, 8_592, 767_520),
    (Layout::L3, Contract::C2, 1, 2, 17_501, 2_280_536),
    (Layout::L3, Contract::C2, 1, 3, 47_255, 7_636_424),
    (Layout::L3, Contract::C2, 1, 4, 103_853, 24_131_968),
    (Layout::Trial, Contract::C1, 1, 2, 52_424, 7_836_026),
    (Layout::Trial, Contract::C1, 1, 3, 139_136, 26_379_930),
    (Layout::Trial, Contract::C1, 1, 7, 3_374_130, 5_228_869_396),
    (Layout::Trial, Contract::C2, 1, 2, 49_580, 7_387_252),
    (Layout::Trial, Contract::C2, 1, 3, 135_248, 25_569_728),
    (Layout::Trial, Contract::C2, 1, 7, 3_324_882, 5_151_023_086),
];

fn cuts(findings: &Findings) -> [Option<u32>; 3] {
    Failure::ALL.map(|failure| {
        findings
            .failures
            .get(&failure)
            .map(|distance| distance.cuts)
    })
}

#[test]
fn quick_exploration() {
    let outcomes: Vec<Outcome> = cases(true).into_iter().map(Outcome::of).collect();
    assert_eq!(outcomes.len(), 27);
    for Outcome { case, findings, .. } in &outcomes {
        // Smallest numbers of cuts: a forbidden step, the wrong order, a lost image.
        let expected = match (case.contract, case.layout) {
            (Contract::C2 | Contract::C3, Layout::L1) => [Some(1), Some(1), Some(1)],
            (Contract::C3, _) => [None, Some(1), Some(1)],
            _ => [None, None, None],
        };
        assert_eq!(cuts(findings), expected, "{case:?}");
        if case.should_hold() {
            assert!(findings.holds(), "{case:?} {findings:?}");
            let size = (case.image_sectors, case.units);
            let (.., states, ways) = COUNTED
                .into_iter()
                .find(|(layout, contract, n, units, ..)| {
                    (*layout, *contract, (*n, *units)) == (case.layout, case.contract, size)
                })
                .expect("a counted case");
            assert_eq!((findings.states, findings.cuts), (states, ways), "{case:?}");
        }
    }
    assert!(outcomes
        .iter()
        .all(|outcome| outcome.is_as_expected() && outcome.surprise.is_none()));
}

/// The torn contents of a sector are kept together until the library looks at them. This saves
/// time and must not change anything else.
#[test]
fn keeping_torn_contents_together_changes_no_number() {
    let sizes = [
        case(Layout::L1, Contract::C1, 1, 3),
        case(Layout::L1, Contract::C2, 1, 3),
        case(Layout::L1, Contract::C1, 2, 6),
        case(Layout::L2, Contract::C2, 2, 1),
        case(Layout::L3, Contract::C2, 1, 2),
        case(Layout::L3, Contract::C2, 1, 3),
        case(Layout::L3, Contract::C3, 1, 4),
        case(Layout::Trial, Contract::C2, 1, 3),
    ];
    for case in sizes {
        let places = Places::new(case);
        let program = library(&places);
        let together = Search::new(&places, &*program).run();
        let one_by_one = Search::new(&places, &*program).one_by_one().run();
        assert_eq!(together.failures, one_by_one.failures, "{case:?}");
        if together.holds() {
            assert_eq!(together, one_by_one, "{case:?}");
        }
    }
}

/// Larger images do not change the smallest numbers of cuts.
#[test]
fn a_second_sector_breaks_nothing_new() {
    for (layout, contract, expected) in [
        (Layout::L1, Contract::C2, [Some(1), Some(1), Some(1)]),
        (Layout::L1, Contract::C3, [Some(1), Some(1), Some(1)]),
        (Layout::L3, Contract::C3, [None, Some(1), Some(1)]),
    ] {
        for case in Case::of_size(layout, contract, 2) {
            assert_eq!(cuts(&Outcome::of(case).findings), expected, "{case:?}");
        }
    }
}
