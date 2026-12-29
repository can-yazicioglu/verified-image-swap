//! One call of the library for each time that the power comes on, as a program for a RISC-V core. The
//! test bench says which call it is and where the sectors are, and it answers for the flash.
#![no_std]
#![no_main]

use core::arch::global_asm;
use core::panic::PanicInfo;
use core::ptr::{read_volatile, write_volatile};
use image_swap::marks::Marks;
use image_swap::{Boot, Flash, Slots, Swap, Trial, Tried};

global_asm!(
    ".section .start, \"ax\"",
    ".globl start",
    "start:",
    "la sp, stack_top",
    "j main",
);

/// The registers of the test bench, one word each.
#[derive(Clone, Copy)]
enum Register {
    /// Starts an operation of the flash: 1 reads a unit, 2 erases a sector, 3 programs a unit.
    Command,
    Sector,
    Unit,
    Data,
    /// Not zero if the last operation has failed.
    Status,
    /// How the call has ended. The run is over when this is written.
    Result,
    Call,
    Layout,
    Sectors,
    Units,
    SlotA,
    SlotB,
    Scratch,
    Length,
    Marks,
}

const REGISTERS: *mut u32 = 0x4000_0000 as *mut u32;

fn get(register: Register, offset: usize) -> u32 {
    // SAFETY: the test bench has a word there.
    unsafe { read_volatile(REGISTERS.add(register as usize + offset)) }
}

fn set(register: Register, value: u32) {
    // SAFETY: the test bench has a word there.
    unsafe { write_volatile(REGISTERS.add(register as usize), value) }
}

/// The driver of the flash.
struct Controller;

impl Controller {
    fn start(&mut self, command: u32, sector: u32, unit: u32) -> Result<(), u32> {
        set(Register::Sector, sector);
        set(Register::Unit, unit);
        set(Register::Command, command);
        match get(Register::Status, 0) {
            0 => Ok(()),
            error => Err(error),
        }
    }
}

impl Flash<4> for Controller {
    type Error = u32;

    fn sectors(&self) -> u32 {
        get(Register::Sectors, 0)
    }

    fn units_per_sector(&self) -> u32 {
        get(Register::Units, 0)
    }

    fn read(&mut self, sector: u32, unit: u32) -> Result<[u8; 4], u32> {
        self.start(1, sector, unit)?;
        Ok(get(Register::Data, 0).to_le_bytes())
    }

    fn erase(&mut self, sector: u32) -> Result<(), u32> {
        self.start(2, sector, 0)
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; 4]) -> Result<(), u32> {
        set(Register::Data, u32::from_le_bytes(*data));
        self.start(3, sector, unit)
    }
}

/// How a call can end, in numbers.
mod result {
    pub const FORMATTED: u32 = 1;
    pub const NOTHING_TO_DO: u32 = 2;
    pub const SWAPPED: u32 = 3;
    pub const ASKED: u32 = 4;
    pub const ON_TRIAL: u32 = 5;
    pub const WENT_BACK: u32 = 6;
    pub const CONFIRMED: u32 = 7;
    pub const ERROR: u32 = 8;
    pub const DOES_NOT_FIT: u32 = 9;
}

fn call<M: Marks<4>>(swap: Option<Swap<4, M>>, flash: &mut Controller) -> u32 {
    let Some(swap) = swap else {
        return result::DOES_NOT_FIT;
    };
    let end = match get(Register::Call, 0) {
        1 => swap.format(flash).map(|()| result::FORMATTED),
        2 => swap.boot(flash).map(|boot| match boot {
            Boot::NothingToDo => result::NOTHING_TO_DO,
            Boot::Swapped => result::SWAPPED,
        }),
        _ => swap.request(flash).map(|()| result::ASKED),
    };
    end.unwrap_or(result::ERROR)
}

fn call_of_a_trial(trial: Option<Trial<4>>, flash: &mut Controller) -> u32 {
    let Some(trial) = trial else {
        return result::DOES_NOT_FIT;
    };
    let end = match get(Register::Call, 0) {
        1 => trial.format(flash).map(|()| result::FORMATTED),
        2 => trial.boot(flash).map(|tried| match tried {
            Tried::NothingToDo => result::NOTHING_TO_DO,
            Tried::OnTrial => result::ON_TRIAL,
            Tried::WentBack => result::WENT_BACK,
        }),
        3 => trial.request(flash).map(|()| result::ASKED),
        _ => trial.confirm(flash).map(|()| result::CONFIRMED),
    };
    end.unwrap_or(result::ERROR)
}

#[no_mangle]
extern "C" fn main() -> ! {
    let mut flash = Controller;
    let slots = Slots {
        a: get(Register::SlotA, 0),
        b: get(Register::SlotB, 0),
        scratch: get(Register::Scratch, 0),
        len: get(Register::Length, 0),
    };
    let marks = [0, 1, 2].map(|i| get(Register::Marks, i));
    let [x, y, z] = marks;
    let end = match get(Register::Layout, 0) {
        1 => call(Swap::with_flag_and_marks(&flash, slots, x, y), &mut flash),
        2 => call(
            Swap::with_rotating_records(&flash, slots, marks),
            &mut flash,
        ),
        3 => call(Swap::with_two_logs(&flash, slots, [x, y], z), &mut flash),
        _ => call_of_a_trial(Trial::new(&flash, slots, [x, y], z), &mut flash),
    };
    set(Register::Result, end);
    loop {}
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
