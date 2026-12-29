//! Where the sectors of a case lie in the simulated flash.
use crate::case::{Case, Layout};
use crate::content::{Content, Image, Unit};
use std::fmt;

/// A sector that the swap uses. The letters are also its name in written runs and in pictures.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Sector {
    /// Sector of slot A.
    A(u32),
    /// Sector of slot B.
    B(u32),
    /// The scratch sector.
    T,
    /// L1: the marks.
    M,
    /// L1: the flag.
    F,
    /// L2: one of the three records.
    R(u32),
    /// L3: one of the two logs.
    G(u32),
    /// L3: the pointer.
    H,
}

impl Sector {
    /// Data is only ever copied. Everything else is a mark.
    pub fn is_data(self) -> bool {
        matches!(self, Sector::A(_) | Sector::B(_) | Sector::T)
    }

    /// Whether a unit of this sector holds a number: a record of L2 or the base of a log of L3.
    pub fn holds_number(self, unit: u32) -> bool {
        matches!(self, Sector::R(_) | Sector::G(_)) && unit == 0
    }
}

impl fmt::Display for Sector {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Sector::A(i) => write!(f, "A[{i}]"),
            Sector::B(i) => write!(f, "B[{i}]"),
            Sector::R(i) => write!(f, "R[{i}]"),
            Sector::G(i) => write!(f, "G[{i}]"),
            Sector::T | Sector::M | Sector::F | Sector::H => write!(f, "{self:?}"),
        }
    }
}

/// The map of the flash. The sectors in use are listed in a fixed order, data first. Between them
/// lie sectors that belong to nobody, so that a wrong sector number is noticed.
pub struct Places {
    pub case: Case,
    /// The sectors in use. Everywhere else a sector is known by its index in this list.
    pub sectors: Vec<Sector>,
    /// For every sector number of the flash the index in `sectors`.
    by_number: Vec<Option<usize>>,
    /// How many units of each sector the layout uses, from unit 0 on.
    used_units: Vec<u32>,
}

impl Places {
    pub fn new(case: Case) -> Places {
        let n = case.image_sectors;
        let marks = match case.layout {
            Layout::L1 => vec![Sector::M, Sector::F],
            Layout::L2 => (0..3).map(Sector::R).collect(),
            Layout::L3 | Layout::Trial => vec![Sector::G(0), Sector::G(1), Sector::H],
        };
        let mut areas: Vec<Vec<Sector>> = vec![
            (0..n).map(Sector::A).collect(),
            (0..n).map(Sector::B).collect(),
            vec![Sector::T],
        ];
        areas.extend(marks.into_iter().map(|sector| vec![sector]));

        let mut sectors = Vec::new();
        let mut by_number = vec![None];
        for area in areas {
            for sector in area {
                by_number.push(Some(sectors.len()));
                sectors.push(sector);
            }
            by_number.push(None);
        }
        let used_units = sectors
            .iter()
            .map(|sector| match sector {
                Sector::A(_) | Sector::B(_) | Sector::T | Sector::G(_) => case.units,
                Sector::M => case.steps(),
                Sector::F | Sector::R(_) | Sector::H => 1,
            })
            .collect();
        Places {
            case,
            sectors,
            by_number,
            used_units,
        }
    }

    /// The number of sectors of the flash, with those that belong to nobody.
    pub fn flash_sectors(&self) -> u32 {
        self.by_number.len() as u32
    }

    /// The index of the sector with this number, if the swap uses it.
    pub fn at_number(&self, number: u32) -> Option<usize> {
        *self.by_number.get(number as usize)?
    }

    /// The number of a sector in the flash.
    pub fn number_of(&self, sector: Sector) -> u32 {
        let index = self.index_of(sector);
        let number = self.by_number.iter().position(|&i| i == Some(index));
        number.expect("every sector in use has a number") as u32
    }

    /// The index of a sector in the list of sectors in use.
    pub fn index_of(&self, sector: Sector) -> usize {
        let n = self.case.image_sectors;
        let index = match sector {
            Sector::A(i) => i,
            Sector::B(i) => n + i,
            Sector::T => 2 * n,
            Sector::M => 2 * n + 1,
            Sector::F => 2 * n + 2,
            Sector::R(j) => 2 * n + 1 + j,
            Sector::G(c) => 2 * n + 1 + c,
            Sector::H => 2 * n + 3,
        } as usize;
        debug_assert_eq!(self.sectors[index], sector);
        index
    }

    /// How many units of the sector with this index the layout uses.
    pub fn used_units(&self, index: usize) -> u32 {
        self.used_units[index]
    }

    /// The flash before `format`: the two images, garbage everywhere else. No unit takes anything.
    pub fn at_the_start(&self) -> Vec<Unit> {
        let mut memory = Vec::new();
        for &sector in &self.sectors {
            for unit in 0..self.case.units {
                memory.push(Unit::programmed(match sector {
                    Sector::A(i) => Content::of_image(Image::X, i, unit),
                    Sector::B(i) => Content::of_image(Image::Y, i, unit),
                    _ => Content::GARBAGE,
                }));
            }
        }
        memory
    }
}
