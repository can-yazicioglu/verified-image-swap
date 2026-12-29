//! The counterexample files: which ones the search writes, and what happens in them in plain words.
//! `L1_C2_mixture.txt` is not one of them, because it is longer than it has to be.
use crate::case::{Case, Contract, Layout};
use crate::device::library;
use crate::due::Failure;
use crate::places::Places;
use crate::search::Search;
use crate::written::{wrap, WrittenRun};

/// The run that `demo` tells if it gets no file.
pub const DEMO: &str = include_str!("../../counterexamples/L1_C2_image-lost.txt");

/// One file for each forbidden step and each lost image that can happen in a broken case. L2, L3 and
/// Trial never start a step that is not allowed, not even under C3.
const FILES: [(Layout, Contract, Failure, &str); 7] = [
    (
        Layout::L1,
        Contract::C2,
        Failure::ForbiddenStep,
        "One power cut hits the first mark, and it still reads as erased. So the next boot makes \
         the first copy again and programs this mark again. This flash allows only one attempt.",
    ),
    (
        Layout::L1,
        Contract::C2,
        Failure::ImageLost,
        "One power cut hits the second mark, and it still reads as erased. The next boot \
         programs it again. This flash does not allow that, and the mark goes on reading as \
         erased. The swap is complete, but one boot later it looks half done, and image X is \
         copied over image Y.",
    ),
    (
        Layout::L1,
        Contract::C3,
        Failure::ForbiddenStep,
        "One power cut hits the first mark. At the next power-on it reads as erased. So the boot \
         makes the first copy again and programs this mark again. This flash allows only one \
         attempt.",
    ),
    (
        Layout::L1,
        Contract::C3,
        Failure::ImageLost,
        "One power cut hits the second mark. The next boot reads it as set and completes the \
         swap. One boot later it reads as erased. The swap looks half done, and image X is copied \
         over image Y.",
    ),
    (
        Layout::L2,
        Contract::C3,
        Failure::ImageLost,
        "One power cut hits the record of a request. The next request reads it twice. First it \
         is garbage, then it says that a swap is due, and the library counts on from there. The \
         new record says that the first copy is done. Nobody has made that copy, and one image \
         is lost.",
    ),
    (
        Layout::L3,
        Contract::C3,
        Failure::ImageLost,
        "One power cut hits the last mark of a swap. The next boot reads it as set, so nothing is \
         due, and the application writes a new image to slot B. One boot later the mark reads as \
         erased. The swap looks unfinished, its last copy is made again, and the new image is \
         gone.",
    ),
    (
        Layout::Trial,
        Contract::C3,
        Failure::ImageLost,
        "One power cut hits the last mark of the way back. The next boot reads it as set, so nothing \
         is due, and the application writes a new image to slot B. One boot later the mark reads as \
         erased. The way back looks unfinished, its last copy is made again, and the new image is \
         gone.",
    ),
];

/// Searches the shortest runs again. Gives the name and the content of every file.
pub fn write_all() -> Vec<(String, WrittenRun)> {
    let mut files = Vec::new();
    for (layout, contract, failure, comment) in FILES {
        // The smallest sectors in L1 and L2. In L3 a log has room for a mark per copy.
        let units = match layout {
            Layout::L1 => 3,
            Layout::L2 => 1,
            Layout::L3 => 4,
            Layout::Trial => 7,
        };
        let places = Places::new(Case {
            layout,
            contract,
            image_sectors: 1,
            units,
        });
        let program = library(&places);
        let mut search = Search::new(&places, &*program);
        search.run();
        let run = search.shortest_run(failure).expect("this can happen");
        let comment = wrap(comment, 78);
        let name = format!("{layout:?}_{contract:?}_{failure}.txt");
        files.push((name, WrittenRun { comment, ..run }));
    }
    files
}
