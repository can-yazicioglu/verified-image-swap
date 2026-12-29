//! The exchange as a list of copies, and why no copy destroys anything that is still needed.
//!
//! Each step copies one sector. For sector `i` of the images there are three of them:
//! slot A to scratch, slot B to slot A, scratch to slot B. The proofs follow the two images
//! instead of the sectors: after `k` steps every part of an image has a *home*, the sector that
//! holds it now. A step copies one home to a sector that is nobody's home, and then moves the home.
use crate::prelude::*;

verus! {

/// Where the two images and the scratch sector are.
#[cfg_attr(verus_only, verus::trusted)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slots {
    /// First sector of slot A.
    pub a: u32,
    /// First sector of slot B.
    pub b: u32,
    /// The scratch sector.
    pub scratch: u32,
    /// Number of sectors of each image.
    pub len: u32,
}

/// No unit of this sector was cut.
pub open spec fn whole<const W: usize>(sector: Sector<W>) -> bool {
    forall|u: int|
        0 <= u < sector.len() ==> !((#[trigger] sector[u]).past is CutInProgram) && !(
        sector[u].past is CutInErase)
}

impl Slots {
    pub open spec fn steps(self) -> int {
        3 * self.len
    }

    /// The sector that step `k` reads.
    pub open spec fn source(self, k: int) -> int {
        if k % 3 == 0 {
            self.a + k / 3
        } else if k % 3 == 1 {
            self.b + k / 3
        } else {
            self.scratch as int
        }
    }

    /// The sector that step `k` writes.
    pub open spec fn target(self, k: int) -> int {
        if k % 3 == 0 {
            self.scratch as int
        } else if k % 3 == 1 {
            self.a + k / 3
        } else {
            self.b + k / 3
        }
    }

    /// Where part `i` of the image from slot A is after `k` steps.
    pub open spec fn home_a(self, k: int, i: int) -> int {
        if i < k / 3 {
            self.b + i
        } else if i == k / 3 && k % 3 != 0 {
            self.scratch as int
        } else {
            self.a + i
        }
    }

    /// Where part `i` of the image from slot B is after `k` steps.
    pub open spec fn home_b(self, k: int, i: int) -> int {
        if i < k / 3 || (i == k / 3 && k % 3 == 2) {
            self.a + i
        } else {
            self.b + i
        }
    }

    /// The image that was in slot A at the start, put together after `k` steps.
    pub open spec fn image_a<const W: usize>(self, m: Memory<W>, k: int) -> Seq<Seq<[u8; W]>> {
        Seq::new(self.len as nat, |i: int| content(m[self.home_a(k, i)]))
    }

    /// The image that was in slot B at the start, put together after `k` steps.
    pub open spec fn image_b<const W: usize>(self, m: Memory<W>, k: int) -> Seq<Seq<[u8; W]>> {
        Seq::new(self.len as nat, |i: int| content(m[self.home_b(k, i)]))
    }

    /// After `k` steps no part of an image is in a sector with a unit that was cut.
    pub open spec fn homes_are_whole<const W: usize>(self, m: Memory<W>, k: int) -> bool {
        forall|i: int|
            #![trigger self.home_a(k, i)]
            #![trigger self.home_b(k, i)]
            0 <= i < self.len ==> whole(m[self.home_a(k, i)]) && whole(m[self.home_b(k, i)])
    }

    pub open spec fn owns(self, s: int) -> bool {
        ||| self.a <= s < self.a + self.len
        ||| self.b <= s < self.b + self.len
        ||| s == self.scratch
    }

    pub open spec fn apart(self) -> bool {
        &&& self.a + self.len <= u32::MAX
        &&& self.b + self.len <= u32::MAX
        &&& self.a + self.len <= self.b || self.b + self.len <= self.a
        &&& !(self.a <= self.scratch < self.a + self.len)
        &&& !(self.b <= self.scratch < self.b + self.len)
    }

    /// The slots and the scratch sector exist and do not overlap.
    pub open spec fn fit(self, sectors: int) -> bool {
        &&& self.len >= 1
        &&& self.steps() <= u32::MAX
        &&& self.apart()
        &&& forall|s: int| #[trigger] self.owns(s) ==> 0 <= s < sectors
    }

    pub(crate) fn fit_in(self, sectors: u32) -> (r: bool)
        ensures
            r == self.fit(sectors as int),
    {
        let (a, b, len) = (self.a, self.b, self.len);
        proof {
            assert(len >= 1 ==> self.owns(a + len - 1) && self.owns(b + len - 1));
            assert(self.owns(self.scratch as int));
        }
        // The first line rules out an overflow in the ones below.
        1 <= len && len <= u32::MAX / 3 && len <= sectors && a <= sectors - len && b <= sectors
            - len && self.scratch < sectors && (a + len <= b || b + len <= a) && !(a <= self.scratch
            && self.scratch < a + len) && !(b <= self.scratch && self.scratch < b + len)
    }

    /// Source and target of step `k`.
    pub(crate) fn step(self, k: u32) -> (r: (u32, u32))
        requires
            self.apart(),
            k < self.steps(),
        ensures
            r.0 == self.source(k as int),
            r.1 == self.target(k as int),
    {
        let (a, b) = (self.a + k / 3, self.b + k / 3);
        match k % 3 {
            0 => (a, self.scratch),
            1 => (b, a),
            _ => (self.scratch, b),
        }
    }

    /// The images are the same after any change that spares their homes.
    pub proof fn homes_are_enough<const W: usize>(self, before: Memory<W>, after: Memory<W>, k: int)
        requires
            0 <= k <= self.steps(),
            forall|s: int| #[trigger]
                self.owns(s) && !(k < self.steps() && s == self.target(k)) ==> after[s]
                    == before[s],
            self.apart(),
        ensures
            self.image_a(after, k) == self.image_a(before, k),
            self.image_b(after, k) == self.image_b(before, k),
            self.homes_are_whole(after, k) == self.homes_are_whole(before, k),
    {
        assert forall|i: int| 0 <= i < self.len implies #[trigger] after[self.home_a(k, i)]
            == before[self.home_a(k, i)] by {
            assert(self.owns(self.home_a(k, i)));
        }
        assert forall|i: int| 0 <= i < self.len implies #[trigger] after[self.home_b(k, i)]
            == before[self.home_b(k, i)] by {
            assert(self.owns(self.home_b(k, i)));
        }
        assert(self.image_a(after, k) =~= self.image_a(before, k));
        assert(self.image_b(after, k) =~= self.image_b(before, k));
    }

    /// Step `k` reads a home.
    pub proof fn a_step_reads_a_home<const W: usize>(self, m: Memory<W>, k: int)
        requires
            0 <= k < self.steps(),
        ensures
            self.homes_are_whole(m, k) ==> whole(m[self.source(k)]),
    {
        if self.homes_are_whole(m, k) {
            assert(whole(m[self.home_a(k, k / 3)]) && whole(m[self.home_b(k, k / 3)]));
        }
    }

    /// Once the copy is complete, the home can move from the source to the target.
    pub proof fn homes_move<const W: usize>(self, m: Memory<W>, k: int)
        requires
            0 <= k < self.steps(),
            self.apart(),
            content(m[self.target(k)]) == content(m[self.source(k)]),
        ensures
            self.image_a(m, k + 1) == self.image_a(m, k),
            self.image_b(m, k + 1) == self.image_b(m, k),
            whole(m[self.target(k)]) && self.homes_are_whole(m, k) ==> self.homes_are_whole(
                m,
                k + 1,
            ),
    {
        assert forall|i: int| 0 <= i < self.len implies content(m[#[trigger] self.home_a(k + 1, i)])
            == content(m[self.home_a(k, i)]) by {
            if self.home_a(k, i) != self.home_a(k + 1, i) {
                assert(self.home_a(k, i) == self.source(k));
                assert(self.home_a(k + 1, i) == self.target(k));
            }
        }
        assert forall|i: int| 0 <= i < self.len implies content(m[#[trigger] self.home_b(k + 1, i)])
            == content(m[self.home_b(k, i)]) by {
            if self.home_b(k, i) != self.home_b(k + 1, i) {
                assert(self.home_b(k, i) == self.source(k));
                assert(self.home_b(k + 1, i) == self.target(k));
            }
        }
        assert(self.image_a(m, k + 1) =~= self.image_a(m, k));
        assert(self.image_b(m, k + 1) =~= self.image_b(m, k));
    }

    /// Before the first step each image is in its own slot, after the last one in the other.
    pub proof fn first_and_last<const W: usize>(self, m: Memory<W>)
        ensures
            self.image_a(m, 0) == image(m, self.a, self.len),
            self.image_b(m, 0) == image(m, self.b, self.len),
            self.image_a(m, self.steps()) == image(m, self.b, self.len),
            self.image_b(m, self.steps()) == image(m, self.a, self.len),
            self.homes_are_whole(m, self.steps()) == self.homes_are_whole(m, 0),
    {
        assert(self.image_a(m, 0) =~= image(m, self.a, self.len));
        assert(self.image_b(m, 0) =~= image(m, self.b, self.len));
        assert(self.image_a(m, self.steps()) =~= image(m, self.b, self.len));
        assert(self.image_b(m, self.steps()) =~= image(m, self.a, self.len));
        let n = self.steps();
        if self.homes_are_whole(m, 0) {
            assert forall|i: int|
                #![trigger self.home_a(n, i)]
                #![trigger self.home_b(n, i)]
                0 <= i < self.len implies whole(m[self.home_a(n, i)]) && whole(
                m[self.home_b(n, i)],
            ) by {
                assert(whole(m[self.home_a(0, i)]) && whole(m[self.home_b(0, i)]));
            }
        }
        if self.homes_are_whole(m, n) {
            assert forall|i: int|
                #![trigger self.home_a(0, i)]
                #![trigger self.home_b(0, i)]
                0 <= i < self.len implies whole(m[self.home_a(0, i)]) && whole(
                m[self.home_b(0, i)],
            ) by {
                assert(whole(m[self.home_a(n, i)]) && whole(m[self.home_b(n, i)]));
            }
        }
    }
}

} // verus!
