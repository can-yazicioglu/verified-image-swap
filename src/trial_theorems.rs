//! What the proofs about trials and about the lowest version add up to. As in `theorems.rs`, each story
//! is a program that nobody runs, and its `ensures` clause is the theorem. This module exists only for
//! the prover.
use crate::flash::*;
use crate::floor::*;
use crate::marks::units::read_number;
use crate::marks::*;
use crate::model::*;
use crate::slots::Slots;
use crate::theorems::Layout;
use crate::trial::*;
use crate::trial_lemmas::*;
use vstd::prelude::*;

verus! {

/// One trial. The marks are prepared, again and again until that gets through. Then the application
/// asks for the trial, once, and from then on the device boots at each power-on until nothing is due
/// any more. Whenever a boot puts the new image on trial, `works` says whether it confirms itself.
///
/// An image that does not work never stays. One that has confirmed itself stays. If it works and there
/// is no cut, it confirms itself.
#[verus::trusted(spec)]
pub fn one_trial<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    works: bool,
) -> (confirmed: bool)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(old(device)@, slots),
        6 * slots.len <= u32::MAX,
    ensures
        ({
            let (before, after) = (old(device)@, final(device)@);
            ||| works && exchanged(before, after, slots.a, slots.b, slots.len)
            ||| !confirmed && in_place(before, after, slots.a, slots.b, slots.len)
        }),
        works && old(device).run().cuts_left == 0 ==> confirmed,
        untouched_but(
            old(device)@,
            final(device)@,
            (Layout::TwoLogs { logs, pointer }).used(slots),
        ),
{
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    proof {
        trial_fits(logs, pointer, device@, slots, units);
    }
    if let Some(trial) = Trial::new(device, slots, logs, pointer) {
        let confirmed = try_once(&trial, device, works);
        proof {
            let used = (Layout::TwoLogs { logs, pointer }).used(slots);
            rest_is_untouched(&trial, None, old(device)@, device@, used);
        }
        return confirmed;
    }
    // Not reached, because the layout fits.

    assert(false);
    false
}

/// What the image in slot A wishes to do when it runs, in this order.
#[verus::trusted]
#[derive(Clone, Copy)]
pub struct Wish {
    /// If it is on trial, it says that it works.
    pub confirms: bool,
    /// If it is kept, it asks for a trial of the image in slot B.
    pub asks: bool,
}

/// One time that a boot got through, and what happened after it.
#[verus::trusted]
pub ghost struct Moment<const W: usize> {
    /// The number of the power-on, counted from 0.
    pub number: int,
    /// How many cuts were still to come when the boot loader was done.
    pub cuts_left: nat,
    /// What the boot loader left in the flash.
    pub flash: Memory<W>,
    /// The boot has said that the image in slot A is on trial.
    pub is_on_trial: bool,
    /// The boot loader has started this image.
    pub runs: bool,
    pub wish: Wish,
    /// This image is kept. It was not on trial, or it has said that it works, and that was not cut.
    pub is_kept: bool,
    /// The flash with what the application then wrote to slot B. It writes only if its image is kept.
    pub written: Memory<W>,
    /// Neither the confirmation nor the request was cut.
    pub got_through: bool,
}

/// How things are the next time that a boot gets through.
///
/// An image that is kept stays where it is, until the application asks for a trial. Then the images
/// change places, and the new one is on trial. If the power is cut on the way there, the trial can also
/// be over without a run of the new image. An image that is not kept leaves, and the old one comes back.
/// If the confirmation was cut, it is one or the other.
///
/// If power-ons are missing between the two moments, their boots were cut. Each cut has hit one boot,
/// one confirmation or one request.
#[verus::trusted]
pub open spec fn next_boot<const W: usize>(now: Moment<W>, next: Moment<W>, slots: Slots) -> bool {
    let Slots { a, b, len, .. } = slots;
    let stays = in_place(now.written, next.flash, a, b, len) && !next.is_on_trial;
    let moves = exchanged(now.written, next.flash, a, b, len);
    let missing = next.number - now.number - 1;
    let cut_wishes: int = if now.got_through {
        0
    } else {
        1
    };
    &&& missing >= 0
    &&& missing + cut_wishes == now.cuts_left - next.cuts_left
    &&& if now.is_kept {
        if now.wish.asks {
            moves && next.is_on_trial || stays && next.cuts_left < now.cuts_left
        } else {
            stays
        }
    } else {
        moves && !next.is_on_trial || stays && now.wish.confirms
    }
}

/// What holds for each moment on its own. An image on trial is kept if it says that it works and this is
/// not cut. Only an image that is kept writes, and it never changes slot A.
#[verus::trusted]
pub open spec fn is_right<const W: usize>(now: Moment<W>, slots: Slots) -> bool {
    &&& if now.is_on_trial {
        &&& now.is_kept ==> now.wish.confirms
        &&& now.wish.confirms && now.got_through ==> now.is_kept
    } else {
        now.is_kept
    }
    &&& if now.is_kept {
        &&& now.written.len() == now.flash.len()
        &&& image(now.written, slots.a, slots.len) == image(now.flash, slots.a, slots.len)
    } else {
        now.written == now.flash
    }
}

/// The wish at this moment. There is none if the image does not run, and none after the last one of the
/// list.
#[verus::trusted]
pub open spec fn wish_at<const W: usize>(wishes: Seq<Wish>, moment: Moment<W>) -> Wish {
    if moment.runs && 0 <= moment.number < wishes.len() {
        wishes[moment.number]
    } else {
        Wish { confirms: false, asks: false }
    }
}

/// The moments of a life that begins with the flash `before` and ends with the flash `after`. Up to the
/// first one nothing has moved, and `next_boot` says what comes after each of them. The application has
/// done exactly what it wished to. At the last moment there are no more wishes, and nothing is on trial.
#[verus::trusted]
pub open spec fn is_a_life<const W: usize>(
    before: Memory<W>,
    cuts_left: nat,
    life: Seq<Moment<W>>,
    wishes: Seq<Wish>,
    after: Memory<W>,
    slots: Slots,
) -> bool {
    &&& life.len() > 0
    &&& 0 <= life[0].number <= cuts_left - life[0].cuts_left
    &&& in_place(before, life[0].flash, slots.a, slots.b, slots.len)
    &&& !life[0].is_on_trial
    &&& forall|i: int| 0 < i < life.len() ==> next_boot(life[i - 1], #[trigger] life[i], slots)
    &&& forall|i: int|
        0 <= i < life.len() ==> is_right(#[trigger] life[i], slots) && life[i].wish == wish_at(
            wishes,
            life[i],
        )
    &&& life.last().number >= wishes.len()
    &&& !life.last().is_on_trial
    &&& life.last().flash == after
}

/// Any life of a device that tries new images before it keeps them. At every power-on it boots. If the
/// boot gets through, the image in slot A runs. If it is on trial, it can say that it works. If it is
/// kept, also in this very run, it may write a new image to slot B, or a part of one, and ask for a trial
/// of whatever stands there. `wishes` says at which power-on it does what. Every boot, every confirmation
/// and every request can be cut. After the last wish the device boots until nothing is on trial any more.
///
/// The moments of this life are the power-ons at which a boot got through, and `is_a_life` says what
/// happens to the images.
#[verus::trusted(spec)]
pub fn any_trials<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    wishes: &[Wish],
) -> (life: Ghost<Seq<Moment<W>>>)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(old(device)@, slots),
        6 * slots.len <= u32::MAX,
    ensures
        is_a_life(old(device)@, old(device).run().cuts_left, life@, wishes@, final(device)@, slots),
        forall|i: int| 0 <= i < life@.len() ==> (#[trigger] life@[i]).runs,
        untouched_but(
            old(device)@,
            final(device)@,
            (Layout::TwoLogs { logs, pointer }).used(slots),
        ),
{
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    proof {
        trial_fits(logs, pointer, device@, slots, units);
    }
    if let Some(trial) = Trial::new(device, slots, logs, pointer) {
        let life = live(&trial, None, device, wishes);
        proof {
            let used = (Layout::TwoLogs { logs, pointer }).used(slots);
            rest_is_untouched(&trial, None, old(device)@, device@, used);
        }
        return life;
    }
    // Not reached, because the layout fits.

    assert(false);
    Ghost(Seq::empty())
}

/// Where a device with a lowest version keeps everything.
#[verus::trusted]
#[derive(Clone, Copy)]
pub struct Places {
    pub slots: Slots,
    pub logs: [u32; 2],
    pub pointer: u32,
    /// These three sectors hold the lowest version.
    pub records: [u32; 2],
    pub record_pointer: u32,
}

#[verus::trusted]
impl Places {
    pub open spec fn used(self) -> Seq<int> {
        let Places { slots, logs, pointer, records, record_pointer } = self;
        (Layout::TwoLogs { logs, pointer }).used(slots) + seq![
            records[0] as int,
            records[1] as int,
            record_pointer as int,
        ]
    }

    /// The sectors exist, none is used twice, and the marks and the version have room.
    pub open spec fn fit<const W: usize>(self, m: Memory<W>) -> bool {
        let Places { slots, logs, pointer, .. } = self;
        &&& (Layout::TwoLogs { logs, pointer }).fits(m, slots)
        &&& 6 * slots.len <= u32::MAX
        &&& self.used().no_duplicates()
        &&& forall|i: int| 0 <= i < self.used().len() ==> 0 <= #[trigger] self.used()[i] < m.len()
    }
}

/// The version of an image: the number in its first four bytes, lowest byte first.
#[verus::trusted]
pub open spec fn version<const W: usize>(image: Seq<Seq<[u8; W]>>) -> int {
    let unit = image[0][0];
    unit[0] + 256 * (unit[1] + 256 * (unit[2] + 256 * unit[3]))
}

/// The version of the image in slot A.
#[verus::trusted]
pub open spec fn version_in_a<const W: usize>(m: Memory<W>, slots: Slots) -> int {
    version(image(m, slots.a, slots.len))
}

/// The image in slot A is not on trial, or it is not older than the one that would come back. That one
/// stands in slot B. The largest number of all is no version.
#[verus::trusted]
pub open spec fn may_run<const W: usize>(moment: Moment<W>, slots: Slots) -> bool {
    moment.is_on_trial ==> {
        let other = version(image(moment.flash, slots.b, slots.len));
        other <= version_in_a(moment.flash, slots) < u32::MAX
    }
}

/// The same life with a boot loader that looks at the versions before it starts an image. First it raises
/// the lowest version to that of the image that is kept. This is the one in slot A or, while that one is
/// on trial, the one in slot B. Then it starts the image in slot A if the lowest version allows it. If
/// not, the device restarts.
///
/// The number is never in the way of an image that is kept, and of one on trial only if this is older or
/// has the number that is no version. And no image runs that is older than one that was kept before.
#[verus::trusted(spec)]
pub fn any_updates<const W: usize, D: Device<W>>(
    device: &mut D,
    places: Places,
    wishes: &[Wish],
) -> (life: Ghost<Seq<Moment<W>>>)
    requires
        places.fit(old(device)@),
        version_in_a(old(device)@, places.slots) < u32::MAX,
    ensures
        is_a_life(
            old(device)@,
            old(device).run().cuts_left,
            life@,
            wishes@,
            final(device)@,
            places.slots,
        ),
        forall|i: int|
            0 <= i < life@.len() ==> (#[trigger] life@[i]).runs == may_run(life@[i], places.slots),
        forall|i: int, j: int|
            0 <= i < j < life@.len() && (#[trigger] life@[i]).is_kept && (#[trigger] life@[j]).runs
                ==> version_in_a(life@[i].flash, places.slots) <= version_in_a(
                life@[j].flash,
                places.slots,
            ),
        untouched_but(old(device)@, final(device)@, places.used()),
{
    let (trial, floor) = both(device, places);
    let life = live(&trial, Some(&floor), device, wishes);
    proof {
        rest_is_untouched(&trial, Some(&floor), old(device)@, device@, places.used());
    }
    life
}

/// An image that the boot loader has started.
#[verus::trusted]
pub ghost struct Start {
    pub is_on_trial: bool,
    pub version: int,
}

/// Any life of a device on which something else can write to the flash. The boot loader is the same as in
/// `any_updates`. But after it, at every power-on, all sectors can change in any way, only not the three
/// of the lowest version. So nothing is known any more about the images and about the marks.
///
/// No image starts that is older than one that has started before without a trial.
#[verus::trusted(spec)]
pub fn whatever_is_written<const W: usize, D: Device<W>>(
    device: &mut D,
    places: Places,
    power_ons: u32,
) -> (starts: Ghost<Seq<Start>>)
    requires
        places.fit(old(device)@),
    ensures
        forall|i: int, j: int|
            0 <= i < j < starts@.len() && !(#[trigger] starts@[i]).is_on_trial
                ==> starts@[i].version <= (#[trigger] starts@[j]).version,
{
    let (trial, floor) = both(device, places);
    prepare(&trial, Some(&floor), device);
    let ghost mut starts: Seq<Start> = Seq::empty();
    let mut i = 0;
    while i < power_ons
        invariant
            both_fit(&trial, Some(&floor), device@),
            forall|i: int|
                0 <= i < starts.len() && !(#[trigger] starts[i]).is_on_trial ==> starts[i].version
                    <= floor.version(device@),
            forall|i: int, j: int|
                0 <= i < j < starts.len() && !(#[trigger] starts[i]).is_on_trial
                    ==> starts[i].version <= (#[trigger] starts[j]).version,
        decreases power_ons - i,
    {
        device.power_on();
        if let Ok(found) = boot_loader(&trial, Some(&floor), device) {
            if found.runs {
                proof {
                    in_the_slots(&trial, device@);
                    let version = version_in_a(device@, trial.slots);
                    starts = starts.push(Start { is_on_trial: found.is_on_trial, version });
                }
            }
        }
        all_else_may_change(&trial, &floor, device);
        i += 1;
    }
    Ghost(starts)
}

/// The trial and the lowest version for these places.
fn both<const W: usize, D: Device<W>>(device: &D, places: Places) -> (r: (Trial<W>, Floor))
    requires
        places.fit(device@),
    ensures
        both_fit(&r.0, Some(&r.1), device@),
        r.0.slots == places.slots,
        works_in(&r.0, places.used()),
        forall|s: int| #[trigger]
            Marks::<W>::sectors(&r.1.marks).contains(s) ==> places.used().contains(s),
{
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    proof {
        places_fit(device@, places, units);
    }
    let Places { slots, logs, pointer, records, record_pointer } = places;
    let trial = Trial::new(device, slots, logs, pointer).unwrap();
    let floor = Floor::new(device, records, record_pointer).unwrap();
    (trial, floor)
}

/// Prepares both, again and again until that gets through.
fn prepare<const W: usize, D: Device<W>>(trial: &Trial<W>, floor: Option<&Floor>, device: &mut D)
    requires
        both_fit(trial, floor, old(device)@),
    ensures
        both_fit(trial, floor, final(device)@),
        rest_is_same(trial, floor, old(device)@, final(device)@),
        trial.meaning(final(device)@).phase is Idle,
        in_place(old(device)@, final(device)@, trial.slots.a, trial.slots.b, trial.slots.len),
        floor matches Some(floor) ==> floor.version(final(device)@) == 0,
        final(device).run().cuts_left <= old(device).run().cuts_left,
{
    loop
        invariant
            both_fit(trial, floor, device@),
            rest_is_same(trial, floor, old(device)@, device@),
            in_place(old(device)@, device@, trial.slots.a, trial.slots.b, trial.slots.len),
            device.run().cuts_left <= old(device).run().cuts_left,
        ensures
            trial.meaning(device@).phase is Idle,
        decreases device.run().cuts_left,
    {
        device.power_on();
        let ghost before = device@;
        let formatted = trial.format(device);
        proof {
            trial_worked(trial, floor, before, device@);
        }
        if formatted.is_ok() {
            break;
        }
    }
    let Some(floor) = floor else {
        return;
    };
    let ghost formatted = device@;
    loop
        invariant
            both_fit(trial, Some(floor), device@),
            rest_is_same(trial, Some(floor), old(device)@, device@),
            here(trial, device@) == here(trial, formatted),
            device@.len() == formatted.len(),
            device.run().cuts_left <= old(device).run().cuts_left,
        ensures
            floor.version(device@) == 0,
        decreases device.run().cuts_left,
    {
        device.power_on();
        let ghost before = device@;
        let prepared = floor.format(device);
        proof {
            floor_worked(trial, floor, before, device@);
        }
        if prepared.is_ok() {
            break;
        }
    }
    proof {
        trial.ends(formatted);
        trial.ends(device@);
    }
}

/// The story of `one_trial`.
fn try_once<const W: usize, D: Device<W>>(
    trial: &Trial<W>,
    device: &mut D,
    works: bool,
) -> (confirmed: bool)
    requires
        trial.fits(old(device)@),
    ensures
        ({
            let (before, after) = (old(device)@, final(device)@);
            let Slots { a, b, len, .. } = trial.slots;
            ||| works && exchanged(before, after, a, b, len)
            ||| !confirmed && in_place(before, after, a, b, len)
        }),
        works && old(device).run().cuts_left == 0 ==> confirmed,
        both_fit(trial, None, final(device)@),
        rest_is_same(trial, None, old(device)@, final(device)@),
{
    prepare(trial, None, device);
    let ghost start = here(trial, device@);
    let ghost formatted = device@;
    device.power_on();
    let _asked = trial.request(device);
    proof {
        trial_worked(trial, None, formatted, device@);
    }
    let mut confirmed = false;
    loop
        invariant
            both_fit(trial, None, device@),
            rest_is_same(trial, None, old(device)@, device@),
            ({
                let now = here(trial, device@);
                ||| !confirmed && now == Trial::later(start, now.phase)
                ||| works && now == Trial::confirmed(start)
            }),
            works && old(device).run().cuts_left == 0 ==> device.run().cuts_left == 0 && (confirmed
                || trial.meaning(device@).phase is Due),
        ensures
            ({
                let now = here(trial, device@);
                ||| !confirmed && now == Trial::later(start, now.phase)
                ||| works && now == Trial::confirmed(start)
            }),
            works && old(device).run().cuts_left == 0 ==> confirmed,
            trial.meaning(device@).phase is Idle,
        decreases still_to_come(trial.meaning(device@).phase), device.run().cuts_left,
    {
        device.power_on();
        let ghost found = device@;
        let booted = trial.boot(device);
        proof {
            trial_worked(trial, None, found, device@);
        }
        match booted {
            Ok(Tried::OnTrial) => {
                if works {
                    let ghost booted = device@;
                    confirmed = trial.confirm(device).is_ok();
                    proof {
                        trial_worked(trial, None, booted, device@);
                    }
                }
            },
            Ok(_) => {
                break;
            },
            Err(_) => {},
        }
    }
    proof {
        trial.ends(formatted);
        trial.ends(device@);
    }
    confirmed
}

/// What the boot loader has found.
struct Found {
    pub is_on_trial: bool,
    /// Without a lowest version every image runs.
    pub runs: bool,
}

/// The boot loader at each power-on, with or without a lowest version. An error means that the power has
/// failed.
fn boot_loader<const W: usize, D: Device<W>>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    device: &mut D,
) -> (r: Result<Found, D::Error>)
    requires
        old(device).run().on,
        both_fit(trial, floor, old(device)@),
    ensures
        both_fit(trial, floor, final(device)@),
        rest_is_same(trial, floor, old(device)@, final(device)@),
        final(device).run().after(old(device).run(), r is Ok),
        booted(trial, old(device)@, final(device)@, r is Ok),
        r matches Ok(found) ==> found.is_on_trial == trial.meaning(old(device)@).phase is Due,
        match floor {
            Some(floor) => raised(
                trial,
                floor,
                old(device)@,
                final(device)@,
                match r {
                    Ok(found) => Some(found.runs),
                    Err(_) => None,
                },
            ),
            None => r matches Ok(found) ==> found.runs,
        },
{
    let ghost before = device@;
    let booted = trial.boot(device);
    proof {
        trial_worked(trial, floor, before, device@);
    }
    let is_on_trial = match booted? {
        Tried::OnTrial => true,
        _ => false,
    };
    let floor = match floor {
        Some(floor) => floor,
        None => return Ok(Found { is_on_trial, runs: true }),
    };
    proof {
        in_the_slots(trial, device@);
    }
    let kept = if is_on_trial {
        trial.slots.b
    } else {
        trial.slots.a
    };
    let lowest = version_in(trial, device, kept)?;
    let ghost before = device@;
    let raised = floor.raise(device, lowest);
    proof {
        floor_worked(trial, floor, before, device@);
        in_the_slots(trial, device@);
    }
    raised?;
    let version = version_in(trial, device, trial.slots.a)?;
    let runs = floor.allows(device, version)?;
    Ok(Found { is_on_trial, runs })
}

/// The version of the image in one of the slots.
fn version_in<const W: usize, D: Device<W>>(trial: &Trial<W>, device: &mut D, slot: u32) -> (r:
    Result<u32, D::Error>)
    requires
        old(device).run().on,
        trial.fits(old(device)@),
        slot == trial.slots.a || slot == trial.slots.b,
    ensures
        final(device)@ == old(device)@,
        final(device).run().after(old(device).run(), r is Ok),
        r matches Ok(found) ==> found == version(image(old(device)@, slot, trial.slots.len)),
{
    // All sectors have the same size, and those of the marks have two units or more.
    let _units = device.units_per_sector();
    proof {
        Marks::<W>::in_range(&trial.marks, device@);
        assert(trial.slots.owns(slot as int));
        assert(device@[trial.marks.pointer as int].len() >= 2);
    }
    let data = device.read(slot, 0)?;
    assert(image(device@, slot, trial.slots.len)[0] == content(device@[slot + 0]));
    Ok(read_number(&data))
}

/// The image in slot A, if it runs. If it does not, the device restarts at once.
fn application<const W: usize, D: Device<W>>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    device: &mut D,
    found: &Found,
    wish: Wish,
) -> (now: Ghost<Moment<W>>)
    requires
        old(device).run().on,
        both_fit(trial, floor, old(device)@),
        found.is_on_trial ==> trial.on_trial(old(device)@),
        !found.is_on_trial ==> trial.meaning(old(device)@).phase is Idle,
    ensures
        both_fit(trial, floor, final(device)@),
        rest_is_same(trial, floor, old(device)@, final(device)@),
        floor matches Some(floor) ==> floor.version(final(device)@) == floor.version(old(device)@),
        now@.cuts_left == old(device).run().cuts_left,
        now@.flash == old(device)@,
        now@.is_on_trial == found.is_on_trial,
        now@.runs == found.runs,
        now@.wish == if found.runs {
            wish
        } else {
            no_wish()
        },
        has_made(trial, now@, final(device)@, final(device).run().cuts_left),
{
    let ghost (flash, cuts_left) = (device@, device.run().cuts_left);
    let Found { is_on_trial, runs } = *found;
    let mut is_kept = !is_on_trial;
    let mut got_through = true;
    let ghost mut written = flash;
    if runs {
        if is_on_trial && wish.confirms {
            got_through = trial.confirm(device).is_ok();
            is_kept = got_through;
            proof {
                trial_worked(trial, floor, flash, device@);
            }
        }
        if is_kept {
            let ghost before = device@;
            device.write_image(trial.slots.b, trial.slots.len);
            proof {
                trial.a_new_image_may_come(before, device@);
                trial_worked(trial, floor, before, device@);
                written = device@;
                trial.seams(flash);
                trial.seams(before);
                trial.seams(written);
            }
            if wish.asks {
                got_through = trial.request(device).is_ok();
                proof {
                    trial_worked(trial, floor, written, device@);
                }
            }
        }
    }
    Ghost(
        Moment {
            number: 0,
            cuts_left,
            flash,
            is_on_trial,
            runs,
            wish: if runs {
                wish
            } else {
                no_wish()
            },
            is_kept,
            written,
            got_through,
        },
    )
}

/// The story of `any_trials` and, with a lowest version, of `any_updates`.
fn live<const W: usize, D: Device<W>>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    device: &mut D,
    wishes: &[Wish],
) -> (life: Ghost<Seq<Moment<W>>>)
    requires
        both_fit(trial, floor, old(device)@),
        floor is Some ==> version_in_a(old(device)@, trial.slots) <= Floor::LARGEST,
    ensures
        is_a_life(
            old(device)@,
            old(device).run().cuts_left,
            life@,
            wishes@,
            final(device)@,
            trial.slots,
        ),
        forall|i: int|
            0 <= i < life@.len() ==> (#[trigger] life@[i]).runs == (floor is None || may_run(
                life@[i],
                trial.slots,
            )),
        floor is Some ==> forall|i: int, j: int|
            0 <= i < j < life@.len() && (#[trigger] life@[i]).is_kept && (#[trigger] life@[j]).runs
                ==> version_in_a(life@[i].flash, trial.slots) <= version_in_a(
                life@[j].flash,
                trial.slots,
            ),
        rest_is_same(trial, floor, old(device)@, final(device)@),
{
    prepare(trial, floor, device);
    let ghost before = before_the_first(device@, device.run().cuts_left);
    let ghost mut life = seq![before];
    let ghost mut number = 0;
    proof {
        life_begins(trial, floor, wishes@, device@, device.run().cuts_left);
    }
    let mut i = 0;
    loop
        invariant_except_break
            goes_on(trial, life, wishes@, device@, device.run().cuts_left, number),
            kept_so_far(trial, floor, life, device@),
        invariant
            i <= wishes@.len(),
            number >= i,
            i < wishes@.len() ==> number == i,
            both_fit(trial, floor, device@),
            rest_is_same(trial, floor, old(device)@, device@),
            life.len() > 0,
            life[0] == before,
        ensures
            goes_on(trial, life, wishes@, device@, device.run().cuts_left, number + 1),
            kept_so_far(trial, floor, life, device@),
            life.len() > 1,
            life.last().number >= wishes@.len(),
            !life.last().is_on_trial,
            life.last().flash == device@,
        decreases
                wishes@.len() - i,
                still_to_come(trial.meaning(device@).phase),
                device.run().cuts_left,
    {
        device.power_on();
        let ghost before = *device;
        match boot_loader(trial, floor, device) {
            Ok(found) => {
                if i == wishes.len() && !found.is_on_trial {
                    proof {
                        let cuts_left = device.run().cuts_left;
                        let now = at_rest(device@, cuts_left, number, found.runs);
                        trial.seams(device@);
                        one_more_moment(
                            trial,
                            floor,
                            life,
                            wishes@,
                            before@,
                            now,
                            device@,
                            cuts_left,
                        );
                        life = life.push(now);
                    }
                    break;
                }
                let wish = if i < wishes.len() {
                    wishes[i]
                } else {
                    Wish { confirms: false, asks: false }
                };
                let now = application(trial, floor, device, &found, wish);
                proof {
                    let now = Moment { number, ..now@ };
                    let cuts_left = device.run().cuts_left;
                    one_more_moment(trial, floor, life, wishes@, before@, now, device@, cuts_left);
                    life = life.push(now);
                }
            },
            Err(_) => {
                proof {
                    let cuts_left = before.run().cuts_left;
                    a_power_on_was_cut(
                        trial,
                        floor,
                        life,
                        wishes@,
                        before@,
                        cuts_left,
                        device@,
                        number,
                    );
                }
            },
        }
        if i < wishes.len() {
            i += 1;
        }
        proof {
            number = number + 1;
        }
    }
    proof {
        let cuts_left = device.run().cuts_left;
        the_first_is_left_out(trial, floor, life, wishes@, device@, cuts_left, number + 1);
    }
    Ghost(life.drop_first())
}

/// Everything but the three sectors of the lowest version changes, or not.
fn all_else_may_change<const W: usize, D: Device<W>>(
    trial: &Trial<W>,
    floor: &Floor,
    device: &mut D,
)
    requires
        both_fit(trial, Some(floor), old(device)@),
    ensures
        both_fit(trial, Some(floor), final(device)@),
        floor.version(final(device)@) == floor.version(old(device)@),
{
    let TwoLogs { logs: records, pointer, .. } = floor.marks;
    let sectors = device.sectors();
    proof {
        Marks::<W>::in_range(&floor.marks, device@);
    }
    let mut s = 0;
    while s < sectors
        invariant
            sectors == old(device)@.len(),
            device@.len() == old(device)@.len(),
            records == floor.marks.logs,
            pointer == floor.marks.pointer,
            forall|t: int|
                0 <= t < device@.len() ==> (#[trigger] device@[t]).len() == old(device)@[t].len(),
            forall|t: int| #[trigger]
                Marks::<W>::sectors(&floor.marks).contains(t) ==> 0 <= t < sectors && device@[t]
                    == old(device)@[t],
        decreases sectors - s,
    {
        if s != records[0] && s != records[1] && s != pointer {
            device.write_image(s, 1);
        }
        s += 1;
    }
    proof {
        Marks::<W>::own_sectors_are_enough(&floor.marks, old(device)@, device@);
        assert forall|t: int| #[trigger] trial.slots.owns(t) implies device@[t].len()
            == trial.units by {
            assert(old(device)@[t].len() == trial.units);
        }
    }
}

} // verus!
