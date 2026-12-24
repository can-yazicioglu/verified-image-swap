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

/// The units that were cut read as in this memory. The power fails at one step, or not at all.
struct ReadsLike<'m> {
    memory: &'m [Unit],
    places: &'m Places,
    cut: Option<(u32, Cut)>,
}

impl Fate for ReadsLike<'_> {
    fn power(&mut self, step: u32, _op: Op) -> Option<Cut> {
        Some(self.cut.take_if(|(at, _)| *at == step)?.1)
    }

    fn shaky_read(&mut self, _read: u32, sector: Sector, unit: u32, _left: Content) -> Content {
        let first = self.places.index_of(sector) * self.places.case.units as usize;
        self.memory[first + unit as usize].content
    }

    fn forbidden(&mut self, step: u32, op: Op, _old: Content) -> Option<Content> {
        panic!("step {step} is not allowed: {op}");
    }
}

/// A device whose application has just been started, with nothing to do for the library.
fn at_rest<'a>(places: &'a Places, program: &'a dyn Program) -> Device<'a> {
    let mut device = Device::new(places, program);
    let end = device.call(Call::Boot, &mut NoCuts);
    assert_eq!(end, End::Returned(Reply::NothingToDo));
    device
}

/// What the flash holds after the first steps of a request. The power fails after them.
fn after_steps(places: &Places, program: &dyn Program, steps: u32) -> Vec<Unit> {
    let mut device = at_rest(places, program);
    if steps > 0 {
        let mut fate = ReadsLike {
            memory: &[],
            places,
            cut: Some((steps, Cut::After)),
        };
        assert_eq!(device.call(Call::Ask, &mut fate), End::PowerCut);
    }
    device.memory
}

/// Whether a boot that finds this in the flash goes to work.
fn goes_to_work(places: &Places, program: &dyn Program, memory: &[Unit]) -> bool {
    let mut device = Device::new(places, program);
    device.memory = memory.to_vec();
    device.call(Call::Boot, &mut NoCuts) != End::Returned(Reply::NothingToDo)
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
            let places = Places::new(case);
            let program = library(&places);
            let step = (1..)
                .find(|&step| {
                    goes_to_work(&places, &*program, &after_steps(&places, &*program, step))
                })
                .expect("a request that is complete has an effect");
            let before = after_steps(&places, &*program, step - 1);
            let complete = after_steps(&places, &*program, step);

            // The power fails in this step, whichever units it works on.
            let hit = (0..before.len()).filter(|&at| before[at] != complete[at]);
            let hit: Vec<Content> = hit.map(|_| Content::GARBAGE).collect();
            let mut device = at_rest(&places, &*program);
            let mut fate = ReadsLike {
                memory: &before,
                places: &places,
                cut: Some((step, Cut::During(hit))),
            };
            assert_eq!(device.call(Call::Ask, &mut fate), End::PowerCut, "{case:?}");

            // The next boot finds nothing to do, and the application begins to write a new image.
            let end = device.call(Call::Boot, &mut fate);
            assert_eq!(end, End::Returned(Reply::NothingToDo), "{case:?}");
            let units = case.units as usize;
            let begin = places.index_of(Sector::B(0)) * units;
            device.memory[begin..begin + units].fill(Unit::programmed(Content::GARBAGE));

            // The boot after that swaps, and the device starts what there is of the new image.
            let mut fate = ReadsLike {
                memory: &complete,
                places: &places,
                cut: None,
            };
            let end = device.call(Call::Boot, &mut fate);
            assert_eq!(end, End::Returned(Reply::Swapped), "{case:?}");
            let slot_a = |i| &device.memory[places.index_of(Sector::A(i)) * units..][..units];
            let new = [Unit::programmed(Content::GARBAGE)].repeat(units);
            assert_eq!(slot_a(0), new, "{case:?}");
            let rest_of_the_old_one = &complete[places.index_of(Sector::B(1)) * units..][..units];
            assert_eq!(slot_a(1), rest_of_the_old_one, "{case:?}");
        }
    }
}
