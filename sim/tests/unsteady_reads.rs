//! What reads that are not steady do to all three layouts, always in the same way. One cut in a request
//! is enough, and whoever makes this cut does not have to know the layout.
//!
//! There is a first step of a request after which a boot goes to work. The power fails in this step. At
//! the next power-on the flash shows what it held before the step, so the request seems not to have been
//! made. At the one after that it shows what it would hold if the step was complete.
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::content::{Content, Unit};
use power_cuts::device::{library, Call, Device, End, Program, Reply};
use power_cuts::flash::{Cut, Fate, NoCuts, Op};
use power_cuts::places::{Places, Sector};

/// The power fails in one step, or after it, or not at all. The units that a cut has hit read as they do in
/// this memory.
struct ReadsLike<'m> {
    memory: &'m [Unit],
    places: &'m Places,
    in_step: Option<u32>,
    after_step: Option<u32>,
}

impl Fate for ReadsLike<'_> {
    fn power(&mut self, step: u32, op: Op) -> Option<Cut> {
        let units = match op {
            Op::Erase(_) => self.places.case.units,
            Op::Program(..) => 1,
        };
        if self.in_step == Some(step) {
            return Some(Cut::During(vec![Content::GARBAGE; units as usize]));
        }
        (self.after_step == Some(step)).then_some(Cut::After)
    }

    fn shaky_read(&mut self, _read: u32, sector: Sector, unit: u32, _left: Content) -> Content {
        let first = self.places.index_of(sector) * self.places.case.units as usize;
        self.memory[first + unit as usize].content
    }

    fn forbidden(&mut self, step: u32, op: Op, _old: Content) -> Option<Content> {
        panic!("step {step} is not allowed: {op}");
    }
}

/// The library with one layout, and what it makes of a flash.
struct Bench {
    places: Places,
    program: Box<dyn Program>,
}

impl Bench {
    fn new(case: Case) -> Bench {
        let places = Places::new(case);
        let program = library(&places);
        Bench { places, program }
    }

    fn device(&self, memory: &[Unit]) -> Device<'_> {
        let mut device = Device::new(&self.places, &*self.program);
        device.memory = memory.to_vec();
        device
    }

    /// The flash after a call that gets through.
    fn after(&self, memory: &[Unit], call: Call, reply: Reply) -> Vec<Unit> {
        let mut device = self.device(memory);
        assert_eq!(device.call(call, &mut NoCuts), End::Returned(reply));
        device.memory
    }

    /// The flash after the first steps of a call. The power fails after the last of them.
    fn after_steps(&self, memory: &[Unit], call: Call, steps: u32) -> Vec<Unit> {
        if steps == 0 {
            return memory.to_vec();
        }
        let mut device = self.device(memory);
        let mut fate = ReadsLike {
            memory: &[],
            places: &self.places,
            in_step: None,
            after_step: Some(steps),
        };
        assert_eq!(device.call(call, &mut fate), End::PowerCut);
        device.memory
    }

    /// Two flashes in which nothing is due. One is as the factory leaves it. The other has seen a swap in
    /// two boots, since the power failed during the first one. With L3 log 1 can count then, and the
    /// next request ends with an erase of the pointer.
    fn at_rest(&self) -> [Vec<Unit>; 2] {
        let new = Device::new(&self.places, &*self.program).memory;
        let asked = self.after(&new, Call::Ask, Reply::Asked);
        let used = self.after_steps(&asked, Call::Boot, 4);
        let used = self.after(&used, Call::Boot, Reply::Swapped);
        [new, used]
    }

    /// Whether a boot that finds this in the flash goes to work.
    fn goes_to_work(&self, memory: &[Unit]) -> bool {
        let end = self.device(memory).call(Call::Boot, &mut NoCuts);
        end != End::Returned(Reply::NothingToDo)
    }

    /// The first step of a request after which a boot goes to work, and the flash before and after it.
    fn step_that_counts(&self, memory: &[Unit]) -> (u32, Vec<Unit>, Vec<Unit>) {
        assert!(!self.goes_to_work(memory));
        let after = |steps| self.after_steps(memory, Call::Ask, steps);
        let step = (1..).find(|&step| self.goes_to_work(&after(step)));
        let step = step.expect("a request that is complete has an effect");
        (step, after(step - 1), after(step))
    }
}

/// It does not take a whole unit that reads differently every time. In the unit that this step changes one
/// loose bit is enough, whichever bit it is. The others are steady then as they were before the step if it
/// sets the flag of L1 or erases the pointer of L3, and otherwise as they are after it.
#[test]
fn one_loose_bit_is_enough() {
    let (mut tried, mut erases) = (0, 0);
    for layout in [Layout::L1, Layout::L2, Layout::L3] {
        for case in Case::of_size(layout, Contract::C3, 2) {
            let bench = Bench::new(case);
            for memory in bench.at_rest() {
                let (_, before, complete) = bench.step_that_counts(&memory);
                let changes = |at: &usize| before[*at] != complete[*at];
                let changed: Vec<usize> = (0..memory.len()).filter(changes).collect();
                let [at] = changed[..] else {
                    panic!("this step changes {} units: {case:?}", changed.len());
                };
                let works_with = |bits: u32| {
                    let mut memory = complete.clone();
                    memory[at] = Unit::programmed(Content(bits.to_le_bytes()));
                    bench.goes_to_work(&memory)
                };
                let bits = |memory: &[Unit]| u32::from_le_bytes(memory[at].content.0);
                let (old, new) = (bits(&before), bits(&complete));
                let is_erase = new == u32::MAX;
                erases += u32::from(is_erase);
                let as_before = layout == Layout::L1 || is_erase;
                for bit in (0..32).filter(|bit| (old ^ new) >> bit & 1 == 1) {
                    let decides = |rest: u32| works_with(rest) != works_with(rest ^ 1 << bit);
                    let found = (decides(old), decides(new));
                    assert_eq!(found, (as_before, !as_before), "bit {bit}: {case:?}");
                    tried += 1;
                }
            }
        }
    }
    // The record of L2 is a 1, so one of its bits stays as it is. In two of the three cases with L3 the
    // second request ends with an erase.
    assert_eq!((tried, erases), (2 * (32 + 2 * 31 + 3 * 32), 2));
}

#[test]
fn one_cut_in_a_request_breaks_every_layout() {
    for (layout, image_sectors) in [
        (Layout::L1, 2),
        (Layout::L2, 2),
        (Layout::L3, 2),
        (Layout::L1, 5),
        (Layout::L2, 5),
        (Layout::L3, 5),
    ] {
        for case in Case::of_size(layout, Contract::C3, image_sectors) {
            let bench = Bench::new(case);
            for memory in bench.at_rest() {
                let (step, before, complete) = bench.step_that_counts(&memory);

                // The power fails in this step, and the next boot finds nothing to do.
                let mut device = bench.device(&memory);
                let mut fate = ReadsLike {
                    memory: &before,
                    places: &bench.places,
                    in_step: Some(step),
                    after_step: None,
                };
                assert_eq!(device.call(Call::Ask, &mut fate), End::PowerCut);
                fate.in_step = None;
                let end = device.call(Call::Boot, &mut fate);
                assert_eq!(end, End::Returned(Reply::NothingToDo), "{case:?}");

                // The application begins to write a new image.
                let units = case.units as usize;
                let begin = |sector| bench.places.index_of(sector) * units;
                let garbage = Unit::programmed(Content::GARBAGE);
                device.memory[begin(Sector::B(0))..][..units].fill(garbage);

                // The boot after that swaps, and the device starts what there is of the new image.
                fate.memory = &complete;
                let end = device.call(Call::Boot, &mut fate);
                assert_eq!(end, End::Returned(Reply::Swapped), "{case:?}");
                let slot_a = |i| &device.memory[begin(Sector::A(i))..][..units];
                assert_eq!(slot_a(0), vec![garbage; units], "{case:?}");
                let rest_of_the_old_one = &complete[begin(Sector::B(1))..][..units];
                assert_eq!(slot_a(1), rest_of_the_old_one, "{case:?}");
            }
        }
    }
}
