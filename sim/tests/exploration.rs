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

/// Power-on states and cuts tried of the cases that hold.
const COUNTED: [(Layout, u32, u32, u64, u64); 6] = [
    (Layout::L1, 1, 3, 1_900, 105_252),
    (Layout::L2, 1, 1, 492, 30_948),
    (Layout::L2, 1, 2, 8_339, 630_224),
    (Layout::L3, 1, 2, 16_667, 1_760_484),
    (Layout::L3, 1, 3, 44_955, 5_697_904),
    (Layout::L3, 1, 4, 99_077, 17_423_854),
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
    assert_eq!(outcomes.len(), 18);
    for Outcome { case, findings, .. } in &outcomes {
        // Smallest numbers of cuts: a forbidden step, the wrong order, a lost image.
        let expected = match (case.contract, case.layout) {
            (Contract::C2 | Contract::C3, Layout::L1) => [Some(1), Some(1), Some(1)],
            (Contract::C3, Layout::L2) => [None, Some(1), Some(1)],
            (Contract::C3, Layout::L3) => [None, Some(1), Some(2)],
            _ => [None, None, None],
        };
        assert_eq!(cuts(findings), expected, "{case:?}");
        if case.should_hold() {
            assert!(findings.holds(), "{case:?} {findings:?}");
            let (.., states, cuts_tried) = COUNTED
                .into_iter()
                .find(|(layout, n, units, ..)| {
                    (*layout, *n, *units) == (case.layout, case.image_sectors, case.units)
                })
                .expect("a counted case");
            assert_eq!(
                (findings.states, findings.cuts_tried),
                (states, cuts_tried),
                "{case:?}"
            );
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
        (Layout::L3, Contract::C3, [None, Some(1), Some(2)]),
    ] {
        for case in Case::of_size(layout, contract, 2) {
            assert_eq!(cuts(&Outcome::of(case).findings), expected, "{case:?}");
        }
    }
}
