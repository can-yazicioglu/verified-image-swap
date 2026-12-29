//! A device: the compiled library on a simulated flash.
use crate::case::Layout;
use crate::content::Unit;
use crate::flash::{Event, Fate, NoCuts, SimFlash, Stop};
use crate::places::{Places, Sector};
use image_swap::marks::Marks;
use image_swap::{Boot, Slots, Swap, Trial, Tried};
use std::cell::Cell;
use std::fmt;
use std::panic::{catch_unwind, set_hook, take_hook, AssertUnwindSafe};
use std::sync::Once;

/// The program under test. This is the library with one of its layouts, or in the tests a layout
/// that is known to be wrong.
pub trait Program {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop>;
    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop>;
    fn request(&self, flash: &mut SimFlash) -> Result<(), Stop>;
    /// Only a trial can be confirmed.
    fn confirm(&self, _flash: &mut SimFlash) -> Result<(), Stop> {
        Ok(())
    }
}

impl<M: Marks<4>> Program for Swap<4, M> {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        Swap::format(self, flash)
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        Ok(match Swap::boot(self, flash)? {
            Boot::NothingToDo => Reply::NothingToDo,
            Boot::Swapped => Reply::Swapped,
        })
    }

    fn request(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        Swap::request(self, flash)
    }
}

impl Program for Trial<4> {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        Trial::format(self, flash)
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        Ok(match Trial::boot(self, flash)? {
            Tried::NothingToDo => Reply::NothingToDo,
            Tried::OnTrial => Reply::OnTrial,
            Tried::WentBack => Reply::WentBack,
        })
    }

    fn request(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        Trial::request(self, flash)
    }

    fn confirm(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        Trial::confirm(self, flash)
    }
}

/// The library with the layout of this case.
pub fn library(places: &Places) -> Box<dyn Program> {
    let number = |sector| places.number_of(sector);
    let slots = slots(places);
    let (mut memory, mut fate, mut events) = (places.at_the_start(), NoCuts, Vec::new());
    let flash = &SimFlash::new(places, &mut memory, &mut fate, &mut events);
    let fits = "the sectors of a case fit the simulated flash";
    match places.case.layout {
        Layout::L1 => {
            let (marks, flag) = (number(Sector::M), number(Sector::F));
            Box::new(Swap::with_flag_and_marks(flash, slots, marks, flag).expect(fits))
        }
        Layout::L2 => {
            let records = [0, 1, 2].map(|j| number(Sector::R(j)));
            Box::new(Swap::with_rotating_records(flash, slots, records).expect(fits))
        }
        Layout::L3 | Layout::Trial => {
            let (logs, pointer) = ([0, 1].map(|c| number(Sector::G(c))), number(Sector::H));
            match places.case.layout {
                Layout::Trial => Box::new(Trial::new(flash, slots, logs, pointer).expect(fits)),
                _ => Box::new(Swap::with_two_logs(flash, slots, logs, pointer).expect(fits)),
            }
        }
    }
}

/// Where the slots and the scratch sector are, in the words of the library.
pub fn slots(places: &Places) -> Slots {
    Slots {
        a: places.number_of(Sector::A(0)),
        b: places.number_of(Sector::B(0)),
        scratch: places.number_of(Sector::T),
        len: places.case.image_sectors,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Call {
    Boot,
    /// The application asks for a swap.
    Ask,
    /// The new image says that it works.
    Confirm,
}

/// What a call returns that gets through.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Reply {
    NothingToDo,
    Swapped,
    /// The library does not tell this apart from `Asked`. Here a request that returns without a
    /// single step counts as `AlreadyDue`.
    AlreadyDue,
    Asked,
    OnTrial,
    WentBack,
    /// As with requests: this confirmation returned without a single step.
    NoTrial,
    Confirmed,
}

/// A failure that has nothing to do with the images or with the contract.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fault {
    /// Access to a sector or a unit that does not belong to the layout.
    Outside {
        sector: u32,
        unit: u32,
    },
    /// A boot worked although there was nothing to do.
    WorkWhileIdle,
    /// A request was turned down although nothing was due.
    RequestRefused,
    /// Another answer that does not fit what is due.
    WrongReply(Call, Reply),
    /// The library went on after the flash had returned an error, or did not pass it on.
    IgnoredStop,
    Endless,
    Panic(String),
}

impl Fault {
    /// A call has given an answer that does not fit what is due.
    pub fn wrong_reply(call: Call, reply: Reply) -> Fault {
        match reply {
            Reply::AlreadyDue => Fault::RequestRefused,
            _ => Fault::WrongReply(call, reply),
        }
    }

    /// Whether this is wrong on any flash, whatever its contract is.
    pub fn is_always_wrong(&self) -> bool {
        !matches!(self, Fault::RequestRefused | Fault::WrongReply(..))
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fault::Outside { sector, unit } => {
                write!(
                    f,
                    "access to unit {unit} of sector {sector}, which is not in use"
                )
            }
            Fault::WorkWhileIdle => f.write_str("work in a boot that has nothing to do"),
            Fault::RequestRefused => f.write_str("a request is refused although nothing is due"),
            Fault::WrongReply(call, reply) => write!(f, "{call} must not return {reply}"),
            Fault::IgnoredStop => f.write_str("the library does not stop after an error"),
            Fault::Endless => f.write_str("a call that does not end"),
            Fault::Panic(text) => write!(f, "panic: {text}"),
        }
    }
}

/// How a call ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum End {
    Returned(Reply),
    PowerCut,
    /// The run was stopped at a program step that the contract does not allow.
    Forbidden,
    Fault(Fault),
}

/// The library and the flash. The flash keeps its contents while the power is off.
pub struct Device<'a> {
    pub places: &'a Places,
    program: &'a dyn Program,
    /// All units of all sectors in use, sector by sector.
    pub memory: Vec<Unit>,
    /// What the last call did.
    pub events: Vec<Event>,
    /// The sectors whose old content could have had an influence on the last call, one bit each.
    pub consulted: u128,
}

impl<'a> Device<'a> {
    /// A new device: two images, garbage everywhere else, then one format without a cut.
    pub fn new(places: &'a Places, program: &'a dyn Program) -> Device<'a> {
        let mut device = Device {
            places,
            program,
            memory: places.at_the_start(),
            events: Vec::new(),
            consulted: 0,
        };
        let formatted = device.run(&mut NoCuts, |program, flash| program.format(flash));
        assert_eq!(formatted, Ok(()), "format without a cut");
        device
    }

    /// Runs one call of the library on the present contents of the flash.
    pub fn call(&mut self, call: Call, fate: &mut dyn Fate) -> End {
        let result = self.run(fate, |program, flash| match call {
            Call::Boot => program.boot(flash),
            Call::Ask => program.request(flash).map(|()| match flash.steps() {
                0 => Reply::AlreadyDue,
                _ => Reply::Asked,
            }),
            Call::Confirm => program.confirm(flash).map(|()| match flash.steps() {
                0 => Reply::NoTrial,
                _ => Reply::Confirmed,
            }),
        });
        let mut events = self.events.iter();
        match result {
            Ok(Reply::NothingToDo) if events.any(|e| matches!(e, Event::Step { .. })) => {
                End::Fault(Fault::WorkWhileIdle)
            }
            Ok(reply) => End::Returned(reply),
            Err(end) => end,
        }
    }

    fn run<T>(
        &mut self,
        fate: &mut dyn Fate,
        call: impl FnOnce(&dyn Program, &mut SimFlash) -> Result<T, Stop>,
    ) -> Result<T, End> {
        self.events.clear();
        let mut flash = SimFlash::new(self.places, &mut self.memory, fate, &mut self.events);
        let program = self.program;
        let result =
            without_a_word(|| catch_unwind(AssertUnwindSafe(|| call(program, &mut flash))));
        self.consulted = flash.consulted();
        let ignored = flash.ignored_stop();
        let fault = match (result, flash.stopped()) {
            (Err(panic), _) => {
                let text = panic.downcast_ref::<String>().cloned();
                let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
                Fault::Panic(text.unwrap_or_default())
            }
            (Ok(Ok(value)), None) => return Ok(value),
            (Ok(Err(_)), Some(stop)) if !ignored => match stop {
                Stop::PowerCut => return Err(End::PowerCut),
                Stop::Forbidden => return Err(End::Forbidden),
                Stop::Outside { sector, unit } => Fault::Outside { sector, unit },
                Stop::Endless => Fault::Endless,
            },
            _ => Fault::IgnoredStop,
        };
        Err(End::Fault(fault))
    }
}

/// Keeps a panic of the library from printing its message. The message is part of the result.
fn without_a_word<T>(run: impl FnOnce() -> T) -> T {
    thread_local!(static QUIET: Cell<bool> = const { Cell::new(false) });
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let usual = take_hook();
        set_hook(Box::new(move |info| {
            if !QUIET.get() {
                usual(info);
            }
        }));
    });
    QUIET.set(true);
    let result = run();
    QUIET.set(false);
    result
}
