//! Lives of devices that the search does not try: units of 1 to 32 bytes, images of up to six sectors,
//! sectors anywhere in the flash, torn units with any bytes, and new images now and then. The power fails
//! at random.
use image_swap::marks::Marks;
use image_swap::{Boot, Slots, Swap};
use power_cuts::random::{Device, PowerCut, Random};

/// The three layouts, with a number for each.
trait Life<const W: usize> {
    fn live(&self, device: &mut Device<W>, slots: Slots, used: &[u32]) -> u32;
}

impl<const W: usize, M: Marks<W>> Life<W> for Swap<W, M> {
    /// Boots 40 times, asks after about half of the boots, and compares the slots with what is due. Now
    /// and then the application first writes a new image to slot B. Gives the number of swaps.
    fn live(&self, device: &mut Device<W>, slots: Slots, used: &[u32]) -> u32 {
        let start = device.memory.clone();
        let in_slots =
            |device: &Device<W>| [slots.a, slots.b].map(|a| device.content(a, slots.len));
        let mut images = in_slots(device);
        let (mut exchanged, mut swaps) = (false, 0);
        // What the slots may hold after the next boot. Both are right after a request that was cut.
        let mut right = vec![false];
        device.power_on();
        while self.format(device).is_err() {
            device.power_on();
        }
        for _ in 0..40 {
            device.power_on();
            let Ok(boot) = self.boot(device) else {
                continue;
            };
            let now = in_slots(device);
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
                let written = device.write_image(slots.b..slots.b + slots.len, &[]);
                images = in_slots(device);
                (exchanged, right) = (false, vec![false]);
                if written.is_err() {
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

/// Lives of devices with units of this size. Gives the number of swaps and of cuts.
fn lives<const W: usize>(count: u64) -> (u32, u32) {
    let (mut swaps, mut cuts) = (0, 0);
    for seed in 1..=count {
        let mut random = Random::new(seed);
        let len = 1 + random.below(6);
        // The marks are numbers in L2 and L3, and a number takes four bytes.
        let layout = if W < 4 { 1 } else { 1 + random.below(3) };
        let least = [3 * len, 1, 2][layout as usize - 1];
        let units = least + random.below(4);
        let sectors = 2 * len + 4 + random.below(4);
        let mut device = Device::new(random, sectors, units, layout == 1);
        // L2 needs less than C2 there.
        device.wide_damage = layout == 2;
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
