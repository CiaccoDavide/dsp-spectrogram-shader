//! The order of the post-processing units, which are switched on, and which run
//! inside the feedback loop (experimental).
//!
//! Unit ids are the indices into [`default_post`](crate::default_post):
//! Edges, Shape, Pixelate, Posterize, Geometry, Glow.

/// Number of reorderable post units.
pub const UNITS: usize = 6;

pub const EDGES: u8 = 0;
pub const SHAPE: u8 = 1;
pub const PIXELATE: u8 = 2;
pub const POSTERIZE: u8 = 3;
pub const GEOMETRY: u8 = 4;
pub const GLOW: u8 = 5;

/// Stable names, used in presets and saved state.
pub const NAMES: [&str; UNITS] = ["edges", "shape", "pixelate", "posterize", "geometry", "glow"];

/// The post chain's order and switches. `Copy` and packable into a `u64`, so it
/// can travel through an atomic and the per-block [`Uniforms`](crate::Uniforms).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChainOrder {
    /// Unit ids in processing order: a permutation of `0..UNITS`.
    pub order: [u8; UNITS],
    /// Bit `id` set: that unit is switched off (bypassed).
    pub off: u8,
    /// Bit `id` set: that unit runs inside the feedback loop instead of after it.
    pub in_loop: u8,
}

impl Default for ChainOrder {
    fn default() -> Self {
        Self { order: [0, 1, 2, 3, 4, 5], off: 0, in_loop: 0 }
    }
}

impl ChainOrder {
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

    /// True if any unit runs inside the loop.
    pub fn uses_loop(&self) -> bool {
        self.in_loop & ALL != 0
    }

    /// Position of `id` in the order.
    pub fn position(&self, id: u8) -> Option<usize> {
        self.order.iter().position(|&u| u == id)
    }

    /// Move `id` so that it ends up at index `to` (clamped).
    pub fn move_to(&mut self, id: u8, to: usize) {
        let Some(from) = self.position(id) else { return };
        let to = to.min(UNITS - 1);
        if from < to {
            self.order[from..=to].rotate_left(1);
        } else {
            self.order[to..=from].rotate_right(1);
        }
    }

    /// The ids in processing order.
    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        self.order.iter().copied()
    }

    /// Repair a broken permutation: drop duplicates and unknown ids, then append
    /// the missing ones in their default order. Unknown bits are cleared.
    pub fn sanitized(self) -> Self {
        let mut order = [0u8; UNITS];
        let mut seen = 0u8;
        let mut n = 0;
        for id in self.order.into_iter().chain(0..UNITS as u8) {
            if (id as usize) < UNITS && seen & (1 << id) == 0 {
                seen |= 1 << id;
                order[n] = id;
                n += 1;
            }
        }
        Self { order, off: self.off & ALL, in_loop: self.in_loop & ALL }
    }

    /// 3 bits per position, then the two masks.
    pub fn pack(&self) -> u64 {
        let mut v = 0u64;
        for (i, &id) in self.order.iter().enumerate() {
            v |= (id as u64 & 7) << (3 * i);
        }
        v | (self.off as u64) << 18 | (self.in_loop as u64) << 24
    }

    pub fn unpack(v: u64) -> Self {
        let mut order = [0u8; UNITS];
        for (i, o) in order.iter_mut().enumerate() {
            *o = ((v >> (3 * i)) & 7) as u8;
        }
        Self { order, off: ((v >> 18) & 0x3F) as u8, in_loop: ((v >> 24) & 0x3F) as u8 }.sanitized()
    }
}

const ALL: u8 = (1 << UNITS) - 1;

fn set_bit(mask: &mut u8, id: u8, on: bool) {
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
        let mut c = ChainOrder { order: [5, 2, 0, 4, 1, 3], off: 0, in_loop: 0 };
        c.set_off(GLOW, true);
        c.set_in_loop(PIXELATE, true);
        assert_eq!(ChainOrder::unpack(c.pack()), c);
        assert_eq!(ChainOrder::unpack(ChainOrder::default().pack()), ChainOrder::default());
        assert_eq!(ChainOrder::unpack(0), ChainOrder::default(), "all zeros repairs to the default");
    }

    #[test]
    fn sanitized_repairs_duplicates_and_unknown_ids() {
        let c = ChainOrder { order: [3, 3, 7, 5, 0, 0], off: 0xFF, in_loop: 0xC1 }.sanitized();
        assert_eq!(c.order, [3, 5, 0, 1, 2, 4]);
        assert_eq!(c.off, 0x3F);
        assert_eq!(c.in_loop, 0x01);
    }

    #[test]
    fn move_to_shifts_the_others() {
        let mut c = ChainOrder::default();
        c.move_to(GLOW, 0);
        assert_eq!(c.order, [5, 0, 1, 2, 3, 4]);
        c.move_to(GLOW, 9);
        assert_eq!(c.order, [0, 1, 2, 3, 4, 5]);
        c.move_to(EDGES, 2);
        assert_eq!(c.order, [1, 2, 0, 3, 4, 5]);
    }

    #[test]
    fn names_round_trip() {
        for id in 0..UNITS as u8 {
            assert_eq!(ChainOrder::from_name(ChainOrder::name(id)), Some(id));
        }
        assert_eq!(ChainOrder::from_name("kazoo"), None);
    }
}
