//! Layouts that are known to be wrong. They test the search: it has to find what is wrong with each
//! of them.
use image_swap::marks::{FlagAndMarks, Marks, TwoLogs};
use image_swap::{Flash, Swap};
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::content::Content;
use power_cuts::device::{library, slots, Call, Fault, Program, Reply};
use power_cuts::due::Failure;
use power_cuts::flash::{SimFlash, Stop};
use power_cuts::places::{Places, Sector};
use power_cuts::replay::replay_on;
use power_cuts::search::{Distance, Findings, Search};

const ONES: [u8; 4] = Content::ONES.0;
const ZEROS: [u8; 4] = Content::ZEROS.0;

/// L1 without the flag. A swap is due unless all marks are set.
struct NoFlag {
    marks: u32,
    steps: u32,
}

impl Marks<4> for NoFlag {
    type Pen = ();

    fn fits_in(&self, _sectors: u32, units: u32) -> bool {
        self.steps <= units
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        !(first..first + len).contains(&self.marks)
    }

    fn format<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        flash.erase(self.marks)?;
        (0..self.steps).try_for_each(|k| flash.program(self.marks, k, &ZEROS))
    }

    fn load<F: Flash<4>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        for k in 0..self.steps {
            if flash.read(self.marks, k)? == ONES {
                return Ok(Some(k));
            }
        }
        Ok(None)
    }

    fn request<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        flash.erase(self.marks)
    }

    fn resume<F: Flash<4>>(&self, _flash: &mut F, _done: u32) -> Result<(), F::Error> {
        Ok(())
    }

    fn advance<F: Flash<4>>(&self, flash: &mut F, _pen: (), done: u32) -> Result<(), F::Error> {
        flash.program(self.marks, done, &ZEROS)
    }
}

/// L1 with a request that never erases the flag after the marks. Before them it does so always, or only
/// if the flag is set.
struct ErasesFlagFirst {
    l1: FlagAndMarks,
    always: bool,
}

impl Marks<4> for ErasesFlagFirst {
    type Pen = ();

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        Marks::<4>::fits_in(&self.l1, sectors, units)
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        Marks::<4>::avoid(&self.l1, first, len)
    }

    fn format<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        self.l1.format(flash)
    }

    fn load<F: Flash<4>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        self.l1.load(flash)
    }

    fn request<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        if self.always || flash.read(self.l1.flag, 0)? != ONES {
            flash.erase(self.l1.flag)?;
        }
        flash.erase(self.l1.marks)?;
        flash.program(self.l1.flag, 0, &ZEROS)
    }

    fn resume<F: Flash<4>>(&self, flash: &mut F, done: u32) -> Result<(), F::Error> {
        self.l1.resume(flash, done)
    }

    fn advance<F: Flash<4>>(&self, flash: &mut F, pen: (), done: u32) -> Result<(), F::Error> {
        self.l1.advance(flash, pen, done)
    }
}

/// L1 where the last mark that is set counts, whatever stands before it.
struct LastMarkCounts(FlagAndMarks);

impl Marks<4> for LastMarkCounts {
    type Pen = ();

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        Marks::<4>::fits_in(&self.0, sectors, units)
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        Marks::<4>::avoid(&self.0, first, len)
    }

    fn format<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        self.0.format(flash)
    }

    fn load<F: Flash<4>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        if flash.read(self.0.flag, 0)? == ONES {
            return Ok(None);
        }
        let mut done = 0;
        for k in 0..self.0.steps {
            if flash.read(self.0.marks, k)? != ONES {
                done = k + 1;
            }
        }
        Ok((done < self.0.steps).then_some(done))
    }

    fn request<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        self.0.request(flash)
    }

    fn resume<F: Flash<4>>(&self, flash: &mut F, done: u32) -> Result<(), F::Error> {
        self.0.resume(flash, done)
    }

    fn advance<F: Flash<4>>(&self, flash: &mut F, pen: (), done: u32) -> Result<(), F::Error> {
        self.0.advance(flash, pen, done)
    }
}

/// L2 with two sectors instead of three. The newest record is the one that follows the
/// other one. If none does, it is the first one that is a possible record.
struct TwoRecords {
    records: [u32; 2],
    steps: u32,
}

impl TwoRecords {
    fn next(&self, number: u32) -> u32 {
        (number + 1) % (self.steps + 1)
    }

    /// The sector and the number of the newest record.
    fn newest<F: Flash<4>>(&self, flash: &mut F) -> Result<(usize, u32), F::Error> {
        let x = u32::from_le_bytes(flash.read(self.records[0], 0)?);
        let y = u32::from_le_bytes(flash.read(self.records[1], 0)?);
        let is_possible = |number| number <= self.steps;
        Ok(match (is_possible(x), is_possible(y)) {
            (true, true) if y == self.next(x) => (1, y),
            (true, _) => (0, x),
            _ => (1, y),
        })
    }

    fn write_next<F: Flash<4>>(
        &self,
        flash: &mut F,
        (at, number): (usize, u32),
    ) -> Result<(usize, u32), F::Error> {
        let next = (1 - at, self.next(number));
        flash.erase(self.records[next.0])?;
        flash.program(self.records[next.0], 0, &next.1.to_le_bytes())?;
        Ok(next)
    }
}

impl Marks<4> for TwoRecords {
    type Pen = (usize, u32);

    fn fits_in(&self, _sectors: u32, _units: u32) -> bool {
        true
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        !self
            .records
            .iter()
            .any(|record| (first..first + len).contains(record))
    }

    fn format<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        flash.erase(self.records[0])?;
        flash.erase(self.records[1])?;
        flash.program(self.records[0], 0, &ZEROS)
    }

    fn load<F: Flash<4>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        Ok(self.newest(flash)?.1.checked_sub(1))
    }

    fn request<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        let newest = self.newest(flash)?;
        self.write_next(flash, newest).map(|_| ())
    }

    fn resume<F: Flash<4>>(&self, flash: &mut F, _done: u32) -> Result<(usize, u32), F::Error> {
        self.newest(flash)
    }

    fn advance<F: Flash<4>>(
        &self,
        flash: &mut F,
        pen: (usize, u32),
        _done: u32,
    ) -> Result<(usize, u32), F::Error> {
        self.write_next(flash, pen)
    }
}

/// L3 that goes on writing into the current log after a power-on.
struct KeepsWriting(TwoLogs);

type LogPen = <TwoLogs as Marks<4>>::Pen;

impl Marks<4> for KeepsWriting {
    type Pen = LogPen;

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        Marks::<4>::fits_in(&self.0, sectors, units)
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        Marks::<4>::avoid(&self.0, first, len)
    }

    fn format<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        self.0.format(flash)
    }

    fn load<F: Flash<4>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        self.0.load(flash)
    }

    fn request<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        self.0.request(flash)
    }

    fn resume<F: Flash<4>>(&self, flash: &mut F, done: u32) -> Result<LogPen, F::Error> {
        let log = usize::from(flash.read(self.0.pointer, 0)? == ZEROS);
        let base = u32::from_le_bytes(flash.read(self.0.logs[log], 0)?);
        Ok(LogPen {
            log,
            free: 1 + done - base,
        })
    }

    fn advance<F: Flash<4>>(
        &self,
        flash: &mut F,
        pen: LogPen,
        done: u32,
    ) -> Result<LogPen, F::Error> {
        self.0.advance(flash, pen, done)
    }
}

/// L1 that keeps the errors of the flash to itself, those of a request or those of a mark.
struct HidesErrors {
    layout: FlagAndMarks,
    of: Call,
}

impl HidesErrors {
    fn hide<E>(&self, call: Call, result: Result<(), E>) -> Result<(), E> {
        match call == self.of {
            true => Ok(()),
            false => result,
        }
    }
}

impl Marks<4> for HidesErrors {
    type Pen = ();

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        Marks::<4>::fits_in(&self.layout, sectors, units)
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        Marks::<4>::avoid(&self.layout, first, len)
    }

    fn format<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        self.layout.format(flash)
    }

    fn load<F: Flash<4>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        self.layout.load(flash)
    }

    fn request<F: Flash<4>>(&self, flash: &mut F) -> Result<(), F::Error> {
        let result = self.layout.request(flash);
        self.hide(Call::Ask, result)
    }

    fn resume<F: Flash<4>>(&self, flash: &mut F, done: u32) -> Result<(), F::Error> {
        self.layout.resume(flash, done)
    }

    fn advance<F: Flash<4>>(&self, flash: &mut F, pen: (), done: u32) -> Result<(), F::Error> {
        let result = self.layout.advance(flash, pen, done);
        self.hide(Call::Boot, result)
    }
}

/// Searches a case with other marks than those of the library. Every failure that the search finds
/// has to come true again when its run is written down and replayed.
fn search<M: Marks<4>>(case: Case, marks: impl Fn(&Places) -> M) -> Findings {
    let places = Places::new(case);
    let program = Swap {
        slots: slots(&places),
        marks: marks(&places),
        units: case.units,
    };
    let mut search = Search::new(&places, &program);
    let findings = search.run();
    for &failure in findings.failures.keys() {
        let run = search.shortest_run(failure).expect("a run");
        assert_eq!(run.cuts() as u32, findings.failures[&failure].cuts);
        replay_on(&run, &places, &program).unwrap_or_else(|error| panic!("{error}\n{run}"));
    }
    findings
}

/// The smallest number of cuts for each kind of failure, in the order of `Failure::ALL`.
fn cuts(findings: &Findings) -> [Option<u32>; 3] {
    Failure::ALL.map(|failure| {
        findings
            .failures
            .get(&failure)
            .map(|distance| distance.cuts)
    })
}

fn cases(layout: Layout, contract: Contract) -> Vec<Case> {
    let sizes = [1, 2].map(|n| Case::of_size(layout, contract, n));
    sizes.concat()
}

#[test]
fn marks_without_a_flag_lose_an_image() {
    for case in cases(Layout::L1, Contract::C1) {
        let findings = search(case, |places| NoFlag {
            marks: places.number_of(Sector::M),
            steps: case.steps(),
        });
        // A cut in the erase of the marks leaves some of them set.
        assert_eq!(cuts(&findings), [Some(1), Some(1), Some(1)], "{case:?}");
    }
}

fn erases_flag_first(case: Case, always: bool) -> Findings {
    search(case, |places| ErasesFlagFirst {
        l1: FlagAndMarks {
            marks: places.number_of(Sector::M),
            flag: places.number_of(Sector::F),
            steps: case.steps(),
        },
        always,
    })
}

#[test]
fn a_flag_that_is_erased_too_early_loses_an_image() {
    for case in cases(Layout::L1, Contract::C1) {
        // The first cut spoils the marks, the second one the flag.
        let findings = erases_flag_first(case, true);
        assert_eq!(cuts(&findings), [Some(2), Some(2), Some(2)], "{case:?}");
    }
}

/// If the flag is not set, a cut in its last erase may have left it as it is. C1 says nothing about
/// zeros there.
#[test]
fn a_flag_that_is_not_erased_after_the_marks_loses_a_request() {
    for case in Case::of_size(Layout::L1, Contract::C1, 1) {
        let findings = erases_flag_first(case, false);
        assert_eq!(cuts(&findings), [Some(1), Some(1), None], "{case:?}");
    }
}

/// Another way to read the marks does not save L1 where a mark gets one attempt only.
#[test]
fn the_last_mark_does_not_save_l1() {
    let find = |case: Case| {
        let layout = |places: &Places| {
            LastMarkCounts(FlagAndMarks {
                marks: places.number_of(Sector::M),
                flag: places.number_of(Sector::F),
                steps: case.steps(),
            })
        };
        cuts(&search(case, layout))
    };
    for case in cases(Layout::L1, Contract::C1) {
        assert_eq!(find(case), [None, None, None], "{case:?}");
    }
    for case in cases(Layout::L1, Contract::C2) {
        assert_eq!(find(case), [Some(1), Some(1), Some(1)], "{case:?}");
    }
}

/// The search has to find this fault of a program right after the first power-on, without a cut.
fn is_found_at_once<P: Program>(wrong: impl Fn(Box<dyn Program>) -> P, fault: Fault) {
    for layout in [Layout::L1, Layout::L2, Layout::L3] {
        for case in Case::of_size(layout, Contract::C1, 1) {
            let places = Places::new(case);
            let program = wrong(library(&places));
            let findings = Search::new(&places, &program).run();
            let at_once = Distance {
                cuts: 0,
                power_ons: 1,
            };
            let expected = Some((at_once, fault.clone()));
            assert_eq!(findings.fault, expected, "{case:?}");
        }
    }
}

/// The library, but each boot says that it has swapped the images.
struct AlwaysSwapped(Box<dyn Program>);

impl Program for AlwaysSwapped {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        self.0.format(flash)
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        self.0.boot(flash).map(|_| Reply::Swapped)
    }

    fn request(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        self.0.request(flash)
    }
}

#[test]
fn a_boot_must_not_say_that_it_has_swapped_if_nobody_has_asked() {
    is_found_at_once(AlwaysSwapped, Fault::WrongReply(Call::Boot, Reply::Swapped));
}

/// The library, but a request does nothing.
struct RefusesRequests(Box<dyn Program>);

impl Program for RefusesRequests {
    fn format(&self, flash: &mut SimFlash) -> Result<(), Stop> {
        self.0.format(flash)
    }

    fn boot(&self, flash: &mut SimFlash) -> Result<Reply, Stop> {
        self.0.boot(flash)
    }

    fn request(&self, _flash: &mut SimFlash) -> Result<(), Stop> {
        Ok(())
    }
}

#[test]
fn a_request_must_not_be_refused_if_nothing_is_due() {
    is_found_at_once(RefusesRequests, Fault::RequestRefused);
}

/// After a cut the flash does nothing more, so no image suffers from this. But a driver can also
/// report an error while the power stays on. So a library that does not stop is wrong in any case.
#[test]
fn an_error_of_the_flash_must_not_be_hidden() {
    // The first boot has nothing to do. Then comes the request, and the swap after the next
    // power-on.
    for (of, power_ons) in [(Call::Ask, 1), (Call::Boot, 2)] {
        for case in cases(Layout::L1, Contract::C1) {
            let findings = search(case, |places| HidesErrors {
                layout: FlagAndMarks {
                    marks: places.number_of(Sector::M),
                    flag: places.number_of(Sector::F),
                    steps: case.steps(),
                },
                of,
            });
            let after_one_cut = Distance { cuts: 1, power_ons };
            let expected = Some((after_one_cut, Fault::IgnoredStop));
            assert_eq!(findings.fault, expected, "{case:?}");
            assert_eq!(cuts(&findings), [None, None, None], "{case:?}");
        }
    }
}

#[test]
fn two_records_are_not_enough() {
    for contract in [Contract::C1, Contract::C2] {
        for case in cases(Layout::L2, contract) {
            let findings = search(case, |places| TwoRecords {
                records: [0, 1].map(|j| places.number_of(Sector::R(j))),
                steps: case.steps(),
            });
            // Every program step goes to a sector that was just erased, so all of them are allowed.
            assert_eq!(cuts(&findings), [None, Some(1), Some(1)], "{case:?}");
        }
    }
}

fn keeps_writing(case: Case) -> Findings {
    search(case, |places| {
        KeepsWriting(TwoLogs {
            logs: [0, 1].map(|c| places.number_of(Sector::G(c))),
            pointer: places.number_of(Sector::H),
            steps: case.steps(),
            units: case.units,
        })
    })
}

#[test]
fn a_log_cannot_be_continued_if_there_is_only_one_attempt() {
    let found = Case::of_size(Layout::L3, Contract::C2, 1)
        .into_iter()
        .map(keeps_writing);
    let cuts: Vec<_> = found.map(|findings| cuts(&findings)).collect();
    let expected = [
        [Some(1), Some(1), Some(1)],
        [Some(1), Some(2), Some(2)],
        [Some(1), Some(1), Some(1)],
    ];
    assert_eq!(cuts, expected);
}

/// The same layout works if a mark can be set again. So it is the contract that breaks it.
#[test]
fn a_log_can_be_continued_with_a_second_attempt() {
    for case in Case::of_size(Layout::L3, Contract::C1, 1) {
        assert!(keeps_writing(case).holds(), "{case:?}");
    }
}
