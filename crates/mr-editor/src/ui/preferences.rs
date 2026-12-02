//! The preferences: the interface's scale and the text's beside it.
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
        });
        if ui.button("Reset").on_hover_text("both back to 1").clicked() {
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
