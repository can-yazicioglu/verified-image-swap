//! A swap on trial and the lowest version that may run, used together by a boot loader and an
//! application that gets new images. The power fails at random. The version of an image stands in its
//! first four bytes.
use image_swap::{Floor, Slots, Trial, Tried};
use power_cuts::random::{Device, PowerCut, Random};
use std::ops::ControlFlow::{self, Break, Continue};

/// How the lowest version is used. Only the first way is right.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Order {
    /// At every power-on the boot loader raises it to the version of the image that is kept.
    RaiseToTheKeptOne,
    /// It raises it to the version of the image that is about to start.
    RaiseToTheNewOne,
    /// It raises it only if nothing is on trial.
    RaiseOnlyWithoutATrial,
    /// A new image raises it as well, just before it confirms itself.
    RaiseBeforeTheConfirmation,
    /// The boot loader does not compare the versions.
    StartEveryImage,
}

struct Updates<const W: usize> {
    trial: Trial<W>,
    floor: Floor,
    slots: Slots,
    order: Order,
    /// Some images fail the check of the boot loader, and then they have no version.
    some_are_bad: bool,
}

/// What must never happen.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Wrong {
    NothingMayRun,
    AnOlderOneRuns,
}

fn version<const W: usize>(device: &Device<W>, slot: u32) -> u32 {
    let first = device.memory[slot as usize][0].data;
    u32::from_le_bytes(first[..4].try_into().unwrap())
}

/// What a test knows about a device.
struct Seen<const W: usize> {
    /// The images in the two slots, in either order.
    images: [Vec<[u8; W]>; 2],
    /// The highest version that the device has kept so far.
    kept: u32,
    /// How often this version went up.
    raised: u32,
    trials: u32,
    new_images: u32,
}

impl<const W: usize> Updates<W> {
    fn in_slots(&self, device: &Device<W>) -> [Vec<[u8; W]>; 2] {
        [self.slots.a, self.slots.b].map(|slot| device.content(slot, self.slots.len))
    }

    /// The version of the image in this slot, if it passes the check.
    fn checked(&self, device: &Device<W>, slot: u32) -> Option<u32> {
        let is_bad = self.some_are_bad && device.memory[slot as usize][1].data[0] < 64;
        (!is_bad).then(|| version(device, slot))
    }

    /// What the boot loader does at each power-on: whether the image in slot A is on trial, and whether
    /// it starts.
    fn boot_loader(&self, device: &mut Device<W>) -> Result<(bool, bool), PowerCut> {
        let is_on_trial = self.trial.boot(device)? == Tried::OnTrial;
        let [in_a, in_b] = [self.slots.a, self.slots.b].map(|slot| self.checked(device, slot));
        let raise_to = match self.order {
            Order::RaiseOnlyWithoutATrial if is_on_trial => None,
            Order::RaiseToTheNewOne => in_a,
            _ if is_on_trial => in_b,
            _ => in_a,
        };
        if let Some(version) = raise_to {
            self.floor.raise(device, version)?;
        }
        let is_allowed = match in_a {
            Some(version) => self.floor.allows(device, version)?,
            None => false,
        };
        Ok((
            is_on_trial,
            is_allowed || self.order == Order::StartEveryImage,
        ))
    }

    fn power_on(
        &self,
        device: &mut Device<W>,
        seen: &mut Seen<W>,
    ) -> Result<ControlFlow<Wrong>, PowerCut> {
        let found = self.boot_loader(device);
        let [a, b] = self.in_slots(device);
        let (is_on_trial, starts) = found?;
        assert!(
            seen.images == [a.clone(), b.clone()] || seen.images == [b, a],
            "an image is lost"
        );
        if !starts {
            // The device restarts. That helps only if another image comes back.
            return Ok(match is_on_trial {
                true => Continue(()),
                false => Break(Wrong::NothingMayRun),
            });
        }
        let running = version(device, self.slots.a);
        // From here on the image in slot A runs.
        if running < seen.kept {
            return Ok(Break(Wrong::AnOlderOneRuns));
        }
        if is_on_trial {
            seen.trials += 1;
            if device.random.below(2) == 0 {
                return Ok(Continue(()));
            }
            if self.order == Order::RaiseBeforeTheConfirmation {
                self.floor.raise(device, running)?;
            }
            self.trial.confirm(device)?;
        }
        // From here on this image is kept.
        seen.raised += u32::from(running > seen.kept);
        seen.kept = running;
        if device.random.below(2) == 0 {
            // One lower than the one that is kept, the same, or up to two higher
            let number = (seen.kept - 1).saturating_add(device.random.below(4));
            let slot = self.slots.b..self.slots.b + self.slots.len;
            let written = device.write_image(slot, &number.to_le_bytes());
            seen.images = self.in_slots(device);
            seen.new_images += u32::from(written.is_ok());
            written?;
        }
        if device.random.below(2) == 0 {
            self.trial.request(device)?;
        }
        Ok(Continue(()))
    }
}

/// The sectors of the lowest version.
const RECORDS: [u32; 2] = [4, 5];
const RECORD_POINTER: u32 = 6;

/// A device with two images, prepared for trials.
fn prepared<const W: usize>(seed: u64, order: Order) -> (Device<W>, Updates<W>) {
    let mut random = Random::new(seed);
    let len = 1 + random.below(3);
    let units = 2 + random.below(4);
    let mut device = Device::<W>::new(random, 2 * len + 7, units, false);
    let slots = Slots {
        a: 7,
        b: 7 + len,
        scratch: 0,
        len,
    };
    for slot in [slots.a, slots.b] {
        let number = 1 + device.random.below(3);
        device.memory[slot as usize][0].data[..4].copy_from_slice(&number.to_le_bytes());
    }
    let updates = Updates {
        trial: Trial::new(&device, slots, [1, 2], 3).unwrap(),
        floor: Floor::new(&device, RECORDS, RECORD_POINTER).unwrap(),
        slots,
        order,
        some_are_bad: false,
    };
    device.power_on();
    while updates.trial.format(&mut device).is_err() {
        device.power_on();
    }
    device.power_on();
    while updates.floor.format(&mut device).is_err() {
        device.power_on();
    }
    (device, updates)
}

/// Lives of devices with units of this size. Gives what went wrong, and the numbers of complete new
/// images, of power-ons with an image on trial, of versions that were kept, and of cuts.
fn lives<const W: usize>(count: u64, order: Order) -> (Vec<Wrong>, [u32; 4]) {
    let (mut wrong, mut trials, mut raised) = (Vec::new(), 0, 0);
    let (mut new_images, mut cuts) = (0, 0);
    for seed in 1..=count {
        let (mut device, updates) = prepared::<W>(seed, order);
        let mut seen = Seen {
            images: updates.in_slots(&device),
            kept: 0,
            raised: 0,
            trials: 0,
            new_images: 0,
        };
        for _ in 0..40 {
            device.power_on();
            if let Ok(Break(failure)) = updates.power_on(&mut device, &mut seen) {
                wrong.push(failure);
                break;
            }
        }
        trials += seen.trials;
        raised += seen.raised;
        new_images += seen.new_images;
        cuts += device.cuts;
    }
    (wrong, [new_images, trials, raised, cuts])
}

#[test]
fn no_image_runs_that_is_older_than_one_that_was_kept() {
    for (wrong, [new_images, trials, raised, cuts]) in [
        lives::<4>(3_000, Order::RaiseToTheKeptOne),
        lives::<8>(3_000, Order::RaiseToTheKeptOne),
        lives::<16>(3_000, Order::RaiseToTheKeptOne),
    ] {
        println!("{new_images} new images, {trials} trials, {raised} kept, {cuts} cuts");
        assert_eq!(wrong, []);
        assert!(new_images > 7_000 && trials > 8_000 && raised > 4_000 && cuts > 40_000);
    }
}

#[test]
fn other_ways_to_use_the_lowest_version_go_wrong() {
    for (order, what) in [
        (Order::RaiseToTheNewOne, Wrong::NothingMayRun),
        (Order::RaiseOnlyWithoutATrial, Wrong::AnOlderOneRuns),
        (Order::RaiseBeforeTheConfirmation, Wrong::NothingMayRun),
        (Order::StartEveryImage, Wrong::AnOlderOneRuns),
    ] {
        let (wrong, ..) = lives::<4>(3_000, order);
        println!("{order:?}: {what:?} in {} of 3000 lives", wrong.len());
        assert!(!wrong.is_empty(), "{order:?}");
        assert!(wrong.iter().all(|found| *found == what), "{order:?}");
    }
}

/// Between the power-ons all sectors but those of the lowest version can get other contents. So the marks
/// say anything, and slot A holds anything. In half of the devices some images fail the check.
#[test]
fn no_older_image_starts_whatever_else_is_written() {
    let (mut started, mut raised, mut refused) = (0, 0, 0);
    for seed in 1..=3_000 {
        let (mut device, mut updates) = prepared::<8>(seed, Order::RaiseToTheKeptOne);
        updates.some_are_bad = seed % 2 == 0;
        let mut kept = 0;
        for number in 0..40 {
            device.power_on();
            if let Ok((is_on_trial, starts)) = updates.boot_loader(&mut device) {
                let running = version(&device, updates.slots.a);
                if starts {
                    assert!(running >= kept, "{running} starts after {kept}");
                    started += 1;
                    if !is_on_trial {
                        raised += u32::from(running > kept);
                        kept = running;
                    }
                } else {
                    refused += 1;
                }
            }
            let sectors = device.memory.len() as u32;
            let others = Random::new(1_000 * seed + number);
            let others = Device::<8>::new(others, sectors, device.memory[0].len() as u32, false);
            for (sector, other) in (0..sectors).zip(others.memory) {
                let is_free = !RECORDS.contains(&sector) && sector != RECORD_POINTER;
                if is_free && device.random.below(3) == 0 {
                    device.memory[sector as usize] = other;
                }
            }
        }
    }
    println!("{started} starts, {raised} of them with a higher version, {refused} refused");
    assert!(started > 10_000 && raised > 3_000 && refused > 10_000);
}
