//! Tells a written run as a story, for a reader who has never seen the project.
//!
//! Nothing of the story is prepared. The run is replayed on the compiled library, and the text says
//! what the library reads and does.
use crate::case::{Contract, Layout};
use crate::content::{Content, Image, Takes, Unit};
use crate::device::{Call, End, Reply};
use crate::due::{Failure, Order};
use crate::flash::{Cut, Event, Op};
use crate::places::{Places, Sector};
use crate::replay::{replay, sector_of, Played};
use crate::written::{name, wrap, Line, WrittenRun};
use std::ops::Range;

/// The story fits a terminal of this many columns.
const WIDTH: usize = 80;
/// What a call does stands to the right of its name.
const INDENT: usize = 11;
/// What the story calls the images that the application writes later on, in turn.
const LATER_IMAGES: [char; 4] = ['Z', 'V', 'W', 'U'];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Plain,
    Strong,
    Alarm,
}

/// Replays a run and tells it.
pub fn tell(run: &WrittenRun, colours: bool) -> Result<String, String> {
    let power_ons = replay(run)?;
    let places = Places::new(run.case);
    let mut story = Story {
        places: &places,
        letters: ['X', 'Y'],
        new_images: 0,
        colours,
        text: String::new(),
    };
    let last = power_ons.last().and_then(|calls| calls.last());
    let last = last.expect("a run has at least one call");
    story.opening(run);
    // These units show in the pictures.
    let shown = power_ons.iter().flat_map(|calls| &calls[0].before);
    story.signs(shown.chain(&last.after));
    let mut title = "POWER-ON 1".to_string();
    for (next, (calls, lines)) in (2..).zip(power_ons.iter().zip(&run.power_ons)) {
        story.power_on(&title, calls, lines);
        title = match calls.last().map(|call| &call.end) {
            Some(End::PowerCut) => format!("POWER-ON {next}, after the power cut"),
            _ => format!("POWER-ON {next}, after a normal restart"),
        };
    }
    story.ending(run, last);
    Ok(story.text)
}

struct Story<'a> {
    places: &'a Places,
    /// The names of `Image::X` and `Image::Y`. A new image takes over the content of the old one, but
    /// here it gets a letter of its own.
    letters: [char; 2],
    new_images: usize,
    colours: bool,
    text: String,
}

impl Story<'_> {
    /// What a reader has to know: the copies, the marks and the flash.
    fn opening(&mut self, run: &WrittenRun) {
        let cuts = in_words(run.cuts());
        let title = match run.failure {
            Failure::ForbiddenStep => format!("{cuts}, and the flash is asked for too much"),
            Failure::WrongOrder => format!("{cuts}, and the images are in the wrong order"),
            Failure::ImageLost => format!("{cuts}, and a firmware image is lost"),
        };
        self.line(Style::Strong, &title);
        self.line(Style::Strong, &"=".repeat(title.len()));
        let layout = match run.case.layout {
            Layout::L1 => "L1, one mark per copy and a flag",
            Layout::L2 => "L2, three records in turn",
            Layout::L3 => "L3, two logs and a pointer",
            Layout::Trial => "L3, for a swap that has to be confirmed",
        };
        let contract = match run.case.contract {
            Contract::C1 => "C1, zero again",
            Contract::C2 => "C2, one attempt",
            Contract::C3 => "C3, unsteady reads",
        };
        self.paragraph(&format!("Layout {layout}. Contract {contract}."));
        let size = match run.case.image_sectors {
            1 => "one sector".to_string(),
            sectors => format!("{sectors} sectors"),
        };
        self.paragraph(&format!(
            "A device has two firmware images, X, the old one, in slot A and Y, the new one, in \
             slot B. Here an image has {size}. An update exchanges the images, sector by sector, \
             with the help of a scratch sector T. The application asks for it with a request, and the \
             next boot carries it out. Each sector takes three copies:"
        ));
        self.blank();
        self.line(
            Style::Plain,
            "    1. A to T        2. B to A        3. T to B",
        );
        self.paragraph(
            "A copy begins with an erase. After a power cut the device has to go on with the right \
             copy, or it takes the wrong image. So it keeps marks in flash:",
        );
        self.blank();
        let around = format!(
            "After {} comes 0 again, when the last copy is done.",
            3 * run.case.image_sectors
        );
        let marks: &[&str] = match run.case.layout {
            Layout::L1 => &[
                "F           the flag. The marks count only while it is set.",
                "M           one mark for each copy that is done.",
                "A mark that reads as erased is not set. Everything else counts as set.",
                "A boot goes on at the first mark that is not set, and does not look further.",
                "If all marks are set, the swap is complete.",
            ],
            Layout::L2 => &[
                "R[0] R[1] R[2]   three records, written in turn. Each one is a number:",
                "0 = nothing is due, 1 = a swap is due, 2 = one copy is done, and so on.",
                "The newest record is the one that follows from the record before it.",
                &around,
            ],
            Layout::L3 | Layout::Trial => &[
                "G[0] G[1]   two logs. A log begins with the number of copies that were done",
                "            when it was opened. Then it has a mark for each copy after that.",
                "            If its first unit holds no such number, nothing is due.",
                "H           the pointer. If it is set, log 1 counts, otherwise log 0.",
            ],
        };
        for line in marks {
            self.line(Style::Plain, &format!("    {line}"));
        }
        if run.case.layout == Layout::Trial {
            self.paragraph(
                "The new image has to confirm itself. If it does not, the next boot makes the same \
                 copies once more, and the old image is back. The logs count these copies as well. A \
                 confirmation opens a log that begins as if all of them were done.",
            );
        }
        self.paragraph(match run.case.contract {
            Contract::C1 => {
                "A unit is the smallest piece of flash that can be programmed. This flash allows \
                 one program step on it after each erase, and one exception. If the power was cut \
                 during this step, the unit can be set again as long as it still reads as erased."
            }
            Contract::C2 if run.failure == Failure::ForbiddenStep => {
                "A unit is the smallest piece of flash that can be programmed. This flash allows \
                 one program step on it after each erase. There is no second attempt, not even if \
                 the power was cut during the first one. What a second attempt does is left open, \
                 so this run ends with it."
            }
            Contract::C2 => {
                "A unit is the smallest piece of flash that can be programmed. This flash allows \
                 one program step on it after each erase. There is no second attempt, not even if \
                 the power was cut during the first one. What a second attempt does is left open. \
                 This run shows one way in which it goes wrong. (No manual that was read describes \
                 a chip that does all of this.)"
            }
            Contract::C3 => {
                "A unit is the smallest piece of flash that can be programmed. This flash allows \
                 one program step on it after each erase. A unit on which the power was cut can read \
                 differently every time, until the next erase."
            }
        });
    }

    /// What the signs in the pictures mean. The last two only stand here if a picture has them.
    fn signs<'a>(&mut self, mut units: impl Iterator<Item = &'a Unit> + Clone) {
        self.paragraph("Each sign in the brackets below stands for one unit:");
        self.blank();
        let mut signs = vec!["    X Y  image data      .  erased      #  set      ?  garbage"];
        if units.clone().any(|&unit| only_looks_erased(unit)) {
            signs.push("    !    reads as erased, but was programmed or cut. No read shows that.");
        }
        if units.any(|unit| unit.shaky) {
            signs.push("    ~    was cut and can read differently every time. No read shows that.");
        }
        for sign in signs {
            self.line(Style::Plain, sign);
        }
    }

    /// The flash when the power comes on, and what the library makes of it.
    fn power_on(&mut self, title: &str, calls: &[Played], lines: &[Line]) {
        self.blank();
        self.line(Style::Strong, title);
        self.picture(&calls[0].before);
        for played in calls {
            let mut own = lines.iter().rev();
            let last = own.find(|line| line.call() == Some(played.call));
            self.blank();
            let begin = self.text.len();
            self.call(played, last);
            // The name of the call stands in front of its first line.
            let name = match played.call {
                Call::Boot => "  boot",
                Call::Ask => "  request",
                Call::Confirm => "  confirm",
            };
            self.text.replace_range(begin..begin + name.len(), name);
            if played.new_image {
                self.new_image(played);
            }
        }
    }

    /// The application writes to slot B after a boot.
    fn new_image(&mut self, played: &Played) {
        let order = Order::of(self.places, |index| {
            sector_of(self.places, &played.after, index)
        });
        let image = order.expect("no image is lost before").in_slot_b();
        let old = self.letter(image);
        // The next letter that no image has.
        let new = loop {
            let letter = LATER_IMAGES[self.new_images % LATER_IMAGES.len()];
            self.new_images += 1;
            if !self.letters.contains(&letter) {
                break letter;
            }
        };
        self.letters[image as usize] = new;
        self.blank();
        let begin = self.text.len();
        self.deed(
            Style::Plain,
            &format!(
                "The application writes a new image, {new}. Nobody needs {old} any more, so what T still \
                 holds of it is drawn as garbage from now on."
            ),
        );
        let name = "  slot B";
        self.text.replace_range(begin..begin + name.len(), name);
    }

    /// What one call reads and does. `last` is the last thing that the file says about it.
    fn call(&mut self, played: &Played, last: Option<&Line>) {
        let is_step = |event: &Event| matches!(event, Event::Step { .. });
        let first_step = played
            .events
            .iter()
            .position(is_step)
            .unwrap_or(played.events.len());
        let (reads, mut events) = played.events.split_at(first_step);
        self.reads(reads);
        let cut = match last {
            Some(Line::IsCut(_, _, op, cut)) => Some((*op, cut)),
            _ => None,
        };
        self.conclusion(played, events, cut.map(|(op, _)| op));
        while let Some((&Event::Step { op, allowed, left }, rest)) = events.split_first() {
            events = rest;
            if op.sector().is_data() {
                // A copy is an erase and then a read and a program step for each unit.
                let end = events
                    .iter()
                    .position(|event| !is_in_copy_to(event, op.sector()));
                let (copy, rest) = events.split_at(end.unwrap_or(events.len()));
                events = rest;
                if !(events.is_empty() && cut.is_some_and(|(at, _)| at.sector() == op.sector())) {
                    self.deed(Style::Plain, &self.copy(source(copy), op.sector()));
                }
            } else if allowed {
                self.deed(Style::Plain, &self.words(op));
            } else {
                self.not_allowed(op);
                self.deed(Style::Plain, &self.after_forbidden(op, left));
            }
        }
        assert!(
            events.is_empty(),
            "marks are only read before the first step"
        );
        match (last, cut) {
            (_, Some((op, cut))) => self.power_cut(op, cut, &played.events),
            (Some(Line::Starts(_, _, op)), _) => self.not_allowed(*op),
            (Some(Line::Returns(_, reply)), _) => {
                let text = match reply {
                    Reply::Swapped => "The swap is complete.",
                    Reply::OnTrial => "The swap is complete, and the new image runs on trial.",
                    Reply::WentBack => "The old image is back.",
                    Reply::Confirmed => "The new image stays.",
                    _ => return,
                };
                self.deed(Style::Plain, text);
            }
            _ => {}
        }
    }

    /// The marks that the call reads before its first step. A second look is only worth a line if
    /// it shows something else.
    fn reads(&mut self, events: &[Event]) {
        let mut looks: Vec<Vec<(Sector, u32, String)>> = vec![Vec::new()];
        for event in events {
            let Event::Read {
                sector,
                unit,
                shown,
                shaky,
            } = *event
            else {
                continue;
            };
            if looks
                .iter()
                .flatten()
                .any(|read| (read.0, read.1) == (sector, unit))
                && looks.len() == 1
            {
                looks.push(Vec::new());
            }
            let this_time = if shaky { " this time" } else { "" };
            let text = format!("{}{this_time}", reading(sector, unit, shown));
            looks
                .last_mut()
                .expect("the first look")
                .push((sector, unit, text));
        }
        let texts = |look: &[(Sector, u32, String)]| {
            look.iter()
                .map(|read| read.2.clone())
                .collect::<Vec<_>>()
                .join(", ")
        };
        self.deed(Style::Plain, &format!("reads {}", texts(&looks[0])));
        if looks.len() > 1 && looks[1].iter().any(|read| !looks[0].contains(read)) {
            self.deed(Style::Plain, &format!("reads again {}", texts(&looks[1])));
        }
    }

    /// What the library concludes from the marks. This is seen from what it does next.
    fn conclusion(&mut self, played: &Played, events: &[Event], cut: Option<Op>) {
        let text = match (played.call, &played.end) {
            (_, End::Returned(Reply::NothingToDo)) => "Nothing is due.".to_string(),
            (_, End::Returned(Reply::AlreadyDue)) => "A swap is due already.".to_string(),
            (_, End::Returned(Reply::NoTrial)) => "Nothing is on trial.".to_string(),
            (Call::Ask, _) => "Nothing is due. The library writes down the request.".to_string(),
            (Call::Confirm, _) => "The new image is on trial and confirms itself.".to_string(),
            (Call::Boot, _) => {
                let ops = events.iter().filter_map(|event| match event {
                    Event::Step { op, .. } => Some(*op),
                    Event::Read { .. } => None,
                });
                let mut targets = ops
                    .chain(cut)
                    .map(Op::sector)
                    .filter(|sector| sector.is_data());
                let Some(target) = targets.next() else {
                    return;
                };
                let next = match (target, source(events)) {
                    (Sector::A(i), _) => 3 * i + 2,
                    (Sector::B(i), _) => 3 * i + 3,
                    (_, Some(Sector::A(i))) => 3 * i + 1,
                    _ if self.places.case.image_sectors == 1 => 1,
                    // The power fails before the copy reads its source.
                    _ => return self.deed(Style::Plain, "A swap is due."),
                };
                let what = match self.is_on_the_way_back(played) {
                    true => "The way back is due",
                    false => "A swap is due",
                };
                let done = match next - 1 {
                    0 => "no copy is done".to_string(),
                    1 => "1 copy is done".to_string(),
                    done => format!("{done} copies are done"),
                };
                format!("{what}, and {done}. Copy {next} is next.")
            }
        };
        self.deed(Style::Plain, &text);
    }

    /// Whether the marks that this call has read count more copies than one swap has.
    fn is_on_the_way_back(&self, played: &Played) -> bool {
        let mut done = 0;
        for event in &played.events {
            match event {
                Event::Step { .. } => break,
                Event::Read {
                    sector: Sector::G(_),
                    unit: 0,
                    shown,
                    ..
                } => {
                    done = u32::from_le_bytes(shown.0);
                }
                Event::Read {
                    sector: Sector::G(_),
                    shown,
                    ..
                } if *shown != Content::ONES => {
                    done += 1;
                }
                Event::Read { .. } => {}
            }
        }
        self.places.case.layout == Layout::Trial && done >= 3 * self.places.case.image_sectors
    }

    fn copy(&self, from: Option<Sector>, to: Sector) -> String {
        let from = from.expect("a copy reads its source");
        format!("copies {} to {}", self.short(from), self.short(to))
    }

    fn power_cut(&mut self, op: Op, cut: &Cut, events: &[Event]) {
        let mut when = match cut {
            Cut::Before => "just before it",
            Cut::During(_) => "while it",
            Cut::After => "right after it",
        };
        let mut deed = self.words(op);
        let mut left_mark = None;
        if let Op::Program(sector, unit, _) = op {
            if sector.is_data() {
                deed = self.copy(events.iter().rev().find_map(data_read), sector);
                // A copy is told as a whole. It is over when its last unit is written.
                if *cut != Cut::After || unit + 1 < self.places.case.units {
                    when = "while it";
                }
            } else if let Cut::During(left) = cut {
                left_mark = Some(self.what_is_left(sector, unit, left[0]));
            }
        }
        self.deed(Style::Alarm, &format!("THE POWER FAILS {when} {deed}."));
        if let Some(text) = left_mark {
            self.deed(Style::Plain, &text);
        }
    }

    fn not_allowed(&mut self, op: Op) {
        let text = format!("{} again. THE FLASH DOES NOT ALLOW THIS.", self.words(op));
        self.deed(Style::Alarm, &text);
    }

    fn after_forbidden(&self, op: Op, left: Content) -> String {
        let Op::Program(sector, unit, _) = op else {
            unreachable!("an erase is always allowed");
        };
        match self.places.case.contract.reads_are_steady() {
            true => format!(
                "Anything can come of it. Here {}",
                self.what_is_left(sector, unit, left)
            ),
            false => self.what_is_left(sector, unit, left),
        }
    }

    /// How a unit reads after a step on it that was cut or not allowed.
    fn what_is_left(&self, sector: Sector, unit: u32, left: Content) -> String {
        let what = unit_name(sector, unit);
        if !self.places.case.contract.reads_are_steady() {
            return format!("From now on {what} can read differently every time.");
        }
        match left {
            Content::ONES => format!("{what} still reads as erased."),
            _ if sector.holds_number(unit) => format!("{}.", reading(sector, unit, left)),
            Content::GARBAGE => format!("{what} is garbage."),
            _ => format!("{what} is set."),
        }
    }

    /// The flash at the end, what is wrong with it, and the run in short.
    fn ending(&mut self, run: &WrittenRun, last: &Played) {
        self.blank();
        self.line(Style::Strong, "THE END");
        self.picture(&last.after);
        self.blank();
        if let End::Returned(reply) = last.end {
            let orders = last.due.right_orders(reply);
            let [a, b] =
                [orders[0].in_slot_a(), orders[0].in_slot_b()].map(|image| self.letter(image));
            // After a request that was cut both orders are right.
            let or = ["", ", or the other way round"][orders.len() - 1];
            self.line(
                Style::Plain,
                &format!("    Slot A should hold image {a} now, and slot B image {b}{or}."),
            );
            let mut missing = [Image::X, Image::Y].into_iter();
            let missing = missing.find(|&image| !self.is_complete(image, &last.after));
            let lost = match missing {
                Some(image) => {
                    let image = self.letter(image);
                    format!("    No slot holds a complete image {image} any more.")
                }
                None => "    Each image is complete, but in the wrong slot.".to_string(),
            };
            self.line(Style::Alarm, &lost);
            let slot_a = 0..self.places.case.image_sectors as usize;
            let mut orders = [Order::XY, Order::YX].into_iter();
            let start = match orders.find(|&o| self.are_right(o, slot_a.clone(), &last.after)) {
                Some(o) => format!(
                    "    The device starts image {}.",
                    self.letter(o.in_slot_a())
                ),
                None => "    Slot A holds no complete image, and the device starts what is there."
                    .to_string(),
            };
            self.line(Style::Alarm, &start);
        } else {
            let text =
                "    The flash promises nothing about what comes now. The device cannot tell.";
            self.line(Style::Alarm, text);
        }
        if !run.comment.is_empty() {
            self.paragraph(&format!("In short: {}", run.comment.join(" ")));
        }
        self.paragraph(
            "The compiled library has just done all of this, on a simulated flash. The folder \
             counterexamples has more runs, for example:",
        );
        self.blank();
        let other = match (self.places.case.layout, self.places.case.image_sectors) {
            (Layout::L1, 1) => "L1_C2_mixture",
            (Layout::L3, _) => "L2_C3_image-lost",
            _ => "L3_C3_image-lost",
        };
        self.line(
            Style::Plain,
            &format!("    make demo RUN=counterexamples/{other}.txt"),
        );
        self.paragraph(
            "L3 survives any finite number of cuts under C2, which means that a unit that was cut \
             reads the same every time and that nothing else changes. To check the proof, in a minute: \
             make verify",
        );
        self.paragraph(
            "To cut the power at every step of all three layouts, in minutes: make check",
        );
    }

    fn letter(&self, image: Image) -> char {
        self.letters[image as usize]
    }

    /// Whether one of the slots holds this image.
    fn is_complete(&self, image: Image, memory: &[Unit]) -> bool {
        let n = self.places.case.image_sectors as usize;
        [Order::XY, Order::YX]
            .into_iter()
            .any(|order| match order.in_slot_a() == image {
                true => self.are_right(order, 0..n, memory),
                false => self.are_right(order, n..2 * n, memory),
            })
    }

    /// Whether these sectors hold what they hold in this order.
    fn are_right(&self, order: Order, mut sectors: Range<usize>, memory: &[Unit]) -> bool {
        sectors
            .all(|index| !order.is_wrong(self.places, index, sector_of(self.places, memory, index)))
    }

    /// Every sector as a row of units, first the data and then the marks.
    fn picture(&mut self, memory: &[Unit]) {
        for data in [true, false] {
            let mut row = String::new();
            for (index, &sector) in self.places.sectors.iter().enumerate() {
                if sector.is_data() != data {
                    continue;
                }
                let used = self.places.used_units(index) as usize;
                let units = &sector_of(self.places, memory, index)[..used];
                let symbols = (0..)
                    .zip(units)
                    .map(|(unit, &held)| self.symbol(sector, unit, held));
                let symbols = symbols.collect::<Vec<_>>().join(" ");
                let sector = format!("    {} [{symbols}]", self.short(sector));
                if row.len() + sector.len() > WIDTH {
                    self.line(Style::Plain, &row);
                    row.clear();
                }
                row.push_str(&sector);
            }
            self.line(Style::Plain, &row);
        }
    }

    /// One character for a unit, or a number.
    fn symbol(&self, sector: Sector, unit: u32, held: Unit) -> String {
        match held.content {
            _ if held.shaky => "~".to_string(),
            _ if only_looks_erased(held) => "!".to_string(),
            Content::ONES => ".".to_string(),
            Content::GARBAGE => "?".to_string(),
            content => match content.in_image() {
                Some((image, ..)) => self.letter(image).to_string(),
                None if sector.holds_number(unit) => name(sector, unit, content),
                None => "#".to_string(),
            },
        }
    }

    /// A step in words.
    fn words(&self, op: Op) -> String {
        match op {
            Op::Erase(sector) => format!("erases {}", self.short(sector)),
            Op::Program(sector, unit, content) if sector.holds_number(unit) => {
                let content = name(sector, unit, content);
                format!("writes {content} into {}", unit_name(sector, unit))
            }
            Op::Program(sector, unit, _) => format!("sets {}", unit_name(sector, unit)),
        }
    }

    /// Images of one sector do not need an index.
    fn short(&self, sector: Sector) -> String {
        match sector {
            Sector::A(_) if self.places.case.image_sectors == 1 => "A".to_string(),
            Sector::B(_) if self.places.case.image_sectors == 1 => "B".to_string(),
            _ => sector.to_string(),
        }
    }

    /// One thing that a call does, indented so that the name of the call has room.
    fn deed(&mut self, style: Style, text: &str) {
        for line in wrap(text, WIDTH - INDENT) {
            self.line(style, &format!("{:INDENT$}{line}", ""));
        }
    }

    fn paragraph(&mut self, text: &str) {
        self.blank();
        for line in wrap(text, WIDTH) {
            self.line(Style::Plain, &line);
        }
    }

    fn line(&mut self, style: Style, text: &str) {
        let words = text.trim_start();
        let indentation = &text[..text.len() - words.len()];
        let (begin, end) = match style {
            Style::Strong if self.colours => ("\x1b[1m", "\x1b[0m"),
            Style::Alarm if self.colours => ("\x1b[1;31m", "\x1b[0m"),
            _ => ("", ""),
        };
        self.text
            .push_str(&format!("{indentation}{begin}{words}{end}\n"));
    }

    fn blank(&mut self) {
        self.text.push('\n');
    }
}

/// Whether a unit reads as erased, but a step has hit it since the last erase, or a cut the erase itself.
fn only_looks_erased(held: Unit) -> bool {
    held.content == Content::ONES && held.takes != Takes::Anything && !held.shaky
}

/// Whether an event belongs to the copy that goes to this sector.
fn is_in_copy_to(event: &Event, to: Sector) -> bool {
    match event {
        Event::Read { sector, .. } => sector.is_data(),
        Event::Step { op, .. } => matches!(op, Op::Program(sector, ..) if *sector == to),
    }
}

/// The sector that a copy reads.
fn data_read(event: &Event) -> Option<Sector> {
    match event {
        Event::Read { sector, .. } if sector.is_data() => Some(*sector),
        _ => None,
    }
}

/// The source of the first copy among these events.
fn source(events: &[Event]) -> Option<Sector> {
    events.iter().find_map(data_read)
}

/// What a read of a mark says.
fn reading(sector: Sector, unit: u32, shown: Content) -> String {
    let what = unit_name(sector, unit);
    let is_set = match sector {
        _ if sector.holds_number(unit) => {
            return match shown {
                Content::ONES => format!("{what} = erased"),
                Content::GARBAGE => format!("{what} = garbage"),
                number => format!("{what} = {}", name(sector, unit, number)),
            };
        }
        Sector::H => shown == Content::ZEROS,
        _ => shown != Content::ONES,
    };
    match is_set {
        true => format!("{what} set"),
        false => format!("{what} not set"),
    }
}

/// Only the first unit of a record is ever used.
fn unit_name(sector: Sector, unit: u32) -> String {
    match sector {
        Sector::R(_) => sector.to_string(),
        _ => format!("{sector}[{unit}]"),
    }
}

fn in_words(cuts: usize) -> String {
    match cuts {
        1 => "One power cut".to_string(),
        2 => "Two power cuts".to_string(),
        cuts => format!("{cuts} power cuts"),
    }
}
