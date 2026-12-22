//! The price of C2: one erase in every boot.
use crate::model::*;
use vstd::prelude::*;

verus! {

/// What a reader finds in all sectors of a memory.
#[verus::trusted]
pub open spec fn contents<const W: usize>(m: Memory<W>) -> Seq<Seq<[u8; W]>> {
    Seq::new(m.len(), |s: int| content(m[s]))
}

#[verus::trusted]
pub enum FirstOp<const W: usize> {
    Erase { sector: int },
    Program { sector: int, unit: int, data: [u8; W] },
}

/// Under C2, code that decides from the marks alone has to erase a mark sector in every boot,
/// before it programs its first mark.
///
/// If its first operation on the mark sectors is a program step, one power cut can leave the unit
/// started but looking untouched. The next boot sees the same marks and starts with the same
/// operation, which C2 does not allow any more.
#[verus::trusted(spec)]
pub proof fn first_op_has_to_be_an_erase<const W: usize>(
    first_op: spec_fn(Seq<Seq<[u8; W]>>) -> FirstOp<W>,
    before: Memory<W>,
    sector: int,
    unit: int,
    data: [u8; W],
) -> (after: Memory<W>)
    requires
        0 <= sector < before.len(),
        0 <= unit < before[sector].len(),
        first_op(contents(before)) == (FirstOp::Program { sector, unit, data }),
    ensures
        cut_in_program(before, sector, unit, after),
        first_op(contents(after)) == (FirstOp::Program { sector, unit, data }),
        !Contract::OneAttempt.allows(after[sector][unit], data),
{
    let untouched = Unit { data: before[sector][unit].data, started: true };
    let after = before.update(sector, before[sector].update(unit, untouched));
    assert forall|s: int| 0 <= s < before.len() implies content(#[trigger] after[s]) == content(
        before[s],
    ) by {
        assert(content(after[s]) =~= content(before[s]));
    }
    assert(contents(after) =~= contents(before));
    after
}

} // verus!
