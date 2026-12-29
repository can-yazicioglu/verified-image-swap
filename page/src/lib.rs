//! The compiled swap in a web page, where a visitor cuts the power.
//!
//! This is the library on the simulated flash of `sim/`, the same one that the search uses. The page
//! asks for a run of a boot, a request or a confirmation, and gets it as a row of pictures, one after
//! each step. It shows them one by one. If the visitor cuts the power in a step, the page asks for the
//! same run once more, with a cut in this step. Nothing is kept before the page accepts a run.
mod life;
mod pictures;
mod shown;
#[cfg(test)]
mod tests;

use life::{Life, Move, Run};
use pictures::Pictures;
use std::cell::RefCell;

/// What the page looks at: a device, and the pictures of its last run.
struct Page {
    life: Life,
    pictures: Pictures,
    run: Option<Run>,
    /// What leads to a failure, if the page has asked for it.
    shortest: Vec<Move>,
    text: String,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

fn with<T>(job: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with_borrow_mut(|page| job(page.as_mut().expect("the page calls `start` first")))
}

impl Page {
    fn show(&mut self, run: Run) -> u32 {
        self.pictures = Pictures::of(&self.life, &run);
        let end = run.end_as_number();
        self.run = Some(run);
        end
    }
}

/// A new device with this layout and this contract, both counted from 1. The marks are formatted,
/// and the first boot has found nothing to do.
#[no_mangle]
pub extern "C" fn start(layout: u32, contract: u32) {
    let life = Life::new(layout, contract);
    let page = Page {
        pictures: Pictures::at_rest(&life),
        life,
        run: None,
        shortest: Vec::new(),
        text: String::new(),
    };
    PAGE.set(Some(page));
}

/// Runs a boot (`call` 0), a request (1) or a confirmation (2). The power fails in step `cut_at`, counted
/// from 1, or not at all if this is 0. `damage` says what the cut leaves, and `seed` decides the rest. Gives
/// the way in which the run ended.
#[no_mangle]
pub extern "C" fn run(call: u32, cut_at: u32, damage: u32, seed: u32) -> u32 {
    with(|page| {
        let run = page.life.try_call(call, cut_at, damage, seed);
        page.show(run)
    })
}

/// The last run counts. Gives 0 if the images are as they should be, 1 if they are complete and in
/// the wrong order, and 2 if one is lost.
#[no_mangle]
pub extern "C" fn accept() -> u32 {
    with(|page| {
        let run = page.run.take().expect("a run before this");
        page.life.accept(run)
    })
}

/// After a boot that got through the application writes a new image to slot B. Gives its version, or 0 if
/// an image is lost already, or if slot B holds the image to go back to.
#[no_mangle]
pub extern "C" fn write_new_image() -> u32 {
    with(|page| {
        let version = page.life.write_new_image();
        page.pictures = Pictures::at_rest(&page.life);
        version
    })
}

/// Looks for a shortest way to lose an image, on a new device. Gives the number of its moves.
#[no_mangle]
pub extern "C" fn find_shortest() -> u32 {
    with(|page| {
        page.shortest = page.life.shortest();
        page.shortest.len() as u32
    })
}

/// Shows move number `i` of the shortest way. Gives the way in which this run ended, or 9 if the
/// application writes a new image here.
#[no_mangle]
pub extern "C" fn show_shortest(i: u32) -> u32 {
    with(|page| match page.shortest[i as usize].clone() {
        Move::Run(run) => page.show(run),
        Move::NewImage => 9,
    })
}

/// Cuts the power of a new device this often, at random. Gives the number of cuts after which an image
/// was lost or in the wrong slot, or 0 if this has not happened. If it has, the page shows that device.
#[no_mangle]
pub extern "C" fn cut_at_random(cuts: u32, seed: u32) -> u32 {
    with(|page| match page.life.cut_at_random(cuts, seed) {
        Some((made, life)) => {
            page.pictures = Pictures::at_rest(&life);
            page.life = life;
            made
        }
        None => 0,
    })
}

/// Numbers about the last run: where its pictures are, how many steps it has, how many bytes a picture
/// takes, how many sectors and units it shows, and which call it is. From 6 on, how many units of each
/// sector are in use.
#[no_mangle]
pub extern "C" fn look(what: u32) -> u32 {
    with(|page| match what {
        0 => page.pictures.bytes().as_ptr() as usize as u32,
        1 => page.pictures.steps(),
        2 => page.pictures.bytes_each(),
        3 => page.life.sectors(),
        4 => page.life.units(),
        5 => page.run.as_ref().map_or(0, Run::call_as_number),
        _ => page.life.used_units(what - 6),
    })
}

/// Writes the life of the device as a file for `power-cuts replay`, up to the first time that something
/// was wrong with the images. Gives its length, which is 0 as long as nothing was.
#[no_mangle]
pub extern "C" fn write_down() -> u32 {
    with(|page| {
        page.text = page.life.written();
        page.text.len() as u32
    })
}

#[no_mangle]
pub extern "C" fn text() -> *const u8 {
    with(|page| page.text.as_ptr())
}
