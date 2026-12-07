//! The preferences: what the kept files hold that the user sets (the interface's scale, the
//! text's beside it, the speed flown, the frame cap and the rate wanted).
use egui::{Context, Grid, Slider, Window};

use crate::{command::Command, editor::Editor, prefs::Scales};

#[derive(Default)]
pub struct Preferences {
    /// What the context was last given.
    applied: Option<Scales>,
}

impl Preferences {
    /// Gives the context the scales when they changed.
    pub fn apply(&mut self, editor: &Editor, ctx: &Context) {
        let scales = editor.scales;
        if self.applied == Some(scales) {
            return;
        }
        let own = egui::Style::default().text_styles;
        ctx.all_styles_mut(|s| {
            for (style, font) in &mut s.text_styles {
                if let Some(own) = own.get(style) {
                    font.size = own.size * scales.text;
                }
            }
        });
        // The editor's own keys scale it.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        ctx.set_zoom_factor(scales.interface);
        self.applied = Some(scales);
    }
}

fn slider(v: &mut f32) -> Slider<'_> {
    Slider::new(v, Scales::RANGE).step_by(0.05).update_while_editing(false)
}

/// The preferences, if they are shown.
pub fn window(editor: &mut Editor, ctx: &Context) {
    if !editor.preferences {
        return;
    }
    let mut open = true;
    let was = editor.scales;
    let mut to = was;
    let middle = ctx.content_rect().center();
    Window::new("Preferences").pivot(egui::Align2::CENTER_CENTER).default_pos(middle).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        Grid::new("scales").num_columns(2).show(ui, |ui| {
            ui.label("interface scale").on_hover_text("the whole interface, its text with it (Ctrl +, Ctrl -, Ctrl 0)");
            // Let go of, so that it does not move under the pointer.
            let mut scale = ui.data(|d| d.get_temp(egui::Id::new("scaling"))).unwrap_or(to.interface);
            let r = ui.add(slider(&mut scale));
            match r.dragged() {
                true => drop(ui.data_mut(|d| d.insert_temp(egui::Id::new("scaling"), scale))),
                false => {
                    ui.data_mut(|d| d.remove::<f32>(egui::Id::new("scaling")));
                    to.interface = scale;
                }
            }
            ui.end_row();
            ui.label("text scale").on_hover_text("the text, beside the interface's scale");
            ui.add(slider(&mut to.text));
            ui.end_row();
            ui.label("fly speed").on_hover_text("how fast the camera flies (the wheel over the view)");
            let mut speed = editor.speed;
            if ui.add(egui::DragValue::new(&mut speed).range(0.1..=10_000.0).speed(0.05).max_decimals(2)).changed() {
                editor.push(Command::Speed(speed));
            }
            ui.end_row();
            let mut hints = editor.hints;
            if ui.checkbox(&mut hints, "hint line").on_hover_text("along the canvas and the view: what the pointer is over and what can be done there").changed() {
                editor.push(Command::Hints(hints));
            }
            ui.end_row();
            let mut as_text = editor.open_as_text;
            if ui.checkbox(&mut as_text, "open graphs as text").on_hover_text("the graph pane starts in the text form; the switch above it works as ever").changed() {
                editor.push(Command::OpenAsText(as_text));
            }
            ui.end_row();
            type Rate = fn(Option<f64>) -> Command;
            let rates: [(&str, &str, Option<f64>, f64, Rate); 2] = [
                ("frame cap", "frames per second at most", editor.cap, 60.0, Command::Cap),
                ("rate wanted", "the frames per second wanted, the pace slowed to it", editor.want, 30.0, Command::Want),
            ];
            for (name, about, now, usual, command) in rates {
                let mut on = now.is_some();
                ui.checkbox(&mut on, name).on_hover_text(about);
                let mut fps = now.unwrap_or(usual);
                let r = ui.add_enabled(on, egui::DragValue::new(&mut fps).range(1.0..=10_000.0).speed(0.5).max_decimals(1));
                let to = on.then_some(fps);
                if to != now && (r.changed() || on != now.is_some()) {
                    editor.push(command(to));
                }
                ui.end_row();
            }
        });
        if ui.button("Reset").on_hover_text("both scales back to 1").clicked() {
            to = Scales::default();
        }
    });
    if to.interface != was.interface {
        editor.push(Command::Scale(to.interface));
    }
    if to.text != was.text {
        editor.push(Command::TextScale(to.text));
    }
    if !open {
        editor.push(Command::Preferences(false));
    }
}
