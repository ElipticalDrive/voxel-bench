//! How the open programs run: an open program's state as a line and the reasons it does not
//! compile; the pane of every one's status.
use crate::ui::tip::Tip;
use std::time::Duration;

use egui::{CollapsingHeader, RichText, ScrollArea, text::{LayoutJob, TextWrapping}};
use egui_plot::{AxisHints, HLine, HoverPosition, Line, Plot, PlotPoints};

use super::{BLUE, ORANGE, colour, dot, table};
use crate::{
    command::{Command, Which},
    editor::Editor,
    report::{self, Group},
    session::{SEEN, State},
};

/// The state and the reasons of program `id`, named `name`.
pub fn state(editor: &mut Editor, id: u64, name: &str, ui: &mut egui::Ui) {
    let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
    let state = open.session.state();
    let mut restart = false;
    ui.horizontal_wrapped(|ui| {
        dot(ui, &state);
        ui.strong(name);
        ui.label(RichText::new(state.to_string()).color(colour(&state)));
        if matches!(state, State::Failed(_)) {
            restart = ui.button("↻ restart").clicked();
        }
    });
    let reasons = open.session.reasons();
    if !reasons.is_empty() {
        ScrollArea::vertical().id_salt("reasons").max_height(ui.available_height() * 0.4).auto_shrink([false, true]).show(ui, |ui| {
            for r in reasons {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&r.at).color(ORANGE).strong());
                    ui.label(&r.reason);
                });
            }
        });
    }
    ui.separator();
    if restart {
        editor.push(Command::Restart(Which::Id(id)));
    }
}

/// How tall the plot of the frames' times is.
const PLOT: f32 = 150.0;

/// The times of the last frames.
fn plot(ui: &mut egui::Ui, id: u64, times: &[(f64, f64)], want: Option<f64>) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), PLOT));
    if !ui.is_rect_visible(rect) {
        ui.allocate_rect(rect, egui::Sense::hover());
        return;
    }
    let points: PlotPoints = times.iter().map(|(ago, took)| [-ago, 1e3 * took]).collect();
    let name = |at: &HoverPosition| match at {
        HoverPosition::NearDataPoint { position: p, .. } => Some(format!("{:.2} ms, {:.1} s ago", p.y, -p.x)),
        HoverPosition::Elsewhere { .. } => None,
    };
    Plot::new(("times", id))
        .height(PLOT)
        .include_y(0.0)
        .include_x(-SEEN.as_secs_f64())
        .include_x(0.0)
        .x_axis_label("seconds (0: now)")
        .custom_y_axes(vec![AxisHints::new_y().label("ms").label_spacing(egui::Rangef::new(8.0, 14.0))])
        .allow_scroll(false)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_boxed_zoom(false)
        .allow_axis_zoom_drag(false)
        .label_formatter(name)
        .show(ui, |p| {
            p.line(Line::new("frame time", points).color(BLUE).width(1.5));
            if let Some(w) = want {
                p.hline(HLine::new("wanted", 1e3 / w).color(ORANGE).width(1.0));
            }
        });
}

/// A header's text, cut where there is no more room.
fn cut(ui: &egui::Ui, text: &str, colour: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.into(), egui::TextStyle::Body.resolve(ui.style()), colour);
    job.wrap = TextWrapping::truncate_at_width(ui.available_width() - 2.0 * ui.spacing().indent);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// A group, folded or not.
fn group(editor: &Editor, ui: &mut egui::Ui, g: &Group, pushed: &mut Vec<Command>, inside: impl FnOnce(&mut egui::Ui, &mut Vec<Command>)) {
    let key = format!("status/{}", g.key);
    let open = editor.section(&key, g.open);
    let text = format!("{}   {}", g.title, g.summary);
    let title = cut(ui, &text, ui.visuals().text_color());
    let whole = !title.elided;
    let r = CollapsingHeader::new(title).id_salt(&key).open(Some(open)).show(ui, |ui| inside(ui, pushed));
    if r.header_response.clicked() {
        pushed.push(Command::Section(key, !open));
    }
    if !whole {
        r.header_response.tip(text);
    }
}

/// Every open program's status.
pub fn pane(editor: &mut Editor, ui: &mut egui::Ui) {
    if editor.graphs.is_empty() {
        ui.label("No program is open.");
        return;
    }
    let mut pushed = vec![];
    let mut wanted = false;
    ScrollArea::vertical().id_salt("status").auto_shrink(false).show(ui, |ui| {
        for open in &editor.graphs {
            let name = open.name(&editor.graphs);
            let key = format!("status/graph {name}");
            let state = open.session.state();
            let shown = editor.section(&key, true);
            let said = format!("{name}   {state}");
            let title = cut(ui, &said, colour(&state));
            let r = CollapsingHeader::new(title).id_salt(("status", open.id)).open(Some(shown)).show(ui, |ui| {
                ui.push_id(open.id, |ui| {
                    let runs_another = matches!(state, State::NotAsShown(_));
                    if matches!(state, State::Failed(_)) && ui.button("↻ restart").clicked() {
                        pushed.push(Command::Restart(Which::Id(open.id)));
                    }
                    if runs_another {
                        ui.weak("What follows is of the last program that compiled.");
                    }
                    for g in report::groups(open, &editor.library, editor.disk.now()) {
                        group(editor, ui, &g, &mut pushed, |ui, pushed| {
                            match g.key {
                                "frames" => {
                                    let times = open.session.times();
                                    if !times.is_empty() {
                                        plot(ui, open.id, &times, open.session.judged().0);
                                    }
                                }
                                "kept" if ui.button("clear").tip("removes every build kept on disk: the next that is needed is built anew").clicked() => {
                                    pushed.push(Command::ClearBuilds);
                                }
                                "data" if ui.button("clear").tip("removes all data nodes keep on disk, and no build: what is needed again is made anew").clicked() => {
                                    pushed.push(Command::ClearData);
                                }
                                _ => {}
                            }
                            if let Some((item, _)) = table::draw(ui, g.key, g.columns, &g.rows) {
                                pushed.push(Command::PickIn(Which::Id(open.id), item));
                            }
                        });
                    }
                });
            });
            wanted |= shown;
            if r.header_response.clicked() {
                pushed.push(Command::Section(key, !shown));
            }
            r.header_response.tip(said);
        }
    });
    editor.wanted.disk |= wanted;
    // What is shown changes as time passes, also with no frame given.
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    pushed.into_iter().for_each(|c| editor.push(c));
}
