//! The image-effect rack: which post units are in it, their order, which are
//! switched off, and which run inside the feedback loop (experimental).
//!
//! Unit ids are the indices into [`default_post`](crate::default_post):
//! Edges, Shape, Pixelate, Posterize, Geometry, Glow, then Displace, Fold,
//! Dither, Scanlines.

/// Number of post units.
pub const UNITS: usize = 10;

pub const EDGES: u8 = 0;
pub const SHAPE: u8 = 1;
pub const PIXELATE: u8 = 2;
pub const POSTERIZE: u8 = 3;
pub const GEOMETRY: u8 = 4;
pub const GLOW: u8 = 5;
pub const DISPLACE: u8 = 6;
pub const FOLD: u8 = 7;
pub const DITHER: u8 = 8;
pub const SCANLINES: u8 = 9;

/// Units in the default rack: the first six.
pub const DEFAULT_RACK: usize = 6;

/// Stable names, used in presets and saved state.
pub const NAMES: [&str; UNITS] =
    ["edges", "shape", "pixelate", "posterize", "geometry", "glow", "displace", "fold", "dither", "scanlines"];

/// The post chain's rack, order and switches. `Copy` and packable into a `u64`,
/// so it can travel through an atomic and the per-block [`Uniforms`](crate::Uniforms).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChainOrder {
    /// Every unit id once. The first `len` are the rack, in processing order;
    /// the rest are not in the rack and never run.
    pub order: [u8; UNITS],
    /// Number of units in the rack.
    pub len: u8,
    /// Bit `id` set: that unit is switched off (bypassed).
    pub off: u16,
    /// Bit `id` set: that unit runs inside the feedback loop instead of after it.
    pub in_loop: u16,
}

impl Default for ChainOrder {
    fn default() -> Self {
        Self { order: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], len: DEFAULT_RACK as u8, off: 0, in_loop: 0 }
    }
}

impl ChainOrder {
    /// A rack holding `ids`, in that order (unknown and repeated ids are skipped).
    pub fn with_rack(ids: &[u8]) -> Self {
        let mut order = [u8::MAX; UNITS];
        let mut n = 0;
        for &id in ids {
            if (id as usize) < UNITS && !order[..n].contains(&id) {
                order[n] = id;
                n += 1;
            }
        }
        Self { order, len: n as u8, off: 0, in_loop: 0 }.sanitized()
    }

    pub fn name(id: u8) -> &'static str {
        NAMES.get(id as usize).copied().unwrap_or("?")
    }

    pub fn from_name(name: &str) -> Option<u8> {
        NAMES.iter().position(|n| *n == name).map(|i| i as u8)
    }

    pub fn is_off(&self, id: u8) -> bool {
        self.off & (1 << id) != 0
    }

    pub fn is_in_loop(&self, id: u8) -> bool {
        self.in_loop & (1 << id) != 0
    }

    pub fn set_off(&mut self, id: u8, off: bool) {
        set_bit(&mut self.off, id, off);
    }

    pub fn set_in_loop(&mut self, id: u8, in_loop: bool) {
        set_bit(&mut self.in_loop, id, in_loop);
    }

    /// True if any unit in the rack runs inside the loop.
    pub fn uses_loop(&self) -> bool {
        self.iter().any(|id| self.is_in_loop(id))
    }

    /// Bit `id` set for every unit in the rack.
    pub fn rack_mask(&self) -> u16 {
        self.iter().fold(0, |m, id| m | 1 << id)
    }

    pub fn in_rack(&self, id: u8) -> bool {
        self.position(id).is_some()
    }

    /// Position of `id` in the rack.
    pub fn position(&self, id: u8) -> Option<usize> {
        self.order[..self.len as usize].iter().position(|&u| u == id)
    }

    /// Add `id` at the end of the rack. Does nothing if it is already in.
    pub fn add(&mut self, id: u8) {
        if (id as usize) >= UNITS || self.in_rack(id) {
            return;
        }
        let from = self.order.iter().position(|&u| u == id).expect("order is a permutation");
        let to = self.len as usize;
        self.order[to..=from].rotate_right(1);
        self.len += 1;
    }

    /// Take `id` out of the rack, clearing its switches. Its knobs keep their values.
    pub fn remove(&mut self, id: u8) {
        let Some(from) = self.position(id) else { return };
        let last = self.len as usize - 1;
        self.order[from..=last].rotate_left(1);
        self.len -= 1;
        self.set_off(id, false);
        self.set_in_loop(id, false);
    }

    /// Move `id` so that it ends up at rack index `to` (clamped to the rack).
    pub fn move_to(&mut self, id: u8, to: usize) {
        let Some(from) = self.position(id) else { return };
        let to = to.min(self.len as usize - 1);
        if from < to {
            self.order[from..=to].rotate_left(1);
        } else {
            self.order[to..=from].rotate_right(1);
        }
    }

    /// The rack's ids in processing order.
    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        self.order[..self.len as usize].iter().copied()
    }

    /// The ids not in the rack, in id order.
    pub fn absent(&self) -> impl Iterator<Item = u8> + '_ {
        (0..UNITS as u8).filter(|&id| !self.in_rack(id))
    }

    /// Repair a broken permutation: drop duplicates and unknown ids, then append
    /// the missing ones in id order. Unknown bits are cleared and `len` is clamped.
    pub fn sanitized(self) -> Self {
        let mut order = [0u8; UNITS];
        let mut seen = 0u16;
        let mut n = 0;
        let mut len = 0;
        for (i, id) in self.order.into_iter().chain(0..UNITS as u8).enumerate() {
            if (id as usize) < UNITS && seen & (1 << id) == 0 {
                seen |= 1 << id;
                order[n] = id;
                n += 1;
                if i < (self.len as usize).min(UNITS) {
                    len += 1;
                }
            }
        }
        Self { order, len, off: self.off & ALL, in_loop: self.in_loop & ALL }
    }

    /// 4 bits per position, then the rack length (4 bits) and the two 10-bit masks.
    pub fn pack(&self) -> u64 {
        let mut v = 0u64;
        for (i, &id) in self.order.iter().enumerate() {
            v |= (id as u64 & 15) << (4 * i);
        }
        v | (self.len as u64 & 15) << 40 | (self.off as u64) << 44 | (self.in_loop as u64) << 54
    }

    pub fn unpack(v: u64) -> Self {
        let mut order = [0u8; UNITS];
        for (i, o) in order.iter_mut().enumerate() {
            *o = ((v >> (4 * i)) & 15) as u8;
        }
        let c = Self { order, len: ((v >> 40) & 15) as u8, off: ((v >> 44) & ALL as u64) as u16, in_loop: ((v >> 54) & ALL as u64) as u16 };
        if v == 0 {
            Self::default()
        } else {
            c.sanitized()
        }
    }
}

const ALL: u16 = (1 << UNITS) - 1;

fn set_bit(mask: &mut u16, id: u8, on: bool) {
    if (id as usize) < UNITS {
        if on {
            *mask |= 1 << id;
        } else {
            *mask &= !(1 << id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_round_trips() {
        let mut c = ChainOrder::with_rack(&[5, 2, 0, 4, 1, 3, 8]);
        c.set_off(GLOW, true);
        c.set_in_loop(PIXELATE, true);
        assert_eq!(ChainOrder::unpack(c.pack()), c);
        assert_eq!(ChainOrder::unpack(ChainOrder::default().pack()), ChainOrder::default());
        assert_eq!(ChainOrder::unpack(0), ChainOrder::default(), "all zeros is the default");
        let full = ChainOrder::with_rack(&[9, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
        assert_eq!(ChainOrder::unpack(full.pack()), full);
        assert_eq!(ChainOrder::unpack(ChainOrder::with_rack(&[]).pack()).len, 0);
    }

    #[test]
    fn default_is_the_first_six() {
        let c = ChainOrder::default();
        assert_eq!(c.iter().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(c.absent().collect::<Vec<_>>(), vec![6, 7, 8, 9]);
    }

    #[test]
    fn sanitized_repairs_duplicates_and_unknown_ids() {
        let c = ChainOrder { order: [3, 3, 12, 5, 0, 0, 1, 1, 1, 1], len: 4, off: 0xFFFF, in_loop: 0xC001 }.sanitized();
        assert_eq!(c.order, [3, 5, 0, 1, 2, 4, 6, 7, 8, 9]);
        assert_eq!(c.len, 2, "only the valid, distinct ids among the first 4 count");
        assert_eq!(c.off, ALL);
        assert_eq!(c.in_loop, 0x0001);
    }

    #[test]
    fn add_and_remove() {
        let mut c = ChainOrder::default();
        c.add(DITHER);
        assert_eq!(c.iter().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5, 8]);
        c.add(DITHER);
        assert_eq!(c.len, 7, "adding twice does nothing");
        c.set_in_loop(GLOW, true);
        c.set_off(GLOW, true);
        c.remove(GLOW);
        assert_eq!(c.iter().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 8]);
        assert!(!c.is_in_loop(GLOW) && !c.is_off(GLOW));
        assert!(!c.in_rack(GLOW) && c.in_rack(DITHER));
        c.remove(GLOW);
        assert_eq!(c.len, 6);
        assert_eq!(ChainOrder::unpack(c.pack()), c);
    }

    #[test]
    fn move_to_shifts_the_others_within_the_rack() {
        let mut c = ChainOrder::default();
        c.move_to(GLOW, 0);
        assert_eq!(c.iter().collect::<Vec<_>>(), vec![5, 0, 1, 2, 3, 4]);
        c.move_to(GLOW, 9);
        assert_eq!(c.iter().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 5], "clamped to the rack");
        c.move_to(EDGES, 2);
        assert_eq!(c.iter().collect::<Vec<_>>(), vec![1, 2, 0, 3, 4, 5]);
        c.move_to(FOLD, 0);
        assert_eq!(c.len, 6, "units outside the rack don't move in");
    }

    #[test]
    fn names_round_trip() {
        for id in 0..UNITS as u8 {
            assert_eq!(ChainOrder::from_name(ChainOrder::name(id)), Some(id));
        }
        assert_eq!(ChainOrder::from_name("kazoo"), None);
    }
}
