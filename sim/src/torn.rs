//! What a power cut can leave behind.
//!
//! A torn unit can hold anything. The library only asks a few questions about a mark, for example
//! whether it reads ONES, so one content for each possible answer is enough. Data is only copied,
//! so one kind of garbage is enough there.
//!
//! Under C3 a torn unit shows any of these contents at every read. What it holds means nothing
//! there, and one torn unit stands for all.
use crate::content::{Content, Takes, Unit};
use crate::places::{Places, Sector};

/// What a unit can hold after a cut, whatever it held before and whatever was being written.
pub fn listed(places: &Places, sector: Sector, unit: u32) -> Vec<Content> {
    let steps = places.case.steps();
    match sector {
        Sector::A(_) | Sector::B(_) | Sector::T => vec![Content::ONES, Content::GARBAGE],
        Sector::M if unit < steps => vec![Content::ONES, Content::GARBAGE],
        Sector::F | Sector::H if unit == 0 => {
            vec![Content::ONES, Content::ZEROS, Content::GARBAGE]
        }
        Sector::R(_) | Sector::G(_) if unit == 0 => {
            let mut contents = vec![Content::ONES, Content::GARBAGE];
            contents.extend((0..=steps).map(Content::number));
            contents
        }
        Sector::G(_) => vec![Content::ONES, Content::GARBAGE],
        // The library never reads the other units of a mark sector.
        _ => vec![Content::GARBAGE],
    }
}

/// What a unit can be after a cut during a program step.
pub fn by_program(places: &Places, sector: Sector, unit: u32, written: Content) -> Vec<Unit> {
    let mut contents = vec![written];
    if places.case.contract.reads_are_steady() {
        contents = listed(places, sector, unit);
        if !contents.contains(&written) {
            contents.push(written);
        }
    }
    let damaged = |content| {
        let takes = places.case.contract.takes_after_a_cut(content);
        damaged(places, sector, unit, content, takes)
    };
    contents.into_iter().map(damaged).collect()
}

/// What a sector can be after a cut during its erase.
///
/// A sector of marks can hold every combination. A sector of data is torn in the same way as a
/// whole: it reads as erased, or it is garbage, or it still holds what it held before.
pub fn by_erase(places: &Places, sector: Sector, old: &[Unit]) -> Vec<Vec<Unit>> {
    let units = 0..places.case.units;
    let steady = places.case.contract.reads_are_steady();
    let contents = if sector.is_data() {
        let kept: Vec<Content> = old.iter().map(|unit| unit.content).collect();
        let mut contents = vec![kept];
        if steady {
            for content in [Content::GARBAGE, Content::ONES] {
                let torn = vec![content; old.len()];
                if !contents.contains(&torn) {
                    contents.insert(0, torn);
                }
            }
        }
        contents
    } else if steady {
        let options = units.map(|unit| listed(places, sector, unit));
        combinations(&options.collect::<Vec<_>>())
    } else {
        vec![units.map(|_| Content::GARBAGE).collect()]
    };
    let damaged = |contents: Vec<Content>| {
        let units = (0..).zip(contents);
        units
            .map(|(unit, content)| damaged(places, sector, unit, content, Takes::Nothing))
            .collect()
    };
    contents.into_iter().map(damaged).collect()
}

/// What a unit is after a step on it that was cut or that was not allowed, if it holds this now.
pub fn damaged(places: &Places, sector: Sector, unit: u32, content: Content, takes: Takes) -> Unit {
    let shaky = !places.case.contract.reads_are_steady();
    let content = one_name(places, sector, unit, content);
    // If a read can show this content anyway, there is no need to remember it.
    let forget = shaky && !sector.is_data() && listed(places, sector, unit).contains(&content);
    Unit {
        content: if forget { Content::GARBAGE } else { content },
        takes,
        shaky,
    }
}

/// A number that is too large for the layout is as good as GARBAGE. Only a library that has lost
/// its way writes one. It would count on from there, and the search would never end.
pub fn one_name(places: &Places, sector: Sector, unit: u32, content: Content) -> Content {
    let too_large = u32::from_le_bytes(content.0) > places.case.steps();
    if sector.holds_number(unit) && too_large && content != Content::ONES {
        return Content::GARBAGE;
    }
    content
}

/// All ways to pick one content for each unit. The last unit changes first.
fn combinations(options: &[Vec<Content>]) -> Vec<Vec<Content>> {
    let mut all = vec![Vec::new()];
    for unit in options {
        let longer = |picked: &Vec<Content>| {
            let picked = picked.clone();
            unit.iter()
                .map(move |&content| [&picked[..], &[content]].concat())
        };
        all = all.iter().flat_map(longer).collect();
    }
    all
}
