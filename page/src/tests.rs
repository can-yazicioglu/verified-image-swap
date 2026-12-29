//! What a visitor can do on the page, done by a test.
use crate::life::{Life, Move, Run};
use crate::pictures::Pictures;
use power_cuts::case::{Contract, Layout};
use power_cuts::replay::replay;
use power_cuts::written::WrittenRun;

const BOOT: u32 = 0;
const ASK: u32 = 1;
const CONFIRM: u32 = 2;
const FINE: u32 = 0;
const LOST: u32 = 2;

/// All pairs of a layout and a contract, and whether it is proved that they hold.
fn pairs() -> impl Iterator<Item = (u32, u32, bool)> {
    let layouts = 1..=Layout::ALL.len() as u32;
    layouts.flat_map(|layout| {
        (1..=Contract::ALL.len() as u32).map(move |contract| {
            let holds = Life::new(layout, contract).places.case.should_hold();
            (layout, contract, holds)
        })
    })
}

#[test]
fn random_cuts_do_harm_only_where_nothing_is_proved() {
    for (layout, contract, holds) in pairs() {
        for seed in 0..20 {
            let harm = Life::new(layout, contract).cut_at_random(2_000, seed);
            assert_eq!(harm.is_none(), holds, "L{layout} under C{contract}");
            if let Some((cuts, life)) = harm {
                assert!(cuts > 0 && !life.written().is_empty());
            }
        }
    }
}

#[test]
fn the_shortest_ways_to_lose_an_image() {
    for (layout, contract, holds) in pairs() {
        let mut life = Life::new(layout, contract);
        let (mut cuts, mut last) = (0, FINE);
        for step in life.shortest() {
            match step {
                Move::Run(run) => {
                    cuts += u32::from(run.cut.is_some());
                    last = life.accept(run);
                }
                Move::NewImage => assert_ne!(life.write_new_image(), 0),
            }
        }
        assert_eq!(cuts, u32::from(!holds), "L{layout} under C{contract}");
        assert_eq!(last, if holds { FINE } else { LOST });
        assert_eq!(life.written().is_empty(), holds);
    }
}

/// What the page writes down is a file that comes true on the library, and names the same failure.
#[test]
fn a_life_that_went_wrong_can_be_replayed() {
    let mut replayed = 0;
    for (layout, contract, _) in pairs().filter(|(.., holds)| !holds) {
        for seed in 0..40 {
            let mut life = Life::new(layout, contract);
            let mut call = ASK;
            for i in 0..60_u32 {
                let seed = seed * 1_000 + i;
                let steps = life.try_call(call, 0, 0, seed).steps();
                let cut_at = if steps > 0 {
                    seed.wrapping_mul(2_654_435_761) % (steps + 1)
                } else {
                    0
                };
                let run = life.try_call(call, cut_at, seed % 3, seed);
                call = if run.cut.is_none() && call == BOOT {
                    // Without a trial a confirmation does nothing, and only one layout has trials.
                    [ASK, CONFIRM][(layout == 4 && seed % 5 < 2) as usize]
                } else {
                    BOOT
                };
                if life.accept(run) != FINE {
                    break;
                }
                if call == ASK && seed % 7 == 0 {
                    life.write_new_image();
                }
            }
            let text = life.written();
            if !text.is_empty() {
                let run = WrittenRun::parse(&text).unwrap();
                replay(&run).unwrap_or_else(|error| panic!("{error}\n{text}"));
                assert_eq!(run.to_string(), text);
                replayed += 1;
            }
        }
    }
    assert!(replayed > 100, "{replayed}");
}

/// The last picture of a run without what it says about the step.
fn last_flash(pictures: &Pictures) -> Vec<u8> {
    let each = pictures.bytes_each() as usize;
    pictures.bytes()[pictures.bytes().len() - each + 4..].to_vec()
}

/// A cut run looks like the uncut one up to the cut, and its last picture says that the power has failed.
#[test]
fn a_cut_run_looks_like_the_uncut_one_before() {
    for (layout, contract, _) in pairs() {
        let mut life = Life::new(layout, contract);
        for call in [ASK, BOOT, CONFIRM, BOOT, ASK, BOOT] {
            if call == CONFIRM && layout != 4 {
                continue;
            }
            let whole = life.try_call(call, 0, 0, 7);
            let pictures = Pictures::of(&life, &whole);
            let each = pictures.bytes_each() as usize;
            assert_eq!(pictures.steps(), whole.steps());
            for cut_at in 1..=whole.steps() {
                let cut = Pictures::of(&life, &life.try_call(call, cut_at, 2, 7));
                let same = cut_at as usize * each;
                assert_eq!(cut.steps(), cut_at);
                assert_eq!(cut.bytes()[..same], pictures.bytes()[..same]);
                assert_eq!(cut.bytes()[same + 3] % 2, 1);
            }
            life.accept(whole);
        }
    }
}

/// The last picture of each run is the flash as the run has left it.
#[test]
fn pictures_show_what_the_flash_holds() {
    for (layout, contract, _) in pairs() {
        for seed in 0..200 {
            let mut life = Life::new(layout, contract);
            let mut call = ASK;
            for round in 0..10 {
                let seed = seed * 10 + round;
                let steps = life.try_call(call, 0, 0, seed).steps();
                let cut_at = seed.wrapping_mul(2_654_435_761) % (2 * steps + 1);
                let run = life.try_call(call, cut_at % (steps + 1), seed % 3, seed);
                call = if run.cut.is_none() && call == BOOT {
                    seed % 2
                } else {
                    BOOT
                };
                let last = last_flash(&Pictures::of(&life, &run));
                life.accept(run);
                let then = last_flash(&Pictures::at_rest(&life));
                assert_eq!(last, then, "L{layout} under C{contract}");
            }
        }
    }
}

/// What the slots show, as the version that all their units have, or 0.
fn versions(life: &Life) -> [u8; 2] {
    let units = life.units() as usize;
    [0, units].map(|first| {
        let slot = &life.flash.version[first..][..units];
        let all_the_same = slot.iter().all(|version| *version == slot[0]);
        if all_the_same {
            slot[0]
        } else {
            0
        }
    })
}

#[test]
fn versions_follow_the_data() {
    for (layout, contract, _) in pairs() {
        let mut life = Life::new(layout, contract);
        let call = |life: &mut Life, call, cut_at| {
            let run = life.try_call(call, cut_at, 2, 1);
            life.accept(run)
        };
        assert_eq!(versions(&life), [1, 2]);
        call(&mut life, ASK, 0);
        call(&mut life, BOOT, 0);
        assert_eq!(versions(&life), [2, 1]);
        if layout == 4 {
            // The old image has to stay until the new one has confirmed itself.
            assert_eq!(life.write_new_image(), 0);
            call(&mut life, CONFIRM, 0);
            call(&mut life, BOOT, 0);
        }
        assert_eq!([life.write_new_image(), life.write_new_image()], [3, 4]);
        assert_eq!(versions(&life), [2, 4]);
        call(&mut life, ASK, 0);
        // The power fails in the middle of a copy, so one of the slots is not complete.
        let steps = life.try_call(BOOT, 0, 0, 1).steps();
        call(&mut life, BOOT, steps - 2);
        assert!(versions(&life).contains(&0));
        if layout != 1 || contract == 1 {
            call(&mut life, BOOT, 0);
            assert_eq!(versions(&life), [4, 2], "L{layout} under C{contract}");
        }
    }
}

/// A cut in the copy of an outdated image leaves garbage, or a finished unit, as the visitor likes.
#[test]
fn a_cut_leaves_what_the_visitor_wants() {
    let copied = |damage| {
        let mut life = Life::new(1, 2);
        for (call, cut_at) in [(ASK, 0), (BOOT, 18), (BOOT, 0)] {
            let run = life.try_call(call, cut_at, 0, 1);
            life.accept(run);
        }
        // The last copy was cut and has been repeated, from a scratch sector that still holds version 1.
        assert_eq!(life.write_new_image(), 3);
        let run = life.try_call(BOOT, 3, damage, 1);
        life.accept(run);
        let units = life.units() as usize;
        life.flash.version[units..2 * units].to_vec()
    };
    assert_eq!(
        [0, 1, 2].map(copied),
        [[1, 0, 0, 0], [1, 1, 0, 0], [1, 0, 0, 0]]
    );
}

/// An outdated copy that comes back is shown as what it is.
#[test]
fn an_old_image_comes_back_over_a_new_one() {
    let mut life = Life::new(3, 3);
    let moves = life.shortest();
    assert!(moves.iter().any(|step| matches!(step, Move::NewImage)));
    let mut newest = 2;
    for step in moves {
        match step {
            Move::Run(run) => _ = life.accept(run),
            Move::NewImage => newest = life.write_new_image(),
        }
    }
    assert_eq!((newest, versions(&life)), (3, [2, 1]));
    assert_eq!(life.write_new_image(), 0);
}

#[test]
fn a_run_ends_as_the_library_says() {
    let mut life = Life::new(3, 2);
    let mut end = |call, cut_at| {
        let run: Run = life.try_call(call, cut_at, 0, 1);
        let end = run.end_as_number();
        assert_eq!(life.accept(run), FINE);
        end
    };
    // Asked, already due, cut, swapped, nothing to do.
    assert_eq!([end(ASK, 0), end(ASK, 0)], [3, 2]);
    assert_eq!([end(BOOT, 5), end(BOOT, 0), end(BOOT, 0)], [4, 1, 0]);
}

#[test]
fn a_trial_ends_as_the_library_says() {
    let mut life = Life::new(4, 2);
    let mut end = |call, cut_at| {
        let run: Run = life.try_call(call, cut_at, 0, 1);
        let end = run.end_as_number();
        assert_eq!(life.accept(run), FINE);
        end
    };
    // No trial, asked, on trial, went back.
    assert_eq!([end(CONFIRM, 0), end(ASK, 0)], [7, 3]);
    assert_eq!([end(BOOT, 0), end(BOOT, 0)], [5, 6]);
    // Asked, on trial, confirmed, nothing to do.
    assert_eq!([end(ASK, 0), end(BOOT, 0)], [3, 5]);
    assert_eq!([end(CONFIRM, 0), end(BOOT, 0)], [8, 0]);
}
