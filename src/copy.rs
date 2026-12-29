//! The copy of one sector.
use crate::flash::Flash;
use crate::prelude::*;

verus! {

/// Copies a sector unit by unit. Whatever happens, no sector but `target` changes.
///
/// Every program step goes to a unit that this very run has erased. So the copy needs no more from
/// the flash than one program step after each erase.
pub fn copy_sector<const W: usize, F: Flash<W>>(
    flash: &mut F,
    source: u32,
    target: u32,
    units: u32,
) -> (r: Result<(), F::Error>)
    requires
        old(flash).run().on,
        source != target,
        source < old(flash)@.len(),
        target < old(flash)@.len(),
        old(flash)@[source as int].len() == units,
        old(flash)@[target as int].len() == units,
    ensures
        final(flash).run().after(old(flash).run(), r is Ok),
        final(flash).run().erases <= old(flash).run().erases + 1,
        only_sector_changed(old(flash)@, final(flash)@, target as int),
        r is Ok ==> content(final(flash)@[target as int]) == content(old(flash)@[source as int]),
        r is Ok ==> crate::slots::whole(final(flash)@[target as int]),
{
    flash.erase(target)?;
    let mut u = 0;
    while u < units
        invariant
            u <= units,
            source != target,
            source < old(flash)@.len(),
            target < old(flash)@.len(),
            old(flash)@[source as int].len() == units,
            old(flash)@[target as int].len() == units,
            flash.run().after(old(flash).run(), true),
            flash.run().erases <= old(flash).run().erases + 1,
            only_sector_changed(old(flash)@, flash@, target as int),
            forall|v: int|
                0 <= v < u ==> (#[trigger] flash@[target as int][v]).data == old(
                    flash,
                )@[source as int][v].data,
            forall|v: int| u <= v < units ==> (#[trigger] flash@[target as int][v]).past is Erased,
            forall|v: int| 0 <= v < u ==> (#[trigger] flash@[target as int][v]).past is Programmed,
        decreases units - u,
    {
        let data = flash.read(source, u)?;
        flash.program(target, u, &data)?;
        u += 1;
    }
    proof {
        assert(content(flash@[target as int]) =~= content(old(flash)@[source as int]));
    }
    Ok(())
}

} // verus!
