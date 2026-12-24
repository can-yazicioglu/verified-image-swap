//! What must hold: which image belongs in which slot, and the ways to fail.
use crate::content::{Content, Image, Unit};
use crate::device::Reply;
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

/// What the application has done since the images were last at rest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Request {
    /// It did not ask.
    None,
    /// It asked, and the request returned.
    Completed,
    /// It asked, and the request was cut.
    Cut,
}

/// What the next boot has to achieve. The device knows nothing of this.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Due {
    /// The order in which the images were last at rest.
    pub order: Order,
    pub request: Request,
}

impl Due {
    /// A boot has returned with the images in this order, and nobody has asked for anything since.
    pub fn at_rest(order: Order) -> Due {
        Due {
            order,
            request: Request::None,
        }
    }

    /// What is due after a request that was cut.
    pub fn after_cut(self) -> Due {
        Due {
            request: Request::Cut,
            ..self
        }
    }

    /// What is due after a request that returned. If the library says that a swap is due already
    /// although nobody has asked, the application cannot know what to expect, as after a cut.
    pub fn after(self, reply: Reply) -> Due {
        match reply {
            Reply::Asked => Due {
                request: Request::Completed,
                ..self
            },
            _ => self.after_cut(),
        }
    }

    /// The orders that are right at the end of a boot. The images are exchanged if a request was
    /// completed, and unchanged if there was none. If the request was cut, both are right, but a
    /// boot that says that it has swapped them must have done so.
    pub fn right_orders(self, reply: Reply) -> Vec<Order> {
        match self.request {
            Request::None => vec![self.order],
            Request::Completed => vec![self.order.exchanged()],
            Request::Cut if reply == Reply::Swapped => vec![self.order.exchanged()],
            Request::Cut => vec![self.order, self.order.exchanged()],
        }
    }

    /// If nobody has asked, a boot has nothing to do.
    pub fn allows(self, reply: Reply) -> bool {
        self.request != Request::None || reply == Reply::NothingToDo
    }
}
