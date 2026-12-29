//! What each layout costs: the erases and program steps of an update.
use crate::case::{Case, Contract, Layout};
use crate::content::Content;
use crate::device::{library, Call, Device, End, Reply};
use crate::explore::readable;
use crate::flash::{Cut, Event, Fate, NoCuts, Op};
use crate::places::{Places, Sector};
use crate::written::wrap;

/// Images of 32 sectors with 256 units each.
const IMAGE_SECTORS: u32 = 32;
const UNITS: u32 = 256;

/// Completed steps, counted by what they work on.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Steps {
    pub data_erases: u64,
    pub data_programs: u64,
    pub mark_erases: u64,
    pub mark_programs: u64,
}

impl Steps {
    fn count(&mut self, events: &[Event]) {
        for event in events {
            let Event::Step { op, .. } = event else {
                continue;
            };
            *match (op, op.sector().is_data()) {
                (Op::Erase(_), true) => &mut self.data_erases,
                (Op::Program(..), true) => &mut self.data_programs,
                (Op::Erase(_), false) => &mut self.mark_erases,
                (Op::Program(..), false) => &mut self.mark_programs,
            } += 1;
        }
    }

    fn columns(&self) -> [String; 4] {
        let Steps {
            data_erases,
            data_programs,
            mark_erases,
            mark_programs,
        } = *self;
        [data_erases, data_programs, mark_erases, mark_programs].map(|n| readable(Some(n)))
    }
}

/// The steps of one update without a cut, and those of a boot after a cut. A trial is confirmed.
pub fn of_layout(layout: Layout) -> (Steps, Steps) {
    let places = Places::new(Case {
        layout,
        // Every layout holds under C1, and the library takes the same steps under every contract.
        contract: Contract::C1,
        image_sectors: IMAGE_SECTORS,
        units: UNITS,
    });
    let program = library(&places);
    let mut device = Device::new(&places, &*program);
    let mut update = Steps::default();
    let exchange = match layout {
        Layout::Trial => Reply::OnTrial,
        _ => Reply::Swapped,
    };
    // The first update finds the marks as `format` has left them. All later ones are alike.
    for _ in 0..2 {
        update = Steps::default();
        update.count(run(&mut device, Call::Ask, Reply::Asked));
        update.count(run(&mut device, Call::Boot, exchange));
        if layout == Layout::Trial {
            update.count(run(&mut device, Call::Confirm, Reply::Confirmed));
        }
    }
    // The power fails when the last sector is copied and its mark is not yet set.
    run(&mut device, Call::Ask, Reply::Asked);
    let end = device.call(Call::Boot, &mut CutAfterLastCopy);
    assert_eq!(end, End::PowerCut);
    let mut after_a_cut = Steps::default();
    after_a_cut.count(run(&mut device, Call::Boot, exchange));
    (update, after_a_cut)
}

/// The steps of a trial that nobody confirms: the request, the exchange and the way back. As in `of_layout`
/// these are the steps of the second one.
pub fn of_way_back() -> Steps {
    let places = Places::new(Case {
        layout: Layout::Trial,
        contract: Contract::C1,
        image_sectors: IMAGE_SECTORS,
        units: UNITS,
    });
    let program = library(&places);
    let mut device = Device::new(&places, &*program);
    let mut steps = Steps::default();
    for _ in 0..2 {
        steps = Steps::default();
        steps.count(run(&mut device, Call::Ask, Reply::Asked));
        steps.count(run(&mut device, Call::Boot, Reply::OnTrial));
        steps.count(run(&mut device, Call::Boot, Reply::WentBack));
    }
    steps
}

/// Runs a call without a cut. It has to give this answer.
fn run<'d>(device: &'d mut Device, call: Call, reply: Reply) -> &'d [Event] {
    assert_eq!(device.call(call, &mut NoCuts), End::Returned(reply));
    &device.events
}

/// Cuts the power when the last unit of the last sector is copied.
struct CutAfterLastCopy;

impl Fate for CutAfterLastCopy {
    fn power(&mut self, _step: u32, op: Op) -> Option<Cut> {
        let (sector, unit) = (Sector::B(IMAGE_SECTORS - 1), UNITS - 1);
        matches!(op, Op::Program(s, u, _) if (s, u) == (sector, unit)).then_some(Cut::After)
    }

    fn shaky_read(&mut self, _read: u32, _sector: Sector, _unit: u32, left: Content) -> Content {
        left
    }

    fn forbidden(&mut self, _step: u32, _op: Op, _old: Content) -> Option<Content> {
        None
    }
}

pub fn table() -> String {
    let row = |name: &str, columns: [&str; 4]| {
        let [a, b, c, d] = columns;
        format!("{name:24}{a:>10}{b:>13}{c:>11}{d:>13}\n")
    };
    let mut text = format!(
        "Erases and program steps for images of {IMAGE_SECTORS} sectors, {UNITS} units in each.\n\n"
    );
    text += &format!("{:31}data sectors{:12}mark sectors\n", "", "");
    text += &row("", ["erases", "programs", "erases", "programs"]);
    for layout in Layout::ALL {
        let (update, after_a_cut) = of_layout(layout);
        text += &row(
            &format!("{layout:?}  one update"),
            update.columns().each_ref().map(String::as_str),
        );
        text += &row(
            "    a boot after a cut",
            after_a_cut.columns().each_ref().map(String::as_str),
        );
    }
    text += &row(
        "    if it goes back",
        of_way_back().columns().each_ref().map(String::as_str),
    );
    for paragraph in [
        "An update is a request and a boot that carries it out, both without a cut, on a device \
         that was updated before.",
        "The cut comes at the end of the last copy, before its mark is set. All that is left for \
         the next boot is this copy, and what it needs to get going again. After a cut at another \
         place it also makes the copies that are still missing, for the price that they have in \
         an update. This boot of L3 turns the pointer to log 1. One that turns it back to log 0 \
         needs one program step less.",
        "A trial is confirmed, which is part of its price here. If it goes back, the price is that of \
         the request and of two boots. In both cases every second trial takes one program step more \
         or less to turn the pointer.",
    ] {
        text += &format!("\n{}\n", wrap(paragraph, 80).join("\n"));
    }
    text
}
