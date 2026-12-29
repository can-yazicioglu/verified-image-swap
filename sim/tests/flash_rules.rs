//! The rules of the simulated flash, one by one.
use image_swap::Flash;
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::content::{Content, Image, Unit};
use power_cuts::device::{Call, Device, End, Fault, Program, Reply};
use power_cuts::flash::{Cut, Event, Fate, Op, SimFlash, Stop};
use power_cuts::places::{Places, Sector};

const ONES: Content = Content::ONES;
const ZEROS: Content = Content::ZEROS;
const GARBAGE: Content = Content::GARBAGE;
const SEVEN: Content = Content::number(7);

/// Everything goes well, except for what a test asks for.
#[derive(Default)]
struct Plan {
    cut: Option<(u32, Cut)>,
    /// What the reads of shaky units show, one after the other.
    shown: Vec<Content>,
    /// What a step leaves that is not allowed. Without this the run stops there.
    forbidden: Option<Content>,
}

impl Fate for Plan {
    fn power(&mut self, step: u32, _op: Op) -> Option<Cut> {
        self.cut
            .clone()
            .filter(|cut| cut.0 == step)
            .map(|cut| cut.1)
    }

    fn shaky_read(&mut self, _: u32, _: Sector, _: u32, _: Content) -> Content {
        self.shown.remove(0)
    }

    fn forbidden(&mut self, _: u32, _: Op, _: Content) -> Option<Content> {
        self.forbidden
    }
}

/// A flash with the sectors of L1: the marks M and the flag F, three units in each sector.
struct Bench {
    places: Places,
    memory: Vec<Unit>,
}

impl Bench {
    fn new(contract: Contract) -> Bench {
        let places = Places::new(Case {
            layout: Layout::L1,
            contract,
            image_sectors: 1,
            units: 3,
        });
        let memory = places.at_the_start();
        Bench { places, memory }
    }

    /// Switches the power on, lets a test work on the flash, and switches it off again.
    fn with<T>(&mut self, mut plan: Plan, work: impl FnOnce(&mut SimFlash) -> T) -> T {
        let mut events = Vec::new();
        work(&mut SimFlash::new(
            &self.places,
            &mut self.memory,
            &mut plan,
            &mut events,
        ))
    }

    fn number(&self, sector: Sector) -> u32 {
        self.places.number_of(sector)
    }

    fn units(&self, sector: Sector) -> &[Unit] {
        &self.memory[3 * self.places.index_of(sector)..][..3]
    }

    /// Erases M without a cut.
    fn erase_marks(&mut self) {
        let m = self.number(Sector::M);
        self.with(Plan::default(), |flash| flash.erase(m)).unwrap();
        assert_eq!(self.units(Sector::M), [Unit::ERASED; 3]);
    }

    /// Everything but this sector is as it was at the start.
    fn only_changed(&self, changed: Sector) {
        let start = self.places.at_the_start();
        for (index, &sector) in self.places.sectors.iter().enumerate() {
            let units = 3 * index..3 * index + 3;
            assert!(
                sector == changed || self.memory[units.clone()] == start[units],
                "{sector}"
            );
        }
    }
}

fn cut(step: u32, cut: Cut) -> Plan {
    Plan {
        cut: Some((step, cut)),
        ..Plan::default()
    }
}

/// A unit that takes nothing more before the next erase.
fn used(content: Content) -> Unit {
    Unit::programmed(content)
}

fn shaky(content: Content) -> Unit {
    Unit {
        shaky: true,
        ..used(content)
    }
}

#[test]
fn at_the_start_no_unit_takes_anything_and_only_the_images_are_complete() {
    let bench = Bench::new(Contract::C1);
    let image = |image| [0, 1, 2].map(|unit| used(Content::of_image(image, 0, unit)));
    assert_eq!(bench.units(Sector::A(0)), image(Image::X));
    assert_eq!(bench.units(Sector::B(0)), image(Image::Y));
    for sector in [Sector::T, Sector::M, Sector::F] {
        assert_eq!(bench.units(sector), [used(GARBAGE); 3]);
    }
}

#[test]
fn an_erase_leaves_ones_that_take_anything() {
    let mut bench = Bench::new(Contract::C2);
    bench.erase_marks();
    bench.only_changed(Sector::M);
}

#[test]
fn a_program_step_changes_one_unit_and_uses_it_up() {
    let mut bench = Bench::new(Contract::C2);
    bench.erase_marks();
    let m = bench.number(Sector::M);
    bench
        .with(Plan::default(), |flash| flash.program(m, 1, &SEVEN.0))
        .unwrap();
    assert_eq!(
        bench.units(Sector::M),
        [Unit::ERASED, used(SEVEN), Unit::ERASED]
    );
    bench.only_changed(Sector::M);
}

#[test]
fn a_read_gives_the_content_and_changes_nothing() {
    let mut bench = Bench::new(Contract::C2);
    let a = bench.number(Sector::A(0));
    let read = bench
        .with(Plan::default(), |flash| flash.read(a, 2))
        .unwrap();
    assert_eq!(Content(read), Content::of_image(Image::X, 0, 2));
    assert_eq!(bench.memory, bench.places.at_the_start());
}

#[test]
fn a_cut_during_an_erase_leaves_anything_and_no_unit_takes_anything() {
    for (contract, unit) in [(Contract::C1, used as fn(_) -> _), (Contract::C3, shaky)] {
        let mut bench = Bench::new(contract);
        let m = bench.number(Sector::M);
        let torn = Cut::During(vec![ONES, GARBAGE, SEVEN]);
        let result = bench.with(cut(1, torn), |flash| flash.erase(m));
        assert_eq!(result, Err(Stop::PowerCut));
        assert_eq!(
            bench.units(Sector::M),
            [unit(ONES), unit(GARBAGE), unit(SEVEN)]
        );
        bench.only_changed(Sector::M);
    }
}

#[test]
fn a_cut_during_a_program_step_leaves_anything_in_this_unit() {
    for (contract, unit) in [(Contract::C2, used as fn(_) -> _), (Contract::C3, shaky)] {
        for content in [ONES, GARBAGE, SEVEN, ZEROS] {
            let mut bench = Bench::new(contract);
            bench.erase_marks();
            let m = bench.number(Sector::M);
            let plan = cut(1, Cut::During(vec![content]));
            let result = bench.with(plan, |flash| flash.program(m, 0, &ZEROS.0));
            assert_eq!(result, Err(Stop::PowerCut));
            assert_eq!(
                bench.units(Sector::M),
                [unit(content), Unit::ERASED, Unit::ERASED]
            );
            bench.only_changed(Sector::M);
        }
    }
}

#[test]
fn a_cut_before_or_after_a_step_leaves_no_half_finished_work() {
    let mut bench = Bench::new(Contract::C3);
    let m = bench.number(Sector::M);
    let result = bench.with(cut(1, Cut::Before), |flash| flash.erase(m));
    assert_eq!(result, Err(Stop::PowerCut));
    assert_eq!(bench.memory, bench.places.at_the_start());

    let result = bench.with(cut(1, Cut::After), |flash| flash.erase(m));
    assert_eq!(result, Err(Stop::PowerCut));
    assert_eq!(bench.units(Sector::M), [Unit::ERASED; 3]);

    let result = bench.with(cut(1, Cut::Before), |flash| flash.program(m, 0, &ZEROS.0));
    assert_eq!(result, Err(Stop::PowerCut));
    assert_eq!(bench.units(Sector::M), [Unit::ERASED; 3]);

    let result = bench.with(cut(1, Cut::After), |flash| flash.program(m, 0, &ZEROS.0));
    assert_eq!(result, Err(Stop::PowerCut));
    assert_eq!(
        bench.units(Sector::M),
        [used(ZEROS), Unit::ERASED, Unit::ERASED]
    );
}

#[test]
fn after_a_cut_nothing_works_before_the_next_power_on() {
    let mut bench = Bench::new(Contract::C1);
    let (m, f) = (bench.number(Sector::M), bench.number(Sector::F));
    let before = bench.memory.clone();
    bench.with(cut(1, Cut::Before), |flash| {
        assert_eq!(flash.erase(m), Err(Stop::PowerCut));
        assert!(!flash.ignored_stop());
        assert_eq!(flash.erase(f), Err(Stop::PowerCut));
        assert_eq!(flash.program(f, 0, &ZEROS.0), Err(Stop::PowerCut));
        assert_eq!(flash.read(f, 0), Err(Stop::PowerCut));
        assert!(flash.ignored_stop());
    });
    assert_eq!(bench.memory, before);
}

#[test]
fn a_unit_can_be_programmed_once_after_an_erase() {
    for contract in Contract::ALL {
        let mut bench = Bench::new(contract);
        let m = bench.number(Sector::M);
        // At the start no unit takes anything.
        let result = bench.with(Plan::default(), |flash| flash.program(m, 0, &SEVEN.0));
        assert_eq!(result, Err(Stop::Forbidden));
        bench.erase_marks();
        bench.with(Plan::default(), |flash| {
            assert_eq!(flash.program(m, 0, &SEVEN.0), Ok(()));
            assert_eq!(flash.program(m, 1, &SEVEN.0), Ok(()));
            assert_eq!(flash.program(m, 0, &SEVEN.0), Err(Stop::Forbidden));
        });
        assert_eq!(
            bench.units(Sector::M),
            [used(SEVEN), used(SEVEN), Unit::ERASED]
        );
    }
}

/// The one point in which C1 and C2 differ: zeros over a unit in which a program step was cut and that
/// still reads ONES.
#[test]
fn only_c1_allows_a_second_attempt_and_only_with_zeros_over_ones() {
    for contract in Contract::ALL {
        for left in [ONES, GARBAGE, SEVEN, ZEROS] {
            for written in [ZEROS, SEVEN] {
                let retry = contract == Contract::C1 && left == ONES && written == ZEROS;
                let mut bench = Bench::new(contract);
                bench.erase_marks();
                let m = bench.number(Sector::M);
                let plan = cut(1, Cut::During(vec![left]));
                bench
                    .with(plan, |flash| flash.program(m, 0, &ZEROS.0))
                    .unwrap_err();
                let again = bench.with(Plan::default(), |flash| flash.program(m, 0, &written.0));
                assert_eq!(again, if retry { Ok(()) } else { Err(Stop::Forbidden) });
                if retry {
                    assert_eq!(bench.units(Sector::M)[0], used(ZEROS));
                }
            }
        }
    }
}

/// Neither ones that an erase has left that was cut, nor ones that somebody has programmed.
#[test]
fn no_contract_allows_zeros_over_other_ones() {
    for contract in Contract::ALL {
        let mut bench = Bench::new(contract);
        let m = bench.number(Sector::M);
        let torn = Cut::During(vec![ONES; 3]);
        bench
            .with(cut(1, torn), |flash| flash.erase(m))
            .unwrap_err();
        let zeros = bench.with(Plan::default(), |flash| flash.program(m, 0, &ZEROS.0));
        assert_eq!(zeros, Err(Stop::Forbidden));

        bench.erase_marks();
        bench.with(Plan::default(), |flash| {
            assert_eq!(flash.program(m, 0, &ONES.0), Ok(()));
            assert_eq!(flash.program(m, 0, &ZEROS.0), Err(Stop::Forbidden));
        });
    }
}

#[test]
fn a_step_that_is_not_allowed_can_be_carried_out_and_leaves_anything() {
    for contract in Contract::ALL {
        let carried_out = Plan {
            forbidden: Some(ONES),
            ..Plan::default()
        };
        let cut_as_well = cut(1, Cut::During(vec![ONES]));
        for (plan, result) in [(carried_out, Ok(())), (cut_as_well, Err(Stop::PowerCut))] {
            let mut bench = Bench::new(contract);
            let m = bench.number(Sector::M);
            let done = bench.with(plan, |flash| flash.program(m, 0, &ZEROS.0));
            assert_eq!(done, result);
            // Not even C1 gives another attempt after that.
            let left = match contract {
                Contract::C3 => shaky(ONES),
                _ => used(ONES),
            };
            assert_eq!(bench.units(Sector::M), [left, used(GARBAGE), used(GARBAGE)]);
        }
    }
}

#[test]
fn under_c3_a_unit_that_was_cut_shows_something_else_at_every_read() {
    let mut bench = Bench::new(Contract::C3);
    bench.erase_marks();
    let m = bench.number(Sector::M);
    let plan = cut(1, Cut::During(vec![GARBAGE]));
    bench
        .with(plan, |flash| flash.program(m, 0, &ZEROS.0))
        .unwrap_err();
    let plan = Plan {
        shown: vec![ONES, ZEROS, SEVEN],
        ..Plan::default()
    };
    bench.with(plan, |flash| {
        for shown in [ONES, ZEROS, SEVEN] {
            assert_eq!(flash.read(m, 0), Ok(shown.0));
            // The unit next to it is steady.
            assert_eq!(flash.read(m, 1), Ok(ONES.0));
        }
    });
    // A complete erase makes it steady again.
    bench.erase_marks();
}

#[test]
fn only_listed_sectors_and_units_can_be_used() {
    let bench = Bench::new(Contract::C1);
    let (first, last) = (0, bench.places.flash_sectors() - 1);
    let next_to_a = bench.number(Sector::A(0)) + 1;
    let f = bench.number(Sector::F);
    for (sector, unit) in [
        (first, 0),
        (last, 0),
        (last + 1, 0),
        (next_to_a, 0),
        (f, 1),
        (f, 3),
    ] {
        let outside = Err(Stop::Outside { sector, unit });
        let mut bench = Bench::new(Contract::C1);
        let read = bench.with(Plan::default(), |flash| flash.read(sector, unit));
        assert_eq!(read.map(|_| ()), outside);
        let program = bench.with(Plan::default(), |flash| {
            flash.program(sector, unit, &ZEROS.0)
        });
        assert_eq!(program, outside);
        if unit == 0 {
            assert_eq!(
                bench.with(Plan::default(), |flash| flash.erase(sector)),
                outside
            );
        }
        assert_eq!(bench.memory, bench.places.at_the_start());
    }
}

/// The names stand for different bytes, but ZEROS is the number 0.
#[test]
fn contents_are_different_from_each_other() {
    let mut contents = vec![ONES, GARBAGE];
    contents.extend((0..=180).map(Content::number));
    for image in [Image::X, Image::Y] {
        for sector in 0..3 {
            contents.extend((0..300).map(|unit| Content::of_image(image, sector, unit)));
        }
    }
    let mut sorted = contents.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), contents.len());
    assert_eq!(ZEROS, Content::number(0));
    assert_eq!(Content::number(0x0403_0201).0, [1, 2, 3, 4]);
    for content in contents {
        assert_eq!(Content::parse(&content.to_string()), Some(content));
    }
}

/// A program that does one wrong thing in its boot.
struct Wrong(fn(&mut SimFlash, u32) -> Result<Reply, Stop>);

impl Program for Wrong {
    fn format(&self, _: &mut SimFlash) -> Result<(), Stop> {
        Ok(())
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        // The last sector but one is the flag.
        let flag = flash.sectors() - 2;
        (self.0)(flash, flag)
    }

    fn request(&self, _: &mut SimFlash) -> Result<(), Stop> {
        Ok(())
    }
}

#[test]
fn a_device_reports_what_a_program_does_wrong() {
    let places = Bench::new(Contract::C1).places;
    let fault = |boot| {
        let program = Wrong(boot);
        let mut device = Device::new(&places, &program);
        match device.call(Call::Boot, &mut Plan::default()) {
            End::Fault(fault) => fault,
            end => panic!("{end:?}"),
        }
    };
    assert_eq!(
        fault(|flash, flag| flash.erase(flag).map(|()| Reply::NothingToDo)),
        Fault::WorkWhileIdle
    );
    assert_eq!(
        fault(|flash, flag| flash.read(flag, 1).map(|_| Reply::NothingToDo)),
        Fault::Outside {
            sector: places.number_of(Sector::F),
            unit: 1
        }
    );
    assert_eq!(
        fault(|flash, flag| {
            let _ = flash.program(flag, 0, &SEVEN.0).is_err() && flash.read(flag, 0).is_err();
            Err(Stop::Forbidden)
        }),
        Fault::IgnoredStop
    );
    assert_eq!(
        fault(|flash, flag| {
            let _ = flash.read(flag, 1);
            Ok(Reply::Swapped)
        }),
        Fault::IgnoredStop
    );
    assert_eq!(
        fault(|flash, flag| loop {
            flash.read(flag, 0)?;
        }),
        Fault::Endless
    );
    assert_eq!(
        fault(|_, _| panic!("lost")),
        Fault::Panic("lost".to_string())
    );
}

/// The flash reports which old contents could have had an influence.
#[test]
fn a_sector_is_consulted_if_it_is_used_before_it_is_erased() {
    let mut bench = Bench::new(Contract::C1);
    let (m, f) = (bench.number(Sector::M), bench.number(Sector::F));
    let bit = |sector| 1 << bench.places.index_of(sector);
    let (bit_m, bit_f) = (bit(Sector::M), bit(Sector::F));
    bench.with(Plan::default(), |flash| {
        flash.erase(m).unwrap();
        flash.read(m, 0).unwrap();
        flash.program(m, 0, &ZEROS.0).unwrap();
        assert_eq!(flash.consulted(), 0);
        flash.read(f, 0).unwrap();
        assert_eq!(flash.consulted(), bit_f);
        flash.erase(f).unwrap();
        assert_eq!(flash.consulted(), bit_f);
    });
    bench.with(cut(1, Cut::During(vec![ONES; 3])), |flash| {
        flash.erase(m).unwrap_err();
        assert_eq!(flash.consulted() & bit_m, 0);
    });
}

/// The events are what the other parts of the program go by.
#[test]
fn every_read_and_every_completed_step_is_an_event() {
    let places = Bench::new(Contract::C2).places;
    let mut memory = places.at_the_start();
    let mut events = Vec::new();
    let f = places.number_of(Sector::F);
    let mut plan = cut(3, Cut::Before);
    let mut flash = SimFlash::new(&places, &mut memory, &mut plan, &mut events);
    flash.erase(f).unwrap();
    flash.program(f, 0, &ZEROS.0).unwrap();
    flash.read(f, 0).unwrap();
    flash.erase(f).unwrap_err();
    assert_eq!(flash.steps(), 3);
    let step = |op, left| Event::Step {
        op,
        allowed: true,
        left,
    };
    let read = Event::Read {
        sector: Sector::F,
        unit: 0,
        shown: ZEROS,
        shaky: false,
    };
    let program = Op::Program(Sector::F, 0, ZEROS);
    assert_eq!(
        events,
        [step(Op::Erase(Sector::F), ONES), step(program, ZEROS), read]
    );
}
