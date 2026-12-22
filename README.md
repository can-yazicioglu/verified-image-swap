# verified-image-swap

**What must flash promise before a firmware swap can survive every power cut?**

A microcontroller can update its firmware by exchanging two images in flash, sector by sector. The
power can fail at any moment, also while the device recovers from an earlier failure. It is known how
to log the progress and go on from there. The open part sits one level lower. What does a half-finished
erase or program step leave behind, and what does a proof have to assume about it?

The answer will be a table of flash contracts against ways to store the progress marks. Each cell is
either a proof in [Verus](https://github.com/verus-lang/verus) about the Rust code that is compiled
and run, or a counterexample that can be replayed.
