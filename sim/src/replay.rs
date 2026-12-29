//! Replays a written run on the compiled library and checks every line of it.
use crate::content::{Content, Unit};
use crate::device::{library, Call, Device, End, Program};
use crate::due::{Due, Failure, Order};
use crate::flash::{Cut, Event, Fate, Op};
use crate::places::{Places, Sector};
use crate::written::{Line, WrittenRun};

/// One call of the library in a replay.
#[derive(Clone, Debug)]
pub struct Played {
    pub call: Call,
    /// What was due before the call.
    pub due: Due,
    /// The flash before the call and after it.
    pub before: Vec<Unit>,
    pub after: Vec<Unit>,
    pub events: Vec<Event>,
    pub end: End,
    /// Whether the application writes a new image to slot B after this boot.
    pub new_image: bool,
}

/// Replays a run on the library. Gives the calls of every power-on, or says what is wrong.
pub fn replay(run: &WrittenRun) -> Result<Vec<Vec<Played>>, String> {
    let places = Places::new(run.case);
    replay_on(run, &places, &*library(&places))
}

/// Replays a run on any program.
pub fn replay_on(
    run: &WrittenRun,
    places: &Places,
    program: &dyn Program,
) -> Result<Vec<Vec<Played>>, String> {
    let goes_on = |line: &&Line| matches!(line, Line::GoesOn(..));
    if let (Failure::ForbiddenStep, Some(line)) =
        (run.failure, run.power_ons.iter().flatten().find(goes_on))
    {
        return Err(format!("`{line}` stands after the failure"));
    }
    let mut device = Device::new(places, program);
    let mut due = Due::at_rest(places.case.layout, Order::XY);
    let mut power_ons = Vec::new();
    let mut lost = None;
    for (number, lines) in (1..).zip(&run.power_ons) {
        let at = |error: String| format!("power on {number}: {error}");
        let mut rest = &lines[..];
        if let [lines @ .., Line::Lost(sector)] = rest {
            if number == run.power_ons.len() {
                (rest, lost) = (lines, Some(*sector));
            }
        }
        let mut calls = Vec::new();
        let after_boot = |line: &Line| line.call().filter(|call| *call != Call::Boot);
        let mut next = Some(Call::Boot);
        while let Some(call) = next {
            let own = rest
                .iter()
                .take_while(|line| line.call() == Some(call))
                .count();
            let (lines, later) = rest.split_at(own);
            let mut played = play(&mut device, call, lines, due).map_err(at)?;
            due = due_after(places, &played);
            rest = later;
            let is_last = number == run.power_ons.len() && rest.is_empty();
            if failure_of(places, &played).is_some() && !is_last {
                return Err(at("the file goes on after the failure".into()));
            }
            let goes_on = call == Call::Boot && matches!(played.end, End::Returned(_));
            if let (true, [Line::NewImage, later @ ..]) = (goes_on, rest) {
                write_new_image(&mut device, due).map_err(at)?;
                played.new_image = true;
                rest = later;
            }
            // At most one other call comes after a boot that returned.
            next = rest.first().and_then(after_boot).filter(|_| goes_on);
            calls.push(played);
        }
        if let Some(line) = rest.first() {
            return Err(at(format!("`{line}` does not happen")));
        }
        power_ons.push(calls);
    }
    let last = power_ons.last().and_then(|calls| calls.last());
    check_end(
        places,
        run.failure,
        last.ok_or("the power never comes on")?,
        lost,
    )?;
    Ok(power_ons)
}

/// The units of one sector.
pub fn sector_of<'u>(places: &Places, memory: &'u [Unit], index: usize) -> &'u [Unit] {
    let units = places.case.units as usize;
    &memory[index * units..][..units]
}

/// The application writes a new image to slot B. It takes over the name of the old one.
fn write_new_image(device: &mut Device, due: Due) -> Result<(), String> {
    if due.order_at_rest().is_none() {
        return Err("slot B still holds the image to go back to".into());
    }
    let places = device.places;
    let order = Order::of(places, |index| sector_of(places, &device.memory, index));
    let order = order.expect("a file ends when an image is lost");
    let units = places.case.units as usize;
    let scratch = &mut device.memory[places.index_of(Sector::T) * units..][..units];
    scratch.copy_from_slice(&order.after_new_image(scratch));
    Ok(())
}

/// Runs one call as its lines say, and checks that all of them come true.
fn play(device: &mut Device, call: Call, lines: &[Line], due: Due) -> Result<Played, String> {
    let before = device.memory.clone();
    let mut script = Lines {
        open: lines.iter().collect(),
        error: None,
        complete: None,
    };
    let end = device.call(call, &mut script);
    if let End::Returned(reply) = &end {
        let returns = Line::Returns(call, *reply);
        if script
            .take(|line| (*line == returns).then_some(()))
            .is_none()
        {
            script.fail(format!("{returns}, and the file does not say so"));
        }
    }
    if let End::Fault(fault) = &end {
        script.fail(format!("{call}: {fault}"));
    }
    if let Some(line) = script.open.first() {
        let error = format!("`{line}` does not happen");
        script.fail(error);
    }
    match script.error {
        Some(error) => Err(error),
        None => Ok(Played {
            call,
            due,
            before,
            after: device.memory.clone(),
            events: device.events.clone(),
            end,
            new_image: false,
        }),
    }
}

fn due_after(places: &Places, played: &Played) -> Due {
    let Played { call, due, end, .. } = played;
    match (call, end) {
        (Call::Boot, End::Returned(reply)) => {
            let order = Order::of(places, |index| sector_of(places, &played.after, index));
            // If an image is lost, this is the last call.
            due.after_boot(*reply, order.unwrap_or(due.right_orders(*reply)[0]))
        }
        (_, End::Returned(reply)) => due.after(*call, *reply),
        _ => due.after_cut(*call),
    }
}

/// The failure with which this call ends, if it does.
fn failure_of(places: &Places, played: &Played) -> Option<Failure> {
    let reply = match (&played.end, played.call) {
        (End::Forbidden, _) => return Some(Failure::ForbiddenStep),
        (End::Returned(reply), Call::Boot) => *reply,
        _ => return None,
    };
    match Order::of(places, |index| sector_of(places, &played.after, index)) {
        None => Some(Failure::ImageLost),
        Some(order) => {
            let is_right = played.due.right_orders(reply).contains(&order);
            (!is_right).then_some(Failure::WrongOrder)
        }
    }
}

/// Checks that the last call of a run ends with the failure that the file names.
fn check_end(
    places: &Places,
    failure: Failure,
    last: &Played,
    lost: Option<Sector>,
) -> Result<(), String> {
    if failure_of(places, last) != Some(failure) {
        return Err(format!("the run does not end with the failure {failure}"));
    }
    match (failure, &last.end, lost) {
        (Failure::ImageLost, _, None) => Err("the file does not say which sector is lost".into()),
        (Failure::ImageLost, End::Returned(reply), Some(sector)) => {
            let index = places.index_of(sector);
            let held = sector_of(places, &last.after, index);
            let is_wrong = |order: &Order| order.is_wrong(places, index, held);
            match last.due.right_orders(*reply).iter().any(is_wrong) {
                true => Ok(()),
                false => Err(format!("{sector} is as it should be")),
            }
        }
        (_, _, None) => Ok(()),
        (_, _, Some(sector)) => Err(format!("`lost {sector}` does not belong here")),
    }
}

/// Decides everything as the lines of a call say.
struct Lines<'l> {
    /// The lines that have not come true yet.
    open: Vec<&'l Line>,
    /// The first thing that is not as the file says.
    error: Option<String>,
    /// The step that is complete when the power fails.
    complete: Option<u32>,
}

impl Lines<'_> {
    fn fail(&mut self, error: String) {
        self.error.get_or_insert(error);
    }

    /// Takes out the next line if `wanted` gives something for it. The lines have to stand in the
    /// order in which they come true.
    fn take<T>(&mut self, wanted: impl Fn(&Line) -> Option<T>) -> Option<T> {
        let found = wanted(self.open.first()?)?;
        self.open.remove(0);
        Some(found)
    }
}

impl Fate for Lines<'_> {
    fn power(&mut self, step: u32, op: Op) -> Option<Cut> {
        let other = self.open.iter().find_map(|line| match line {
            Line::IsCut(_, s, o, _) | Line::Starts(_, s, o) | Line::GoesOn(_, s, o, _) => {
                (*s == step && *o != op).then(|| format!("step {step} is {op}, not {o}"))
            }
            _ => None,
        });
        if let Some(other) = other {
            self.fail(other);
        }
        if self.error.is_some() {
            // Nothing is worth looking at any more.
            return Some(Cut::Before);
        }
        let cut = self.take(|line| match line {
            Line::IsCut(_, s, _, cut) if *s == step => Some(cut.clone()),
            _ => None,
        });
        self.complete = (cut == Some(Cut::After)).then_some(step);
        cut
    }

    fn shaky_read(&mut self, read: u32, sector: Sector, unit: u32, left: Content) -> Content {
        let shown = self.take(|line| match line {
            Line::Read {
                number,
                sector: s,
                unit: u,
                shows,
                ..
            } if (*number, *s, *u) == (read, sector, unit) => Some(*shows),
            _ => None,
        });
        shown.unwrap_or_else(|| {
            self.fail(format!(
                "read {read} is of {sector}[{unit}], and the file does not say what it shows"
            ));
            left
        })
    }

    fn forbidden(&mut self, step: u32, op: Op, _old: Content) -> Option<Content> {
        if self.complete == Some(step) {
            self.fail(format!(
                "step {step}, {op}, is not allowed, so it is never complete"
            ));
        }
        let answer = self.take(|line| match line {
            Line::GoesOn(_, s, _, left) if *s == step => Some(Some(*left)),
            Line::Starts(_, s, _) if *s == step => Some(None),
            _ => None,
        });
        answer.unwrap_or_else(|| {
            self.fail(format!(
                "step {step}, {op}, is not allowed, and the file does not say so"
            ));
            None
        })
    }
}
