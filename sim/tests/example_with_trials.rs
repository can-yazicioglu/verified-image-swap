//! The second example in docs/contracts.md, word for word: a boot loader that uses trials and the lowest
//! version together, and the application.
use image_swap::{Flash, Slots};
use power_cuts::random::{Device, PowerCut, Random};

/// The sectors of the first example.
const SLOTS: Slots = Slots {
    a: 16,
    b: 22,
    scratch: 28,
    len: 6,
};
const UNITS: u32 = 12;

#[derive(Debug)]
enum Error {
    Sectors,
    Flash,
}

impl From<PowerCut> for Error {
    fn from(_: PowerCut) -> Error {
        Error::Flash
    }
}

/// An image begins with its version, and its last unit makes the sum of all units zero.
fn image(version: u32) -> Vec<u32> {
    let mut units: Vec<u32> = (0..SLOTS.len * UNITS - 1).map(|i| version + i).collect();
    let sum = units
        .iter()
        .fold(0, |sum: u32, unit| sum.wrapping_add(*unit));
    units.push(sum.wrapping_neg());
    units
}

fn write(device: &mut Device<4>, slot: u32, image: &[u32]) {
    let bytes: Vec<u8> = image.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    device.write_image(slot..slot + SLOTS.len, &bytes).unwrap();
}

fn version_in(device: &mut Device<4>, slot: u32) -> Result<Option<u32>, PowerCut> {
    let (mut version, mut sum) = (None, 0u32);
    for sector in slot..slot + SLOTS.len {
        for unit in 0..UNITS {
            let data = u32::from_le_bytes(device.read(sector, unit)?);
            version = version.or(Some(data));
            sum = sum.wrapping_add(data);
        }
    }
    Ok(version.filter(|_| sum == 0))
}

/// One power-on without a cut. Says whether the image in slot A has started. If it has and if it works,
/// the application does its part. A new device goes through the factory first.
#[rustfmt::skip]
fn power_on(mut flash: Device<4>, is_new: bool, works: bool) -> (Device<4>, bool) {
    let slots = SLOTS;
    let mut has_started = false;
    flash.power_stays_on();
    let mut run = || -> Result<(), Error> {
        let mut start = |slot| has_started = slot == slots.a;
        let restart = || ();
        // In docs/contracts.md:
        use image_swap::{Floor, Trial, Tried};

        let trial = Trial::new(&flash, slots, [29, 30], 31)
            .ok_or(Error::Sectors)?;
        // Three sectors that nothing else uses
        let floor = Floor::new(&flash, [32, 33], 34)
            .ok_or(Error::Sectors)?;

        // Only here:
        if is_new {
        // Again there:
        // Factory, until both get through
        trial.format(&mut flash)?;
        floor.format(&mut flash)?;

        // Only here:
        }
        // Again there:
        // Boot loader, at each power-on. The function
        // version_in is your own. It checks the image in
        // this slot, and a bad one has no version
        let tried = trial.boot(&mut flash)?;
        let in_a = version_in(&mut flash, slots.a)?;
        let kept = match tried {
            Tried::OnTrial => {
                version_in(&mut flash, slots.b)?
            }
            _ => in_a,
        };
        // If the old image has gone bad, the new one
        // can still start
        if let Some(version) = kept {
            floor.raise(&mut flash, version)?;
        }
        if let Some(version) = in_a {
            if floor.allows(&mut flash, version)? {
                start(slots.a);
            }
        }
        restart();

        // Only here:
        if !has_started || !works {
            return Ok(());
        }
        // Again there:
        // Application, once it knows that it works.
        // Without a trial this changes nothing
        trial.confirm(&mut flash)?;
        // Now slot B is free for the next image. Once it
        // is complete there
        trial.request(&mut flash)?;
        // Up to here.
        Ok(())
    };
    run().unwrap();
    (flash, has_started)
}

/// The first power-on of a device that holds these images. The one in slot A works.
fn new_device(in_a: u32, in_b: u32) -> Device<4> {
    let mut device = Device::<4>::new(Random::new(1), 35, UNITS, false);
    device.power_stays_on();
    write(&mut device, SLOTS.a, &image(in_a));
    write(&mut device, SLOTS.b, &image(in_b));
    let (device, has_started) = power_on(device, true, true);
    assert!(has_started);
    device
}

/// A later power-on. Says as well which versions the slots hold then.
fn later(device: Device<4>, works: bool) -> (Device<4>, bool, [Option<u32>; 2]) {
    let (mut device, has_started) = power_on(device, false, works);
    let versions = [SLOTS.a, SLOTS.b].map(|slot| version_in(&mut device, slot).unwrap());
    (device, has_started, versions)
}

#[test]
fn the_example_in_the_docs_is_this_one() {
    let page = include_str!("../../docs/contracts.md");
    let (_, printed) = page.split_once("```rust\nuse image_swap::{Floor,").unwrap();
    let (printed, _) = printed.split_once("```").unwrap();
    let printed = format!("use image_swap::{{Floor,{printed}");
    let printed: Vec<&str> = printed.lines().map(str::trim).collect();

    let here = include_str!("example_with_trials.rs");
    let (_, compiled) = here.split_once("// In docs/contracts.md:\n").unwrap();
    let (compiled, _) = compiled.split_once("        // Up to here.").unwrap();
    let mut is_there = true;
    let is_printed = |line: &&str| {
        match *line {
            "// Only here:" => is_there = false,
            "// Again there:" => is_there = true,
            _ => return is_there,
        }
        false
    };
    let compiled: Vec<&str> = compiled.lines().map(str::trim).filter(is_printed).collect();
    assert_eq!(printed, compiled);
}

#[test]
fn a_new_image_that_works_stays_and_one_that_does_not_goes() {
    // Version 1 has asked for a trial of version 2, but this one does not work.
    let device = new_device(1, 2);
    let (device, has_started, versions) = later(device, false);
    assert!(has_started && versions == [Some(2), Some(1)]);
    // So version 1 comes back, and asks again.
    let (device, has_started, versions) = later(device, true);
    assert!(has_started && versions == [Some(1), Some(2)]);
    // This time version 2 confirms itself. It asks for a trial of version 1, which is too old by now.
    let (device, has_started, versions) = later(device, true);
    assert!(has_started && versions == [Some(2), Some(1)]);
    let (device, has_started, versions) = later(device, true);
    assert!(!has_started && versions == [Some(1), Some(2)]);
    let (_, has_started, versions) = later(device, false);
    assert!(has_started && versions == [Some(2), Some(1)]);
}

/// The old image fails its check while the new one is on trial. The new one starts all the same, and it
/// stays. The bad one never starts again.
#[test]
fn an_old_image_that_has_gone_bad_does_not_stop_the_new_one() {
    let mut device = new_device(1, 2);
    device.memory[SLOTS.a as usize + 1][3].data[0] ^= 1;
    let (device, has_started, versions) = later(device, true);
    assert!(has_started && versions == [Some(2), None]);
    let (device, has_started, versions) = later(device, false);
    assert!(!has_started && versions == [None, Some(2)]);
    let (_, has_started, versions) = later(device, false);
    assert!(has_started && versions == [Some(2), None]);
}
