//! The library as machine code on a RISC-V core. The core runs in a test bench of its own, see
//! `rtl/bench.cpp`, and asks here for each operation of the flash. So the search follows it as it
//! follows the library that is compiled for this computer.
use crate::case::{Case, Layout};
use crate::device::{library, slots, Program, Reply};
use crate::explore::{cases, head, Outcome};
use crate::flash::{SimFlash, Stop};
use crate::places::{Places, Sector};
use image_swap::Flash;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

/// What the test bench says: the commands of the flash, and how a run ends.
const READ: u32 = 1;
const ERASE: u32 = 2;
const PROGRAM: u32 = 3;
const ENDED: u32 = 4;
const TRAPPED: u32 = 5;
const ENDLESS: u32 = 6;

/// The calls, and what the program says when they return.
const TOTALS: u32 = 0;
const FORMAT: u32 = 1;
const BOOT: u32 = 2;
const REQUEST: u32 = 3;
const CONFIRM: u32 = 4;
const FORMATTED: u32 = 1;
const NOTHING_TO_DO: u32 = 2;
const SWAPPED: u32 = 3;
const ASKED: u32 = 4;
const ON_TRIAL: u32 = 5;
const WENT_BACK: u32 = 6;
const CONFIRMED: u32 = 7;

/// A running test bench.
pub struct Bench {
    process: Child,
    pipes: RefCell<(ChildStdin, ChildStdout)>,
}

impl Bench {
    /// Starts the test bench with a program for the core.
    pub fn start(bench: &str, program: &str) -> Result<Bench, String> {
        let mut process = Command::new(bench)
            .arg(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("{bench}: {error}"))?;
        let to = process.stdin.take().expect("it is piped");
        let from = process.stdout.take().expect("it is piped");
        let pipes = RefCell::new((to, from));
        Ok(Bench { process, pipes })
    }

    /// How many clock cycles it has simulated, and how often the power came on.
    pub fn totals(&self) -> (u64, u32) {
        self.send(&[TOTALS; 11]);
        let [_, low, high, power_ons] = self.receive();
        (u64::from(high) << 32 | u64::from(low), power_ons)
    }

    fn send(&self, words: &[u32]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let sent = self.pipes.borrow_mut().0.write_all(&bytes);
        sent.expect("the test bench listens");
    }

    fn receive(&self) -> [u32; 4] {
        let mut bytes = [0; 16];
        let received = self.pipes.borrow_mut().1.read_exact(&mut bytes);
        received.expect("the test bench answers");
        [0, 4, 8, 12].map(|at| u32::from_le_bytes([0, 1, 2, 3].map(|i| bytes[at + i])))
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        // It ends by itself when nobody writes any more, but nobody has to wait for that.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The library on the core, with the layout and the sectors of one case.
pub struct OnCore<'a> {
    bench: &'a Bench,
    /// The registers from `Layout` on, in the order of `rtl/program/src/main.rs`.
    places: [u32; 10],
}

impl<'a> OnCore<'a> {
    pub fn new(bench: &'a Bench, places: &Places) -> OnCore<'a> {
        let number = |sector| places.number_of(sector);
        let (layout, marks) = match places.case.layout {
            Layout::L1 => (1, [number(Sector::M), number(Sector::F), 0]),
            Layout::L2 => (2, [0, 1, 2].map(|j| number(Sector::R(j)))),
            Layout::L3 => (3, [Sector::G(0), Sector::G(1), Sector::H].map(number)),
            Layout::Trial => (4, [Sector::G(0), Sector::G(1), Sector::H].map(number)),
        };
        let (slots, sectors) = (slots(places), places.flash_sectors());
        let [x, y, z] = marks;
        let units = places.case.units;
        let places = [
            layout,
            sectors,
            units,
            slots.a,
            slots.b,
            slots.scratch,
            slots.len,
            x,
            y,
            z,
        ];
        OnCore { bench, places }
    }

    /// The power comes on, and the core makes one call. If the flash returns an error, the power is
    /// gone, and nothing of the core is left.
    fn power_on(&self, call: u32, flash: &mut SimFlash) -> Result<u32, Stop> {
        let mut start = vec![call];
        start.extend(self.places);
        self.bench.send(&start);
        loop {
            let [what, sector, unit, data] = self.bench.receive();
            let answer = match what {
                READ => flash.read(sector, unit).map(u32::from_le_bytes),
                ERASE => flash.erase(sector).map(|()| 0),
                PROGRAM => flash.program(sector, unit, &data.to_le_bytes()).map(|()| 0),
                ENDED => return Ok(data),
                TRAPPED => panic!("the core has met an instruction that it cannot execute"),
                ENDLESS => panic!("a call on the core does not end"),
                _ => panic!("the test bench says {what}"),
            };
            match answer {
                Ok(data) => self.bench.send(&[0, data]),
                Err(stop) => {
                    self.bench.send(&[1, 0]);
                    return Err(stop);
                }
            }
        }
    }
}

impl Program for OnCore<'_> {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        let end = self.power_on(FORMAT, flash)?;
        assert_eq!(end, FORMATTED, "format on the core");
        Ok(())
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        Ok(match self.power_on(BOOT, flash)? {
            NOTHING_TO_DO => Reply::NothingToDo,
            SWAPPED => Reply::Swapped,
            ON_TRIAL => Reply::OnTrial,
            WENT_BACK => Reply::WentBack,
            end => panic!("a boot on the core ends with {end}"),
        })
    }

    fn request(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        let end = self.power_on(REQUEST, flash)?;
        assert_eq!(end, ASKED, "a request on the core");
        Ok(())
    }

    fn confirm(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        let end = self.power_on(CONFIRM, flash)?;
        assert_eq!(end, CONFIRMED, "a confirmation on the core");
        Ok(())
    }
}

/// A program, and one number for all that it has read, erased and programmed, in this order. Two programs
/// with the same number have done the same on the flash.
struct Followed<'a> {
    program: Box<dyn Program + 'a>,
    so_far: &'a Cell<u64>,
}

impl Followed<'_> {
    fn follow<T: Copy + Hash>(&self, flash: &SimFlash, end: Result<T, Stop>) -> Result<T, Stop> {
        let mut hasher = DefaultHasher::new();
        (self.so_far.get(), flash.events(), end.ok()).hash(&mut hasher);
        self.so_far.set(hasher.finish());
        end
    }
}

impl Program for Followed<'_> {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        let end = self.program.format(flash);
        self.follow(flash, end)
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        let end = self.program.boot(flash);
        self.follow(flash, end)
    }

    fn request(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        let end = self.program.request(flash);
        self.follow(flash, end)
    }

    fn confirm(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        let end = self.program.confirm(flash);
        self.follow(flash, end)
    }
}

/// A case on the core, and the same one on this computer.
struct Compared {
    row: String,
    is_same: bool,
    power_ons: u64,
    cycles: u64,
}

impl Compared {
    fn of(case: Case, bench: &str, program: &str) -> Result<Compared, String> {
        let bench = Bench::start(bench, program)?;
        let deeds = [Cell::new(0), Cell::new(0)];
        let follow = |program, so_far| Box::new(Followed { program, so_far });
        let on_core = Outcome::with(case, |places| {
            follow(Box::new(OnCore::new(&bench, places)), &deeds[0])
        });
        let (cycles, power_ons) = bench.totals();
        let here = Outcome::with(case, |places| follow(library(places), &deeds[1]));
        let is_same = on_core.is_same_as(&here) && deeds[0] == deeds[1];
        let row = match is_same {
            true => on_core.row(),
            false => format!(
                "{}\nTHE CORE MAKES A DIFFERENCE. This computer:\n{}\n\
                 What each run reads, erases and programs is compared as well.",
                on_core.row(),
                here.row()
            ),
        };
        Ok(Compared {
            row,
            is_same,
            power_ons: power_ons.into(),
            cycles,
        })
    }
}

/// Goes through the cases with images of one sector with the library on the core, some of them at the
/// same time, and compares each with the library on this computer. True if they are all the same. A
/// sample has only the case with the smallest sectors for each layout under each contract.
pub fn compare(
    bench: &str,
    program: &str,
    sample: bool,
    say: impl Fn(&str) -> Result<(), String>,
) -> Result<bool, String> {
    say(&format!("{}\n", head()))?;
    let mut cases = cases(true);
    if sample {
        cases.dedup_by_key(|case| (case.contract, case.layout));
    }
    let (cases, next) = (&cases, &AtomicUsize::new(0));
    let (sender, receiver) = mpsc::channel();
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from) {
            let sender = sender.clone();
            scope.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&case) = cases.get(i) else {
                    return;
                };
                let compared = Compared::of(case, bench, program);
                sender.send((i, compared)).expect("each row is awaited");
            });
        }
        drop(sender);
        let (mut power_ons, mut cycles) = (0, 0);
        let mut waiting: BTreeMap<usize, Compared> = BTreeMap::new();
        for row in 0..cases.len() {
            // The rows come in any order and are printed in this one.
            let compared = loop {
                if let Some(compared) = waiting.remove(&row) {
                    break compared;
                }
                let (i, compared) = receiver.recv().expect("each case ends");
                waiting.insert(i, compared?);
            };
            say(&format!("{}\n", compared.row))?;
            if !compared.is_same {
                next.store(cases.len(), Ordering::Relaxed);
                return Ok(false);
            }
            power_ons += compared.power_ons;
            cycles += compared.cycles;
        }
        let count = cases.len();
        say(&format!(
            "\nThe core makes no difference in all {count} cases: {power_ons} power-ons, {cycles} clock cycles\n"
        ))?;
        Ok(true)
    })
}
