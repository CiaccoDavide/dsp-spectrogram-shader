//! The preset bar in the header: previous / next arrows, the preset menu
//! (factory and user presets, rename, delete, open folder) and Save.

use super::layout::{ParamAccess, CARD_RADIUS};
use super::theme::{self, alpha};
use super::Gui;
use crate::presets::{Preset, Slot};
use crate::specs::{self, SPECS};
use nih_plug_egui::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind};

const PILL_W: f32 = 236.0;
const PILL_H: f32 = 26.0;
const MENU_W: f32 = 262.0;

/// A preset being named, for Save as or Rename.
pub struct Naming {
    /// `Some(i)`: renaming user preset `i`. `None`: saving the current sound.
    pub rename: Option<usize>,
    pub text: String,
    focused: bool,
}

/// The current sound as a preset.
pub fn capture(acc: &impl ParamAccess) -> Preset {
    let mut p = Preset::init("");
    for (i, s) in SPECS.iter().enumerate() {
        p.values[i] = specs::from_norm(s, acc.norm(i));
    }
    p.blend_sum = acc.blend_sum();
    p.fft_index = acc.fft_index();
    p.chain = acc.chain();
    p
}

/// Set every parameter from `p`, as one gesture per parameter (so hosts record it).
pub fn apply(acc: &impl ParamAccess, p: &Preset) {
    for (i, s) in SPECS.iter().enumerate() {
        acc.begin(i);
        acc.set_norm(i, specs::to_norm(s, p.values[i]));
        acc.end(i);
    }
    acc.set_blend_sum(p.blend_sum);
    acc.set_fft_index(p.fft_index);
    acc.set_chain(p.chain);
}

fn load(acc: &impl ParamAccess, gui: &mut Gui, slot: Slot) {
    if let Some(p) = gui.presets.get(slot).cloned() {
        apply(acc, &p);
        gui.loop_fx |= p.chain.uses_loop();
        gui.presets.current = Some(slot);
    }
}

fn start_naming(gui: &mut Gui, rename: Option<usize>, text: String) {
    gui.presets.error = None;
    gui.naming = Some(Naming { rename, text, focused: false });
}

pub fn show(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui) {
    let sound = capture(acc);
    if gui.presets.current.is_none() {
        gui.presets.current = gui.presets.find_match(&sound);
    }
    let selected = gui.presets.selected().cloned();
    let is_user = matches!(gui.presets.current, Some(Slot::User(_)));
    let modified = selected.as_ref().is_some_and(|p| !p.same_sound(&sound));

    ui.spacing_mut().item_spacing.x = 4.0;
    if arrow(ui, false).on_hover_text("Previous preset").clicked() {
        let s = gui.presets.neighbour(-1);
        load(acc, gui, s);
    }

    // the pill showing the current preset; it opens the menu
    let (rect, resp) = ui.allocate_exact_size(vec2(PILL_W, PILL_H), Sense::click());
    let popup_id = ui.make_persistent_id("preset-menu");
    let open = ui.memory(|m| m.is_popup_open(popup_id));
    {
        let p = ui.painter();
        let r = CornerRadius::same((PILL_H / 2.0) as u8);
        p.rect_filled(rect, r, theme::KNOB_BODY);
        let edge = if open || resp.hovered() { alpha(theme::VIOLET, 0.7) } else { theme::CARD_BORDER };
        p.rect_stroke(rect, r, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
        let tag = match (&selected, is_user) {
            (None, _) => "",
            (Some(_), true) => "user",
            (Some(_), false) => "factory",
        };
        let mut x = rect.left() + 13.0;
        if !tag.is_empty() {
            let t = p.layout_job(theme::spaced(tag, 7.5, theme::DIM, 1.2));
            p.galley(pos2(x, rect.center().y - t.size().y / 2.0), t.clone(), theme::DIM);
            x += t.size().x + 8.0;
        }
        let name = selected.as_ref().map_or("Custom", |p| p.name.as_str());
        let max_w = rect.right() - 30.0 - x;
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), egui::FontId::proportional(12.5), theme::TEXT);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
        let g = p.layout_job(job);
        let name_end = x + g.size().x;
        p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, theme::TEXT);
        if modified {
            p.circle_filled(pos2(name_end + 7.0, rect.center().y), 2.6, theme::AMBER);
        }
        chevron(p, pos2(rect.right() - 15.0, rect.center().y), 3.5, true, theme::MUTED);
    }
    let resp = if modified { resp.on_hover_text("Modified: Save to keep the changes") } else { resp };
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
        gui.confirm_delete = None;
    }
    egui::popup_below_widget(ui, popup_id, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(MENU_W);
        menu(ui, acc, gui, &sound);
    });

    if arrow(ui, true).on_hover_text("Next preset").clicked() {
        let s = gui.presets.neighbour(1);
        load(acc, gui, s);
    }
    ui.add_space(6.0);

    let overwrite = is_user && modified;
    let save = egui::Button::new(egui::RichText::new("Save").size(11.0).color(if modified || selected.is_none() {
        theme::TEXT
    } else {
        theme::MUTED
    }))
    .corner_radius(CornerRadius::same(11))
    .min_size(vec2(0.0, 22.0))
    .fill(theme::CARD)
    .stroke(Stroke::new(1.0_f32, if overwrite { alpha(theme::AMBER, 0.6) } else { theme::CARD_BORDER }));
    let hint = match (&selected, overwrite) {
        (Some(p), true) => format!("Overwrite '{}'", p.name),
        _ => "Save the current sound as a new preset".into(),
    };
    if ui.add(save).on_hover_text(hint).clicked() {
        match (&selected, overwrite) {
            (Some(p), true) => {
                if let Err(e) = gui.presets.save(&p.name, &sound) {
                    gui.presets.error = Some(e);
                }
            }
            (Some(p), false) => start_naming(gui, None, format!("{} copy", p.name)),
            (None, _) => start_naming(gui, None, "My preset".into()),
        }
    }
}

fn menu(ui: &mut egui::Ui, acc: &impl ParamAccess, gui: &mut Gui, sound: &Preset) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let mut pick = None;
    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
        section(ui, "Factory");
        for i in 0..gui.presets.factory.len() {
            let slot = Slot::Factory(i);
            if row(ui, &gui.presets.factory[i].name, gui.presets.current == Some(slot), None).0 {
                pick = Some(slot);
            }
        }
        ui.add_space(6.0);
        section(ui, "User");
        if gui.presets.user.is_empty() {
            ui.label(egui::RichText::new("   Nothing saved yet").size(10.5).color(theme::DIM));
        }
        for i in 0..gui.presets.user.len() {
            let slot = Slot::User(i);
            let confirm = gui.confirm_delete == Some(i);
            let name = gui.presets.user[i].name.clone();
            let (clicked, action) = row(ui, &name, gui.presets.current == Some(slot), Some(confirm));
            match action {
                Some(RowAction::Rename) => {
                    start_naming(gui, Some(i), name);
                    ui.memory_mut(|m| m.close_popup());
                }
                Some(RowAction::Delete) if confirm => {
                    if let Err(e) = gui.presets.delete(i) {
                        gui.presets.error = Some(e);
                    }
                    gui.confirm_delete = None;
                    return;
                }
                Some(RowAction::Delete) => gui.confirm_delete = Some(i),
                None if clicked => pick = Some(slot),
                None => {}
            }
        }
    });
    if let Some(s) = pick {
        load(acc, gui, s);
        ui.memory_mut(|m| m.close_popup());
    }

    ui.add_space(6.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if menu_button(ui, "Save as…").clicked() {
            let base = gui.presets.selected().map_or("My preset".to_string(), |p| format!("{} copy", p.name));
            start_naming(gui, None, base);
            ui.memory_mut(|m| m.close_popup());
        }
        let folder = gui.presets.dir().map(|d| d.to_path_buf());
        if let Some(dir) = folder {
            if menu_button(ui, "Open folder").on_hover_text(dir.display().to_string()).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                open_folder(&dir);
            }
        }
        if menu_button(ui, "Rescan").on_hover_text("Reload presets from the folder").clicked() {
            gui.presets.rescan();
            gui.presets.current = gui.presets.find_match(sound);
        }
    });
    if let Some(e) = &gui.presets.error {
        ui.label(egui::RichText::new(e).size(10.0).color(theme::ROSE));
    }
}

fn open_folder(dir: &std::path::Path) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(theme::spaced(text, 8.5, theme::DIM, 2.0));
    ui.add_space(2.0);
}

enum RowAction {
    Rename,
    Delete,
}

/// One preset in the menu. `user` is `Some(confirming delete)` for user presets,
/// whose rows show Rename and Delete on hover. Returns (row clicked, action clicked).
fn row(ui: &mut egui::Ui, name: &str, selected: bool, user: Option<bool>) -> (bool, Option<RowAction>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let p = ui.painter().clone();
    if selected || hovered {
        p.rect_filled(rect, CornerRadius::same(6), alpha(theme::VIOLET, if selected { 0.16 } else { 0.08 }));
    }
    if selected {
        p.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 5.0), vec2(2.0, 12.0)), CornerRadius::same(1), theme::VIOLET);
    }
    let color = if selected { theme::WHITE } else { theme::TEXT };
    p.text(pos2(rect.left() + 12.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), color);
    let action = match user {
        Some(confirm) if hovered || confirm => user_actions(ui, rect, confirm),
        _ => None,
    };
    (resp.clicked() && action.is_none(), action)
}

/// The Rename / Delete buttons at the right of a user row.
fn user_actions(ui: &mut egui::Ui, rect: Rect, confirm: bool) -> Option<RowAction> {
    let mut action = None;
    let del_text = if confirm { "confirm delete" } else { "delete" };
    let font = egui::FontId::proportional(10.0);
    let del_w = ui.painter().layout_no_wrap(del_text.into(), font.clone(), Color32::WHITE).size().x + 10.0;
    let ren_w = ui.painter().layout_no_wrap("rename".into(), font.clone(), Color32::WHITE).size().x + 10.0;
    let del = Rect::from_min_max(pos2(rect.right() - del_w - 4.0, rect.top() + 3.0), pos2(rect.right() - 4.0, rect.bottom() - 3.0));
    let ren = Rect::from_min_max(pos2(del.left() - ren_w - 2.0, del.top()), pos2(del.left() - 2.0, del.bottom()));
    for (r, text, id, is_del) in [(ren, "rename", "ren", false), (del, del_text, "del", true)] {
        let resp = ui.interact(r, ui.id().with((id, rect.top() as i32)), Sense::click());
        let base = if is_del && confirm { theme::ROSE } else { theme::MUTED };
        let c = if resp.hovered() { if is_del { theme::ROSE } else { theme::TEXT } } else { base };
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(5), alpha(c, 0.12));
        }
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, font.clone(), c);
        if resp.clicked() {
            action = Some(if is_del { RowAction::Delete } else { RowAction::Rename });
        }
    }
    action
}

fn menu_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(10.5).color(theme::MUTED))
            .corner_radius(CornerRadius::same(8))
            .fill(theme::CARD)
            .stroke(Stroke::new(1.0_f32, theme::CARD_BORDER)),
    )
}

/// A round ‹ / › button, painted (so it never depends on font coverage).
fn arrow(ui: &mut egui::Ui, right: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(PILL_H, PILL_H), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() { theme::KNOB_BODY } else { theme::CARD };
    p.circle_filled(rect.center(), PILL_H / 2.0 - 1.0, fill);
    p.circle_stroke(rect.center(), PILL_H / 2.0 - 1.0, Stroke::new(1.0_f32, theme::CARD_BORDER));
    let c = if resp.hovered() { theme::TEXT } else { theme::MUTED };
    let tip = rect.center() + vec2(if right { 1.5 } else { -1.5 }, 0.0);
    let d = if right { -4.0 } else { 4.0 };
    p.line_segment([tip, tip + vec2(d, -4.0)], Stroke::new(1.5_f32, c));
    p.line_segment([tip, tip + vec2(d, 4.0)], Stroke::new(1.5_f32, c));
    resp
}

fn chevron(p: &egui::Painter, c: egui::Pos2, s: f32, down: bool, color: Color32) {
    let dy = if down { s * 0.5 } else { -s * 0.5 };
    p.line_segment([c + vec2(-s, -dy), c + vec2(0.0, dy)], Stroke::new(1.5_f32, color));
    p.line_segment([c + vec2(0.0, dy), c + vec2(s, -dy)], Stroke::new(1.5_f32, color));
}

/// The small window that names a preset (Save as / Rename).
pub fn naming_dialog(ctx: &egui::Context, acc: &impl ParamAccess, gui: &mut Gui) {
    let Some(naming) = &mut gui.naming else { return };
    let mut done = false;
    let mut submit = false;
    let title = if naming.rename.is_some() { "Rename preset" } else { "Save preset" };
    egui::Window::new("preset-naming")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 66.0))
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, alpha(theme::VIOLET, 0.5)))
                .corner_radius(CornerRadius::same(CARD_RADIUS))
                .inner_margin(egui::Margin::same(14)),
        )
        .show(ctx, |ui| {
            ui.label(theme::spaced(title, 10.0, theme::TEXT, 2.5));
            ui.add_space(6.0);
            let edit = ui.add(egui::TextEdit::singleline(&mut naming.text).desired_width(260.0).hint_text("Preset name"));
            if !naming.focused {
                edit.request_focus();
                naming.focused = true;
            }
            let same_as_source = naming
                .rename
                .and_then(|i| gui.presets.user.get(i))
                .is_some_and(|p| crate::presets::file_stem(&p.name).eq_ignore_ascii_case(&crate::presets::file_stem(&naming.text)));
            if gui.presets.name_taken(&naming.text) && !same_as_source {
                let msg = if naming.rename.is_some() { "That name is taken" } else { "Replaces the preset with this name" };
                ui.label(egui::RichText::new(msg).size(10.0).color(theme::AMBER));
            }
            if let Some(e) = &gui.presets.error {
                ui.label(egui::RichText::new(e).size(10.0).color(theme::ROSE));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let ok = egui::Button::new(egui::RichText::new("Save").size(11.0).color(theme::BG))
                    .fill(theme::VIOLET)
                    .corner_radius(CornerRadius::same(8));
                if ui.add_enabled(!naming.text.trim().is_empty(), ok).clicked() {
                    submit = true;
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !naming.text.trim().is_empty() {
                submit = true;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = true;
            }
        });
    if submit {
        let text = naming.text.clone();
        let result = match naming.rename {
            Some(i) => gui.presets.rename(i, &text),
            None => {
                let sound = capture(acc);
                gui.presets.save(&text, &sound)
            }
        };
        match result {
            Ok(()) => done = true,
            Err(e) => gui.presets.error = Some(e),
        }
    }
    if done {
        gui.naming = None;
    }
}
