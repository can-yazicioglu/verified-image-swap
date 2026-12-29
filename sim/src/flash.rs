//! The simulated flash.
//!
//! It is all that the library can see and touch. It keeps what no read can tell, it cuts the power
//! when it is told to, and it checks every access against the contract and the map of the flash.
//!
//! After a complete erase every unit of the sector reads ONES and takes anything. After a complete
//! program step the unit reads what was written and takes nothing more. A cut during a step leaves any
//! content in all units that the step was working on, and what they still take is for the contract to
//! say. A step that is not allowed leaves any content in its unit, cut or not, and the unit takes
//! nothing more. Nothing else changes.
use crate::case::Case;
use crate::content::{Content, Takes, Unit};
use crate::places::{Places, Sector};
use image_swap::Flash;

/// An erase or a program step. Both count as steps of a call.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Op {
    Erase(Sector),
    Program(Sector, u32, Content),
}

impl Op {
    pub fn sector(self) -> Sector {
        match self {
            Op::Erase(sector) | Op::Program(sector, _, _) => sector,
        }
    }
}

/// A power cut at a step.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Cut {
    Before,
    /// Leaves one content for each unit that the step was working on.
    During(Vec<Content>),
    After,
}

/// Decides everything that the rules leave open. Steps and reads are counted from 1 in each call.
pub trait Fate {
    /// Whether the power is cut at this step.
    fn power(&mut self, step: u32, op: Op) -> Option<Cut>;

    /// What a read of a shaky unit shows. `left` is what the cut has left there.
    fn shaky_read(&mut self, read: u32, sector: Sector, unit: u32, left: Content) -> Content;

    /// The contract does not allow this step. Either it is carried out all the same and leaves
    /// this content, or the run stops here. `old` is what the unit holds now.
    fn forbidden(&mut self, step: u32, op: Op, old: Content) -> Option<Content>;
}

/// The power stays on, and the run stops at a step that is not allowed.
pub struct NoCuts;

impl Fate for NoCuts {
    fn power(&mut self, _step: u32, _op: Op) -> Option<Cut> {
        None
    }

    fn shaky_read(&mut self, _read: u32, _sector: Sector, _unit: u32, left: Content) -> Content {
        left
    }

    fn forbidden(&mut self, _step: u32, _op: Op, _old: Content) -> Option<Content> {
        None
    }
}

/// Something that happened on the flash. A step that was cut before its end is not listed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Event {
    Read {
        sector: Sector,
        unit: u32,
        shown: Content,
        shaky: bool,
    },
    Step {
        op: Op,
        /// Whether the contract allowed it.
        allowed: bool,
        /// What the unit or the sector holds afterwards.
        left: Content,
    },
}

/// Why the flash returned an error. After that nothing works before the next power-on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    PowerCut,
    /// A program step that the contract does not allow was started.
    Forbidden,
    /// Access to a sector or a unit that does not belong to the layout.
    Outside {
        sector: u32,
        unit: u32,
    },
    /// The call has done far more than any swap needs.
    Endless,
}

/// More events than this in one call mean that it does not end. A swap reads and programs each unit of
/// three sectors for each sector of the image, and the marks take a few events for each copy.
fn most_events(case: &Case) -> usize {
    let (steps, units) = (case.steps() as usize, case.units as usize);
    4 * (steps + 8) * (2 * units + 8)
}

/// The flash during one call of the library.
pub struct SimFlash<'a> {
    places: &'a Places,
    /// All units of all sectors in use, sector by sector.
    memory: &'a mut [Unit],
    fate: &'a mut dyn Fate,
    events: &'a mut Vec<Event>,
    reads: u32,
    steps: u32,
    /// The error that has ended the run.
    stopped: Option<Stop>,
    /// The library has gone on after that.
    ignored_stop: bool,
    /// One bit for each sector that was erased completely in this call.
    erased: u128,
    /// One bit for each sector that was read or programmed before that.
    consulted: u128,
}

impl<'a> SimFlash<'a> {
    pub fn new(
        places: &'a Places,
        memory: &'a mut [Unit],
        fate: &'a mut dyn Fate,
        events: &'a mut Vec<Event>,
    ) -> SimFlash<'a> {
        SimFlash {
            places,
            memory,
            fate,
            events,
            reads: 0,
            steps: 0,
            stopped: None,
            ignored_stop: false,
            erased: 0,
            consulted: 0,
        }
    }

    /// What has happened in this call.
    pub fn events(&self) -> &[Event] {
        self.events
    }

    /// How many erases and program steps were started.
    pub fn steps(&self) -> u32 {
        self.steps
    }

    pub fn stopped(&self) -> Option<Stop> {
        self.stopped
    }

    pub fn ignored_stop(&self) -> bool {
        self.ignored_stop
    }

    /// The sectors whose old content could have had an influence on this call, one bit for each.
    pub fn consulted(&self) -> u128 {
        self.consulted
    }

    fn stop<T>(&mut self, why: Stop) -> Result<T, Stop> {
        self.stopped = Some(why);
        Err(why)
    }

    /// Checks an access. Gives the index of the sector and where its units begin in `memory`.
    fn find(&mut self, sector: u32, unit: u32) -> Result<(usize, usize), Stop> {
        if let Some(why) = self.stopped {
            self.ignored_stop = true;
            return Err(why);
        }
        if self.events.len() >= most_events(&self.places.case) {
            return self.stop(Stop::Endless);
        }
        match self.places.at_number(sector) {
            Some(index) if unit < self.places.used_units(index) => {
                Ok((index, index * self.places.case.units as usize))
            }
            _ => self.stop(Stop::Outside { sector, unit }),
        }
    }

    fn consult(&mut self, index: usize) {
        self.consulted |= !self.erased & (1 << index);
    }

    /// A unit after a cut, or after a step that was not allowed.
    fn torn(&self, content: Content, takes: Takes) -> Unit {
        Unit {
            content,
            takes,
            shaky: !self.places.case.contract.reads_are_steady(),
        }
    }
}

impl Flash<4> for SimFlash<'_> {
    type Error = Stop;

    fn sectors(&self) -> u32 {
        self.places.flash_sectors()
    }

    fn units_per_sector(&self) -> u32 {
        self.places.case.units
    }

    fn read(&mut self, sector: u32, unit: u32) -> Result<[u8; 4], Stop> {
        let (index, first) = self.find(sector, unit)?;
        self.consult(index);
        self.reads += 1;
        let sector = self.places.sectors[index];
        let Unit { content, shaky, .. } = self.memory[first + unit as usize];
        let shown = match shaky {
            true => self.fate.shaky_read(self.reads, sector, unit, content),
            false => content,
        };
        self.events.push(Event::Read {
            sector,
            unit,
            shown,
            shaky,
        });
        Ok(shown.0)
    }

    fn erase(&mut self, sector: u32) -> Result<(), Stop> {
        let (index, first) = self.find(sector, 0)?;
        let units = first..first + self.places.case.units as usize;
        let op = Op::Erase(self.places.sectors[index]);
        self.steps += 1;
        let cut = self.fate.power(self.steps, op);
        if cut == Some(Cut::Before) {
            return self.stop(Stop::PowerCut);
        }
        if let Some(Cut::During(left)) = &cut {
            assert_eq!(left.len(), units.len(), "one content for each unit");
            for (at, &content) in units.zip(left) {
                self.memory[at] = self.torn(content, Takes::Nothing);
            }
            return self.stop(Stop::PowerCut);
        }
        self.memory[units].fill(Unit::ERASED);
        self.erased |= 1 << index;
        self.events.push(Event::Step {
            op,
            allowed: true,
            left: Content::ONES,
        });
        match cut {
            Some(_) => self.stop(Stop::PowerCut),
            None => Ok(()),
        }
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; 4]) -> Result<(), Stop> {
        let (index, first) = self.find(sector, unit)?;
        self.consult(index);
        let at = first + unit as usize;
        let written = Content(*data);
        let sector = self.places.sectors[index];
        let op = Op::Program(sector, unit, written);
        self.steps += 1;
        let allowed = self.memory[at].allows(written);
        let cut = self.fate.power(self.steps, op);
        if cut == Some(Cut::Before) {
            return self.stop(Stop::PowerCut);
        }
        if let Some(Cut::During(torn)) = &cut {
            assert_eq!(torn.len(), 1, "one content for the unit");
            let takes = match allowed {
                true => self.places.case.contract.takes_after_a_cut(torn[0]),
                false => Takes::Nothing,
            };
            self.memory[at] = self.torn(torn[0], takes);
            return self.stop(Stop::PowerCut);
        }
        let mut left = written;
        if !allowed {
            match self.fate.forbidden(self.steps, op, self.memory[at].content) {
                Some(anything) => left = anything,
                None => return self.stop(Stop::Forbidden),
            }
        }
        self.memory[at] = match allowed {
            true => Unit::programmed(written),
            false => self.torn(left, Takes::Nothing),
        };
        self.events.push(Event::Step { op, allowed, left });
        match cut {
            Some(_) => self.stop(Stop::PowerCut),
            None => Ok(()),
        }
    }
}
