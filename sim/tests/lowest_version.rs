//! The lowest version that may run, under every contract.
use image_swap::Floor;
use power_cuts::floor::search_all;
use power_cuts::random::{Device, Random};

#[test]
fn it_never_goes_down_if_reads_are_steady() {
    for found in search_all() {
        println!("{found:?}");
        assert!(found.is_as_expected(), "{found:?}");
    }
}

/// The search uses small numbers only. The largest number of all is no version, because an erased slot
/// reads like that. So it changes nothing, and no image may run with it.
#[test]
fn an_erased_slot_has_no_version() {
    let mut device = Device::<4>::new(Random::new(1), 3, 2, false);
    device.power_stays_on();
    let floor = Floor::new(&device, [0, 1], 2).unwrap();
    floor.format(&mut device).unwrap();
    for (raised, lowest) in [
        (u32::MAX, 0),
        (5, 5),
        (u32::MAX, 5),
        (4, 5),
        (Floor::LARGEST, Floor::LARGEST),
        (u32::MAX, Floor::LARGEST),
    ] {
        floor.raise(&mut device, raised).unwrap();
        assert_eq!(floor.get(&mut device).unwrap(), lowest);
        for version in [0, 4, 5, 6, Floor::LARGEST, u32::MAX] {
            let is_right = version >= lowest && version != u32::MAX;
            assert_eq!(floor.allows(&mut device, version).unwrap(), is_right);
        }
    }
}
