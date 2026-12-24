//! What a unit of the simulated flash can hold.
//!
//! The library sees four bytes. Here they have names, the same ones as in the written runs.
use std::fmt;

/// One of the two images. At the start X is in slot A and Y is in slot B.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Image {
    X,
    Y,
}

/// The four bytes that the library reads from a unit or writes to it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Content(pub [u8; 4]);

impl Content {
    /// What an erased unit reads as.
    pub const ONES: Content = Content([0xff; 4]);
    pub const ZEROS: Content = Content([0; 4]);
    /// Stands for everything that nobody has written. As a number it is far too large for a mark.
    pub const GARBAGE: Content = Content([0xba, 0xad, 0xf0, 0x0d]);

    /// A number, lowest byte first. The number 0 and `ZEROS` are the same bytes.
    pub const fn number(number: u32) -> Content {
        Content(number.to_le_bytes())
    }

    /// The content of one unit of an image. It is different from every other content here, because
    /// the last byte names the image.
    pub fn of_image(image: Image, sector: u32, unit: u32) -> Content {
        let unit = u16::try_from(unit).expect("an image sector has at most 65536 units");
        let sector = u8::try_from(sector).expect("an image has at most 256 sectors");
        let [low, high] = unit.to_le_bytes();
        Content([low, high, sector, image.letter()])
    }

    /// The place in an image that this content belongs to: image, sector and unit.
    pub fn in_image(self) -> Option<(Image, u32, u32)> {
        let [low, high, sector, letter] = self.0;
        let image = [Image::X, Image::Y]
            .into_iter()
            .find(|i| i.letter() == letter)?;
        Some((image, sector.into(), u16::from_le_bytes([low, high]).into()))
    }

    /// The content that this text names, as in a counterexample file.
    pub fn parse(text: &str) -> Option<Content> {
        match text {
            "ONES" => Some(Content::ONES),
            "ZEROS" => Some(Content::ZEROS),
            "GARBAGE" => Some(Content::GARBAGE),
            _ => {
                let image = match text.get(..1)? {
                    "X" => Image::X,
                    "Y" => Image::Y,
                    _ => return text.parse().ok().map(Content::number),
                };
                let (sector, unit) = text[1..]
                    .strip_prefix('[')?
                    .strip_suffix(']')?
                    .split_once("][")?;
                Some(Content::of_image(
                    image,
                    sector.parse::<u8>().ok()?.into(),
                    unit.parse::<u16>().ok()?.into(),
                ))
            }
        }
    }
}

impl Image {
    fn letter(self) -> u8 {
        match self {
            Image::X => b'X',
            Image::Y => b'Y',
        }
    }
}

impl fmt::Display for Content {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Content::ONES => f.write_str("ONES"),
            Content::ZEROS => f.write_str("ZEROS"),
            Content::GARBAGE => f.write_str("GARBAGE"),
            other => match other.in_image() {
                Some((image, sector, unit)) => write!(f, "{image:?}[{sector}][{unit}]"),
                None => write!(f, "{}", u32::from_le_bytes(other.0)),
            },
        }
    }
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// What may be programmed into a unit before the next erase.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Takes {
    Anything,
    Zeros,
    Nothing,
}

/// One write unit: what a read gives, and what no read can tell.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Unit {
    pub content: Content,
    pub takes: Takes,
    /// Only under C3: the unit was cut, and every read of it can show something else.
    pub shaky: bool,
}

impl Unit {
    pub const ERASED: Unit = Unit {
        content: Content::ONES,
        takes: Takes::Anything,
        shaky: false,
    };

    /// A unit after a program step.
    pub const fn programmed(content: Content) -> Unit {
        Unit {
            content,
            takes: Takes::Nothing,
            shaky: false,
        }
    }

    /// Whether the library may start to program this into the unit.
    pub fn allows(self, written: Content) -> bool {
        match self.takes {
            Takes::Anything => true,
            Takes::Zeros => written == Content::ZEROS,
            Takes::Nothing => false,
        }
    }
}
