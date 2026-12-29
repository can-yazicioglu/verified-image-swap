"""Trials and the lowest version, used together (section 3, Updates).

The other searches show that a call which is cut has its effect or none. So here
each call is one step, and a cut leaves the device before or after it. A new image
is complete, so it is one step as well, without a cut.
"""

from __future__ import annotations

from collections.abc import Iterator
from typing import NamedTuple

from .floor import HIGHEST
from .layouts import CONFIRMED, ON_TRIAL
from .runs import cuts_in_words
from .trial import Situation, effect

RIGHT = "raise it to the image that is kept"
RAISED_TO_THE_NEW_ONE = "raise it to the image that is about to start"
RAISED_TOO_RARELY = "raise it only if nothing is on trial"
RAISED_TOO_EARLY = "let the new image raise it before it confirms"
NO_LOOK = "start every image"
ORDERS = (RIGHT, RAISED_TO_THE_NEW_ONE, RAISED_TOO_RARELY, RAISED_TOO_EARLY, NO_LOOK)

VERSIONS = range(1, HIGHEST + 1)

NOTHING_MAY_RUN = "nothing_may_run"
AN_OLDER_ONE_RUNS = "an_older_one_runs"


class Device(NamedTuple):
    """What the flash holds, and the highest version among the images that were kept."""

    now: Situation
    versions: tuple[int, int]  # of the images X and Y
    lowest: int = 0
    kept: int = 0

    def in_slots(self) -> tuple[int, int]:
        """The versions of the images in slot A and slot B."""
        return self.versions if self.now.slots() == "XY" else self.versions[::-1]

    def with_new_image(self, version: int) -> Device:
        """A new image in slot B takes over the name of the old one."""
        x, y = self.versions
        versions = (x, version) if self.now.slots() == "XY" else (version, y)
        return self._replace(versions=versions)


class Outcome(NamedTuple):
    """The smallest numbers of cuts until something goes wrong with this order of
    the calls, or None if it cannot."""

    order: str
    nothing_may_run: int | None
    an_older_one_runs: int | None


def power_on(device: Device, order: str) -> Iterator[tuple[bool, Device | str]]:
    """Every way in which one power-on can go: whether the power is cut in a call, and
    then the device that is left, or what goes wrong."""

    def call(name: str, version: int = 0) -> Iterator[tuple[bool, Device | str]]:
        """Both ends of a cut in this call. Without a cut it leads to the second one."""
        nonlocal device
        if name == "raise":
            after = device._replace(lowest=max(device.lowest, version))
        else:
            after = device._replace(now=effect(name, device.now)[1])
        yield True, device
        yield True, after
        device = after

    is_on_trial = effect("boot", device.now)[0] == ON_TRIAL
    yield from call("boot")
    running, other = device.in_slots()
    if order == RAISED_TO_THE_NEW_ONE or not is_on_trial:
        yield from call("raise", running)
    elif order != RAISED_TOO_RARELY:
        yield from call("raise", other)
    if running < device.lowest and order != NO_LOOK:
        # The device restarts. That helps only if another image comes back.
        yield False, device if is_on_trial else NOTHING_MAY_RUN
        return
    if running < device.kept:
        yield False, AN_OLDER_ONE_RUNS
        return
    # The image in slot A runs. If it is on trial, it does nothing or confirms itself.
    if is_on_trial:
        yield False, device
        if order == RAISED_TOO_EARLY:
            yield from call("raise", running)
        assert effect("confirm", device.now)[0] == CONFIRMED
        yield from call("confirm")
    # From here on it is kept. It may write a new image to slot B, and it may ask for a trial.
    device = device._replace(kept=running)
    for written in (device, *map(device.with_new_image, VERSIONS)):
        yield False, written
        device = written
        yield from call("ask")
        yield False, device


def examine(order: str) -> Outcome:
    """Every life with this order of the calls, from any two versions at the start."""
    found: dict[str, int] = {}
    level = [Device(Situation("XY", "idle"), (x, y)) for x in VERSIONS for y in VERSIONS]
    seen = set(level)
    cuts = 0
    while level:
        after_cut = []
        for device in level:  # the list grows while it is being read
            for is_cut, after in power_on(device, order):
                if isinstance(after, str):
                    found.setdefault(after, cuts)
                elif is_cut:
                    after_cut.append(after)
                elif after not in seen:
                    seen.add(after)
                    level.append(after)
        level = [device for device in dict.fromkeys(after_cut) if device not in seen]
        seen.update(level)
        cuts += 1
    return Outcome(order, found.get(NOTHING_MAY_RUN), found.get(AN_OLDER_ONE_RUNS))


def examine_all() -> list[Outcome]:
    return [examine(order) for order in ORDERS]


def in_words(outcome: Outcome) -> str:
    """For example `after 1 cut nothing may run`."""
    kinds = ("nothing may run", outcome.nothing_may_run), ("an older one runs", outcome.an_older_one_runs)
    found = [f"{after(cuts)} {what}" for what, cuts in kinds if cuts is not None]
    return " and ".join(found) or "nothing"


def after(cuts: int) -> str:
    return f"after {cuts_in_words(cuts)}" if cuts else "without a cut"
