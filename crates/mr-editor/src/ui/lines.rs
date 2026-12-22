//! The lines of the boundary ([`Line`]), drawn alike on the canvas and in the inspector.
use crate::ui::tip::Tip;
use egui::{Color32, FontId, Id, Rect, RichText, Sense, Stroke, Ui, Vec2};

use super::knobs;
use crate::{
    boundary::Line,
    command::{Ask, Command},
    scene::{BODY, KNOB, MARK, ROW},
};

/// What drawing a line gave.
#[derive(Default)]
pub struct Did {
    pub commands: Vec<Command>,
    /// Why what is typed is no value.
    pub bad: Option<String>,
}

/// The line in `rect`, `scale` times as large as elsewhere; `at`: where on the canvas a picker
/// it opens is.
pub fn at(ui: &mut Ui, rect: Rect, id: Id, line: &Line, scale: f32, at: Option<[f32; 2]>) -> Did {
    let mut did = Did::default();
    let font = FontId::proportional(BODY * scale);
    let painter = ui.painter_at(rect.expand(1.0));
    let text = rect.left_top() + Vec2::new(MARK, 0.0) * scale;
    // Text that does something at a click.
    let button = |ui: &mut Ui, words: String, doc: &str| {
        let g = painter.layout_no_wrap(words, font.clone(), knobs::BRIGHT);
        let place = Rect::from_min_size(text + Vec2::new(0.0, (rect.height() - g.size().y) / 2.0), g.size());
        let r = ui.interact(place.expand(1.0), id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.hovered() {
            painter.line_segment([place.left_bottom(), place.right_bottom()], Stroke::new(1.0, knobs::BRIGHT));
        }
        painter.galley(place.min, g, knobs::BRIGHT);
        let clicked = r.clicked();
        if !doc.is_empty() {
            r.tip(doc);
        }
        clicked
    };
    match line {
        Line::Row(row) => {
            let set = knobs::at(ui, rect, id, &knobs::Row::of(row), scale);
            did.bad = set.bad;
            did.commands.extend(set.set.map(|s| row.set(s.value())));
            if set.mark {
                did.commands.extend(row.other.clone());
            }
        }
        Line::Said(words) => {
            let g = painter.layout(words.clone(), font, Color32::from_gray(160), rect.width() - MARK * scale + 2.0);
            painter.galley(text, g, knobs::DIM);
        }
        Line::Pick { text: words, choice } => {
            if button(ui, format!("{words} ⏷"), "") {
                did.commands.push(Command::Ask(Ask::pick(choice.clone(), at)));
            }
        }
        Line::Act { text: words, doc, does } => {
            if button(ui, format!("▶ {words}"), doc) {
                did.commands.push(does.clone());
            }
        }
    }
    did
}

/// The line in the flow of `ui`, the reasons under it.
pub(crate) fn flow(ui: &mut Ui, id: Id, line: &Line) -> Vec<Command> {
    let scale = super::text_scale(ui);
    if let Line::Said(words) = line {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(MARK);
            ui.label(RichText::new(words).color(Color32::from_gray(160)));
        });
        return vec![];
    }
    let height = if let Line::Row(_) = line { KNOB } else { ROW + 2.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height * scale), Sense::hover());
    let did = at(ui, rect, id, line, scale, None);
    let refused = if let Line::Row(row) = line { &row.refused[..] } else { &[] };
    // Why the value is refused in red; why what is typed is no value, in red on black.
    let mark = crate::explain::look(crate::explain::Key::RowRefused);
    for (r, typed) in refused.iter().map(|r| (r, false)).chain(did.bad.iter().map(|r| (r, true))) {
        let words = RichText::new(r).color(mark.words);
        ui.horizontal(|ui| {
            ui.add_space(MARK);
            ui.add(egui::Label::new(if typed { words.background_color(mark.fill) } else { words }).wrap());
        });
    }
    did.commands
}

/// A line's name: its row's, else its words.
pub fn name(line: &Line) -> &str {
    match line {
        Line::Row(r) => &r.name,
        Line::Said(t) | Line::Pick { text: t, .. } | Line::Act { text: t, .. } => t,
    }
}

/// The lines under each other.
pub fn all<'a>(ui: &mut Ui, id: Id, lines: impl IntoIterator<Item = &'a Line>) -> Vec<Command> {
    lines.into_iter().flat_map(|l| flow(ui, id.with(name(l)), l)).collect()
}
