//! The one picker of every list of choices: a filter, the entries in groups, what cannot fit
//! last with why. The arrows move, Enter picks, Escape closes.
use egui::{Color32, FontId, Popup, PopupCloseBehavior, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};

use super::{ORANGE, keys, knobs};
use crate::{
    choose::{self, Choice, Entry, Group},
    command::{Ask, Asked, Command},
    editor::Editor,
};

/// The least width; it grows to fit its entries, up to the window's.
const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 430.0;
const ROW: f32 = 20.0;

/// What the open picker keeps.
#[derive(Default)]
pub struct Picker {
    /// Which opening it is of.
    of: u64,
    filter: String,
    /// The entry the keys are at.
    at: usize,
    offset: f32,
    /// What it lists, as of a filter and a change of the graph.
    groups: Vec<Group>,
    listed: Option<(String, u64, usize)>,
    /// The width its entries ask for.
    width: f32,
}

/// A row of the list.
enum Row<'a> {
    Group(&'a Group),
    Entry(usize, &'a Entry),
}

/// What the choice is of, in words.
fn title(choice: &Choice) -> String {
    match choice {
        Choice::Node { wire: None, .. } => "a new node of".into(),
        Choice::Node { wire: Some(crate::gesture::Loose::From(e)), .. } => format!("a new node taking {e}, of"),
        Choice::Node { wire: Some(crate::gesture::Loose::Into(e)), .. } => format!("a new node giving {e}, of"),
        Choice::Component { id } => format!("the component of {id}"),
        Choice::Input { .. } => "a new input node of type".into(),
        Choice::InputType { name } => format!("the type of {name}"),
        Choice::Output { .. } => "a new output node showing".into(),
        Choice::OutputFrom { name } => format!("{name} shows"),
        Choice::Kernel { id } => format!("the kernel of {id}"),
        Choice::Api { id } => format!("the API of {id}"),
        Choice::Devices { id } => format!("the devices of {id}"),
        Choice::KernelDevices { name } => format!("the devices of kernel {name}"),
        Choice::NewKernel { name } => format!("the device of the new kernel {name}"),
        Choice::World { input } => format!("the world feeding {input}"),
        Choice::Goes { output } => format!("{output} goes to"),
        Choice::Reference => "the graph frames are checked against".into(),
        Choice::File { beside: false } => "open".into(),
        Choice::File { beside: true } => "open beside".into(),
        Choice::Copy => "open a copy".into(),
    }
}

impl Picker {
    /// Draws the open picker, if one is, at `pos`.
    pub fn draw(&mut self, editor: &mut Editor, ui: &Ui, pos: Pos2) {
        let Some((count, Ask { asked: Asked::Pick(choice), filter, .. })) = editor.asked.clone() else {
            *self = Picker::default();
            return;
        };
        if self.of != count {
            *self = Picker { of: count, filter, ..Picker::default() };
        }
        let version = editor.shown().map_or(0, |o| o.doc.version());
        let now = (self.filter.clone(), version, editor.heads.len());
        if self.listed.as_ref() != Some(&now) {
            editor.read_heads(&self.filter);
            // Typed, the keys are at the first that fits.
            if self.listed.as_ref().is_none_or(|l| l.0 != self.filter) {
                (self.at, self.offset) = (0, 0.0);
            }
            self.groups = choose::filtered(&choose::groups(&editor.offer(&self.filter), &choice), &self.filter);
            self.listed = Some(now);
            let entries = self.groups.iter().flat_map(|g| &g.entries);
            self.width = entries.map(|e| wanted(ui, e)).fold(WIDTH, f32::max);
        }
        let width = self.width.min(ui.ctx().content_rect().width() - 2.0 * MARGIN);
        let mut open = true;
        let mut picked = None;
        Popup::new(ui.id().with(("picker", count)), ui.ctx().clone(), pos, ui.layer_id())
            .open_bool(&mut open)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(width)
            .show(|ui| picked = self.inside(ui, &choice, width));
        if let Some(key) = picked {
            editor.push(Command::Choose(key));
        } else if !open {
            // The click beside it may have asked for another.
            editor.queue.precede(Command::Dismiss);
        }
    }

    fn inside(&mut self, ui: &mut Ui, choice: &Choice, width: f32) -> Option<String> {
        ui.set_width(width);
        let tall = ROW * super::text_scale(ui);
        let key = |g: keys::Gesture| g.taken(ui.ctx());
        let step = key(keys::NEXT_ENTRY) as isize - key(keys::LAST_ENTRY) as isize + 12 * (key(keys::PAGE_DOWN) as isize - key(keys::PAGE_UP) as isize);
        let enter = key(keys::CHOOSE);
        ui.label(RichText::new(title(choice)).color(knobs::DIM));
        let edit = TextEdit::singleline(&mut self.filter).hint_text("filter").desired_width(f32::INFINITY);
        let field = ui.add(edit);
        if !field.has_focus() {
            field.request_focus();
        }
        let groups = std::mem::take(&mut self.groups);
        let mut rows = vec![];
        for g in &groups {
            if !g.name.is_empty() {
                rows.push(Row::Group(g));
            }
            rows.extend(g.entries.iter().map(|e| Row::Entry(0, e)));
        }
        let mut count = 0;
        for r in &mut rows {
            if let Row::Entry(k, _) = r {
                *k = count;
                count += 1;
            }
        }
        let mut picked = None;
        if count == 0 {
            ui.weak("nothing has these words");
        } else {
            self.at = self.at.saturating_add_signed(step).min(count - 1);
            // What the keys are at stays in view.
            let place = rows.iter().position(|r| matches!(r, Row::Entry(k, _) if *k == self.at)).unwrap_or(0) as f32 * tall;
            let high = HEIGHT.min(tall * rows.len() as f32);
            let mut list = ScrollArea::vertical().id_salt("list").max_height(HEIGHT).auto_shrink([false, true]);
            if step != 0 {
                let top = if place <= tall { 0.0 } else { place };
                self.offset = self.offset.clamp(place + tall - high, top.max(place + tall - high));
                list = list.vertical_scroll_offset(self.offset);
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            let out = list.show_rows(ui, tall, rows.len(), |ui, seen| {
                for r in &rows[seen] {
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tall), Sense::click());
                    match r {
                        Row::Group(g) => {
                            ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, &g.name, FontId::proportional(12.0 * super::text_scale(ui)), super::BLUE);
                            if !g.doc.is_empty() {
                                response.on_hover_text(&g.doc);
                            }
                        }
                        Row::Entry(k, e) => {
                            entry(ui, e, rect, *k == self.at, response.hovered());
                            if response.clicked() {
                                picked = Some(e.key.clone());
                            }
                            response.on_hover_ui(|ui| {
                                ui.strong(&e.text);
                                if !e.doc.is_empty() {
                                    ui.label(&e.doc);
                                }
                                if let Some(no) = &e.no {
                                    ui.label(RichText::new(no).color(ORANGE));
                                }
                            });
                        }
                    }
                }
            });
            self.offset = out.state.offset.y;
            if enter {
                picked = rows.iter().find_map(|r| match r {
                    Row::Entry(k, e) if *k == self.at => Some(e.key.clone()),
                    _ => None,
                });
            }
        }
        drop(rows);
        self.groups = groups;
        picked
    }
}

/// Kept free between the picker and the window's edges, and beside the scroll bar.
const MARGIN: f32 = 16.0;
/// Room left for what an entry says of itself, where it says something.
const SAID: f32 = 140.0;

/// The width an entry is drawn whole in: its name and marks, some of what it says.
fn wanted(ui: &Ui, e: &Entry) -> f32 {
    let s = super::text_scale(ui);
    let wide = |text: &str, size: f32| ui.painter().layout_no_wrap(text.into(), FontId::proportional(size * s), Color32::WHITE).size().x;
    let marks: f32 = e.marks.iter().map(|m| wide(m, 11.0) + 13.0).sum();
    let said = if e.no.is_some() || !e.doc.is_empty() { SAID } else { 0.0 };
    // As `entry` places them, and the scroll bar.
    24.0 + wide(e.text.lines().next().unwrap_or(""), 13.0) + 8.0 + marks + said + MARGIN
}

/// An entry: its name, its marks, then why it cannot fit or the start of what it says of itself.
fn entry(ui: &Ui, e: &Entry, rect: Rect, at: bool, hovered: bool) {
    let painter = ui.painter_at(rect);
    if at || hovered {
        painter.rect_filled(rect, 3.0, if at { Color32::from_rgb(44, 66, 104) } else { Color32::from_gray(50) });
    }
    let fits = e.no.is_none();
    let colour = if fits { knobs::BRIGHT } else { knobs::DIM };
    let s = super::text_scale(ui);
    let font = FontId::proportional(13.0 * s);
    let small = FontId::proportional(12.0 * s);
    let mut x = rect.min.x + 8.0;
    let middle = |x: f32, g: &egui::Galley| Pos2::new(x, rect.center().y - g.size().y / 2.0);
    if e.now {
        let g = painter.layout_no_wrap("✔".into(), small.clone(), super::GREEN);
        painter.galley(middle(x, &g), g, colour);
    }
    x += 16.0;
    let row = |text: &str, font: &FontId, colour: Color32, room: f32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.lines().next().unwrap_or("").into(), font.clone(), colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(1.0));
        painter.layout_job(job)
    };
    let wide = |text: &str| painter.layout_no_wrap(text.into(), font.clone(), colour).size().x;
    let text = choose::shortened(e.text.lines().next().unwrap_or(""), rect.max.x - x - 4.0, e.tail, wide);
    let g = painter.layout_no_wrap(text, font.clone(), colour);
    painter.galley(middle(x, &g), g.clone(), colour);
    x += g.size().x + 8.0;
    for mark in &e.marks {
        let g = painter.layout_no_wrap(mark.clone(), FontId::proportional(11.0 * s), knobs::DIM);
        let chip = Rect::from_min_size(Pos2::new(x, rect.min.y + 3.0), Vec2::new(g.size().x + 8.0, rect.height() - 6.0));
        painter.rect_stroke(chip, 3.0, Stroke::new(1.0, Color32::from_gray(95)), egui::StrokeKind::Inside);
        painter.galley(middle(x + 4.0, &g), g, knobs::DIM);
        x = chip.max.x + 5.0;
    }
    let (said, colour) = match &e.no {
        Some(no) => (no.as_str(), ORANGE.gamma_multiply(0.75)),
        None => (e.doc.as_str(), Color32::from_gray(120)),
    };
    let room = rect.max.x - x - 8.0;
    if room > 24.0 && !said.is_empty() {
        let g = row(said, &small, colour, room);
        painter.galley(middle(x + 2.0, &g), g, colour);
    }
}
