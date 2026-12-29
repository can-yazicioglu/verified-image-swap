//! What the search does not try: sectors that do not fit, marks that have no room, sector numbers close
//! to 2^32, large images, a second request, garbage in all records of L2, a chip that refuses a second
//! attempt, a confirmation that comes too early or too late, and the example in docs/contracts.md.
use image_swap::marks::Marks;
use image_swap::{Boot, Flash, Slots, Swap, Trial, Tried};
use std::collections::{HashMap, HashSet};

/// A flash of any size. A unit that is not in the map reads as erased.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sparse {
    sectors: u32,
    units: u32,
    programmed: HashMap<(u32, u32), [u8; 4]>,
    /// The power fails after so many erases and program steps.
    steps_left: u32,
    /// Units that had an attempt since the last erase, if the chip refuses another one.
    tried: Option<HashSet<(u32, u32)>>,
}

impl Sparse {
    /// Two images whose sectors are numbered.
    fn with_images(sectors: u32, units: u32, slots: Slots) -> Sparse {
        let mut programmed = HashMap::new();
        for i in 0..slots.len {
            programmed.insert((slots.a + i, 0), (2 * i + 1).to_le_bytes());
            programmed.insert((slots.b + i, 0), (2 * i + 2).to_le_bytes());
        }
        Sparse {
            sectors,
            units,
            programmed,
            steps_left: u32::MAX,
            tried: None,
        }
    }

    fn step(&mut self) -> Result<(), ()> {
        self.steps_left = self.steps_left.checked_sub(1).ok_or(())?;
        Ok(())
    }

    /// Whether each slot holds the image that it held at the beginning.
    fn is_in_place(&self, slots: Slots) -> bool {
        (0..slots.len).all(|i| {
            let held = |slot: u32| self.programmed.get(&(slot + i, 0)).copied();
            held(slots.a) == Some((2 * i + 1).to_le_bytes())
                && held(slots.b) == Some((2 * i + 2).to_le_bytes())
        })
    }

    /// Whether slot A holds the image that began in slot B, and the other way round.
    fn is_exchanged(&self, slots: Slots) -> bool {
        let Slots { a, b, .. } = slots;
        self.is_in_place(Slots {
            a: b,
            b: a,
            ..slots
        })
    }
}

impl Flash<4> for Sparse {
    type Error = ();

    fn sectors(&self) -> u32 {
        self.sectors
    }

    fn units_per_sector(&self) -> u32 {
        self.units
    }

    fn read(&mut self, sector: u32, unit: u32) -> Result<[u8; 4], ()> {
        assert!(sector < self.sectors && unit < self.units);
        Ok(*self.programmed.get(&(sector, unit)).unwrap_or(&[0xff; 4]))
    }

    fn erase(&mut self, sector: u32) -> Result<(), ()> {
        assert!(sector < self.sectors);
        self.step()?;
        for unit in 0..self.units {
            self.programmed.remove(&(sector, unit));
            if let Some(tried) = &mut self.tried {
                tried.remove(&(sector, unit));
            }
        }
        Ok(())
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; 4]) -> Result<(), ()> {
        assert!(sector < self.sectors && unit < self.units);
        if let Some(tried) = &mut self.tried {
            let is_first = tried.insert((sector, unit));
            is_first.then_some(()).ok_or(())?;
        }
        self.step()?;
        self.programmed.insert((sector, unit), *data);
        Ok(())
    }
}

/// Whether these sectors exist and are all different.
fn fit(sectors: u32, slots: Slots, marks: &[u32]) -> bool {
    let images = (0..slots.len as u64).flat_map(|i| [slots.a as u64 + i, slots.b as u64 + i]);
    let others = marks.iter().map(|&s| s as u64);
    let mut used: Vec<u64> = images.chain([slots.scratch as u64]).chain(others).collect();
    let count = used.len();
    used.sort();
    used.dedup();
    slots.len > 0 && used.len() == count && used.iter().all(|&s| s < sectors as u64)
}

/// Compares the three constructors with `fit`. The marks have room in this flash.
fn check_places(flash: &Sparse, slots: Slots, [x, y, z]: [u32; 3]) -> usize {
    let fits_two = fit(flash.sectors, slots, &[x, y]);
    let fits_three = fit(flash.sectors, slots, &[x, y, z]);
    let l1 = Swap::with_flag_and_marks(flash, slots, x, y).is_some();
    let l2 = Swap::with_rotating_records(flash, slots, [x, y, z]).is_some();
    let l3 = Swap::with_two_logs(flash, slots, [x, y], z).is_some();
    let trial = Trial::new(flash, slots, [x, y], z).is_some();
    assert_eq!(l1, fits_two, "L1 {slots:?} {x} {y}");
    assert_eq!(l2, fits_three, "L2 {slots:?} {x} {y} {z}");
    assert_eq!(l3, fits_three, "L3 {slots:?} {x} {y} {z}");
    assert_eq!(trial, fits_three, "Trial {slots:?} {x} {y} {z}");
    usize::from(fits_two) + 2 * usize::from(fits_three)
}

#[test]
fn only_sectors_that_exist_and_are_all_different_are_taken() {
    let flash = Sparse::with_images(8, 6, slots(0, 0, 0, 0));
    let mut taken = 0;
    for len in 0..=2 {
        for places in 0..9u32.pow(6) {
            let digit = |i| places / 9u32.pow(i) % 9;
            let slots = slots(digit(0), digit(1), digit(2), len);
            taken += check_places(&flash, slots, [digit(3), digit(4), digit(5)]);
        }
    }
    assert!(taken > 0);
}

/// The size of a flash. The constructors do not ask for more.
struct Size {
    sectors: u32,
    units: u32,
}

impl<const W: usize> Flash<W> for Size {
    type Error = ();

    fn sectors(&self) -> u32 {
        self.sectors
    }

    fn units_per_sector(&self) -> u32 {
        self.units
    }

    fn read(&mut self, _sector: u32, _unit: u32) -> Result<[u8; W], ()> {
        Err(())
    }

    fn erase(&mut self, _sector: u32) -> Result<(), ()> {
        Err(())
    }

    fn program(&mut self, _sector: u32, _unit: u32, _data: &[u8; W]) -> Result<(), ()> {
        Err(())
    }
}

/// Compares the three constructors with the room that the marks need, for units of `W` bytes.
fn check_room<const W: usize>() {
    for len in 1..=3 {
        for units in 0..=10 {
            let sectors = 2 * len + 4;
            let (flash, slots) = (Size { sectors, units }, slots(0, len, 2 * len, len));
            let [x, y, z] = [1, 2, 3].map(|i| 2 * len + i);
            let l1 = Swap::<W, _>::with_flag_and_marks(&flash, slots, x, y).is_some();
            let l2 = Swap::<W, _>::with_rotating_records(&flash, slots, [x, y, z]).is_some();
            let l3 = Swap::<W, _>::with_two_logs(&flash, slots, [x, y], z).is_some();
            // One unit for each copy, one for a number, and a number with at least one mark behind it.
            let has_room = [
                W >= 1 && units >= 3 * len,
                W >= 4 && units >= 1,
                W >= 4 && units >= 2,
            ];
            assert_eq!(
                [l1, l2, l3],
                has_room,
                "{W} bytes, {units} units, {len} sectors"
            );
        }
    }
}

#[test]
fn only_marks_that_have_room_are_taken() {
    check_room::<0>();
    check_room::<1>();
    check_room::<3>();
    check_room::<4>();
    check_room::<8>();
}

#[test]
fn sector_numbers_close_to_the_largest_one_do_not_overflow() {
    let last = u32::MAX - 1;
    let flash = Sparse::with_images(u32::MAX, 9, slots(0, 0, 0, 0));
    let mut taken = 0;
    for a in [0, last - 6, last - 1, last, u32::MAX] {
        for b in [3, last - 6, last - 3, last - 1, last, u32::MAX] {
            for len in [1, 2, 3, u32::MAX / 3, u32::MAX / 3 + 1, u32::MAX] {
                if len < 4 {
                    taken += check_places(&flash, slots(a, b, last - 8, len), [last - 9, 9, 10]);
                } else {
                    let slots = slots(a, b, last - 8, len);
                    assert!(Swap::with_two_logs(&flash, slots, [last - 9, 9], 10).is_none());
                    assert!(Trial::new(&flash, slots, [last - 9, 9], 10).is_none());
                    assert!(
                        Swap::with_rotating_records(&flash, slots, [last - 9, 9, 10]).is_none()
                    );
                }
            }
        }
    }
    assert!(taken > 0);

    let slots = slots(last - 1, last - 3, last - 4, 2);
    let mut flash = Sparse::with_images(u32::MAX, 6, slots);
    let swap = Swap::with_two_logs(&flash, slots, [last - 5, last - 6], 0).unwrap();
    exchange_once(&swap, &mut flash, slots);
}

#[test]
fn images_with_many_sectors_are_exchanged_as_well() {
    let slots = slots(0, 22_000, 44_000, 22_000);
    let start = Sparse::with_images(44_004, 2, slots);
    let records = Swap::with_rotating_records(&start, slots, [44_001, 44_002, 44_003]).unwrap();
    exchange_once(&records, &mut start.clone(), slots);
    let logs = Swap::with_two_logs(&start, slots, [44_001, 44_002], 44_003).unwrap();
    exchange_once(&logs, &mut start.clone(), slots);
}

#[test]
fn a_second_request_changes_nothing() {
    let slots = slots(0, 2, 4, 2);
    let start = Sparse::with_images(8, 6, slots);
    ask_twice(
        &Swap::with_flag_and_marks(&start, slots, 5, 6).unwrap(),
        &start,
    );
    ask_twice(
        &Swap::with_rotating_records(&start, slots, [5, 6, 7]).unwrap(),
        &start,
    );
    ask_twice(
        &Swap::with_two_logs(&start, slots, [5, 6], 7).unwrap(),
        &start,
    );
}

/// A confirmation can come at any time, also after a boot that was cut. It must not end a swap or a
/// way back that is under way.
#[test]
fn a_confirmation_in_the_middle_changes_nothing() {
    let slots = slots(2, 0, 4, 2);
    let mut flash = Sparse::with_images(8, 5, slots);
    let trial = Trial::new(&flash, slots, [5, 6], 7).unwrap();
    trial.format(&mut flash).unwrap();
    let mut confirmations = Vec::new();
    let mut confirm = |flash: &Sparse| {
        let mut confirmed = flash.clone();
        trial.confirm(&mut confirmed).unwrap();
        let has_ended = confirmed != *flash;
        confirmations.push(has_ended);
        if has_ended {
            assert!(confirmed.is_exchanged(slots));
        }
        // What has not ended goes on: the exchange, if there is one, and the way back.
        while trial.boot(&mut confirmed) == Ok(Tried::OnTrial) {}
        assert_eq!(confirmed.is_exchanged(slots), has_ended);
        assert_eq!(confirmed.is_in_place(slots), !has_ended);
    };
    confirm(&flash);
    trial.request(&mut flash).unwrap();
    for end in [Tried::OnTrial, Tried::WentBack] {
        for steps in 0.. {
            let mut cut = flash.clone();
            cut.steps_left = steps;
            let booted = trial.boot(&mut cut);
            cut.steps_left = u32::MAX;
            confirm(&cut);
            if booted.is_ok() {
                assert_eq!(booted, Ok(end));
                flash = cut;
                break;
            }
        }
    }
    // It counts from the last mark of the exchange to the first mark of the way back.
    let changes = confirmations.windows(2).filter(|two| two[0] != two[1]);
    assert_eq!(changes.count(), 2);
}

/// Only unsteady reads can show such records, so the proofs leave them out.
#[test]
fn garbage_in_all_records_is_not_a_number_of_steps() {
    let slots = slots(0, 2, 4, 2);
    let mut flash = Sparse::with_images(8, 6, slots);
    let swap = Swap::with_rotating_records(&flash, slots, [5, 6, 7]).unwrap();
    for (record, number) in [(5, 1_000_u32), (6, 5_000), (7, 9_000)] {
        flash.programmed.insert((record, 0), number.to_le_bytes());
    }
    let before = flash.clone();
    assert_eq!(swap.boot(&mut flash), Ok(Boot::NothingToDo));
    assert_eq!(flash, before);
}

/// Under C2 a chip may refuse a second attempt with an error. Then one cut is enough to stop L1 for
/// good. After a cut in one of the six marks no boot gets to its end any more. A cut in a request stops
/// nothing, because the next request erases the flag before it sets it. L2 and L3 do not need such an
/// attempt.
#[test]
fn l1_gets_stuck_if_the_chip_refuses_a_second_attempt() {
    let slots = slots(0, 2, 4, 2);
    let start = Sparse::with_images(8, 6, slots);
    let l1 = Swap::with_flag_and_marks(&start, slots, 5, 6).unwrap();
    assert_eq!(cuts_that_stop(&l1, &start), [6, 0]);
    let l2 = Swap::with_rotating_records(&start, slots, [5, 6, 7]).unwrap();
    assert_eq!(cuts_that_stop(&l2, &start), [0, 0]);
    let l3 = Swap::with_two_logs(&start, slots, [5, 6], 7).unwrap();
    assert_eq!(cuts_that_stop(&l3, &start), [0, 0]);
}

/// How many cuts in a boot stop all further boots, and how many in a request stop all further requests.
fn cuts_that_stop<M: Marks<4>>(swap: &Swap<4, M>, start: &Sparse) -> [usize; 2] {
    let mut idle = start.clone();
    idle.tried = Some(HashSet::new());
    swap.format(&mut idle).unwrap();
    let mut asked = idle.clone();
    swap.request(&mut asked).unwrap();
    let asks = |flash: &mut Sparse| {
        swap.boot(flash).unwrap();
        swap.request(flash).is_ok()
    };
    let boots = |flash: &mut Sparse| swap.boot(flash).is_ok();
    [
        cuts_that_stop_all(boots, &asked),
        cuts_that_stop_all(asks, &idle),
    ]
}

/// Cuts this right before each step has an effect. Counts the cuts after which it fails a hundred times.
fn cuts_that_stop_all(succeeds: impl Fn(&mut Sparse) -> bool, start: &Sparse) -> usize {
    let mut stuck = 0;
    for steps in 0.. {
        let mut flash = start.clone();
        flash.steps_left = steps;
        if succeeds(&mut flash) {
            return stuck;
        }
        flash.steps_left = u32::MAX;
        if !(0..100).any(|_| succeeds(&mut flash)) {
            stuck += 1;
            // All four sectors of the images are still there.
            let held: HashSet<[u8; 4]> = flash.programmed.values().copied().collect();
            assert!((1..=4_u32).all(|number| held.contains(&number.to_le_bytes())));
        }
    }
    stuck
}

fn slots(a: u32, b: u32, scratch: u32, len: u32) -> Slots {
    Slots { a, b, scratch, len }
}

/// One request, and more boots than are needed.
fn exchange_once<M: Marks<4>>(swap: &Swap<4, M>, flash: &mut Sparse, slots: Slots) {
    swap.format(flash).unwrap();
    assert_eq!(swap.boot(flash), Ok(Boot::NothingToDo));
    swap.request(flash).unwrap();
    assert_eq!(swap.boot(flash), Ok(Boot::Swapped));
    for _ in 0..2 {
        assert!(flash.is_exchanged(slots));
        assert_eq!(swap.boot(flash), Ok(Boot::NothingToDo));
    }
}

/// Asks again before the swap has begun, and after each number of steps in the middle of it.
fn ask_twice<M: Marks<4>>(swap: &Swap<4, M>, start: &Sparse) {
    let mut asked = start.clone();
    swap.format(&mut asked).unwrap();
    swap.request(&mut asked).unwrap();
    for steps in 0.. {
        let mut flash = asked.clone();
        flash.steps_left = steps;
        let booted = swap.boot(&mut flash);
        flash.steps_left = u32::MAX;
        if booted.is_ok() {
            return;
        }
        let before = flash.clone();
        swap.request(&mut flash).unwrap();
        // After a cut in the last mark nothing may be due any more. Then this is a new request.
        if flash != before {
            assert_eq!(swap.boot(&mut before.clone()), Ok(Boot::NothingToDo));
        }
    }
}

#[derive(Debug)]
enum Error {
    Sectors,
    Flash,
}

impl From<()> for Error {
    fn from(_: ()) -> Error {
        Error::Flash
    }
}

/// The three calls of the example one after the other.
#[rustfmt::skip]
fn example(mut flash: Sparse) -> Result<Sparse, Error> {
    // In docs/contracts.md:
    use image_swap::{Slots, Swap};

    // Error is a type of your own. Two slots of six sectors each
    let slots = Slots { a: 16, b: 22, scratch: 28, len: 6 };
    // Two logs and a pointer
    let swap = Swap::with_two_logs(&flash, slots, [29, 30], 31)
        .ok_or(Error::Sectors)?;

    // Factory, until it gets through
    swap.format(&mut flash)?;

    // Boot loader, at each power-on
    // Start slot A only after Ok
    swap.boot(&mut flash)?;

    // Application, to ask for the swap
    swap.request(&mut flash)?;
    // Up to here.
    Ok(flash)
}

#[test]
fn the_example_in_the_docs_is_this_one_and_works() {
    let between = |text: &str, start: &str, end: &str| -> Vec<String> {
        let text = text.split_once(start).unwrap().1.split_once(end).unwrap().0;
        text.lines().map(|line| line.trim().to_string()).collect()
    };
    let printed = between(include_str!("../../docs/contracts.md"), "```rust\n", "```");
    let here = include_str!("sizes_and_places.rs");
    let compiled = between(here, "// In docs/contracts.md:\n", "    // Up to here.");
    assert_eq!(printed, compiled);

    let slots = slots(16, 22, 28, 6);
    let mut flash = example(Sparse::with_images(32, 256, slots)).unwrap();
    assert!(!flash.is_exchanged(slots));
    let swap = Swap::with_two_logs(&flash, slots, [29, 30], 31).unwrap();
    assert_eq!(swap.boot(&mut flash), Ok(Boot::Swapped));
    assert!(flash.is_exchanged(slots));
    // Without room for the marks there is no swap.
    let small = example(Sparse::with_images(32, 1, slots));
    assert!(matches!(small, Err(Error::Sectors)));
}
