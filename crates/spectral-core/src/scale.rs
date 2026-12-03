//! Musical scales for the spiders: snap pitch offsets to scale degrees, and find
//! the nearest scale note to a frequency. Equal temperament, A4 = 440 Hz.

/// Scale names, in parameter order.
pub const NAMES: [&str; 12] = [
    "Chromatic",
    "Major",
    "Minor",
    "Harmonic minor",
    "Dorian",
    "Phrygian",
    "Lydian",
    "Mixolydian",
    "Major pent.",
    "Minor pent.",
    "Blues",
    "Whole tone",
];

/// Root note names, C = 0.
pub const ROOTS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// The semitones of each scale above its root.
const STEPS: [&[u8]; 12] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 3, 5, 7, 8, 11],
    &[0, 2, 3, 5, 7, 9, 10],
    &[0, 1, 3, 5, 7, 8, 10],
    &[0, 2, 4, 6, 7, 9, 11],
    &[0, 2, 4, 5, 7, 9, 10],
    &[0, 2, 4, 7, 9],
    &[0, 3, 5, 7, 10],
    &[0, 3, 5, 6, 7, 10],
    &[0, 2, 4, 6, 8, 10],
];

/// [`STEPS`] as bit masks (bit `n` = semitone `n` above the root).
const MASKS: [u16; 12] = {
    let mut m = [0u16; 12];
    let mut i = 0;
    while i < 12 {
        let mut j = 0;
        while j < STEPS[i].len() {
            m[i] |= 1 << STEPS[i][j];
            j += 1;
        }
        i += 1;
    }
    m
};

/// A key: a root (0 = C) and a scale (index into [`NAMES`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub root: u8,
    pub scale: u8,
}

impl Key {
    /// Out-of-range values are clamped.
    pub fn new(root: f32, scale: f32) -> Self {
        Self { root: (root.round().max(0.0) as u8).min(11), scale: (scale.round().max(0.0) as u8).min(11) }
    }

    /// Whether semitone `n` above the root is in the scale.
    #[inline]
    fn has_degree(self, n: i32) -> bool {
        MASKS[self.scale.min(11) as usize] >> n.rem_euclid(12) & 1 != 0
    }

    /// The nearest interval of the scale, counted from the root, to `st`
    /// semitones. Ties go toward zero.
    pub fn snap_interval(self, st: f32) -> f32 {
        let n = st.round() as i32;
        for d in 0..=12 {
            let toward = if n >= 0 { n - d } else { n + d };
            let away = if n >= 0 { n + d } else { n - d };
            if self.has_degree(toward) {
                return toward as f32;
            }
            if self.has_degree(away) {
                return away as f32;
            }
        }
        st
    }

    /// The nearest scale note to `midi` (a fractional MIDI note number).
    pub fn nearest_note(self, midi: f32) -> f32 {
        let n = midi.round() as i32;
        let root = self.root as i32;
        // every scale has a note within 2 semitones; look outward, nearer side first
        let up = midi >= n as f32;
        for d in 0..=6 {
            let (a, b) = if up { (n + d, n - d) } else { (n - d, n + d) };
            if self.has_degree(a - root) {
                return a as f32;
            }
            if self.has_degree(b - root) {
                return b as f32;
            }
        }
        midi
    }
}

/// Frequency to fractional MIDI note number.
pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Fractional MIDI note number to frequency.
pub fn midi_to_hz(midi: f32) -> f32 {
    440.0 * ((midi - 69.0) / 12.0).exp2()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scale_starts_on_the_root_and_climbs() {
        for (i, s) in STEPS.iter().enumerate() {
            assert_eq!(s[0], 0, "{}", NAMES[i]);
            assert!(s.windows(2).all(|w| w[0] < w[1] && w[1] < 12), "{}", NAMES[i]);
            let k = Key { root: 0, scale: i as u8 };
            // scale intervals are their own snap, in every octave and both directions
            for &d in s.iter() {
                for o in [-24, -12, 0, 12] {
                    assert_eq!(k.snap_interval((d as i32 + o) as f32), (d as i32 + o) as f32, "{} {d}{o:+}", NAMES[i]);
                }
            }
        }
    }

    #[test]
    fn snapping_offsets_in_c_major() {
        let k = Key { root: 0, scale: 1 };
        assert_eq!([5.0, 10.0, 15.0].map(|s| k.snap_interval(s)), [5.0, 9.0, 14.0], "ties go toward zero");
        assert_eq!(k.snap_interval(-2.0), -1.0, "down a B♭ is not in C major; B is");
        assert_eq!(k.snap_interval(-6.0), -5.0, "ties go toward zero");
        let chromatic = Key { root: 0, scale: 0 };
        assert_eq!(chromatic.snap_interval(7.3), 7.0);
    }

    #[test]
    fn nearest_notes_follow_the_root() {
        let c_major = Key { root: 0, scale: 1 };
        // 1030 Hz is between B5 (987.8) and C6 (1046.5): C6 is nearer
        let n = c_major.nearest_note(hz_to_midi(1030.0));
        assert_eq!(n, 84.0);
        assert!((midi_to_hz(n) - 1046.5).abs() < 0.1);
        // F♯ is not in C major; it is in G major
        assert_ne!(c_major.nearest_note(66.0), 66.0);
        assert_eq!(Key { root: 7, scale: 1 }.nearest_note(66.0), 66.0);
        assert_eq!(Key::new(3.4, 99.0), Key { root: 3, scale: 11 });
    }
}
