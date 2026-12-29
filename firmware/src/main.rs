//! A program that does nothing but boot with one of the three layouts, or try a new image and confirm
//! it, to see how large the swap gets on a microcontroller. The flash behind it is a stub: this
//! program is built, not run.
#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;
#[cfg(not(feature = "trial"))]
use image_swap::Swap;
use image_swap::{Flash, Slots};
#[cfg(feature = "trial")]
use image_swap::{Trial, Tried};

struct Stub;

// What a driver would do. These functions have fixed names, so that `tools/size.py` can leave them out.

#[no_mangle]
#[inline(never)]
fn flash_read(sector: u32, unit: u32) -> Result<[u8; 4], ()> {
    black_box((sector, unit));
    black_box(Ok([0; 4]))
}

#[no_mangle]
#[inline(never)]
fn flash_erase(sector: u32) -> Result<(), ()> {
    black_box(sector);
    black_box(Ok(()))
}

#[no_mangle]
#[inline(never)]
fn flash_program(sector: u32, unit: u32, data: &[u8; 4]) -> Result<(), ()> {
    black_box((sector, unit, data));
    black_box(Ok(()))
}

impl Flash<4> for Stub {
    type Error = ();

    fn sectors(&self) -> u32 {
        128
    }

    fn units_per_sector(&self) -> u32 {
        1024
    }

    fn read(&mut self, sector: u32, unit: u32) -> Result<[u8; 4], ()> {
        flash_read(sector, unit)
    }

    fn erase(&mut self, sector: u32) -> Result<(), ()> {
        flash_erase(sector)
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; 4]) -> Result<(), ()> {
        flash_program(sector, unit, data)
    }
}

const SLOTS: Slots = Slots {
    a: 16,
    b: 64,
    scratch: 112,
    len: 48,
};

/// The same for a swap that has to be confirmed. Here the new image works at once.
#[cfg(feature = "trial")]
#[no_mangle]
#[inline(never)]
fn boot(flash: &mut Stub) -> bool {
    match Trial::new(flash, SLOTS, [113, 114], 115) {
        Some(trial) => match trial.boot(flash) {
            Ok(Tried::OnTrial) => trial.confirm(flash).is_ok(),
            booted => booted.is_ok(),
        },
        None => false,
    }
}

/// Everything that a boot loader needs: check the sectors and carry out a swap that is due.
#[cfg(not(feature = "trial"))]
#[no_mangle]
#[inline(never)]
fn boot(flash: &mut Stub) -> bool {
    #[cfg(feature = "flag-and-marks")]
    let swap = Swap::with_flag_and_marks(flash, SLOTS, 113, 114);
    #[cfg(feature = "rotating-records")]
    let swap = Swap::with_rotating_records(flash, SLOTS, [113, 114, 115]);
    #[cfg(feature = "two-logs")]
    let swap = Swap::with_two_logs(flash, SLOTS, [113, 114], 115);
    match swap {
        Some(swap) => swap.boot(flash).is_ok(),
        None => false,
    }
}

#[no_mangle]
extern "C" fn _start() -> ! {
    black_box(boot(&mut Stub));
    loop {}
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
