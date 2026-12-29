//! A flash whose power fails at random, for lives that the search does not try. A cut leaves any bytes
//! behind, and a step that the contract does not allow is a panic.
use image_swap::Flash;
use std::ops::Range;

/// Xorshift. The same seed gives the same numbers.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        random.below(1);
        random
    }

    pub fn below(&mut self, end: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % end as u64) as u32
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Unit<const W: usize> {
    pub data: [u8; W],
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
pub struct Device<const W: usize> {
    pub memory: Vec<Vec<Unit<W>>>,
    pub random: Random,
    /// So many steps get through before the next cut. If this is nothing, the power stays on.
    steps_left: Option<u32>,
    on: bool,
    /// Whether zeros may go over a unit in which a program step was cut and that still reads as erased
    /// (C1).
    zero_again: bool,
    /// Whether a cut in a program step can damage the whole sector. This is less than C2 promises.
    pub wide_damage: bool,
    pub cuts: u32,
}

#[derive(Debug)]
pub struct PowerCut;

impl<const W: usize> Device<W> {
    /// A device whose sectors hold anything, also what looks like a mark or like a record.
    pub fn new(random: Random, sectors: u32, units: u32, zero_again: bool) -> Device<W> {
        let mut device = Device {
            memory: Vec::new(),
            random,
            steps_left: None,
            on: false,
            zero_again,
            wide_damage: false,
            cuts: 0,
        };
        for _ in 0..sectors {
            let left_over = |_| Unit {
                data: device.left_over(),
                past: Past::Programmed,
            };
            let sector = (0..units).map(left_over).collect();
            device.memory.push(sector);
        }
        device
    }

    /// Switches the power on. Most cuts come early in a run, and some runs see none.
    pub fn power_on(&mut self) {
        self.on = true;
        let often = [3, 30, 300][self.random.below(3) as usize];
        self.steps_left = Some(self.random.below(often));
    }

    /// Switches the power on, and it does not fail any more.
    pub fn power_stays_on(&mut self) {
        self.on = true;
        self.steps_left = None;
    }

    /// The bytes in the `len` sectors from `first` on.
    pub fn content(&self, first: u32, len: u32) -> Vec<[u8; W]> {
        let sectors = &self.memory[first as usize..(first + len) as usize];
        sectors.iter().flatten().map(|unit| unit.data).collect()
    }

    /// Writes a new image to these sectors: these bytes, and then any others. A cut ends it, and the rest
    /// does not come.
    pub fn write_image(&mut self, sectors: Range<u32>, head: &[u8]) -> Result<(), PowerCut> {
        let mut head = head.iter();
        for sector in sectors {
            self.erase(sector)?;
            for unit in 0..self.units_per_sector() {
                let data = self.any_bytes().map(|any| *head.next().unwrap_or(&any));
                self.program(sector, unit, &data)?;
            }
        }
        Ok(())
    }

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
        let steps = self.steps_left.as_mut()?;
        if *steps > 0 {
            *steps -= 1;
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
        if self.steps_left.is_some() && self.random.below(500) == 0 {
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
