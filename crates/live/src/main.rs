//! `spectromorph_live`: play an instrument through Spectromorph using any input
//! and output devices, even two separate ones such as the built-in mic and
//! Bluetooth headphones.
//!
//! ```text
//! spectromorph_live            # system default devices, pick others in the window
//! spectromorph_live --list
//! spectromorph_live --input "MacBook Pro Microphone" --output "JBL" [--sample-rate 44100] [--latency-ms 20] [--period 256]
//! spectromorph_live --input "MacBook Pro Microphone" --output "BlackHole 2ch" --monitor "Headphones" --sound "Voice Robot" --mix 1
//!                              # a voice changer for calls: see scripts/voice-call.sh
//! spectromorph_live --demo guitar --preset Cathedral [--palette Aurora] [--snap 1.5,3] [--mute-first] [--screenshot out.png --after 7]
//! ```

mod audio;
mod demo_mode;
mod shared;

use eframe::egui;
use shared::Shared;
use spectromorph::specs::{self, SPECS};
use spectromorph::presets::{self, Preset};
use spectromorph::ui::{self, theme, Gui, ParamAccess};
use spectromorph::Column;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

fn usage() -> ! {
    eprintln!(
        "usage: spectromorph_live [--list] [--input NAME] [--output NAME] [--monitor NAME] [--sample-rate HZ] \
         [--period FRAMES] [--latency-ms MS] [--sound PRESET] [--mix 0..1]\n\
         \x20      spectromorph_live --demo guitar|synth|drums [--preset NAME] [--palette NAME] [--snap S,S..] \
         [--mute-first] [--add-menu] [--spider-modal granular|freeze] [--showcase NAME] [--card TITLE] [--screenshot PNG] [--after SECONDS]\n\
         Device names can be partial (case-insensitive). Without them, the system defaults are used."
    );
    std::process::exit(2)
}

/// What to load at start, on top of the last session.
#[derive(Default)]
struct Startup {
    /// A factory or user preset, by name.
    sound: Option<String>,
    /// Overrides the preset's dry/wet mix, 0 to 1 (1 for a voice changer: no dry voice leaks out).
    mix: Option<f32>,
}

/// The device options, the starting Buffer time in ms, the demo script if any, and what to load.
fn parse_args() -> (audio::Options, f32, Option<demo_mode::DemoScript>, Startup) {
    let mut startup = Startup::default();
    let mut demo: Option<demo_mode::DemoScript> = None;
    let mut o = audio::Options { input: None, output: None, monitor: None, sample_rate: None, period: None, channels: None };
    let mut buffer_ms = 20.0;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_else(|| usage());
        match a.as_str() {
            "--list" | "-l" => {
                print!("{}", audio::list_devices());
                std::process::exit(0)
            }
            "--input" | "-i" => o.input = Some(val()),
            "--output" | "-o" => o.output = Some(val()),
            "--monitor" | "-m" => o.monitor = Some(val()),
            "--sound" => startup.sound = Some(val()),
            "--mix" => startup.mix = Some(val().parse::<f32>().unwrap_or_else(|_| usage()).clamp(0.0, 1.0)),
            "--sample-rate" | "-r" => o.sample_rate = Some(val().parse().unwrap_or_else(|_| usage())),
            "--period" | "-p" => o.period = Some(val().parse().unwrap_or_else(|_| usage())),
            "--latency-ms" => buffer_ms = val().parse().unwrap_or_else(|_| usage()),
            "--demo" => demo.get_or_insert_with(Default::default).source = val(),
            "--preset" => demo.get_or_insert_with(Default::default).preset = Some(val()),
            "--palette" => demo.get_or_insert_with(Default::default).palette = Some(val()),
            "--snap" => {
                demo.get_or_insert_with(Default::default).snapshots =
                    val().split(',').map(|t| t.trim().parse().unwrap_or_else(|_| usage())).collect()
            }
            "--mute-first" => demo.get_or_insert_with(Default::default).mute_first = true,
            "--add-menu" => demo.get_or_insert_with(Default::default).add_menu = true,
            "--spider-modal" => {
                let which = match val().as_str() {
                    "granular" => 0,
                    "freeze" => 1,
                    _ => usage(),
                };
                demo.get_or_insert_with(Default::default).spider_modal = Some(which);
            }
            "--showcase" => {
                let name = val();
                let Some(show) = spectromorph::showcase::find(&name) else {
                    eprintln!("no showcase '{name}'");
                    usage()
                };
                let d = demo.get_or_insert_with(Default::default);
                d.source = spectromorph::showcase::SOURCE.into();
                d.snapshots = show.snapshots.to_vec();
                d.showcase = Some(name);
            }
            "--card" => demo.get_or_insert_with(Default::default).card = Some(val()),
            "--screenshot" => demo.get_or_insert_with(Default::default).screenshot = Some(val().into()),
            "--after" => demo.get_or_insert_with(Default::default).after = val().parse().unwrap_or_else(|_| usage()),
            _ => usage(),
        }
    }
    if let Some(d) = &mut demo {
        if d.source.is_empty() {
            d.source = "guitar".into();
        }
        if d.after <= 0.0 {
            d.after = 6.0;
        }
    }
    (o, buffer_ms, demo, startup)
}

struct App {
    shared: Arc<Shared>,
    rx: rtrb::Consumer<Column>,
    gui: Gui,
    /// The CLI options. Device names are replaced as the user picks devices.
    opts: audio::Options,
    running: Option<audio::Running>,
    error: Option<String>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    /// Scripted demo instead of audio devices (see `demo_mode`).
    demo: Option<demo_mode::DemoScript>,
    started: std::time::Instant,
    screenshot_requested: bool,
}

impl App {
    fn new(opts: audio::Options, buffer_ms: f32, demo: Option<demo_mode::DemoScript>, startup: Startup) -> Self {
        let (_, rx) = rtrb::RingBuffer::new(1);
        let shared = Arc::new(Shared::default());
        shared.buffer_ms.set(buffer_ms);
        // pick up where the last session left off (a demo starts from its preset instead)
        if demo.is_none() {
            if let Some(p) = session_path().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| Preset::from_json(&t).ok()) {
                shared.load(&p);
            }
        }
        let mut app = Self {
            shared,
            rx,
            gui: Gui::default(),
            opts,
            running: None,
            error: None,
            inputs: audio::input_names(),
            outputs: audio::output_names(),
            demo,
            started: std::time::Instant::now(),
            screenshot_requested: false,
        };
        if app.demo.is_none() {
            if let Some(name) = &startup.sound {
                match app.gui.presets.find_by_name(name) {
                    Some(slot) => {
                        if let Some(p) = app.gui.presets.get(slot).cloned() {
                            app.shared.load(&p);
                        }
                        app.gui.presets.current = Some(slot);
                    }
                    None => eprintln!("no preset named '{name}'"),
                }
            }
            if let Some(m) = startup.mix {
                app.shared.values[specs::index(specs::P::Mix)].set(m);
            }
        }
        app.gui.loop_fx = app.shared.chain().uses_loop();
        match app.demo.clone() {
            None => app.restart(),
            Some(script) => app.start_demo(&script),
        }
        app
    }

    fn start_demo(&mut self, script: &demo_mode::DemoScript) {
        if let Some(name) = &script.preset {
            match self.gui.presets.find_by_name(name) {
                Some(slot) => {
                    if let Some(p) = self.gui.presets.get(slot).cloned() {
                        self.shared.load(&p);
                        self.gui.loop_fx = p.chain.uses_loop();
                    }
                    self.gui.presets.current = Some(slot);
                }
                None => eprintln!("no preset named '{name}'"),
            }
        }
        if let Some(show) = script.showcase.as_deref().and_then(spectromorph::showcase::find) {
            self.shared.load(&show.sound);
            self.gui.loop_fx = show.sound.chain.uses_loop();
        }
        if let Some(pal) = script.palette.as_deref().and_then(|n| ui::Palette::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(n))) {
            self.gui.view.set_palette(pal);
        }
        let (tx, rx) = rtrb::RingBuffer::new(2048);
        self.rx = rx;
        if let Err(e) = demo_mode::start(script, self.shared.clone(), tx) {
            eprintln!("{e}");
            self.error = Some(e);
        }
    }

    /// (Re)open the audio streams with the devices in `self.opts`.
    fn restart(&mut self) {
        // drop the old streams first, so a device is never opened twice
        self.running = None;
        self.shared.reset_stats();
        let (tx, rx) = rtrb::RingBuffer::new(2048);
        self.rx = rx;
        match audio::start(&self.opts, self.shared.clone(), tx) {
            Ok(r) => {
                println!("Spectromorph live: {} → {} at {} Hz", r.input_name, r.output_name, r.sample_rate);
                self.opts.input = Some(r.input_name.clone());
                self.opts.output = Some(r.output_name.clone());
                self.opts.monitor = r.monitor_name.clone();
                self.opts.channels = Some(r.channels);
                self.running = Some(r);
                self.error = None;
            }
            Err(e) => {
                eprintln!("{e}");
                self.error = Some(e.lines().next().unwrap_or_default().to_string());
            }
        }
    }

    fn status_line(&self) -> String {
        let sh = &self.shared;
        let Some(r) = &self.running else {
            return "no audio".into();
        };
        let ms = |s: usize| s as f32 * 1000.0 / r.sample_rate as f32;
        let (inp, out) = (sh.input_latency_ms.get(), sh.output_latency_ms.get());
        let buf = ms(sh.target_samples.load(Relaxed));
        let monitor = r.monitor_name.as_deref().map(|m| format!("   monitor {m}")).unwrap_or_default();
        format!(
            "{} Hz{monitor}   dry ≈ {:.0} in + {:.0} buffer + {:.0} out = {:.0} ms   wet +{:.1} ms   dsp {:.0}%   glitches {}   drift {}",
            r.sample_rate,
            inp,
            buf,
            out,
            inp + buf + out,
            sh.triggers.wet_delay_ms(),
            sh.dsp_load.get() * 100.0,
            sh.underruns.load(Relaxed),
            sh.drift_skips.load(Relaxed),
        )
    }
}

/// The shared UI reads and writes the lock-free atomics directly.
struct LiveAccess<'a>(&'a Shared);

impl ParamAccess for LiveAccess<'_> {
    fn norm(&self, i: usize) -> f32 {
        specs::to_norm(&SPECS[i], self.0.values[i].get())
    }
    fn default_norm(&self, i: usize) -> f32 {
        specs::to_norm(&SPECS[i], SPECS[i].default)
    }
    fn display(&self, i: usize) -> String {
        specs::format(&SPECS[i], self.0.values[i].get())
    }
    fn begin(&self, _: usize) {}
    fn set_norm(&self, i: usize, v: f32) {
        self.0.values[i].set(specs::from_norm(&SPECS[i], v));
    }
    fn end(&self, _: usize) {}
    fn fft_index(&self) -> usize {
        self.0.fft_index.load(Relaxed)
    }
    fn set_fft_index(&self, i: usize) {
        self.0.fft_index.store(i, Relaxed)
    }
    fn blend_sum(&self) -> bool {
        self.0.blend_sum.load(Relaxed)
    }
    fn set_blend_sum(&self, v: bool) {
        self.0.blend_sum.store(v, Relaxed)
    }
    fn triggers(&self) -> &spectromorph::Triggers {
        &self.0.triggers
    }
    fn input_mode(&self) -> spectromorph::InputMode {
        spectromorph::InputMode::from_index(self.0.input_mode.load(Relaxed))
    }
    fn set_input_mode(&self, m: spectromorph::InputMode) {
        self.0.input_mode.store(m.index(), Relaxed)
    }
    fn chain(&self) -> spectral_core::ChainOrder {
        self.0.chain()
    }
    fn set_chain(&self, c: spectral_core::ChainOrder) {
        self.0.chain.store(c)
    }
}

/// The monitor picker's entry for "no monitor".
const MONITOR_OFF: &str = "off";

/// A device combo box. Returns the newly picked name, if any.
fn device_combo(ui: &mut egui::Ui, id: &str, label: &str, current: &str, names: &[String]) -> Option<String> {
    ui.label(theme::spaced(label, 9.0, theme::DIM, 1.5));
    let mut picked = None;
    egui::ComboBox::from_id_salt(id)
        .width(190.0)
        .selected_text(egui::RichText::new(current).size(11.0))
        .show_ui(ui, |ui| {
            for n in names {
                if ui.selectable_label(n == current, n).clicked() && n != current {
                    picked = Some(n.clone());
                }
            }
        });
    picked
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(col) = self.rx.pop() {
            self.gui.view.push(&col);
        }
        let status = self.status_line();
        let cur_in = self.opts.input.clone().unwrap_or_default();
        let cur_out = self.opts.output.clone().unwrap_or_default();
        let cur_mon = self.opts.monitor.clone().unwrap_or_else(|| MONITOR_OFF.to_string());
        // "off" first, then every output
        let monitors: Vec<String> = std::iter::once(MONITOR_OFF.to_string()).chain(self.outputs.iter().cloned()).collect();
        let mut new_monitor: Option<String> = None;
        let mut new_in = None;
        let mut new_out = None;
        let mut rescan = false;
        let mut new_channels = None;
        let channels = self.running.as_ref().map(|r| (r.input_channel_count, r.channels));
        let error = self.error.clone();
        let (inputs, outputs) = (&self.inputs, &self.outputs);
        let shared = &self.shared;
        let mut footer = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                new_in = device_combo(ui, "in-dev", "in", &cur_in, inputs);
                ui.add_space(8.0);
                new_out = device_combo(ui, "out-dev", "out", &cur_out, outputs);
                ui.add_space(8.0);
                new_monitor = device_combo(ui, "mon-dev", "monitor", &cur_mon, &monitors);
                if let Some((count, current)) = channels {
                    ui.add_space(6.0);
                    ui.label(theme::spaced("ch", 9.0, theme::DIM, 1.5));
                    egui::ComboBox::from_id_salt("in-ch")
                        .width(56.0)
                        .selected_text(egui::RichText::new(audio::channel_label(current)).size(11.0))
                        .show_ui(ui, |ui| {
                            for c in audio::channel_choices(count) {
                                if ui.selectable_label(c == current, audio::channel_label(c)).clicked() && c != current {
                                    new_channels = Some(c);
                                }
                            }
                        })
                        .response
                        .on_hover_text("Input channels: a pair feeds left and right, a single channel feeds both");
                }
                rescan = ui.button("↻").on_hover_text("Re-scan audio devices").clicked();
                ui.add_space(14.0);
                ui.label(theme::spaced("buffer", 9.0, theme::DIM, 1.5));
                let mut ms = shared.buffer_ms.get();
                let slider = egui::Slider::new(&mut ms, audio::BUFFER_MS.0..=audio::BUFFER_MS.1)
                    .logarithmic(true)
                    .suffix(" ms")
                    .fixed_decimals(0);
                if ui
                    .add_sized([150.0, 18.0], slider)
                    .on_hover_text("Safety buffer between the input and output devices. Lower is tighter; raise it if you hear glitches.")
                    .changed()
                {
                    shared.buffer_ms.set(ms);
                }
            });
            let text = match &error {
                Some(e) => egui::RichText::new(e).font(theme::mono(10.0)).color(theme::ROSE),
                None => egui::RichText::new(&status).font(theme::mono(10.0)).color(theme::DIM),
            };
            ui.label(text);
        };
        // a demo looks like the plugin: no device footer
        let footer: Option<&mut dyn FnMut(&mut egui::Ui)> = if self.demo.is_some() { None } else { Some(&mut footer) };
        if self.demo.as_ref().is_some_and(|d| d.add_menu) {
            ctx.memory_mut(|m| m.open_popup(ui::add_effect_menu()));
        }
        if let Some(which) = self.demo.as_ref().and_then(|d| d.spider_modal) {
            self.gui.spider_open = Some(which);
        }
        ui::draw(ctx, &LiveAccess(&self.shared), &mut self.gui, footer);
        if let Some(script) = &self.demo {
            demo_mode::screenshot_step(ctx, script, self.started, &mut self.screenshot_requested, &self.gui.card_rects());
        }

        if rescan {
            self.inputs = audio::input_names();
            self.outputs = audio::output_names();
        }
        if new_in.is_some() || new_out.is_some() || new_channels.is_some() || new_monitor.is_some() {
            if let Some(n) = new_in {
                self.opts.input = Some(n);
                // a different device has its own channels
                self.opts.channels = None;
            }
            if let Some(c) = new_channels {
                self.opts.channels = Some(c);
            }
            if let Some(n) = new_out {
                self.opts.output = Some(n);
            }
            if let Some(n) = new_monitor {
                self.opts.monitor = if n == MONITOR_OFF { None } else { Some(n) };
            }
            self.restart();
        }
        ctx.request_repaint();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // a demo must not overwrite the user's last session
        if self.demo.is_some() {
            return;
        }
        if let Some(path) = session_path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, self.shared.capture().to_json());
        }
    }
}

/// The last session's sound, next to the presets folder.
fn session_path() -> Option<std::path::PathBuf> {
    Some(presets::user_dir()?.parent()?.join("live-session.json"))
}

/// The app icon (Dock and window), decoded from the PNG built by `scripts/build-icon.sh`.
fn icon() -> egui::IconData {
    let decoder = png::Decoder::new(&include_bytes!("../../../assets/icon/icon-256.png")[..]);
    let mut reader = decoder.read_info().expect("embedded icon is a valid PNG");
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).expect("embedded icon decodes");
    assert_eq!(info.color_type, png::ColorType::Rgba, "the icon must be RGBA");
    rgba.truncate(info.buffer_size());
    egui::IconData { rgba, width: info.width, height: info.height }
}

fn main() {
    let (opts, buffer_ms, demo, startup) = parse_args();
    let app = App::new(opts, buffer_ms, demo, startup);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([spectromorph::EDITOR_SIZE.0 as f32, spectromorph::EDITOR_SIZE.1 as f32 + 40.0])
            .with_min_inner_size([1060.0, 660.0])
            .with_title("Spectromorph")
            .with_icon(icon()),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "Spectromorph",
        native,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    ) {
        eprintln!("window error: {e}");
    }
}
