//! Written runs: the text format of the counterexample files.
//!
//! ```text
//! # A comment.
//! layout L1
//! contract C2
//! n 1
//! U 3
//! failure forbidden-step
//!
//! power on
//!   boot returns NOTHING_TO_DO
//!   ask returns ASKED
//! power on
//!   boot is cut during step 5, program M[0] ZEROS, leaves ONES
//! power on
//!   boot starts step 5, program M[0] ZEROS, not allowed
//! ```
//!
//! Every power-on is a list of [`Line`]s. Erases and program steps are counted from 1 in each call,
//! and reads as well. A unit is written as `M[0]` or `A[0][2]`, and the data of the two images as
//! `X[0][2]` and `Y[0][2]`, both with the sector first. A new image takes over the name of the one that
//! it replaces.
use crate::case::{Case, Contract, Layout};
use crate::content::Content;
use crate::device::{Call, Reply};
use crate::due::Failure;
use crate::flash::{Cut, Event, Op};
use crate::places::{Places, Sector};
use std::fmt;
use std::str::FromStr;

/// One line of a power-on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    /// What a read of a shaky unit shows.
    Read {
        number: u32,
        call: Call,
        sector: Sector,
        unit: u32,
        shows: Content,
    },
    Returns(Call, Reply),
    /// After a boot the application writes a new image to slot B.
    NewImage,
    /// The power is cut at this step.
    IsCut(Call, u32, Op, Cut),
    /// The step is not allowed, and the run stops there.
    Starts(Call, u32, Op),
    /// The step is not allowed. It is carried out all the same and leaves this content.
    GoesOn(Call, u32, Op, Content),
    /// A sector of a slot that is wrong at the end.
    Lost(Sector),
}

impl Line {
    /// The call that the line is about.
    pub fn call(&self) -> Option<Call> {
        match self {
            Line::Read { call, .. }
            | Line::Returns(call, _)
            | Line::IsCut(call, ..)
            | Line::Starts(call, ..)
            | Line::GoesOn(call, ..) => Some(*call),
            Line::NewImage | Line::Lost(_) => None,
        }
    }
}

/// A run from the first power-on to a failure.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WrittenRun {
    /// The comment at the top, line by line, without the `# `.
    pub comment: Vec<String>,
    pub case: Case,
    pub failure: Failure,
    pub power_ons: Vec<Vec<Line>>,
}

impl WrittenRun {
    /// How often the power is cut.
    pub fn cuts(&self) -> usize {
        let lines = self.power_ons.iter().flatten();
        lines.filter(|line| matches!(line, Line::IsCut(..))).count()
    }

    /// Reads a file. An error names the line.
    pub fn parse(text: &str) -> Result<WrittenRun, String> {
        let mut comment = Vec::new();
        let mut header = Header::default();
        let mut places = None;
        let mut power_ons: Vec<Vec<Line>> = Vec::new();
        for (number, line) in (1..).zip(text.split('\n')) {
            let at = |error: String| format!("line {number}: {error}");
            let line = line.trim_matches([' ', '\t', '\r']);
            if let Some(text) = line.strip_prefix('#') {
                if header == Header::default() {
                    comment.push(text.strip_prefix(' ').unwrap_or(text).to_string());
                }
            } else if line == "power on" {
                if places.is_none() {
                    places = Some(Places::new(header.case().map_err(at)?));
                }
                power_ons.push(Vec::new());
            } else if let (Some(places), Some(lines)) = (&places, power_ons.last_mut()) {
                if !line.is_empty() {
                    lines.push(parse_line(line, places).map_err(at)?);
                }
            } else if !line.is_empty() {
                header.read(line).map_err(at)?;
            }
        }
        Ok(WrittenRun {
            comment,
            case: header.case()?,
            failure: header.failure.ok_or("the line `failure ..` is missing")?,
            power_ons,
        })
    }
}

/// The lines before the first power-on.
#[derive(Default, PartialEq)]
struct Header {
    layout: Option<Layout>,
    contract: Option<Contract>,
    image_sectors: Option<u32>,
    units: Option<u32>,
    failure: Option<Failure>,
}

impl Header {
    fn read(&mut self, line: &str) -> Result<(), String> {
        let unknown = || format!("cannot read `{line}`");
        let (key, value) = line.split_once(' ').ok_or_else(unknown)?;
        match key {
            "layout" if self.layout.is_none() => {
                self.layout = Some(value.parse().map_err(|()| unknown())?)
            }
            "contract" if self.contract.is_none() => {
                self.contract = Some(value.parse().map_err(|()| unknown())?)
            }
            "n" if self.image_sectors.is_none() => {
                self.image_sectors = Some(parse_number(value).ok_or_else(unknown)?)
            }
            "U" if self.units.is_none() => {
                self.units = Some(parse_number(value).ok_or_else(unknown)?)
            }
            "failure" if self.failure.is_none() => {
                let failure = Failure::ALL.into_iter().find(|f| f.to_string() == value);
                self.failure = Some(failure.ok_or_else(unknown)?);
            }
            _ => return Err(unknown()),
        }
        Ok(())
    }

    fn case(&self) -> Result<Case, String> {
        let missing = |name| format!("the line `{name} ..` is missing");
        let case = Case {
            layout: self.layout.ok_or_else(|| missing("layout"))?,
            contract: self.contract.ok_or_else(|| missing("contract"))?,
            image_sectors: self.image_sectors.ok_or_else(|| missing("n"))?,
            units: self.units.ok_or_else(|| missing("U"))?,
        };
        match case.is_possible() {
            true => Ok(case),
            false => Err("n or U is too small or too large".to_string()),
        }
    }
}

fn parse_line(line: &str, places: &Places) -> Result<Line, String> {
    let unknown = || format!("cannot read `{line}`");
    let parts: Vec<&str> = line.split(", ").collect();
    let words: Vec<&str> = parts[0].split(' ').collect();
    let call = |word: &str| match word {
        "boot" => Ok(Call::Boot),
        "ask" => Ok(Call::Ask),
        "confirm" => Ok(Call::Confirm),
        _ => Err(unknown()),
    };
    let number = |word: &str| parse_number(word).ok_or_else(unknown);
    let op = |text: &str| parse_op(text, places).ok_or_else(unknown);
    // One content for a program step, and one for each unit of the sector for an erase.
    let contents = |text: &str, op: Op| -> Result<Vec<Content>, String> {
        let words = text.strip_prefix("leaves ").ok_or_else(unknown)?.split(' ');
        let (sector, first, units) = match op {
            Op::Erase(sector) => (sector, 0, places.case.units),
            Op::Program(sector, unit, _) => (sector, unit, 1),
        };
        if words.clone().count() != units as usize {
            return Err(format!("`{line}` should list {units} contents"));
        }
        (first..)
            .zip(words)
            .map(|(unit, word)| parse_content(word, sector, unit, places).ok_or_else(unknown))
            .collect()
    };
    match (&words[..], &parts[1..]) {
        (["new", "image", "in", "B"], []) => Ok(Line::NewImage),
        (["lost", sector], []) => {
            let sector = parse_sector(sector, places).ok_or_else(unknown)?;
            Ok(Line::Lost(sector))
        }
        (["read", read, "of", who], [unit, shows]) => {
            let (sector, unit) = parse_unit(unit, places).ok_or_else(unknown)?;
            let shows = shows.strip_prefix("shows ");
            let shows = shows.and_then(|word| parse_content(word, sector, unit, places));
            Ok(Line::Read {
                number: number(read)?,
                call: call(who)?,
                sector,
                unit,
                shows: shows.ok_or_else(unknown)?,
            })
        }
        ([who, "returns", reply], []) => {
            let replies = [
                Reply::NothingToDo,
                Reply::Swapped,
                Reply::AlreadyDue,
                Reply::Asked,
                Reply::OnTrial,
                Reply::WentBack,
                Reply::NoTrial,
                Reply::Confirmed,
            ];
            let reply = replies.into_iter().find(|r| r.to_string() == *reply);
            Ok(Line::Returns(call(who)?, reply.ok_or_else(unknown)?))
        }
        ([who, "is", "cut", moment, "step", step], [what, left @ ..]) => {
            let op = op(what)?;
            let cut = match (*moment, left) {
                ("before", []) => Cut::Before,
                ("after", []) => Cut::After,
                ("during", [left]) => Cut::During(contents(left, op)?),
                _ => return Err(unknown()),
            };
            Ok(Line::IsCut(call(who)?, number(step)?, op, cut))
        }
        ([who, "starts", "step", step], [what, "not allowed"]) => {
            Ok(Line::Starts(call(who)?, number(step)?, op(what)?))
        }
        ([who, "goes", "on", "after", "step", step], [what, "not allowed", left]) => {
            let op = op(what)?;
            match contents(left, op)?[..] {
                [left] => Ok(Line::GoesOn(call(who)?, number(step)?, op, left)),
                _ => Err(unknown()),
            }
        }
        _ => Err(unknown()),
    }
}

fn parse_op(text: &str, places: &Places) -> Option<Op> {
    match text.split(' ').collect::<Vec<_>>()[..] {
        ["erase", sector] => Some(Op::Erase(parse_sector(sector, places)?)),
        ["program", unit, content] => {
            let (sector, unit) = parse_unit(unit, places)?;
            let content = parse_content(content, sector, unit, places)?;
            Some(Op::Program(sector, unit, content))
        }
        _ => None,
    }
}

/// The content of this unit, written in the one way that is right for it, see [`name`]. A number says
/// how many steps are done, or one more than that, so it is never larger than the number of steps. A
/// unit of an image has its place in the image.
fn parse_content(word: &str, sector: Sector, unit: u32, places: &Places) -> Option<Content> {
    if parse_number(word).is_some_and(|number: u32| number > places.case.steps()) {
        return None;
    }
    let content = Content::parse(word)?;
    let has_a_place = match content.in_image() {
        Some((_, i, u)) => i < places.case.image_sectors && u < places.case.units,
        None => true,
    };
    (has_a_place && name(sector, unit, content) == word).then_some(content)
}

/// A number has one spelling, without a sign and without zeros in front.
fn parse_number<T: FromStr + ToString>(text: &str) -> Option<T> {
    let number: T = text.parse().ok()?;
    (number.to_string() == text).then_some(number)
}

fn parse_sector(text: &str, places: &Places) -> Option<Sector> {
    let mut sectors = places.sectors.iter().copied();
    sectors.find(|sector| sector.to_string() == text)
}

fn parse_unit(text: &str, places: &Places) -> Option<(Sector, u32)> {
    let (sector, unit) = text.strip_suffix(']')?.rsplit_once('[')?;
    let unit = parse_number(unit).filter(|&unit| unit < places.case.units)?;
    Some((parse_sector(sector, places)?, unit))
}

/// What a file says about the events of a run: reads of shaky units and steps not allowed.
pub fn lines_of(call: Call, events: &[Event]) -> Vec<Line> {
    let (mut reads, mut steps) = (0, 0);
    let mut lines = Vec::new();
    for event in events {
        match *event {
            Event::Read {
                sector,
                unit,
                shown,
                shaky,
            } => {
                reads += 1;
                if shaky {
                    lines.push(Line::Read {
                        number: reads,
                        call,
                        sector,
                        unit,
                        shows: shown,
                    });
                }
            }
            Event::Step { op, allowed, left } => {
                steps += 1;
                if !allowed {
                    lines.push(Line::GoesOn(call, steps, op, left));
                }
            }
        }
    }
    lines
}

/// Breaks a text into lines of at most this many characters.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there is always a line");
        if line.is_empty() {
            line.push_str(word);
        } else if line.len() + 1 + word.len() <= width {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

/// The name of the content of a unit. Where a layout keeps a number, `0` says more than `ZEROS`.
pub fn name(sector: Sector, unit: u32, content: Content) -> String {
    if content == Content::ZEROS && sector.holds_number(unit) {
        return "0".to_string();
    }
    content.to_string()
}

/// What a step leaves, one name for each unit that it was working on.
fn names(op: Op, left: &[Content]) -> String {
    let first = match op {
        Op::Erase(_) => 0,
        Op::Program(_, unit, _) => unit,
    };
    let units = (first..).zip(left);
    let names: Vec<_> = units
        .map(|(unit, &content)| name(op.sector(), unit, content))
        .collect();
    names.join(" ")
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Op::Erase(sector) => write!(f, "erase {sector}"),
            Op::Program(sector, unit, content) => {
                let content = name(sector, unit, content);
                write!(f, "program {sector}[{unit}] {content}")
            }
        }
    }
}

impl fmt::Display for Call {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Call::Boot => "boot",
            Call::Ask => "ask",
            Call::Confirm => "confirm",
        })
    }
}

impl fmt::Display for Reply {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Reply::NothingToDo => "NOTHING_TO_DO",
            Reply::Swapped => "SWAPPED",
            Reply::AlreadyDue => "ALREADY_DUE",
            Reply::Asked => "ASKED",
            Reply::OnTrial => "ON_TRIAL",
            Reply::WentBack => "WENT_BACK",
            Reply::NoTrial => "NO_TRIAL",
            Reply::Confirmed => "CONFIRMED",
        })
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Line::Read {
                number,
                call,
                sector,
                unit,
                shows,
            } => {
                let shows = name(*sector, *unit, *shows);
                write!(
                    f,
                    "read {number} of {call}, {sector}[{unit}], shows {shows}"
                )
            }
            Line::Returns(call, reply) => write!(f, "{call} returns {reply}"),
            Line::NewImage => write!(f, "new image in B"),
            Line::IsCut(call, step, op, Cut::Before) => {
                write!(f, "{call} is cut before step {step}, {op}")
            }
            Line::IsCut(call, step, op, Cut::After) => {
                write!(f, "{call} is cut after step {step}, {op}")
            }
            Line::IsCut(call, step, op, Cut::During(left)) => {
                let left = names(*op, left);
                write!(f, "{call} is cut during step {step}, {op}, leaves {left}")
            }
            Line::Starts(call, step, op) => {
                write!(f, "{call} starts step {step}, {op}, not allowed")
            }
            Line::GoesOn(call, step, op, left) => {
                let left = names(*op, &[*left]);
                write!(
                    f,
                    "{call} goes on after step {step}, {op}, not allowed, leaves {left}"
                )
            }
            Line::Lost(sector) => write!(f, "lost {sector}"),
        }
    }
}

impl fmt::Display for WrittenRun {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for line in &self.comment {
            writeln!(f, "{}", format!("# {line}").trim_end())?;
        }
        let Case {
            layout,
            contract,
            image_sectors,
            units,
        } = self.case;
        writeln!(f, "layout {layout:?}\ncontract {contract:?}")?;
        writeln!(
            f,
            "n {image_sectors}\nU {units}\nfailure {}\n",
            self.failure
        )?;
        for lines in &self.power_ons {
            writeln!(f, "power on")?;
            for line in lines {
                writeln!(f, "  {line}")?;
            }
        }
        Ok(())
    }
}
