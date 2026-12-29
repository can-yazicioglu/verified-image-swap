# Planted faults

A check that never fails says little. So `make faults` plants the faults of
[`faults/faults.toml`](../faults/faults.toml) one at a time in a copy of the repository, and looks at
what the checks say.

There are 155 of them in the code, the statements, the definitions and one proof, and
67 more in the checks themselves.

The faults are slips that are easy to make: a missing or a wrong step, a wrong order, a wrong number, a
promise that says too little. They show that the checks can fail, not that nothing else could get
through. To test statements with planted faults and with proofs of what they say is the method of
IronSpec (row 39 of [sources.md](sources.md#earlier-proofs)). What each check should say stands in the
same file, and `make faults` compares.

## In the compiled code

- **The power cuts find**: the first case in which the search with the compiled library ends in another
  way than without the fault, for images of one sector.
- **Verus refuses**: the functions whose proof does not go through any more.

The proofs miss one of these 50 faults, and the power cuts 14. The table says
why.

| Fault | The power cuts find | Verus refuses |
|---|---|---|
| The flag is always erased before the marks, also when it is not set | L1 under C1: a forbidden step after 2 cuts | `FlagAndMarks::request` |
| The flag is always erased after the marks, also when it is set | L1 under C1: a forbidden step after 1 cut | `FlagAndMarks::request` |
| The flag is erased only when it is set | L1 under C1: a forbidden step after 1 cut | `FlagAndMarks::request` |
| The marks of the last swap are not erased | L1 under C1: images in the wrong order without a cut | `FlagAndMarks::request` |
| The flag is set before the marks are erased | L1 under C1: a forbidden step after 1 cut | `FlagAndMarks::request` |
| A mark counts only when it is complete | L1 under C1: a forbidden step after 1 cut | `FlagAndMarks::load` |
| The last mark is not read | L1 under C1: a lost image after 1 cut | `FlagAndMarks::load` |
| The mark goes one unit too far | L1 under C1: access to unit 3 of sector 7, which is not in use, without a cut | `FlagAndMarks::advance` |
| No marks at all | L1 under C1: a request is refused although nothing is due, without a cut | `FlagAndMarks::advance` |
| The marks of L1 may have room for one copy too few | nothing. The search uses only sectors in which the marks have room. | `FlagAndMarks::fits_in` |
| The factory leaves the second record as it is | nothing. It takes a small number that stands there before. | `RotatingRecords::format` |
| A record is written without an erase | L2 under C1: a forbidden step without a cut | `RotatingRecords::write_next` |
| The wrong old record is overwritten | L2 under C1: images in the wrong order without a cut | `RotatingRecords::write_next` |
| The numbers do not start again at 0 | L2 under C1: a request is refused although nothing is due, without a cut | `RotatingRecords::write_next` |
| The highest number counts as the newest | L2 under C1: a lost image without a cut | `RotatingRecords::find_newest` |
| Garbage in all three records counts as a number of steps | L2 under C3: access to unit 0 of sector 77958976, which is not in use, after 1 cut | nothing. After a complete `format` only unsteady reads lead to this place, and the proofs count on steady ones. |
| The factory leaves the pointer as it is | nothing. It takes zeros in the pointer and a small number in the second log that stand there before. | `TwoLogs::format` |
| A boot goes on in the old log | L3 under C2: a forbidden step after 1 cut | `TwoLogs::resume` |
| The pointer is turned before the new log is written | L3 under C1: a lost image after 1 cut | `TwoLogs::open_other` |
| A new log always starts at step 0 | L3 under C1: a request is refused although nothing is due, without a cut | `TwoLogs::open_other` |
| The pointer is written without an erase | L3 under C1: a forbidden step without a cut | `TwoLogs::open_other` |
| A log is taken to be one unit longer than it is | L3 under C1: access to unit 2 of sector 7, which is not in use, without a cut | `TwoLogs::advance` |
| A step is forgotten when a log is full | L3 under C1: a request is refused although nothing is due, without a cut | `TwoLogs::advance` |
| The step is marked before the copy | L1 under C1: a lost image after 1 cut | `Swap::boot` |
| The swap goes on after a copy that failed | L1 under C1: the library does not stop after an error, after 1 cut | `Swap::boot` |
| A boot starts one step too late | L1 under C1: a lost image without a cut | `Swap::boot` |
| A boot starts one step too early | L1 under C1: a forbidden step after 1 cut | `Swap::boot` |
| The last step is left out | L1 under C1: a lost image without a cut | `Swap::boot` |
| A second request starts the swap again | nothing. The search asks only after a boot, and then nothing is due. | `Swap::request` |
| A slot is filled before it is saved | L1 under C1: a lost image without a cut | `Slots::step` |
| The scratch sector may lie in slot B | nothing. The search uses only sectors that fit. | `Slots::fit_in` |
| The marks may lie in the scratch sector | nothing. The search uses only sectors that fit. | `Swap::checked` |
| The end of a slot is computed with an overflow | nothing. It takes a sector number close to the largest one. | `Slots::fit_in` |
| A number is written with two bytes only | nothing. It takes an image of more than 21,845 sectors. | `units::write_number` |
| A trial has no way back | Trial under C1: ask must not return ASKED, without a cut | `Trial::new` |
| The way back from a trial is not told from the exchange | Trial under C1: access to unit 0 of sector 2, which is not in use, without a cut | `Trial::boot` |
| A boot does not stop for the trial | Trial under C1: access to unit 0 of sector 2, which is not in use, without a cut | `Trial::boot` |
| A trial that is confirmed ends one copy too early | Trial under C1: boot must not return WENT_BACK, without a cut | `Trial::confirm` |
| A trial can be confirmed before the images are exchanged | nothing. The search confirms only after a boot, and then no exchange is under way. | `Trial::confirm` |
| A request in a trial starts another one | Trial under C1: ask must not return ASKED, without a cut | `Trial::request` |
| The answers of a trial are mixed up | Trial under C1: boot must not return WENT_BACK, without a cut | `Trial::boot` |
| The lowest version can be set to a lower one | Floor under C1: a lower version than before without a cut | `Floor::raise` |
| The number of an erased sector raises the lowest version | nothing. The search uses the versions 0 to 3. | `Floor::raise` |
| An image below the lowest version may run | nothing. The search reads the number and raises it. It does not ask whether an image may run. | `Floor::allows` |
| The number of an erased sector counts as a version | nothing. The search uses the versions 0 to 3. | `Floor::raise`, `trial_lemmas::one_more_moment` |
| The last unit of a sector is not copied | L1 under C1: a lost image without a cut | `copy::copy_sector` |
| One byte of a unit is lost | L1 under C1: a lost image without a cut | `copy::copy_sector` |
| The fifth byte of a unit is lost | nothing. The search uses units of four bytes. | `copy::copy_sector` |
| A copy goes on after a read that failed | nothing. On the simulated flash of the search a read never fails. | `copy::copy_sector` |
| The target is not erased | L1 under C1: a forbidden step without a cut | `copy::copy_sector` |

Tests in [`sim/tests/`](../sim/tests) find what the power cuts miss:

- `only_marks_that_have_room_are_taken`:
  - The marks of L1 may have room for one copy too few
- `no_image_is_lost_with_other_units_sizes_and_places`:
  - The factory leaves the second record as it is
  - The factory leaves the pointer as it is
  - The fifth byte of a unit is lost
  - A copy goes on after a read that failed
- `a_second_request_changes_nothing`:
  - A second request starts the swap again
- `only_sectors_that_exist_and_are_all_different_are_taken`:
  - The scratch sector may lie in slot B
  - The marks may lie in the scratch sector
- `sector_numbers_close_to_the_largest_one_do_not_overflow`:
  - The end of a slot is computed with an overflow
- `images_with_many_sectors_are_exchanged_as_well`:
  - A number is written with two bytes only
- `a_confirmation_in_the_middle_changes_nothing`:
  - A trial can be confirmed before the images are exchanged
- `an_erased_slot_has_no_version`:
  - The number of an erased sector raises the lowest version
  - An image below the lowest version may run
  - The number of an erased sector counts as a version

## In the statements, the definitions and a proof

With these faults the compiled code is the same as before. Only the proofs can notice them, and they
notice all 105.

| Fault | Verus refuses |
|---|---|
| The table says that L1 holds under C2 | `theorems::any_life`, `theorems::one_update` |
| L1 itself says that it holds under C2 | `FlagAndMarks::advance` |
| The price of L3 allows 200 erases for each cut | `witness::one_update_of_any_device` |
| The price of L3 is one erase too low | `theorems::one_update` |
| The application writes a new image only if a cut hits all of its sectors | `witness::a_new_image_can_be_anything` |
| One of the two images may get lost | `lemmas::one_more_day`, `theorems::exchange`, `trial_lemmas::one_more_moment`, `trial_theorems::try_once`, `witness::images_show`, `witness::one_day`, `witness::one_moment`, `witness::sector_by_sector` |
| One update exchanges the images even if the request was cut | `theorems::one_update` |
| One update says nothing about the images if the request was cut | `witness::an_update`, `witness::one_update_of_any_device` |
| A request that was cut always counts | `lemmas::one_more_day` |
| Nothing is said about a request that got through in a life | `witness::one_day`, `witness::one_day_of_any_device` |
| A request that was cut is reported as complete | `theorems::live` |
| The theorems say nothing about L1 | `witness::any_places_fit`, `witness::fits_the_test` |
| One update counts on two images that are different | `witness::an_update`, `witness::one_update_of_any_device` |
| The theorems are about L2 in sectors of at most ten units only | `witness::any_places_fit` |
| The theorems are about images of one or two sectors only | `witness::any_places_fit`, `witness::fits_the_test`, `witness::these_places_fit` |
| One update promises something about images of up to three sectors only | `witness::one_update_of_any_device` |
| Without a cut one update gets through with small images only | `witness::one_update_of_any_device` |
| In a life only images of up to three sectors stay without a request | `theorems::live`, `witness::one_day_of_any_device` |
| Only the sectors of a small flash count as untouched | `witness::any_life_of_any_device`, `witness::any_trials_of_any_device`, `witness::any_updates_of_any_device`, `witness::one_trial_of_any_device`, `witness::one_update_of_any_device`, `witness::others_are_untouched`, `witness::some_updates` |
| With a new image any sector may change if the images have more than three | `witness::one_day_of_any_device` |
| Any number of power-ons can go by before the first day of large images | `witness::any_life_of_any_device` |
| Cuts are not counted if the images have more than three sectors | `theorems::live`, `witness::one_day_of_any_device` |
| Nothing is said about requests after the third power-on | `witness::a_life`, `witness::any_life_of_any_device` |
| A life with more than two wishes may end before the last one | `witness::any_life_of_any_device` |
| The last day of a life need not say how many cuts are left | `witness::any_life_of_any_device` |
| The theorems are about slots that lie side by side only | `witness::any_places_fit` |
| The first sectors are left out of what is untouched | `witness::any_life_of_any_device`, `witness::any_trials_of_any_device`, `witness::any_updates_of_any_device`, `witness::one_trial_of_any_device`, `witness::one_update_of_any_device`, `witness::others_are_untouched` |
| All sectors count as untouched | `witness::a_life`, `witness::a_trial`, `witness::an_update`, `witness::any_life_of_any_device`, `witness::any_trials_of_any_device`, `witness::any_updates_of_any_device`, `witness::one_trial_of_any_device`, `witness::one_update_of_any_device`, `witness::others_are_untouched`, `witness::some_trials`, `witness::some_updates` |
| Images that are in place count as exchanged | `witness::exchanged_is_not_in_place`, `witness::images_show`, `witness::one_day`, `witness::one_moment`, `witness::sector_by_sector` |
| In a trial a confirmation that was cut always counts | `trial_lemmas::one_more_moment` |
| In a life boots can fail without a cut | `theorems::live`, `witness::one_day`, `witness::one_day_of_any_device` |
| Nothing is said about a confirmation that got through | `witness::one_moment`, `witness::one_moment_of_any_device` |
| An image on trial that says nothing may stay | `witness::one_moment`, `witness::one_moment_of_any_device` |
| A trial may be left out although there was no cut | `witness::one_moment`, `witness::one_moment_of_any_device` |
| In a life with trials boots can fail without a cut | `trial_lemmas::the_first_is_left_out`, `witness::one_moment`, `witness::one_moment_of_any_device` |
| The application writes to slot B while an image is on trial | `trial_theorems::application` |
| An image is kept although nobody has confirmed it | `trial_theorems::application` |
| One trial may end with an image that does not work | `witness::a_trial`, `witness::one_trial_of_any_device` |
| One trial speaks only of images of up to three sectors | `witness::one_trial_of_any_device` |
| Trials work only for images of up to three sectors | `witness::any_trials_of_any_device` |
| A trial of a longer image may be left out without a cut | `witness::one_moment_of_any_device` |
| With longer images the application may do something else than it wishes to | `trial_theorems::live`, `witness::moments_of_any_device` |
| A life with longer images may end before the last wish | `witness::moments_of_any_device` |
| A higher version counts even if raising it was cut | `Floor::raise` |
| The boot loader raises the lowest version to that of an image on trial | `trial_theorems::boot_loader` |
| The boot loader raises the lowest version only if nothing is on trial | `trial_theorems::boot_loader` |
| The boot loader starts every image | `trial_theorems::boot_loader` |
| Updates work only for images of up to three sectors | `witness::any_updates_of_any_device` |
| With longer images nothing is said about which of them run | `witness::any_updates_of_any_device` |
| An image on trial may be refused although it is not older | `witness::any_updates_of_any_device`, `witness::some_updates` |
| The lowest version may lie in a slot | `trial_lemmas::places_fit` |
| Something else can write to the lowest version as well | `trial_theorems::all_else_may_change` |
| Whatever is written, no image starts that is older than one on trial before it | `trial_theorems::whatever_is_written`, `witness::some_starts`, `witness::whatever_is_written_of_any_device` |
| Whatever is written, only the next image that starts is not older | `witness::some_starts`, `witness::whatever_is_written_of_any_device` |
| Whatever is written, the theorem speaks only of images of up to three sectors | `witness::whatever_is_written_of_any_device` |
| In the story of a life the application gives up after a boot that was cut | `theorems::live` |
| In the story of a life nobody asks for a swap | `theorems::live` |
| The price of an update holds for small images only | `witness::one_update_of_any_device` |
| In the story of a life the application writes to slot B after it has asked | `theorems::live` |
| A new image can change other sectors as well | `Swap::a_new_image_may_come`, `Trial::a_new_image_may_come`, `trial_theorems::all_else_may_change`, `witness::one_day`, `witness::one_day_of_any_device` |
| L3 keeps to its price only if one log has much more room than it needs | `witness::one_update_of_any_device` |
| The price of an update is left out | `witness::one_update_of_any_device` |
| A boot that finds nothing to do may leave its traces | `witness::one_boot_of_any_swap` |
| A boot that finds nothing to do may erase | `witness::one_boot_of_any_swap` |
| A cut may throw a boot back | `witness::one_boot_of_any_swap` |
| A request may leave its traces although a swap is due | `witness::one_request_of_any_swap` |
| A boot may leave parts of an image behind that were cut | `witness::no_boot_copies_a_unit_that_was_cut` |
| Units that an erase has left that was cut may be copied | `witness::no_boot_copies_a_unit_that_was_cut` |
| Nothing is said about slot A when a new image comes | `witness::a_new_image_changes_slot_b_only` |
| A new image may come while a swap is due | `Swap::a_new_image_may_come` |
| The flash does not promise steady reads of a unit that was cut | `FlagAndMarks::load`, `FlagAndMarks::request`, `RotatingRecords::find_newest`, `TwoLogs::find_current`, `TwoLogs::load`, `copy::copy_sector`, `trial_theorems::version_in` |
| The flash does not promise that an erase that is cut leaves the other sectors alone | `FlagAndMarks::format`, `FlagAndMarks::request`, `RotatingRecords::format`, `RotatingRecords::write_next`, `TwoLogs::format`, `TwoLogs::open_other`, `copy::copy_sector` |
| The flash promises that an erase that is cut leaves bytes in the first unit that are all alike | `Ram::erase` |
| The flash promises that an erase that is cut leaves the same in every unit but the first | `Ram::erase` |
| The flash promises that all bytes of a unit that was cut are alike | `Ram::program` |
| An erase can go uncounted | `witness::every_erase_counts` |
| Nobody has to ask the contract before a program step | `Ram::program` |
| C1 lets zeros go over any unit that reads as erased | `witness::second_attempts` |
| C1 lets zeros go over a unit after an erase that was cut | `witness::second_attempts` |
| A program step that is cut leaves the old content | `Ram::program`, `witness::cut_program_step_leaves_anything` |
| A unit that was cut counts as fresh | `Ram::program`, `witness::cut_program_step_leaves_anything` |
| A program step that is cut can damage its whole sector | `FlagAndMarks::advance`, `TwoLogs::advance` |
| An erase that is cut leaves the same content in every unit | `Ram::erase`, `witness::cut_erase_leaves_anything` |
| With unsteady reads a cut leaves one content that stays | `calm::one_calm_more`, `calm::what_a_cut_leaves` |
| With steady reads a cut leaves what was there before | `calm::one_power_on`, `calm::what_a_cut_leaves` |
| With old or new a cut leaves the old one | `calm::old_or_new_is_not_steady`, `calm::what_a_cut_leaves` |
| A cut can hit units on which the step does not work | `calm::old_or_new_is_not_steady`, `calm::one_calm_more`, `calm::one_power_on`, `calm::what_a_cut_leaves`, `votes::one_power_on` |
| A unit can still show what it could show before a complete step on it | `calm::a_unit_after`, `calm::one_power_on`, `calm::what_a_cut_leaves`, `votes::written_so_far` |
| A new flash can show anything if its reads are unsteady | `calm::what_a_cut_leaves` |
| Every unit can show anything, also one that no cut has hit | `calm::a_day_stays_inside`, `calm::one_calm_more`, `calm::one_power_on`, `calm::the_order_stays`, `calm::what_a_cut_leaves`, `votes::the_vote_is_right` |
| A boot does not count if a cut hits the first step after it | `calm::a_life_that_goes_right` |
| Code does always as asked if it does so in lives of one power-on | `calm::a_life_that_goes_right` |
| A boot that gives up has done as asked | `calm::a_life_that_goes_right`, `calm::calm_after` |
| A request that was cut counts as one that got through | `calm::a_life_that_goes_wrong`, `calm::small_code_does_as_asked`, `votes::one_life` |
| A boot that was cut counts as one that has returned | `calm::one_power_on`, `votes::one_life` |
| A swap counts as unasked although somebody has asked | `calm::small_code_does_as_asked`, `votes::one_life` |
| Code that forgets a request has done as asked | `calm::a_life_that_goes_right`, `calm::calm_after` |
| Code that exchanges the images although nobody has asked has done as asked | `calm::a_life_that_goes_right`, `calm::calm_after` |
| The theorem about any code lets the application ask as often as it likes | `calm::a_life_that_goes_wrong` |
| More copies stand one cut in a row more than they are said to | `votes::enough_copies`, `votes::since_then` |
| More copies have to stand cuts only in the last power-ons | `votes::enough_copies`, `votes::since_then` |
| More copies have to do as asked only in lives of one power-on | `votes::enough_copies` |
| The theorem about more copies speaks of single cuts only | `votes::enough_copies` |
| The theorem about more copies counts one copy too few | `unsteady::more_copies_stand_more_cuts`, `votes::enough_copies` |
| A proof is cut short with an assumption | the assumption itself |

## In the checks themselves

Each of these commands passes without the fault. Those with `make page` need Node, and those with
`tools/core.py` need Verilator, see [rtl/README.md](../rtl/README.md).

| Fault | Check that fails |
|---|---|
| Verus is told to trust the swap | `python3 tools/check_trusted.py` |
| An assumption stands in a file that is trusted as a whole | `python3 tools/check_trusted.py` |
| A string hides an assumption | `python3 tools/check_trusted.py` |
| An assumption stands between two lines that look like the ends of a comment | `python3 tools/check_trusted.py` |
| The prover takes the size of a type for granted | `python3 tools/check_trusted.py` |
| The compiler gets other code than the prover | `python3 tools/check_trusted.py` |
| The compiler starts from another file than the prover | `python3 tools/check_trusted.py` |
| The compiler is another version of Rust than the one of Verus | `python3 tools/check_trusted.py` |
| The compiler gets other code for units of eight bytes | `python3 tools/check_trusted.py` |
| The compiler gets a crate that the prover does not know | `python3 tools/check_trusted.py` |
| A module for the prover has a module of its own | `python3 tools/check_trusted.py` |
| A trait could have a method that one of the prover hides | `python3 tools/check_trusted.py` |
| A macro hides behind a word of the language | `python3 tools/check_trusted.py` |
| The compiler leaves out a statement that the prover sees | `python3 tools/check_trusted.py` |
| The prover takes a method that the compiler does not know | `python3 tools/check_trusted.py` |
| A type within a function makes a method of the prover look harmless | `python3 tools/check_trusted.py` |
| The prover gets a type that hides one of the language | `python3 tools/check_trusted.py` |
| Code that nobody proves stands between two parts that are proved | `python3 tools/check_trusted.py` |
| A character that Rust takes for a blank hides a macro | `python3 tools/check_trusted.py` |
| A comment ends for Python where it does not end for Rust, and hides code that nobody proves | `python3 tools/check_trusted.py` |
| Code that nobody proves stands between two attributes in one line | `python3 tools/check_trusted.py` |
| The tests of the definitions drop out | `python3 tools/proofs.py` |
| The theorems cover L2 under C1 only | `python3 tools/report.py` |
| The simulated flash allows a second attempt under C2 | `cargo run --quiet --locked --release --package power-cuts -- explore --quick` |
| The simulated flash allows a second attempt under C1 also after an erase that was cut | `cargo test --quiet --locked --package power-cuts --test flash_rules` |
| The search takes ones that an erase has left that was cut for fresh ones | `cargo test --quiet --locked --release --package power-cuts --test exploration` |
| The search lets no new image come in | `cargo test --quiet --locked --package power-cuts --test broken_layouts` |
| The search does not mind if a boot says that it has swapped although nobody has asked | `cargo test --quiet --locked --package power-cuts --test broken_layouts` |
| The search does not mind if a request is refused | `cargo test --quiet --locked --package power-cuts --test broken_layouts` |
| The search does not mind if the library goes on after a cut | `cargo test --quiet --locked --package power-cuts --test broken_layouts` |
| The driver on the core writes half of each unit | `python3 tools/core.py --sample` |
| The driver on the core reads each unit twice | `python3 tools/core.py --sample` |
| The core goes on after a power cut | `python3 tools/core.py --sample` |
| The core cannot divide | `python3 tools/core.py --sample` |
| A counterexample says something else | `cargo run --quiet --locked --release --package power-cuts -- replay counterexamples/L1_C2_image-lost.txt` |
| The same counterexample in the model | `python3 -m model replay counterexamples/L1_C2_image-lost.txt` |
| The model forgets that an erase can be cut | `python3 -m unittest --quiet model.test_model` |
| The model allows zeros again after an erase that was cut | `python3 -m unittest --quiet model.test_model` |
| In the model the lowest version goes up to a new image that is not kept yet | `python3 -m unittest --quiet model.test_model.UpdatesTest` |
| The model replays a run in which nothing goes wrong | `python3 -m unittest --quiet model.test_model` |
| The model lets no new image come in | `python3 -m unittest --quiet model.test_model` |
| The two searches count one state differently | `python3 tools/report.py` |
| A fault drops out of the list | `python3 tools/report.py` |
| The results say that a planted fault went in another way than expected | `python3 tools/report.py` |
| The page on the proof shows another theorem than the code | `python3 tools/claims.py` |
| The page says that one image is gone when both are | `make page` |
| The page takes garbage that a loose unit has shown for a part of an image | `make page` |
| The figure shows an old number | `python3 tools/figure.py` |
| A sentence stands a second time where it is not true | `python3 tools/claims.py` |
| A sentence stands right below a heading | `python3 tools/claims.py` |
| A sentence stands beside the figure | `python3 tools/claims.py` |
| The address of a link is missing | `python3 tools/claims.py` |
| An empty line cuts a table in two | `python3 tools/claims.py` |
| A number in the README is wrong | `python3 tools/claims.py` |
| On the page a cut always comes right after a step | `cargo test --quiet --locked --manifest-path page/Cargo.toml` |
| The page always shows the flash before the run | `cargo test --quiet --locked --manifest-path page/Cargo.toml` |
| The page shows a unit as steady after a second attempt under C3 | `cargo test --quiet --locked --manifest-path page/Cargo.toml` |
| On the page a copy does not take its version along | `cargo test --quiet --locked --manifest-path page/Cargo.toml` |
| The page does not notice that an image is lost | `cargo test --quiet --locked --manifest-path page/Cargo.toml` |
| The page writes down a cut at another step | `cargo test --quiet --locked --manifest-path page/Cargo.toml` |
| The page promises that L1 holds under C2 | `make page` |
| The page counts a unit that reads differently each time as part of an image | `make page` |
| The page calls an image lost that the scratch sector still holds | `make page` |
| The page does not say that a later boot can start to copy | `make page` |
| A button of the page can be pressed at the wrong time | `make page` |
| The page itself does not start | `make page` |
| The page says that a mark still reads as erased when it can read as anything | `make page` |
