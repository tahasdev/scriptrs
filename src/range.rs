//! Matematiksel (taşmasız) aralık analizi. i128 kullanır, böylece u32*u32 bile taşmaz.
//! Bir işlemin gerçek sonuç aralığı tipin aralığına sığıyorsa daraltma kodu elenir.

use crate::types::Ty;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub lo: i128,
    pub hi: i128,
}

impl Range {
    pub fn point(v: i128) -> Self {
        Range { lo: v, hi: v }
    }

    pub fn of_ty(ty: Ty) -> Option<Self> {
        ty.int_bounds().map(|(lo, hi)| Range { lo, hi })
    }

    pub fn within(self, other: Range) -> bool {
        self.lo >= other.lo && self.hi <= other.hi
    }

    pub fn plus(self, o: Range) -> Range {
        Range {
            lo: self.lo + o.lo,
            hi: self.hi + o.hi,
        }
    }

    pub fn minus(self, o: Range) -> Range {
        Range {
            lo: self.lo - o.hi,
            hi: self.hi - o.lo,
        }
    }

    pub fn times(self, o: Range) -> Range {
        let c = [
            self.lo * o.lo,
            self.lo * o.hi,
            self.hi * o.lo,
            self.hi * o.hi,
        ];
        Range {
            lo: *c.iter().min().unwrap(),
            hi: *c.iter().max().unwrap(),
        }
    }
}
