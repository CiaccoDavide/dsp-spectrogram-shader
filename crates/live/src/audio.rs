//! Audio I/O on cpal, with separate input and output devices allowed.
//!
//! The input and output devices run on independent clocks, and Bluetooth delivers
//! audio in bursts. So the input callback writes into a large ring buffer, and the
//! output callback reads from it through an *elastic* buffer:
//!
//! * it first waits until about `target` samples have accumulated (priming);
//! * on an underrun it outputs what it has, pads with silence and primes again,
//!   which counts as a glitch;
//! * if the fill level grows too large (the input clock runs fast), it skips
//!   ahead back to the target, which counts as a drift skip.
//!
//! Neither callback ever blocks or spins.

use crate::shared::Shared;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};
use spectromorph::{Column, Engine};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Instant;

/// Largest block processed in one go. Bigger callbacks are split up.
const MAX_BLOCK: usize = 4096;
/// Smallest margin kept on top of one callback, so a slightly late input burst doesn't underrun.
const SAFETY_FRAMES: usize = 64;
/// Range of the Buffer slider, in ms.
pub const BUFFER_MS: (f32, f32) = (2.0, 200.0);

/// Samples the elastic buffer aims to hold: the requested time, but never less
/// than one output callback plus a small margin.
pub fn buffer_target(buffer_ms: f32, sample_rate: u32, callback_frames: usize) -> usize {
    let wanted = (buffer_ms.clamp(BUFFER_MS.0, BUFFER_MS.1) * 0.001 * sample_rate as f32).round() as usize;
    wanted.max(callback_frames + SAFETY_FRAMES)
}

#[derive(Clone)]
pub struct Options {
    pub input: Option<String>,
    pub output: Option<String>,
    /// A second output that plays the same sound, to hear yourself while the main
    /// output feeds a call. `None`: off.
    pub monitor: Option<String>,
    pub sample_rate: Option<u32>,
    pub period: Option<u32>,
    /// Device channels feeding the effect's left and right (0-based). `None`: 1+2, or 1 on a mono device.
    pub channels: Option<(usize, usize)>,
}

/// The channel choices for a device with `count` input channels: pairs first
/// (1+2, 3+4, …), then single channels, which feed both sides.
pub fn channel_choices(count: usize) -> Vec<(usize, usize)> {
    let pairs = (0..count / 2).map(|i| (2 * i, 2 * i + 1));
    pairs.chain((0..count).map(|i| (i, i))).collect()
}

/// "1+2" for a pair, "3" for a single channel.
pub fn channel_label(c: (usize, usize)) -> String {
    if c.0 == c.1 {
        format!("{}", c.0 + 1)
    } else {
        format!("{}+{}", c.0 + 1, c.1 + 1)
    }
}

pub struct Running {
    _input: Stream,
    _output: Stream,
    _monitor: Option<Stream>,
    pub input_name: String,
    pub output_name: String,
    pub monitor_name: Option<String>,
    pub sample_rate: u32,
    /// How many input channels the device has, and which ones are in use.
    pub input_channel_count: usize,
    pub channels: (usize, usize),
}

pub fn input_names() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices().map(|d| d.filter_map(|d| d.name().ok()).collect()).unwrap_or_default()
}

pub fn output_names() -> Vec<String> {
    let host = cpal::default_host();
    host.output_devices().map(|d| d.filter_map(|d| d.name().ok()).collect()).unwrap_or_default()
}

/// Pick a sample rate both devices support. An explicit request must be supported
/// as given. Otherwise try the input's current rate (so an audio interface is never
/// asked to switch: some time out doing it), then the output's, then 48k, 44.1k and 96k.
/// Ranges are inclusive (min, max) pairs.
pub fn choose_rate(
    requested: Option<u32>,
    in_current: Option<u32>,
    out_default: u32,
    out_ranges: &[(u32, u32)],
    in_ranges: &[(u32, u32)],
) -> Option<u32> {
    let ok = |r: u32, ranges: &[(u32, u32)]| ranges.iter().any(|&(lo, hi)| lo <= r && r <= hi);
    let candidates: Vec<u32> = match requested {
        Some(r) => vec![r],
        None => in_current.into_iter().chain([out_default, 48_000, 44_100, 96_000]).collect(),
    };
    candidates.into_iter().find(|&r| ok(r, out_ranges) && ok(r, in_ranges))
}

/// The rates both lists have in common (inclusive pairs).
pub fn intersect_ranges(a: &[(u32, u32)], b: &[(u32, u32)]) -> Vec<(u32, u32)> {
    a.iter()
        .flat_map(|&(alo, ahi)| b.iter().map(move |&(blo, bhi)| (alo.max(blo), ahi.min(bhi))))
        .filter(|&(lo, hi)| lo <= hi)
        .collect()
}

/// Add advice to a device error caused by a sample rate switch.
fn rate_hint(msg: String, err: &str) -> String {
    if err.contains("sample rate") {
        format!("{msg}. Set both devices to the same sample rate in Audio MIDI Setup, or use the interface as the output too.")
    } else {
        msg
    }
}

pub fn list_devices() -> String {
    let host = cpal::default_host();
    let mut s = String::from("Input devices:\n");
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            s += &format!("  {}\n", d.name().unwrap_or_default());
        }
    }
    s += "Output devices:\n";
    if let Ok(devs) = host.output_devices() {
        for d in devs {
            s += &format!("  {}\n", d.name().unwrap_or_default());
        }
    }
    s
}

fn find(devices: impl Iterator<Item = Device>, name: &str) -> Option<Device> {
    let devices: Vec<Device> = devices.collect();
    let lower = name.to_lowercase();
    devices
        .iter()
        .find(|d| d.name().map(|n| n == name).unwrap_or(false))
        .or_else(|| devices.iter().find(|d| d.name().map(|n| n.to_lowercase().contains(&lower)).unwrap_or(false)))
        .cloned()
}

pub fn start(opts: &Options, shared: Arc<Shared>, columns: rtrb::Producer<Column>) -> Result<Running, String> {
    let host = cpal::default_host();
    let in_dev = match &opts.input {
        Some(n) => find(host.input_devices().map_err(|e| e.to_string())?, n)
            .ok_or_else(|| format!("No input device matching '{n}'.\n\n{}", list_devices()))?,
        None => host.default_input_device().ok_or("No default input device")?,
    };
    let out_dev = match &opts.output {
        Some(n) => find(host.output_devices().map_err(|e| e.to_string())?, n)
            .ok_or_else(|| format!("No output device matching '{n}'.\n\n{}", list_devices()))?,
        None => host.default_output_device().ok_or("No default output device")?,
    };
    let mon_dev = match &opts.monitor {
        Some(n) => Some(
            find(host.output_devices().map_err(|e| e.to_string())?, n)
                .ok_or_else(|| format!("No monitor device matching '{n}'.\n\n{}", list_devices()))?,
        ),
        None => None,
    };
    let in_name = in_dev.name().unwrap_or_default();
    let out_name = out_dev.name().unwrap_or_default();
    let mon_name = mon_dev.as_ref().map(|d| d.name().unwrap_or_default());

    let out_default = out_dev.default_output_config().map_err(|e| format!("{out_name}: {e}"))?;
    let out_channels = out_default.channels();
    let in_configs: Vec<_> = in_dev
        .supported_input_configs()
        .map_err(|e| format!("{in_name}: {e}"))?
        .filter(|r| r.sample_format() == SampleFormat::F32)
        .collect();
    let mut out_ranges: Vec<(u32, u32)> = out_dev
        .supported_output_configs()
        .map_err(|e| format!("{out_name}: {e}"))?
        .filter(|r| r.sample_format() == SampleFormat::F32)
        .map(|r| (r.min_sample_rate().0, r.max_sample_rate().0))
        .collect();
    // the monitor shares the clock rate, so the rate must suit it too
    let mon_default = match (&mon_dev, &mon_name) {
        (Some(d), Some(n)) => {
            let ranges: Vec<(u32, u32)> = d
                .supported_output_configs()
                .map_err(|e| format!("{n}: {e}"))?
                .filter(|r| r.sample_format() == SampleFormat::F32)
                .map(|r| (r.min_sample_rate().0, r.max_sample_rate().0))
                .collect();
            out_ranges = intersect_ranges(&out_ranges, &ranges);
            Some(d.default_output_config().map_err(|e| format!("{n}: {e}"))?)
        }
        _ => None,
    };
    let in_ranges: Vec<(u32, u32)> =
        in_configs.iter().map(|r| (r.min_sample_rate().0, r.max_sample_rate().0)).collect();
    let in_current = in_dev.default_input_config().ok().map(|c| c.sample_rate().0);
    let sample_rate = choose_rate(opts.sample_rate, in_current, out_default.sample_rate().0, &out_ranges, &in_ranges)
        .ok_or_else(|| match opts.sample_rate {
            Some(r) => format!("'{in_name}' and '{out_name}' can't both run at {r} Hz."),
            None => match &mon_name {
                Some(m) => format!("'{in_name}', '{out_name}' and '{m}' have no sample rate in common."),
                None => format!("'{in_name}' and '{out_name}' have no sample rate in common."),
            },
        })?;
    let in_channels = in_configs
        .iter()
        .find(|r| r.min_sample_rate().0 <= sample_rate && sample_rate <= r.max_sample_rate().0)
        .map(|r| r.channels())
        .unwrap_or(1);

    let buffer_size = match opts.period {
        Some(p) => cpal::BufferSize::Fixed(p),
        None => cpal::BufferSize::Default,
    };
    let in_cfg = StreamConfig { channels: in_channels, sample_rate: cpal::SampleRate(sample_rate), buffer_size };
    let out_cfg = StreamConfig { channels: out_channels, sample_rate: cpal::SampleRate(sample_rate), buffer_size };

    let in_ch = in_channels as usize;
    let default_pick = if in_ch >= 2 { (0, 1) } else { (0, 0) };
    let pick = opts.channels.filter(|&(l, r)| l < in_ch && r < in_ch).unwrap_or(default_pick);

    // a device switching its sample rate can time out and be ready a moment later: try twice
    let mut attempt = 0;
    let (input, mut cons) = loop {
        // one second of interleaved L/R pairs: plenty of room for Bluetooth bursts
        let (mut prod, cons) = rtrb::RingBuffer::<f32>::new(2 * sample_rate as usize);
        let sh_in = shared.clone();
        let built = in_dev.build_input_stream(
            &in_cfg,
            move |data: &[f32], info: &cpal::InputCallbackInfo| {
                let t = info.timestamp();
                if let Some(d) = t.callback.duration_since(&t.capture) {
                    sh_in.input_latency_ms.set(d.as_secs_f32() * 1000.0);
                }
                for frame in data.chunks(in_ch) {
                    if prod.slots() < 2 {
                        sh_in.input_overflows.fetch_add(1, Relaxed);
                        break;
                    }
                    let _ = prod.push(frame[pick.0]);
                    let _ = prod.push(frame[pick.1]);
                }
            },
            |e| eprintln!("input stream error: {e}"),
            None,
        );
        match built {
            Ok(s) => break (s, cons),
            Err(e) if attempt == 0 && e.to_string().contains("sample rate") => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            Err(e) => return Err(rate_hint(format!("Could not open input '{in_name}' at {sample_rate} Hz: {e}"), &e.to_string())),
        }
    };

    // the processed sound, copied to the monitor as L/R pairs: one second of room
    let (mut mon_prod, mut mon_cons) = rtrb::RingBuffer::<f32>::new(2 * sample_rate as usize);
    let monitor_on = mon_dev.is_some();
    let mut engine = Engine::new(2, sample_rate as f32, MAX_BLOCK, Some(columns), shared.triggers.clone());
    let mut left = vec![0.0f32; MAX_BLOCK];
    let mut right = vec![0.0f32; MAX_BLOCK];
    let mut primed = false;
    let sh_out = shared.clone();
    let out_ch = out_channels as usize;
    let output = out_dev
        .build_output_stream(
            &out_cfg,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let started = Instant::now();
                let t = info.timestamp();
                if let Some(d) = t.playback.duration_since(&t.callback) {
                    sh_out.output_latency_ms.set(d.as_secs_f32() * 1000.0);
                }
                let frames_total = data.len() / out_ch;
                sh_out.callback_frames.store(frames_total, Relaxed);
                // read every callback, so the Buffer slider acts straight away
                let target = buffer_target(sh_out.buffer_ms.get(), sample_rate, frames_total);
                sh_out.target_samples.store(target, Relaxed);
                let settings = sh_out.settings();
                let ui_open = sh_out.ui_open.load(Relaxed);

                for out_chunk in data.chunks_mut(MAX_BLOCK * out_ch) {
                    let n = out_chunk.len() / out_ch;
                    // the ring holds L/R pairs; count in frames
                    let avail = cons.slots() / 2;
                    if !primed && avail >= target + n {
                        primed = true;
                    }
                    let mut got = 0;
                    if primed {
                        if avail < n {
                            primed = false;
                            sh_out.underruns.fetch_add(1, Relaxed);
                        } else if avail > 2 * target + n {
                            // the input runs faster than the output: skip back to the target
                            let skip = avail - target - n;
                            if let Ok(c) = cons.read_chunk(2 * skip) {
                                c.commit_all();
                            }
                            sh_out.drift_skips.fetch_add(1, Relaxed);
                        }
                        let take = n.min(cons.slots() / 2);
                        if let Ok(c) = cons.read_chunk(2 * take) {
                            let (a, b) = c.as_slices();
                            for (k, &v) in a.iter().chain(b).enumerate() {
                                if k % 2 == 0 {
                                    left[k / 2] = v;
                                } else {
                                    right[k / 2] = v;
                                }
                            }
                            c.commit_all();
                            got = take;
                        }
                    }
                    left[got..n].fill(0.0);
                    right[got..n].fill(0.0);
                    {
                        let mut chans: [&mut [f32]; 2] = [&mut left[..n], &mut right[..n]];
                        engine.process(&mut chans, &settings, ui_open);
                    }
                    for (i, frame) in out_chunk.chunks_mut(out_ch).enumerate() {
                        match out_ch {
                            1 => frame[0] = 0.5 * (left[i] + right[i]),
                            _ => {
                                frame[0] = left[i];
                                frame[1] = right[i];
                                frame[2..].fill(0.0);
                            }
                        }
                    }
                    if monitor_on {
                        for i in 0..n {
                            if mon_prod.slots() < 2 {
                                break;
                            }
                            let _ = mon_prod.push(left[i]);
                            let _ = mon_prod.push(right[i]);
                        }
                    }
                }
                sh_out.fill_samples.store(cons.slots() / 2, Relaxed);
                let budget = frames_total as f32 / sample_rate as f32;
                sh_out.dsp_load.set(started.elapsed().as_secs_f32() / budget);
            },
            |e| eprintln!("output stream error: {e}"),
            None,
        )
        .map_err(|e| rate_hint(format!("Could not open output '{out_name}' at {sample_rate} Hz: {e}"), &e.to_string()))?;

    let monitor = match (&mon_dev, &mon_name, mon_default) {
        (Some(dev), Some(name), Some(default)) => {
            let ch = default.channels() as usize;
            let cfg = StreamConfig { channels: default.channels(), sample_rate: cpal::SampleRate(sample_rate), buffer_size };
            let sh = shared.clone();
            let mut primed = false;
            let stream = dev
                .build_output_stream(
                    &cfg,
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        let frames = data.len() / ch;
                        let target = buffer_target(sh.buffer_ms.get(), sample_rate, frames);
                        let mut avail = mon_cons.slots() / 2;
                        if !primed && avail >= target + frames {
                            primed = true;
                        }
                        if primed && avail < frames {
                            primed = false;
                        }
                        if primed && avail > 2 * target + frames {
                            // the main output runs faster than the monitor: skip back to the target
                            if let Ok(c) = mon_cons.read_chunk(2 * (avail - target - frames)) {
                                c.commit_all();
                            }
                            avail = mon_cons.slots() / 2;
                        }
                        let take = if primed { frames.min(avail) } else { 0 };
                        let mut written = 0;
                        if take > 0 {
                            if let Ok(c) = mon_cons.read_chunk(2 * take) {
                                let (a, b) = c.as_slices();
                                let mut samples = a.iter().chain(b);
                                let mut k = 0;
                                while let (Some(&l), Some(&r)) = (samples.next(), samples.next()) {
                                    let frame = &mut data[k * ch..(k + 1) * ch];
                                    match ch {
                                        1 => frame[0] = 0.5 * (l + r),
                                        _ => {
                                            frame[0] = l;
                                            frame[1] = r;
                                            frame[2..].fill(0.0);
                                        }
                                    }
                                    k += 1;
                                }
                                c.commit_all();
                                written = take;
                            }
                        }
                        data[written * ch..].fill(0.0);
                    },
                    |e| eprintln!("monitor stream error: {e}"),
                    None,
                )
                .map_err(|e| rate_hint(format!("Could not open monitor '{name}' at {sample_rate} Hz: {e}"), &e.to_string()))?;
            Some(stream)
        }
        _ => None,
    };

    input.play().map_err(|e| e.to_string())?;
    output.play().map_err(|e| e.to_string())?;
    if let Some(m) = &monitor {
        m.play().map_err(|e| e.to_string())?;
    }
    Ok(Running {
        _input: input,
        _output: output,
        _monitor: monitor,
        input_name: in_name,
        output_name: out_name,
        monitor_name: mon_name,
        sample_rate,
        input_channel_count: in_ch,
        channels: pick,
    })
}

#[cfg(test)]
mod tests {
    use super::{buffer_target, channel_choices, channel_label, choose_rate, intersect_ranges};

    #[test]
    fn channel_choices_list_pairs_then_singles() {
        assert_eq!(channel_choices(1), vec![(0, 0)]);
        assert_eq!(channel_choices(2), vec![(0, 1), (0, 0), (1, 1)]);
        let four = channel_choices(4);
        assert_eq!(&four[..2], &[(0, 1), (2, 3)]);
        assert_eq!(four.len(), 6);
        // an odd count has no pair for the last channel, only a single
        assert_eq!(channel_choices(3), vec![(0, 1), (0, 0), (1, 1), (2, 2)]);
        assert_eq!(channel_label((2, 3)), "3+4");
        assert_eq!(channel_label((4, 4)), "5");
    }

    #[test]
    fn buffer_target_never_drops_below_one_callback() {
        assert_eq!(buffer_target(20.0, 48_000, 256), 960);
        // a 5 ms buffer can't hold a 512-frame (10.7 ms) callback
        assert_eq!(buffer_target(5.0, 48_000, 512), 512 + 64);
        // out-of-range requests are clamped
        assert_eq!(buffer_target(10_000.0, 48_000, 256), 9600);
    }

    #[test]
    fn picks_the_first_common_rate() {
        // Bluetooth earbuds at 44.1k only, mic supports 44.1k and 48k
        assert_eq!(choose_rate(None, Some(48_000), 44_100, &[(44_100, 44_100)], &[(44_100, 48_000)]), Some(44_100));
        // the output default is unsupported by the input: fall back to 48k
        assert_eq!(choose_rate(None, None, 96_000, &[(44_100, 96_000)], &[(8_000, 48_000)]), Some(48_000));
        // an explicit rate must be supported as given
        assert_eq!(choose_rate(Some(96_000), Some(96_000), 48_000, &[(48_000, 48_000)], &[(8_000, 96_000)]), None);
        assert_eq!(choose_rate(Some(48_000), Some(44_100), 44_100, &[(44_100, 48_000)], &[(48_000, 48_000)]), Some(48_000));
        // nothing in common
        assert_eq!(choose_rate(None, Some(16_000), 44_100, &[(44_100, 44_100)], &[(16_000, 16_000)]), None);
    }

    #[test]
    fn ranges_intersect_pairwise() {
        assert_eq!(intersect_ranges(&[(44_100, 96_000)], &[(48_000, 48_000)]), vec![(48_000, 48_000)]);
        assert_eq!(intersect_ranges(&[(8_000, 16_000), (44_100, 48_000)], &[(40_000, 50_000)]), vec![(44_100, 48_000)]);
        assert!(intersect_ranges(&[(8_000, 16_000)], &[(44_100, 48_000)]).is_empty());
    }

    #[test]
    fn an_interface_keeps_its_own_rate() {
        // an interface at 44.1k and the Mac's speakers at 48k, both able to do both:
        // run at 44.1k so the interface isn't asked to switch (the speakers switch quickly)
        let both = [(44_100, 192_000)];
        assert_eq!(choose_rate(None, Some(44_100), 48_000, &both, &both), Some(44_100));
        // the output can't do the interface's rate: use the output's
        assert_eq!(choose_rate(None, Some(96_000), 48_000, &[(44_100, 48_000)], &both), Some(48_000));
    }
}
