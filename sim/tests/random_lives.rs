//! Lives of devices that the search does not try: units of 1 to 32 bytes, images of up to six sectors,
//! sectors anywhere in the flash, torn units with any bytes, and new images now and then. The power fails
//! at random.
use image_swap::marks::Marks;
use image_swap::{Boot, Flash, Slots, Swap};
use std::ops::Range;

/// Xorshift, so that every run of this test is the same.
struct Random(u64);

impl Random {
    fn below(&mut self, end: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % end as u64) as u32
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Unit<const W: usize> {
    data: [u8; W],
    /// What has happened to it since the last complete erase.
    past: Past,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Past {
    Erased,
    Programmed,
    CutInProgram,
    CutInErase,
}

/// A flash that forgets nothing, and stops when a rule is broken.
struct Device<const W: usize> {
    memory: Vec<Vec<Unit<W>>>,
    random: Random,
    /// So many steps get through before the next cut.
    steps_left: u32,
    on: bool,
    /// Whether zeros may go over a unit in which a program step was cut and that still reads as erased
    /// (C1).
    zero_again: bool,
    /// Whether a cut in a program step can damage the whole sector. This is less than C2 promises.
    wide_damage: bool,
    cuts: u32,
}

#[derive(Debug)]
struct PowerCut;

impl<const W: usize> Device<W> {
    fn any_bytes(&mut self) -> [u8; W] {
        std::array::from_fn(|_| self.random.below(256) as u8)
    }

    /// What stands in a unit before the first `format`. It can look like a mark or like a record.
    fn left_over(&mut self) -> [u8; W] {
        match self.random.below(4) {
            0 => [0xff; W],
            1 => [0; W],
            2 => {
                let mut small = [0; W];
                small[0] = self.random.below(20) as u8;
                small
            }
            _ => self.any_bytes(),
        }
    }

    /// Whether this step gets through. If not, whether it has started, and whether it is complete.
    fn cut(&mut self) -> Option<(bool, bool)> {
        assert!(self.on, "the library goes on after a power cut");
        if self.steps_left > 0 {
            self.steps_left -= 1;
            return None;
        }
        self.on = false;
        self.cuts += 1;
        let started = self.random.below(4) > 0;
        Some((started, started && self.random.below(3) == 0))
    }

    /// What a cut leaves in a unit: often something that looks right or untouched.
    fn torn(&mut self, past: Past, old: [u8; W], new: [u8; W]) -> Unit<W> {
        let data = match self.random.below(5) {
            0 => old,
            1 => new,
            2 => [0xff; W],
            3 => [0; W],
            _ => self.any_bytes(),
        };
        Unit { data, past }
    }
}

impl<const W: usize> Flash<W> for Device<W> {
    type Error = PowerCut;

    fn sectors(&self) -> u32 {
        self.memory.len() as u32
    }

    fn units_per_sector(&self) -> u32 {
        self.memory[0].len() as u32
    }

    fn read(&mut self, sector: u32, unit: u32) -> Result<[u8; W], PowerCut> {
        assert!(self.on, "the library goes on after a power cut");
        // The power can fail before a read as well. That is rare here, because there are many reads.
        if self.random.below(500) == 0 {
            self.on = false;
            self.cuts += 1;
            return Err(PowerCut);
        }
        Ok(self.memory[sector as usize][unit as usize].data)
    }

    fn erase(&mut self, sector: u32) -> Result<(), PowerCut> {
        let cut = self.cut();
        let all_at_once = self.random.below(3) == 0;
        let looks = self.torn(Past::CutInErase, [0xff; W], [0; W]);
        for unit in 0..self.memory[0].len() {
            let old = self.memory[sector as usize][unit].data;
            self.memory[sector as usize][unit] = match cut {
                Some((false, _)) => break,
                Some((_, false)) if all_at_once => looks,
                Some((_, false)) => self.torn(Past::CutInErase, old, [0xff; W]),
                _ => Unit {
                    data: [0xff; W],
                    past: Past::Erased,
                },
            };
        }
        cut.map_or(Ok(()), |_| Err(PowerCut))
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; W]) -> Result<(), PowerCut> {
        let Unit { data: old, past } = self.memory[sector as usize][unit as usize];
        let again = self.zero_again && old == [0xff; W] && *data == [0; W];
        assert!(
            past == Past::Erased || past == Past::CutInProgram && again,
            "a step that the contract does not allow"
        );
        let cut = self.cut();
        if self.wide_damage && matches!(cut, Some((true, false))) && self.random.below(2) == 0 {
            for other in 0..self.memory[0].len() {
                let old = self.memory[sector as usize][other].data;
                self.memory[sector as usize][other] = self.torn(Past::CutInProgram, old, *data);
            }
        }
        let left = match cut {
            Some((false, _)) => return Err(PowerCut),
            Some((_, false)) => self.torn(Past::CutInProgram, old, *data),
            _ => Unit {
                data: *data,
                past: Past::Programmed,
            },
        };
        self.memory[sector as usize][unit as usize] = left;
        cut.map_or(Ok(()), |_| Err(PowerCut))
    }
}

/// The three layouts, with a number for each.
trait Life<const W: usize> {
    fn live(&self, device: &mut Device<W>, slots: Slots, used: &[u32]) -> u32;
}

impl<const W: usize, M: Marks<W>> Life<W> for Swap<W, M> {
    /// Boots 40 times, asks after about half of the boots, and compares the slots with what is due. Now
    /// and then the application first writes a new image to slot B. Gives the number of swaps.
    fn live(&self, device: &mut Device<W>, slots: Slots, used: &[u32]) -> u32 {
        let start = device.memory.clone();
        let content = |memory: &[Vec<Unit<W>>], first: u32| -> Vec<[u8; W]> {
            let sectors = &memory[first as usize..(first + slots.len) as usize];
            sectors.iter().flatten().map(|unit| unit.data).collect()
        };
        let mut images = [content(&start, slots.a), content(&start, slots.b)];
        let (mut exchanged, mut swaps) = (false, 0);
        // What the slots may hold after the next boot. Both are right after a request that was cut.
        let mut right = vec![false];
        while power_on(device) && self.format(device).is_err() {}
        for _ in 0..40 {
            power_on(device);
            let Ok(boot) = self.boot(device) else {
                continue;
            };
            let now = [
                content(&device.memory, slots.a),
                content(&device.memory, slots.b),
            ];
            let fits = |is_exchanged| match is_exchanged {
                true => now[0] == images[1] && now[1] == images[0],
                false => now == images,
            };
            assert!(fits(true) || fits(false), "an image is lost");
            if boot == Boot::Swapped {
                right.retain(|&order| order != exchanged);
                swaps += 1;
            }
            // Two images that were not written completely can be the same.
            let order = right.into_iter().find(|&order| fits(order));
            exchanged = order.expect("the right order");
            right = vec![exchanged];
            if device.random.below(4) == 0 {
                let complete = write_an_image(device, slots.b..slots.b + slots.len).is_ok();
                images = [
                    content(&device.memory, slots.a),
                    content(&device.memory, slots.b),
                ];
                (exchanged, right) = (false, vec![false]);
                if !complete {
                    continue;
                }
            }
            if device.random.below(2) == 0 {
                right = match self.request(device) {
                    Ok(()) => vec![!exchanged],
                    Err(PowerCut) => vec![exchanged, !exchanged],
                };
            }
        }
        for (number, sector) in start.iter().enumerate() {
            let is_used = used.contains(&(number as u32));
            assert!(
                is_used || *sector == device.memory[number],
                "it touched sector {number}"
            );
        }
        swaps
    }
}

/// Any bytes in these sectors. If the power fails, what is there already stays, and the rest does not
/// come.
fn write_an_image<const W: usize>(
    device: &mut Device<W>,
    sectors: Range<u32>,
) -> Result<(), PowerCut> {
    for sector in sectors {
        device.erase(sector)?;
        for unit in 0..device.units_per_sector() {
            let data = device.any_bytes();
            device.program(sector, unit, &data)?;
        }
    }
    Ok(())
}

fn power_on<const W: usize>(device: &mut Device<W>) -> bool {
    device.on = true;
    // Most cuts come early in a run, and some power-ons see none.
    let often = [3, 30, 300][device.random.below(3) as usize];
    device.steps_left = device.random.below(often);
    true
}

/// Lives of devices with units of this size. Gives the number of swaps and of cuts.
fn lives<const W: usize>(count: u64) -> (u32, u32) {
    let (mut swaps, mut cuts) = (0, 0);
    for seed in 1..=count {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        random.below(1);
        let len = 1 + random.below(6);
        // The marks are numbers in L2 and L3, and a number takes four bytes.
        let layout = if W < 4 { 1 } else { 1 + random.below(3) };
        let least = [3 * len, 1, 2][layout as usize - 1];
        let units = least + random.below(4);
        let sectors = 2 * len + 4 + random.below(4);
        let mut device = Device {
            memory: Vec::new(),
            random,
            steps_left: 0,
            on: false,
            zero_again: layout == 1,
            wide_damage: layout == 2,
            cuts: 0,
        };
        for _ in 0..sectors {
            let past = Past::Programmed;
            let sector = (0..units).map(|_| device.left_over());
            let sector = sector.collect::<Vec<_>>().into_iter();
            device
                .memory
                .push(sector.map(|data| Unit { data, past }).collect());
        }
        // Any places, until one of them fits.
        let (swap, slots, used) = loop {
            let mut any = || device.random.below(sectors);
            let (a, b, scratch, [x, y, z]) = (any(), any(), any(), [any(), any(), any()]);
            let slots = Slots { a, b, scratch, len };
            let swap: Option<Box<dyn Life<W>>> = match layout {
                1 => Swap::with_flag_and_marks(&device, slots, x, y).map(|s| Box::new(s) as _),
                2 => {
                    Swap::with_rotating_records(&device, slots, [x, y, z]).map(|s| Box::new(s) as _)
                }
                _ => Swap::with_two_logs(&device, slots, [x, y], z).map(|s| Box::new(s) as _),
            };
            if let Some(swap) = swap {
                let marks = [x, y, z].into_iter().take(if layout == 1 { 2 } else { 3 });
                let used = (a..a + len).chain(b..b + len).chain([scratch]).chain(marks);
                break (swap, slots, used.collect::<Vec<_>>());
            }
        };
        swaps += swap.live(&mut device, slots, &used);
        cuts += device.cuts;
    }
    (swaps, cuts)
}

#[test]
fn no_image_is_lost_with_other_units_sizes_and_places() {
    for (swaps, cuts) in [
        lives::<1>(2_000),
        lives::<2>(2_000),
        lives::<4>(2_000),
        lives::<8>(2_000),
        lives::<16>(2_000),
        lives::<32>(2_000),
    ] {
        println!("{swaps} swaps, {cuts} cuts");
        assert!(
            swaps > 10_000 && cuts > 40_000,
            "{swaps} swaps, {cuts} cuts"
        );
    }
}
