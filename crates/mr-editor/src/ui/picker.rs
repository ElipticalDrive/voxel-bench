//! The one picker of every list of choices: a filter, the entries in groups, what cannot fit
//! last with why. The arrows move, Enter picks, Escape closes.
use crate::ui::tip::Tip;
use egui::{Color32, FontId, Popup, PopupCloseBehavior, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};

use super::{ORANGE, keys, knobs};
use crate::{
    choose::{self, Card, Chip, Choice, Entry, Group, Twig},
    command::{Ask, Asked, Command},
    editor::Editor,
};

/// The least width; it grows to fit its entries, up to the window's.
const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 430.0;
/// The size a window of graph files opens at.
const WINDOW: [f32; 2] = [1000.0, 700.0];
const ROW: f32 = 20.0;
/// A row's height where entries are drawn small beside their names.
const SKETCHED: f32 = 30.0;
/// The most room the chips take before they scroll.
const CHIPS: f32 = 110.0;

/// What the open picker keeps.
#[derive(Default)]
pub(crate) struct Picker {
    /// Which opening it is of.
    of: u64,
    filter: String,
    /// The entry the keys are at.
    at: usize,
    /// Typed and not moved since: the keys stay at the first file that fits.
    first: bool,
    offset: f32,
    /// What it lists, as of a filter and a change of the graph.
    groups: Vec<Group>,
    listed: Option<(String, u64, usize, Vec<Fact>)>,
    /// The facet values chosen: only entries having every one are listed.
    chosen: Vec<Fact>,
    /// Every facet value of what it lists, each counted over what is left.
    chips: Vec<Chip>,
    /// The facets opened past their folded values.
    open: Vec<String>,
    /// The width its entries ask for.
    width: f32,
    /// The card of the graph file hovered, else of the one the keys are at once they moved,
    /// shown beside the list.
    card: Option<Card>,
    /// Whether the keys moved since the pointer last moved.
    keyed: bool,
    /// The branches of the tree of kinds folded or opened against their default.
    toggled: Vec<String>,
    /// Whether the graph files are listed, as the editor keeps it; and a click on `tree | list`.
    list: bool,
    /// How the list is ordered, as the editor keeps it; and a click on a header over it.
    sort: choose::Sort,
    ordered: Option<choose::Sort>,
    flip: Option<bool>,
    /// Shown in a window of its own.
    windowed: bool,
}

/// A facet and a value of it.
type Fact = (String, String);

/// A row of the list: a group's name, an entry (its index among the rows the keys go to, its
/// depth in the tree), a branch of the tree of kinds (its index).
enum Row<'a> {
    Group(&'a Group),
    Entry(usize, usize, &'a Entry),
    Branch(usize, Twig<'a>),
}

impl Row<'_> {
    fn at(&self) -> Option<usize> {
        match self {
            Row::Group(_) => None,
            Row::Entry(k, ..) | Row::Branch(k, _) => Some(*k),
        }
    }
}

/// How far in a row of depth one is drawn.
const INDENT: f32 = 14.0;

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
        Choice::Unit { id } => format!("the unit of {id}"),
        Choice::Api { id } => format!("the API of {id}"),
        Choice::Devices { id } => format!("the devices of {id}"),
        Choice::UnitDevices { name } => format!("the devices of unit {name}"),
        Choice::NewUnit { name } => format!("the device of the new unit {name}"),
        Choice::Worlds => "the world feeding every input it can".into(),
        Choice::Goes { output } => format!("{output} goes to"),
        Choice::Reference => "the graph frames are checked against".into(),
        Choice::File { beside: false } => "open".into(),
        Choice::File { beside: true } => "open beside".into(),
        Choice::Copy => "open a copy".into(),
        Choice::Palette { line, .. } => if line.is_empty() { "a command".into() } else { line.clone() },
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
        self.list = editor.picker_list;
        self.sort = editor.picker_sort;
        let version = editor.shown().map_or(0, |o| o.doc.version());
        let now = (self.filter.clone(), version, editor.heads.len(), self.chosen.clone());
        if self.listed.as_ref() != Some(&now) {
            editor.read_heads(&self.filter);
            // Typed, the keys are at the first that fits.
            if self.listed.as_ref().is_none_or(|l| l.0 != self.filter) {
                (self.at, self.offset, self.first) = (0, 0.0, true);
            }
            let all = editor.groups(&self.filter, &choice);
            self.groups = choose::having(&choose::filtered(&all, &self.filter), &self.chosen);
            self.chips = choose::chips(&all, &self.groups);
            self.listed = Some(now);
            let entries = self.groups.iter().flat_map(|g| &g.entries);
            self.width = entries.map(|e| wanted(ui, e)).fold(WIDTH, f32::max);
        }
        let width = self.width.min(ui.ctx().content_rect().width() - 2.0 * MARGIN);
        let mut open = true;
        let mut picked = None;
        let hints = editor.hints;
        if choose::of_files(&choice) {
            self.window(ui.ctx(), &choice, (&mut open, &mut picked), hints);
        } else {
            let shown = Popup::new(ui.id().with(("picker", count)), ui.ctx().clone(), pos, ui.layer_id())
                .open_bool(&mut open)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .width(width)
                .show(|ui| {
                    picked = self.inside(ui, &choice, width, HEIGHT);
                    // An entry under the pointer: the hint line along the picker.
                    if hints {
                        super::hint::draw(ui, ui.min_rect(), super::keys::On::Picker, None);
                    }
                });
            if let (Some(shown), Some(card)) = (shown, &self.card) {
                card_beside(ui, shown.response.rect, card);
            }
        }
        if let Some(list) = self.flip.take() {
            editor.push(Command::PickerList(list));
        }
        if let Some(sort) = self.ordered.take() {
            editor.push(Command::PickerSort(sort));
        }
        if let Some(key) = picked {
            editor.push(Command::Choose(key));
        } else if !open {
            // The click beside it may have asked for another.
            editor.queue.precede(Command::Dismiss);
        }
    }

    /// A picker of graph files, in a window of its own: the list with room, the card of the
    /// file hovered or keyed beside it. A click keys an entry, a double click or Enter picks it;
    /// Escape or closing the window closes it, picking nothing.
    fn window(&mut self, ctx: &egui::Context, choice: &Choice, (open, picked): (&mut bool, &mut Option<String>), hints: bool) {
        let id = egui::ViewportId::from_hash_of("graph files");
        // As wide as its entries ask with the card beside, up to the editor's window.
        let wide = (self.width + CARD + 40.0).max(WINDOW[0]).min(ctx.content_rect().width() - 2.0 * MARGIN);
        let size = [wide, WINDOW[1]];
        let builder = crate::icon::viewport(&format!("MultiRenderer: {}", title(choice))).with_inner_size(size);
        ctx.show_viewport_immediate(id, builder, |ui, class| {
            if class == egui::ViewportClass::Immediate && ui.input(|i| i.viewport().close_requested()) {
                *open = false;
            }
            if keys::CLOSE.taken(ui.ctx()) {
                *open = false;
            }
            if class != egui::ViewportClass::Immediate {
                ui.set_min_size(size.into());
            }
            let all = ui.available_rect_before_wrap();
            let all = if class == egui::ViewportClass::Immediate { ui.max_rect().union(all) } else { all };
            ui.painter().rect_filled(all, 0.0, ui.visuals().panel_fill);
            let all = all.shrink(8.0);
            let card = (CARD + 16.0).min(all.width() - self.width.min(all.width()));
            let (list, beside) = all.split_left_right_at_x(all.max.x - card);
            let mut left = ui.new_child(egui::UiBuilder::new().id_salt("list").max_rect(list.with_max_x(list.max.x - 8.0)));
            self.windowed = true;
            let high = (list.height() - 160.0).max(4.0 * ROW);
            let width = left.available_width();
            *picked = self.inside(&mut left, choice, width, high);
            if hints {
                super::hint::draw(&left, left.min_rect(), super::keys::On::Picker, None);
            }
            if let Some(card) = &self.card {
                let mut right = ui.new_child(egui::UiBuilder::new().id_salt("card").max_rect(beside));
                ScrollArea::vertical().id_salt("card").show(&mut right, |ui| card_inside(ui, card));
            }
            ui.allocate_rect(all, Sense::hover());
        });
    }

    fn inside(&mut self, ui: &mut Ui, choice: &Choice, width: f32, height: f32) -> Option<String> {
        ui.set_width(width);
        let sketched = self.groups.iter().flat_map(|g| &g.entries).any(|e| e.sketch.is_some() || e.picture.is_some());
        let tall = if sketched { SKETCHED } else { ROW } * super::text_scale(ui);
        let key = |g: keys::Gesture| g.taken(ui.ctx());
        let step = key(keys::NEXT_ENTRY) as isize - key(keys::LAST_ENTRY) as isize + 12 * (key(keys::PAGE_DOWN) as isize - key(keys::PAGE_UP) as isize);
        let enter = key(keys::CHOOSE);
        // Taken before the filter is drawn, which would move its cursor by them.
        let kinds = self.groups.iter().flat_map(|g| &g.entries).any(|e| !e.kinds.is_empty());
        let tree = kinds && !self.list;
        let (fold, unfold) = if tree { (key(keys::FOLD), key(keys::UNFOLD)) } else { (false, false) };
        ui.label(RichText::new(title(choice)).color(knobs::DIM));
        let edit = TextEdit::singleline(&mut self.filter).hint_text("filter").desired_width(f32::INFINITY);
        let field = ui.add(edit);
        if !field.has_focus() {
            field.request_focus();
        }
        match chips(ui, &self.chips, &self.open, &self.chosen) {
            Some(Clicked::Chip(chip)) => self.chosen = choose::toggled(&self.chosen, &chip),
            Some(Clicked::Facet(facet)) => self.open = choose::toggled(&self.open, &facet),
            None => {}
        }
        let groups = std::mem::take(&mut self.groups);
        if kinds {
            ui.horizontal(|ui| {
                for (list, name) in [(false, "tree"), (true, "list")] {
                    if ui.selectable_label(self.list == list, name).clicked() && self.list != list {
                        self.flip = Some(list);
                    }
                }
            });
        }
        if kinds && self.list {
            // The header over the list: a click orders by it, again reverses.
            ui.horizontal(|ui| {
                ui.weak("order by");
                for by in choose::By::ALL {
                    let now = self.sort.by == by;
                    let arrow = if !now { "" } else if self.sort.down { " ▼" } else { " ▲" };
                    if ui.selectable_label(now, format!("{}{arrow}", by.word())).clicked() {
                        self.ordered = Some(self.sort.clicked(by));
                    }
                }
            });
        }
        let groups = if kinds && self.list { choose::sorted(&groups, self.sort) } else { groups };
        let mut rows = vec![];
        if tree {
            let narrowed = !self.filter.trim().is_empty() || !self.chosen.is_empty();
            for t in choose::tree(&groups, &self.toggled, narrowed) {
                rows.push(match t {
                    Twig::Leaf { depth, entry } => Row::Entry(0, depth, entry),
                    branch => Row::Branch(0, branch),
                });
            }
        } else {
            for g in &groups {
                if !g.name.is_empty() {
                    rows.push(Row::Group(g));
                }
                rows.extend(g.entries.iter().map(|e| Row::Entry(0, 0, e)));
            }
        }
        let mut count = 0;
        for r in &mut rows {
            if let Row::Entry(k, ..) | Row::Branch(k, _) = r {
                *k = count;
                count += 1;
            }
        }
        // Typed in the tree, the keys are at the file of that very name, else at the first that
        // fits, not at its branch, until moved.
        if tree && self.first && !self.filter.trim().is_empty() {
            let files = || rows.iter().filter_map(|r| if let Row::Entry(k, _, e) = r { Some((*k, e)) } else { None });
            let named = files().find(|(_, e)| std::path::Path::new(&e.text).file_stem().is_some_and(|n| n.eq_ignore_ascii_case(self.filter.trim())));
            self.at = named.or_else(|| files().next()).map_or(0, |(k, _)| k);
        }
        if tree && count > 0 {
            let at = self.at.min(count - 1);
            let place = rows.iter().position(|r| r.at() == Some(at)).unwrap_or(0);
            // At a file, folding folds its branch and goes to it.
            let (place, path, open) = match &rows[place] {
                Row::Entry(_, depth, _) => {
                    let parent = rows[..place].iter().rposition(|r| matches!(r, Row::Branch(_, Twig::Branch { depth: d, .. }) if d < depth));
                    match parent.map(|p| (p, &rows[p])) {
                        Some((p, Row::Branch(_, Twig::Branch { path, open, .. }))) => (p, Some(path.clone()), *open),
                        _ => (place, None, false),
                    }
                }
                Row::Branch(_, Twig::Branch { path, open, .. }) => (place, Some(path.clone()), *open),
                _ => (place, None, false),
            };
            if let Some(path) = path.filter(|_| (fold && open) || (unfold && !open) || (enter && matches!(rows[place], Row::Branch(..)) && rows[place].at() == Some(at))) {
                self.toggled = choose::toggled(&self.toggled, &path);
                self.at = rows[place].at().unwrap_or(at);
                self.first = false;
                drop(rows);
                self.groups = groups;
                ui.ctx().request_repaint();
                return None;
            }
        }
        let mut picked = None;
        self.card = None;
        if step != 0 {
            self.keyed = true;
        } else if ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
            self.keyed = false;
        }
        let mut hovered = None;
        if count == 0 {
            ui.weak("nothing has these words");
        } else {
            self.at = self.at.saturating_add_signed(step).min(count - 1);
            self.first &= step == 0;
            // What the keys are at stays in view.
            let place = rows.iter().position(|r| r.at() == Some(self.at)).unwrap_or(0) as f32 * tall;
            let high = height.min(tall * rows.len() as f32);
            let mut list = ScrollArea::vertical().id_salt("list").max_height(height).auto_shrink([false, true]);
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
                                response.tip(&g.doc);
                            }
                        }
                        Row::Branch(k, Twig::Branch { depth, path, name, count, open }) => {
                            branch(ui, rect.with_min_x(rect.min.x + *depth as f32 * INDENT), (name, *count, *open), *k == self.at, response.hovered());
                            if response.clicked() {
                                self.toggled = choose::toggled(&self.toggled, path);
                                self.at = *k;
                                self.first = false;
                            }
                        }
                        Row::Branch(..) => {}
                        Row::Entry(k, depth, e) => {
                            entry(ui, e, rect.with_min_x(rect.min.x + *depth as f32 * INDENT), *k == self.at, response.hovered());
                            // In a window a click keys it and a double click picks it; else a click picks it.
                            if response.double_clicked() || response.clicked() && !self.windowed {
                                picked = Some(e.key.clone());
                            } else if response.clicked() {
                                (self.at, self.keyed, self.first) = (*k, true, false);
                            }
                            if response.hovered() {
                                hovered = Some(*k);
                                super::hint::mark(ui, super::keys::On::Picker, super::hint::Under::at(&[], e.text.clone()));
                            }
                            if Card::of(e).is_some() && response.hovered() {
                                // Beside the list, which stays as it is.
                                continue;
                            }
                            response.tip_ui(|ui| {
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
            if let Some(k) = choose::carded(hovered, self.at, self.keyed) {
                self.card = rows.iter().find_map(|r| match r {
                    Row::Entry(j, _, e) if *j == k => Card::of(e),
                    _ => None,
                });
            }
            if enter {
                picked = rows.iter().find_map(|r| match r {
                    Row::Entry(k, _, e) if *k == self.at => Some(e.key.clone()),
                    _ => None,
                });
            }
        }
        drop(rows);
        self.groups = groups;
        picked
    }
}

/// What a click on the chips did.
enum Clicked {
    Chip(Fact),
    /// Opened or folded a facet.
    Facet(String),
}

/// The facet values as chips, by facet (the telling first, a facet of many values folded
/// behind a chip of how many more), each with how many entries left have it (dimmed at none);
/// what was clicked.
fn chips(ui: &mut Ui, chips: &[Chip], open: &[String], chosen: &[Fact]) -> Option<Clicked> {
    if chips.is_empty() {
        return None;
    }
    let mut clicked = None;
    let small = 11.0 * super::text_scale(ui);
    let shown = choose::shown(chips, open, chosen);
    ScrollArea::vertical().id_salt("chips").max_height(CHIPS).auto_shrink([false, true]).show(ui, |ui| {
        let mut k = 0;
        while k < shown.len() {
            let facet = match &shown[k] {
                choose::Shown::Chip(c) => c.facet.clone(),
                choose::Shown::More(f, _) | choose::Shown::Fold(f) => f.clone(),
            };
            let of = |s: &choose::Shown| match s {
                choose::Shown::Chip(c) => c.facet == facet,
                choose::Shown::More(f, _) | choose::Shown::Fold(f) => *f == facet,
            };
            let n = shown[k..].iter().take_while(|s| of(s)).count();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                ui.label(RichText::new(facet.as_str()).size(small).color(super::BLUE));
                for s in &shown[k..k + n] {
                    match s {
                        choose::Shown::Chip(c) => {
                            let on = chosen.iter().any(|x| x.0 == c.facet && x.1 == c.value);
                            let colour = if c.count == 0 && !on { Color32::from_gray(90) } else { knobs::BRIGHT };
                            let text = RichText::new(format!("{} {}", c.value, c.count)).size(small).color(colour);
                            if ui.add(egui::Button::selectable(on, text)).clicked() {
                                clicked = Some(Clicked::Chip((c.facet.clone(), c.value.clone())));
                            }
                        }
                        choose::Shown::More(f, more) => {
                            let text = RichText::new(format!("+{more}")).size(small).color(knobs::DIM);
                            if ui.add(egui::Button::new(text)).tip(format!("every {f}")).clicked() {
                                clicked = Some(Clicked::Facet(f.clone()));
                            }
                        }
                        choose::Shown::Fold(f) => {
                            let text = RichText::new("−").size(small).color(knobs::DIM);
                            if ui.add(egui::Button::new(text)).tip("fold").clicked() {
                                clicked = Some(Clicked::Facet(f.clone()));
                            }
                        }
                    }
                }
            });
            k += n;
        }
    });
    ui.separator();
    clicked
}

/// A card's width and its sketch's most height.
const CARD: f32 = 380.0;
const CARD_SKETCH: f32 = 240.0;

/// The card of a graph file beside the picker at `beside` (right of it, else left): its whole
/// description, its facts by facet, its graph drawn larger with its boxes' names.
fn card_beside(ui: &Ui, beside: Rect, card: &Card) {
    let room = ui.ctx().content_rect();
    let x = if beside.max.x + 8.0 + CARD + MARGIN <= room.max.x { beside.max.x + 8.0 } else { (beside.min.x - 8.0 - CARD - MARGIN).max(room.min.x) };
    egui::Area::new(ui.id().with("picker card")).order(egui::Order::Tooltip).fixed_pos(Pos2::new(x, beside.min.y)).interactable(false).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| card_inside(ui, card));
    });
}

/// What a card shows, in `ui`.
fn card_inside(ui: &mut Ui, card: &Card) {
    ui.set_width(CARD);
    if !card.description.is_empty() {
        ui.label(&card.description);
        ui.add_space(4.0);
    }
    let small = 12.0 * super::text_scale(ui);
    for (facet, values) in &card.facets {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(facet).size(small).color(super::BLUE));
            ui.label(RichText::new(values.join(", ")).size(small).color(knobs::BRIGHT));
        });
    }
    let left = ui.cursor().min + Vec2::new(0.0, 6.0);
    if let Some((rect, boxes, wires)) = card.placed([left.x, left.y], CARD, CARD_SKETCH) {
        let tints = card.sketch.as_ref().map_or(&[][..], |s| &s.1[..]);
        let rect = Rect::from_min_max(Pos2::new(rect[0], rect[1]), Pos2::new(rect[2], rect[3]));
        ui.allocate_rect(rect.expand2(Vec2::new(0.0, 3.0)), Sense::hover());
        draw(ui, rect, &boxes, &wires, tints, true);
    }
    if let Some(p) = &card.picture {
        let side = CARD_SKETCH.min(CARD);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        picture(ui, rect, p);
    }
}

/// A graph drawn small in `rect`: its boxes, tinted as on the canvas, and its wires.
fn sketch(ui: &Ui, rect: Rect, (sketch, tints): &(crate::sketch::Sketch, Vec<Option<String>>)) {
    let (boxes, wires) = sketch.placed([rect.min.x, rect.min.y, rect.max.x, rect.max.y]);
    let boxes: Vec<([f32; 4], String)> = boxes.into_iter().map(|b| (b, String::new())).collect();
    draw(ui, rect, &boxes, &wires, tints, false);
}

/// A world's picture in `rect`, its texture made once per picture and kept in egui's memory.
fn picture(ui: &Ui, rect: Rect, p: &crate::describe::Picture) {
    let id = egui::Id::new(("world picture", std::sync::Arc::as_ptr(p) as usize));
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let rgb: Vec<u8> = p.rgb.iter().flatten().copied().collect();
        let image = egui::ColorImage::from_rgb([p.w as usize, p.h as usize], &rgb);
        let t = ui.ctx().load_texture(format!("world picture {}", id.value()), image, egui::TextureOptions::NEAREST);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let square = Rect::from_center_size(rect.center(), Vec2::splat(rect.width().min(rect.height())));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter_at(rect).image(texture.id(), square, uv, Color32::WHITE);
}

/// Boxes (each with its name, written where it fits when `named`) and wires, clipped to `rect`.
fn draw(ui: &Ui, rect: Rect, boxes: &[([f32; 4], String)], wires: &[[[f32; 2]; 2]], tints: &[Option<String>], named: bool) {
    let painter = ui.painter_at(rect);
    for w in wires {
        painter.line_segment([Pos2::new(w[0][0], w[0][1]), Pos2::new(w[1][0], w[1][1])], Stroke::new(1.0, Color32::from_gray(120)));
    }
    let font = FontId::proportional(10.0 * super::text_scale(ui));
    for ((b, name), tint) in boxes.iter().zip(tints) {
        let fill = match tint {
            None => Color32::from_gray(110),
            Some(ty) => Color32::from_gray(110).lerp_to_gamma(super::canvas::type_colour(Some(ty)), 0.6),
        };
        let r = Rect::from_min_max(Pos2::new(b[0], b[1]), Pos2::new(b[2], b[3]));
        painter.rect_filled(r, 1.0, fill);
        if named && !name.is_empty() {
            let g = painter.layout_no_wrap(name.clone(), font.clone(), Color32::from_gray(20));
            if g.size().x + 4.0 <= r.width() && g.size().y <= r.height() {
                painter.galley(Pos2::new(r.center().x - g.size().x / 2.0, r.min.y + (r.height().min(20.0) - g.size().y) / 2.0), g, Color32::from_gray(20));
            }
        }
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
    let said = said + if e.sketch.is_some() || e.picture.is_some() { SKETCHED * s * WIDE + 8.0 } else { 0.0 };
    // As `entry` places them, and the scroll bar.
    24.0 + wide(e.text.lines().next().unwrap_or(""), 13.0) + 8.0 + marks + said + MARGIN
}

/// A sketch's width, in its row's heights.
const WIDE: f32 = 2.4;

/// An entry: its name, its marks, then why it cannot fit or the start of what it says of itself;
/// a graph file's graph drawn small at its right.
fn entry(ui: &Ui, e: &Entry, rect: Rect, at: bool, hovered: bool) {
    let painter = ui.painter_at(rect);
    if at || hovered {
        painter.rect_filled(rect, 3.0, if at { Color32::from_rgb(44, 66, 104) } else { Color32::from_gray(50) });
    }
    let mut rect = rect;
    if let Some(drawn) = &e.sketch {
        let wide = rect.height() * WIDE;
        let place = Rect::from_min_max(Pos2::new(rect.max.x - wide - 4.0, rect.min.y + 3.0), Pos2::new(rect.max.x - 4.0, rect.max.y - 3.0));
        sketch(ui, place, drawn);
        rect.max.x = place.min.x - 4.0;
    }
    if let Some(p) = &e.picture {
        let wide = rect.height() * WIDE;
        let place = Rect::from_min_max(Pos2::new(rect.max.x - wide - 4.0, rect.min.y + 3.0), Pos2::new(rect.max.x - 4.0, rect.max.y - 3.0));
        picture(ui, place, p);
        rect.max.x = place.min.x - 4.0;
    }
    let painter = ui.painter_at(rect);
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

/// A branch of the tree of kinds: folded or open, its name, how many files are under it.
fn branch(ui: &Ui, rect: Rect, (name, count, open): (&str, usize, bool), at: bool, hovered: bool) {
    let painter = ui.painter_at(rect);
    if at || hovered {
        painter.rect_filled(rect, 3.0, if at { Color32::from_rgb(44, 66, 104) } else { Color32::from_gray(50) });
    }
    let s = super::text_scale(ui);
    let text = format!("{} {name}  ({count})", if open { "▾" } else { "▸" });
    let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(13.0 * s), super::BLUE);
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 12.0).max(1.0));
    let g = painter.layout_job(job);
    painter.galley(egui::pos2(rect.min.x + 6.0, rect.center().y - g.size().y / 2.0), g, super::BLUE);
}
