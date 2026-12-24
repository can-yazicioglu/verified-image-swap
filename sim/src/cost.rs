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

/// The steps of one update without a cut, and those of a boot after a cut.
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
    // The first update finds the marks as `format` has left them. All later ones are alike.
    for _ in 0..2 {
        update = Steps::default();
        update.count(run(
            &mut device,
            Call::Ask,
            &mut NoCuts,
            End::Returned(Reply::Asked),
        ));
        update.count(run(
            &mut device,
            Call::Boot,
            &mut NoCuts,
            End::Returned(Reply::Swapped),
        ));
    }
    // The power fails when the last sector is copied and its mark is not yet set.
    let steps = device.events.iter().filter_map(|event| match event {
        Event::Step { op, .. } => Some(op.sector()),
        Event::Read { .. } => None,
    });
    let copied = (1..).zip(steps).filter(|(_, sector)| sector.is_data());
    let mut cut = CutAfter(copied.last().expect("an update copies data").0);
    run(
        &mut device,
        Call::Ask,
        &mut NoCuts,
        End::Returned(Reply::Asked),
    );
    run(&mut device, Call::Boot, &mut cut, End::PowerCut);
    let mut after_a_cut = Steps::default();
    after_a_cut.count(run(
        &mut device,
        Call::Boot,
        &mut NoCuts,
        End::Returned(Reply::Swapped),
    ));
    (update, after_a_cut)
}

/// Runs a call that has to end in this way.
fn run<'d>(device: &'d mut Device, call: Call, fate: &mut dyn Fate, end: End) -> &'d [Event] {
    assert_eq!(device.call(call, fate), end);
    &device.events
}

/// Cuts the power right after this step.
struct CutAfter(u32);

impl Fate for CutAfter {
    fn power(&mut self, step: u32, _op: Op) -> Option<Cut> {
        (step == self.0).then_some(Cut::After)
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
    for paragraph in [
        "An update is a request and a boot that carries it out, both without a cut, on a device \
         that was updated before.",
        "The cut comes at the end of the last copy, before its mark is set. All that is left for \
         the next boot is this copy, and what it needs to get going again. After a cut at another \
         place it also makes the copies that are still missing, for the price that they have in \
         an update. This boot of L3 turns the pointer to log 1. One that turns it back to log 0 \
         needs one program step less.",
    ] {
        text += &format!("\n{}\n", wrap(paragraph, 80).join("\n"));
    }
    text
}
