//! A device whose power somebody cuts.
use crate::shown::Shown;
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::content::{Content, Unit};
use power_cuts::device::{library, Call, Device, End, Program, Reply};
use power_cuts::due::{Due, Failure, Order};
use power_cuts::flash::{Cut, Event, Fate, Op};
use power_cuts::places::{Places, Sector};
use power_cuts::replay::{replay, sector_of};
use power_cuts::search::Search;
use power_cuts::torn;
use power_cuts::written::{lines_of, Line, WrittenRun};

/// The calls, with the numbers that the page uses for them.
const CALLS: [Call; 3] = [Call::Boot, Call::Ask, Call::Confirm];

/// The smallest flash on which L1 and L3 have room for all marks in one sector.
const IMAGE_SECTORS: u32 = 1;
const UNITS: u32 = 4;

/// What a cut leaves in the units that it hits.
#[derive(Clone, Copy)]
enum Damage {
    LooksErased,
    LooksFinished,
    Garbage,
}

/// One run of the library.
#[derive(Clone)]
pub struct Run {
    pub call: Call,
    pub events: Vec<Event>,
    /// The step in which the power failed, counted from 1, and what the cut has left.
    pub cut: Option<(u32, Op, Cut)>,
    /// Whether the visitor wants the cut to leave what was being written.
    pub looks_finished: bool,
    pub after: Vec<Unit>,
    end: End,
}

impl Run {
    /// How many erases and program steps were completed.
    pub fn steps(&self) -> u32 {
        let is_step = |event: &&Event| matches!(event, Event::Step { .. });
        self.events.iter().filter(is_step).count() as u32
    }

    pub fn call_as_number(&self) -> u32 {
        self.call as u32
    }

    pub fn end_as_number(&self) -> u32 {
        match &self.end {
            End::Returned(Reply::NothingToDo) => 0,
            End::Returned(Reply::Swapped) => 1,
            End::Returned(Reply::AlreadyDue) => 2,
            End::Returned(Reply::Asked) => 3,
            End::PowerCut => 4,
            End::Returned(Reply::OnTrial) => 5,
            End::Returned(Reply::WentBack) => 6,
            End::Returned(Reply::NoTrial) => 7,
            End::Returned(Reply::Confirmed) => 8,
            End::Forbidden | End::Fault(_) => unreachable!("{:?}", self.end),
        }
    }
}

/// What can happen next to a device on which the page shows how to lose an image.
#[derive(Clone)]
pub enum Move {
    Run(Run),
    NewImage,
}

/// A device and all that has happened to it.
pub struct Life {
    pub places: Places,
    program: Box<dyn Program>,
    /// The flash between two runs.
    pub flash: Shown,
    due: Due,
    power_ons: Vec<Vec<Line>>,
    /// The life up to the first time that something was wrong with the images.
    failure: Option<WrittenRun>,
}

impl Life {
    pub fn new(layout: u32, contract: u32) -> Life {
        Life::of(Case {
            layout: Layout::ALL[layout as usize - 1],
            contract: Contract::ALL[contract as usize - 1],
            image_sectors: IMAGE_SECTORS,
            units: UNITS,
        })
    }

    fn of(case: Case) -> Life {
        let places = Places::new(case);
        let program = library(&places);
        let memory = Device::new(&places, &*program).memory;
        let mut life = Life {
            flash: Shown::new(&places, memory),
            places,
            program,
            due: Due::at_rest(case.layout, Order::XY),
            power_ons: Vec::new(),
            failure: None,
        };
        let first = life.try_call(0, 0, 0, 0);
        life.accept(first);
        life
    }

    pub fn sectors(&self) -> u32 {
        self.places.sectors.len() as u32
    }

    pub fn units(&self) -> u32 {
        self.places.case.units
    }

    /// How many units of this sector the library uses.
    pub fn used_units(&self, sector: u32) -> u32 {
        self.places.used_units(sector as usize)
    }

    /// Runs a boot (0), a request (1) or a confirmation (2) on the present flash, with a cut in this step
    /// or without one.
    pub fn try_call(&self, call: u32, cut_at: u32, damage: u32, seed: u32) -> Run {
        let call = CALLS[call as usize];
        let damage = [Damage::LooksErased, Damage::LooksFinished, Damage::Garbage][damage as usize];
        let mut fate = Visitor {
            places: &self.places,
            cut_at,
            damage,
            random: Random(seed),
            cut: None,
        };
        let mut device = Device::new(&self.places, &*self.program);
        device.memory.clone_from(&self.flash.memory);
        let end = device.call(call, &mut fate);
        Run {
            call,
            cut: fate.cut,
            looks_finished: matches!(damage, Damage::LooksFinished),
            events: device.events,
            after: device.memory,
            end,
        }
    }

    /// This run has happened. Gives 0 if the images are as they should be, 1 if they are complete and
    /// in the wrong order, and 2 if one is lost.
    pub fn accept(&mut self, run: Run) -> u32 {
        for event in &run.events {
            self.flash.follow(&self.places, event);
        }
        self.flash.end(&self.places, &run);
        if run.call == Call::Boot {
            self.power_ons.push(Vec::new());
        }
        let lines = self.power_ons.last_mut().expect("a boot comes first");
        lines.extend(lines_of(run.call, &run.events));
        let reply = match run.end {
            End::Returned(reply) => {
                lines.push(Line::Returns(run.call, reply));
                Some(reply)
            }
            _ => {
                let (step, op, cut) = run.cut.expect("the power was cut");
                lines.push(Line::IsCut(run.call, step, op, cut));
                None
            }
        };
        match (run.call, reply) {
            (Call::Boot, Some(reply)) => self.judge(reply),
            (call, None) => {
                self.due = self.due.after_cut(call);
                0
            }
            (call, Some(reply)) => {
                self.due = self.due.after(call, reply);
                0
            }
        }
    }

    /// After a boot that got through the application writes a new image to slot B. Gives its version, or
    /// 0 if an image is lost already, or if slot B holds the image to go back to.
    pub fn write_new_image(&mut self) -> u32 {
        if self.due.order_at_rest().is_none() {
            return 0;
        }
        let version = self.flash.write_new_image(&self.places);
        let lines = self.power_ons.last_mut().expect("a boot comes first");
        // One after the other is the same as only the last one.
        if version > 0 && lines.last() != Some(&Line::NewImage) {
            lines.push(Line::NewImage);
        }
        version.into()
    }

    /// Compares the images after a boot with what was due.
    fn judge(&mut self, reply: Reply) -> u32 {
        let units = |index| sector_of(&self.places, &self.flash.memory, index);
        let right = self.due.right_orders(reply);
        let (verdict, failure) = match Order::of(&self.places, units) {
            Some(order) => {
                self.due = self.due.after_boot(reply, order);
                (u32::from(!right.contains(&order)), Failure::WrongOrder)
            }
            None => (2, Failure::ImageLost),
        };
        if verdict > 0 && self.failure.is_none() {
            let mut power_ons = self.power_ons.clone();
            if failure == Failure::ImageLost {
                let mut slots = 0..2 * self.places.case.image_sectors as usize;
                let is_wrong =
                    |&index: &usize| right[0].is_wrong(&self.places, index, units(index));
                let lost = slots.find(is_wrong).expect("an image is lost");
                let lines = power_ons.last_mut().expect("the last power-on");
                lines.push(Line::Lost(self.places.sectors[lost]));
            }
            self.failure = Some(WrittenRun {
                comment: Vec::new(),
                case: self.places.case,
                failure,
                power_ons,
            });
        }
        verdict
    }

    /// The life up to the first failure as a file, or nothing.
    pub fn written(&self) -> String {
        self.failure
            .as_ref()
            .map_or(String::new(), WrittenRun::to_string)
    }

    /// A shortest way to lose an image on a new device, or nothing if there is none.
    pub fn shortest(&self) -> Vec<Move> {
        let mut search = Search::new(&self.places, &*self.program);
        search.run();
        let Some(run) = search.shortest_run(Failure::ImageLost) else {
            return Vec::new();
        };
        let played = replay(&run).expect("the search has found this run");
        let mut moves = Vec::new();
        for (lines, calls) in run.power_ons.iter().zip(played) {
            for played in calls {
                let cut = lines.iter().find_map(|line| match line {
                    Line::IsCut(call, step, op, cut) if *call == played.call => {
                        Some((*step, *op, cut.clone()))
                    }
                    _ => None,
                });
                moves.push(Move::Run(Run {
                    call: played.call,
                    events: played.events,
                    cut,
                    looks_finished: false,
                    after: played.after,
                    end: played.end,
                }));
                if played.new_image {
                    moves.push(Move::NewImage);
                }
            }
        }
        // A new device has made its first boot already.
        moves.split_off(1)
    }

    /// Cuts the power of a new device this often, in steps that are picked at random. Gives the device
    /// as soon as something is wrong with the images, and the number of cuts until then.
    pub fn cut_at_random(&self, cuts: u32, seed: u32) -> Option<(u32, Life)> {
        let mut random = Random(seed);
        let mut life = Life::of(self.places.case);
        let (mut made, mut may_ask) = (0, true);
        while made < cuts {
            let others = self.places.case.calls();
            let call = match may_ask && random.below(2) == 0 {
                true => others[random.below(others.len() as u32) as usize] as u32,
                false => 0,
            };
            let seed = random.next();
            let mut run = life.try_call(call, 0, 0, seed);
            let steps = run.steps();
            // One run in five gets through, so that there is something to cut later on.
            if steps > 0 && random.below(5) > 0 {
                run = life.try_call(call, 1 + random.below(steps), random.below(3), seed);
                made += 1;
            }
            may_ask = call == 0 && run.end != End::PowerCut;
            if life.accept(run) > 0 {
                return Some((made, life));
            }
            if may_ask && random.below(3) == 0 {
                life.write_new_image();
            }
        }
        None
    }
}

/// Cuts the power where the visitor wants it. Everything else is picked at random.
struct Visitor<'l> {
    places: &'l Places,
    cut_at: u32,
    damage: Damage,
    random: Random,
    cut: Option<(u32, Op, Cut)>,
}

impl Visitor<'_> {
    /// One of the contents that a torn unit can have.
    fn anything(&mut self, sector: Sector, unit: u32) -> Content {
        let listed = torn::listed(self.places, sector, unit);
        listed[self.random.below(listed.len() as u32) as usize]
    }
}

impl Fate for Visitor<'_> {
    fn power(&mut self, step: u32, op: Op) -> Option<Cut> {
        if step != self.cut_at {
            return None;
        }
        let left = match (op, self.damage) {
            (Op::Erase(sector), Damage::Garbage) => {
                let units = 0..self.places.case.units;
                units.map(|unit| self.anything(sector, unit)).collect()
            }
            (Op::Erase(_), _) => vec![Content::ONES; self.places.case.units as usize],
            (Op::Program(..), Damage::LooksErased) => vec![Content::ONES],
            (Op::Program(_, _, written), Damage::LooksFinished) => vec![written],
            (Op::Program(..), Damage::Garbage) => vec![Content::GARBAGE],
        };
        let cut = Cut::During(left);
        self.cut = Some((step, op, cut.clone()));
        Some(cut)
    }

    fn shaky_read(&mut self, _read: u32, sector: Sector, unit: u32, _left: Content) -> Content {
        self.anything(sector, unit)
    }

    /// A second attempt has no effect, and the flash does not say so.
    fn forbidden(&mut self, _step: u32, _op: Op, old: Content) -> Option<Content> {
        Some(old)
    }
}

/// Numbers that look random (SplitMix32). The same seed gives the same numbers.
struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x21f0_aaad);
        z = (z ^ (z >> 15)).wrapping_mul(0x735a_2d97);
        z ^ (z >> 15)
    }

    fn below(&mut self, limit: u32) -> u32 {
        self.next() % limit
    }
}
