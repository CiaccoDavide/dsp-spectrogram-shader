#![allow(dead_code)]

pub struct Noise(u32);
impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-30).log10()
}

/// Estimate RT60 from an impulse response by Schroeder backward integration,
/// fitting the energy decay curve between -5 dB and -35 dB (T30).
pub fn rt60_schroeder(ir: &[f32], sample_rate: f32) -> f32 {
    let mut edc = vec![0.0f64; ir.len()];
    let mut acc = 0.0f64;
    for i in (0..ir.len()).rev() {
        acc += (ir[i] as f64).powi(2);
        edc[i] = acc;
    }
    let total = edc[0];
    let edc_db: Vec<f64> = edc.iter().map(|e| 10.0 * (e / total).max(1e-30).log10()).collect();
    let start = edc_db.iter().position(|&d| d <= -5.0).unwrap();
    let end = edc_db.iter().position(|&d| d <= -35.0).expect("IR too short for T30");
    // least-squares line fit of dB over time
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    let n = (end - start) as f64;
    for i in start..end {
        let x = i as f64 / sample_rate as f64;
        let y = edc_db[i];
        sx += x;
        sy += y;
        sxx += x * x;
        sxy += x * y;
    }
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    (-60.0 / slope) as f32
}
