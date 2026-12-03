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

/// Power spectrum of `x` under a hann window.
pub fn power_spectrum(x: &[f32]) -> Vec<f32> {
    use realfft::RealFftPlanner;
    let len = x.len();
    let mut w: Vec<f32> =
        x.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos())).collect();
    let f = RealFftPlanner::<f32>::new().plan_fft_forward(len);
    let mut s = f.make_output_vec();
    f.process(&mut w, &mut s).unwrap();
    s.iter().map(|c| c.norm_sqr()).collect()
}

/// Share of `x`'s energy (at `fs`) within 10 cents + 3 Hz of any of `targets`, or the
/// analysis window's main lobe if that is wider.
pub fn share_at(x: &[f32], fs: f32, targets: &[f32]) -> f32 {
    let s = power_spectrum(x);
    let bin = fs / x.len() as f32;
    let total: f32 = s.iter().sum();
    let near: f32 = s
        .iter()
        .enumerate()
        .filter(|(k, _)| targets.iter().any(|t| (*k as f32 * bin - t).abs() <= (3.0 + t * 0.0058).max(2.5 * bin)))
        .map(|(_, v)| v)
        .sum();
    near / total.max(1e-30)
}

/// Where `x` sounds: runs (start, end) in samples whose 5 ms level is within 40 dB of the
/// loudest, in order.
pub fn sounding(x: &[f32]) -> Vec<(usize, usize)> {
    let w = 240;
    let env: Vec<f32> = x.chunks(w).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let peak = env.iter().cloned().fold(0.0, f32::max);
    let mut out = Vec::new();
    let mut start = None;
    for (i, &e) in env.iter().enumerate() {
        match (e > peak * 0.01, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s > 4 {
                    out.push((s * w, i * w));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// The loudest 20 ms (at 48 kHz) of `x`, as an RMS level. Long windows smear a sound's
/// edges, so this compares loudness better than the average.
pub fn loudest(x: &[f32]) -> f32 {
    x.windows(960).step_by(240).map(|w| (w.iter().map(|v| v * v).sum::<f32>() / 960.0).sqrt()).fold(0.0, f32::max)
}
