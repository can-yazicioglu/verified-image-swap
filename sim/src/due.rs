//! What must hold: which image belongs in which slot, and the ways to fail.
use crate::case::Layout;
use crate::content::{Content, Image, Unit};
use crate::device::{Call, Reply};
use crate::places::{Places, Sector};
use std::fmt;

/// The three ways to fail that are looked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Failure {
    /// The library starts a program step that the contract does not allow.
    ForbiddenStep,
    /// A boot returns with both images complete, but not in the order that is due.
    WrongOrder,
    /// A boot returns, and the slots do not hold both images complete, in whatever order.
    ImageLost,
}

impl Failure {
    pub const ALL: [Failure; 3] = [
        Failure::ForbiddenStep,
        Failure::WrongOrder,
        Failure::ImageLost,
    ];
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Failure::ForbiddenStep => "forbidden-step",
            Failure::WrongOrder => "wrong-order",
            Failure::ImageLost => "image-lost",
        })
    }
}

/// Which image is in which slot.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Order {
    /// X in slot A, Y in slot B.
    XY,
    /// Y in slot A, X in slot B.
    YX,
}

impl Order {
    pub fn exchanged(self) -> Order {
        match self {
            Order::XY => Order::YX,
            Order::YX => Order::XY,
        }
    }

    pub fn in_slot_a(self) -> Image {
        match self {
            Order::XY => Image::X,
            Order::YX => Image::Y,
        }
    }

    pub fn in_slot_b(self) -> Image {
        self.exchanged().in_slot_a()
    }

    /// The scratch sector after the application has written a new image to slot B. The new image takes
    /// over the name of the old one, so what is left of the old one here is garbage from then on.
    pub fn after_new_image(self, scratch: &[Unit]) -> Vec<Unit> {
        let is_old = |unit: &Unit| match unit.content.in_image() {
            Some((image, ..)) => image == self.in_slot_b(),
            None => false,
        };
        let renamed = |unit: &Unit| match is_old(unit) {
            true => Unit {
                content: Content::GARBAGE,
                ..*unit
            },
            false => *unit,
        };
        scratch.iter().map(renamed).collect()
    }

    /// The order of the images, if both are complete. `units` gives the units of a sector.
    pub fn of<'u>(places: &Places, units: impl Fn(usize) -> &'u [Unit]) -> Option<Order> {
        [Order::XY, Order::YX].into_iter().find(|order| {
            let mut sectors = 0..places.sectors.len();
            !sectors.any(|index| order.is_wrong(places, index, units(index)))
        })
    }

    /// Whether this sector is part of a slot and does not hold what it should.
    pub fn is_wrong(self, places: &Places, index: usize, units: &[Unit]) -> bool {
        let (image, i) = match places.sectors[index] {
            Sector::A(i) => (self.in_slot_a(), i),
            Sector::B(i) => (self.in_slot_b(), i),
            _ => return false,
        };
        // A shaky unit is not complete, even if it shows the right content now and then.
        (0..)
            .zip(units)
            .any(|(unit, found)| found.content != Content::of_image(image, i, unit) || found.shaky)
    }
}

/// What the marks can mean. The order is the one that the images have while nothing is due, and the
/// one that a trial goes back to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Meaning {
    /// Nothing is due.
    Rest(Order),
    /// The application has asked, and the next boot exchanges the images.
    Asked(Order),
    /// The new image is in slot A and has not confirmed itself. The next boot brings the old one back.
    OnTrial(Order),
}

impl Meaning {
    const ALL: [Meaning; 6] = [
        Meaning::Rest(Order::XY),
        Meaning::Rest(Order::YX),
        Meaning::Asked(Order::XY),
        Meaning::Asked(Order::YX),
        Meaning::OnTrial(Order::XY),
        Meaning::OnTrial(Order::YX),
    ];

    /// The whole specification: the answer of a call that gets through, and what the marks mean after
    /// it. A call that is cut leaves the old meaning or this one.
    fn after(self, call: Call, layout: Layout) -> (Reply, Meaning) {
        use Meaning::*;
        match (call, self) {
            (Call::Boot, Rest(_)) => (Reply::NothingToDo, self),
            (Call::Boot, Asked(old)) if layout == Layout::Trial => (Reply::OnTrial, OnTrial(old)),
            (Call::Boot, Asked(old)) => (Reply::Swapped, Rest(old.exchanged())),
            (Call::Boot, OnTrial(old)) => (Reply::WentBack, Rest(old)),
            (Call::Ask, Rest(old)) => (Reply::Asked, Asked(old)),
            (Call::Ask, _) => (Reply::AlreadyDue, self),
            (Call::Confirm, OnTrial(old)) => (Reply::Confirmed, Rest(old.exchanged())),
            (Call::Confirm, _) => (Reply::NoTrial, self),
        }
    }

    /// The order in the two slots, if no boot was cut since.
    fn in_slots(self) -> Order {
        match self {
            Meaning::Rest(old) | Meaning::Asked(old) => old,
            Meaning::OnTrial(old) => old.exchanged(),
        }
    }
}

/// Everything that the marks can mean after what has happened so far. It is one thing after a call
/// that got through, and more after a cut. The device knows nothing of this.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Due {
    /// One bit for each meaning in `Meaning::ALL`.
    possible: u8,
    layout: Layout,
}

impl Due {
    fn of(layout: Layout, meanings: impl Iterator<Item = Meaning>) -> Due {
        let bit = |meaning| {
            1 << Meaning::ALL
                .iter()
                .position(|&other| other == meaning)
                .unwrap()
        };
        Due {
            possible: meanings.fold(0, |bits, meaning| bits | bit(meaning)),
            layout,
        }
    }

    fn meanings(self) -> impl Iterator<Item = Meaning> {
        let is_possible = move |i: &usize| self.possible & (1 << i) != 0;
        (0..Meaning::ALL.len())
            .filter(is_possible)
            .map(|i| Meaning::ALL[i])
    }

    /// Nobody has asked for anything, and the images are in this order.
    pub fn at_rest(layout: Layout, order: Order) -> Due {
        Due::of(layout, [Meaning::Rest(order)].into_iter())
    }

    /// The order of the images, if it is certain that nothing is due.
    pub fn order_at_rest(self) -> Option<Order> {
        match self.meanings().collect::<Vec<_>>()[..] {
            [Meaning::Rest(order)] => Some(order),
            _ => None,
        }
    }

    /// What can be due after a call that was cut.
    pub fn after_cut(self, call: Call) -> Due {
        let after = |meaning: Meaning| [meaning, meaning.after(call, self.layout).1];
        Due::of(self.layout, self.meanings().flat_map(after))
    }

    /// What is due after a boot that gave this answer and left the images in this order. No boot was
    /// cut since, so there is no doubt.
    pub fn after_boot(self, reply: Reply, order: Order) -> Due {
        let meaning = match reply {
            Reply::OnTrial => Meaning::OnTrial(order.exchanged()),
            _ => Meaning::Rest(order),
        };
        Due::of(self.layout, [meaning].into_iter())
    }

    /// What is due after another call that gave this answer. If the answer is wrong, the application
    /// cannot know what to expect, as after a cut.
    pub fn after(self, call: Call, reply: Reply) -> Due {
        match self.allows(call, reply) {
            true => {
                let after = self
                    .meanings()
                    .map(|meaning| meaning.after(call, self.layout));
                let fits = after.filter(|after| after.0 == reply);
                Due::of(self.layout, fits.map(|after| after.1))
            }
            false => self.after_cut(call),
        }
    }

    /// Whether this is a right answer of a call that gets through.
    pub fn allows(self, call: Call, reply: Reply) -> bool {
        self.meanings()
            .any(|meaning| meaning.after(call, self.layout).0 == reply)
    }

    /// The orders that are right at the end of a boot with this answer. If the answer is wrong, these
    /// are the orders that would be right with another one.
    pub fn right_orders(self, reply: Reply) -> Vec<Order> {
        let is_allowed = self.allows(Call::Boot, reply);
        let after = self
            .meanings()
            .map(|meaning| meaning.after(Call::Boot, self.layout));
        let fits = after.filter(|after| after.0 == reply || !is_allowed);
        let mut orders: Vec<Order> = fits.map(|after| after.1.in_slots()).collect();
        orders.sort();
        orders.dedup();
        orders
    }
}
