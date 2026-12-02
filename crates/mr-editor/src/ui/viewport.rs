//! The view: a tile per output of every open graph's program that an observer shows.
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2};

use super::{Ui, colour, keys};
use mr_parts::sink::Sink;

use crate::{
    boundary::{Checked, percent},
    command::{Command, Which},
    editor::Editor,
    session::State,
    values,
};

/// A tile's picture, of the session's frame it counts.
pub struct Picture {
    texture: TextureHandle,
    frame: u64,
}

/// One tile: a graph, and an output its program gives (`None`: none yet).
struct Tile {
    graph: u64,
    name: String,
    output: Option<(String, String)>,
}

/// The shape a frame is thought to have where its tile decides.
const ASPECT: f32 = 1.6;

/// How many columns keep `n` tiles in `size` nearest a frame's shape.
fn columns(n: usize, size: Vec2) -> usize {
    let area = |cols: usize| {
        let (w, h) = (size.x / cols as f32, size.y / n.div_ceil(cols) as f32);
        w.min(h * ASPECT)
    };
    (1..=n.max(1)).max_by(|a, b| area(*a).total_cmp(&area(*b))).unwrap_or(1)
}

impl Ui {
    /// Every tile of the open graphs.
    fn tiles(&mut self, editor: &Editor) -> Vec<Tile> {
        let mut tiles = vec![];
        for o in &editor.graphs {
            let name = o.name(&editor.graphs);
            let outputs = o.session.outputs();
            let viewed = |name: &str, shows: bool| o.around.goes(name, shows) == Sink::Window;
            let shown: Vec<_> = outputs.iter().filter(|v| self.shown.shows(&v.ty) && viewed(&v.name, true)).collect();
            // All goes elsewhere, or is nothing to be shown: nothing but what is wrong is said.
            let elsewhere = !outputs.is_empty() && outputs.iter().all(|v| o.around.sinks.iter().any(|s| s.0 == v.name && s.1 != Sink::Window));
            let runs = matches!(o.session.state(), State::Runs { .. } | State::Building | State::Compiling { .. });
            if shown.is_empty() && !(elsewhere && runs) {
                tiles.push(Tile { graph: o.id, name: name.clone(), output: None });
            }
            for v in shown {
                tiles.push(Tile { graph: o.id, name: name.clone(), output: Some((v.name.clone(), v.ty.clone())) });
            }
        }
        tiles
    }

    pub fn view(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Color32::from_gray(18));
        ui.allocate_rect(all, Sense::hover());
        self.flying = false;
        let tiles = self.tiles(editor);
        if tiles.is_empty() {
            let why = if editor.graphs.is_empty() { "No graph is open: 📂 Open" } else { "No output goes to the view" };
            ui.painter().text(all.center(), Align2::CENTER_CENTER, why, FontId::proportional(18.0), Color32::GRAY);
            return;
        }
        let visible: Vec<usize> = match editor.view.large {
            Some(n) if n < tiles.len() => vec![n],
            _ => (0..tiles.len()).collect(),
        };
        let cols = columns(visible.len(), all.size());
        let size = all.size() / Vec2::new(cols as f32, visible.len().div_ceil(cols) as f32);
        let mut sized = vec![];
        for (k, &i) in visible.iter().enumerate() {
            let min = all.min + Vec2::new((k % cols) as f32, (k / cols) as f32) * size;
            let mut rect = Rect::from_min_size(min, size);
            if visible.len() > 1 {
                rect = rect.shrink(2.0);
            }
            let ppp = ui.ctx().pixels_per_point();
            let snap = |p: Pos2| (p * ppp).round() / ppp;
            let rect = Rect::from_min_max(snap(rect.min), snap(rect.max));
            // A graph's frames are of the size of its first tile's; those of a graph whose frames
            // are not shown stay of the last.
            let given = editor.graphs.iter().any(|o| o.id == tiles[i].graph && !o.session.outputs().is_empty());
            let sizes = tiles[i].output.is_some() || !given;
            if sizes && !sized.contains(&tiles[i].graph) {
                sized.push(tiles[i].graph);
                let pixels = (rect.size() * ppp).round();
                if let Some(o) = editor.graphs.iter_mut().find(|o| o.id == tiles[i].graph) {
                    o.session.shown_at([pixels.x as u32, pixels.y as u32]);
                }
            }
            self.tile(editor, ui, &tiles[i], rect, tiles.len());
        }
    }

    fn tile(&mut self, editor: &mut Editor, ui: &mut egui::Ui, tile: &Tile, rect: Rect, tiles: usize) {
        let label = tile.output.as_ref().map(|o| &o.0);
        let id = ui.id().with(("tile", tile.graph, label));
        let r = ui.interact(rect, id, Sense::click_and_drag());
        if keys::FLY.clicked_at_all(&r) || keys::LOOK.started(&r) {
            r.request_focus();
        }
        if r.has_focus() {
            self.flying = true;
            let own = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, own));
            if !keys::tile(editor, ui, tile.graph, tiles) {
                r.surrender_focus();
                self.flying = false;
            }
        }
        if keys::LOOK.dragged(&r) {
            let look = r.drag_delta() * 0.004;
            if look != Vec2::ZERO {
                editor.push(Command::Fly { go: [0.0; 3], turn: [look.x as f64, -look.y as f64] });
            }
        }
        if r.hovered() {
            let wheel = ui.input(|i| keys::SPEED.turned(i));
            if wheel != 0.0 {
                editor.push(Command::Speed((editor.speed * 1.1f64.powf(wheel as f64 / 40.0)).clamp(0.1, 10_000.0)));
            }
        }
        let overlays = editor.view.overlays;
        let exact = editor.view.exact;
        let speed = editor.speed;
        let held = editor.held;
        let Some(open) = editor.graphs.iter_mut().find(|o| o.id == tile.graph) else { return };
        let session = &mut open.session;
        let painter = ui.painter_at(rect);
        let mut said = vec![];
        if let Some((name, ty)) = &tile.output {
            let (frame, size) = (session.counts().1, session.size());
            let key = (tile.graph, name.clone());
            let output = session.outputs().iter().find(|o| o.name == *name);
            if let Some(output) = output.filter(|_| self.pictures.get(&key).is_none_or(|p| p.frame != frame)) {
                match values::picture(output, size) {
                    Ok(image) => {
                        let rgb: Vec<u8> = image.rgb.iter().flatten().copied().collect();
                        let image = egui::ColorImage::from_rgb([image.w as usize, image.h as usize], &rgb);
                        match self.pictures.get_mut(&key) {
                            Some(p) => {
                                p.texture.set(image, TextureOptions::NEAREST);
                                p.frame = frame;
                            }
                            None => {
                                let texture = ui.ctx().load_texture(format!("{}/{name}", tile.graph), image, TextureOptions::NEAREST);
                                self.pictures.insert(key.clone(), Picture { texture, frame });
                            }
                        }
                    }
                    Err(why) => {
                        self.pictures.remove(&key);
                        said.push((format!("not shown: {why}"), Color32::GRAY));
                    }
                }
            }
            if let Some(p) = self.pictures.get(&key) {
                let ppp = ui.ctx().pixels_per_point();
                let pixels = p.texture.size_vec2();
                let fit = (rect.size() / pixels).min_elem();
                let size = if exact { pixels / ppp } else { pixels * fit };
                let min = ((rect.center() - size / 2.0) * ppp).round() / ppp;
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                painter.image(p.texture.id(), Rect::from_min_size(min, size), uv, Color32::WHITE);
            }
            let mut line = format!("{} · {name} · {ty}", tile.name);
            if let Some((fps, seconds)) = session.speed() {
                line += &format!("   {fps:.0} fps  {:.2} ms", seconds * 1e3);
            }
            said.insert(0, (line, Color32::WHITE));
        } else {
            said.push((tile.name.clone(), Color32::WHITE));
        }
        if let Some(paced) = session.paced() {
            said.push((paced, Color32::LIGHT_GRAY));
        }
        let state = session.state();
        if !matches!(state, State::Runs { .. }) {
            said.push((state.to_string(), colour(&state)));
        }
        if let Some((name, _)) = &tile.output {
            let features = session.status().and_then(|s| s.features.iter().find(|f| f.output == *name));
            if let Some(f) = features.filter(|f| !f.left_out.is_empty()) {
                said.push((format!("left out: {}", f.left_out.join(", ")), super::ORANGE));
            }
            match session.checked() {
                Some(Checked::Done { outputs, .. }) => {
                    let mine = outputs.iter().find(|o| o.0 == *name);
                    said.extend(mine.map(|(_, equal, total)| (format!("{} as the reference", percent(*equal, *total)), Color32::WHITE)));
                }
                Some(c) => said.push((c.to_string(), Color32::GRAY)),
                None => {}
            }
        } else if matches!(state, State::Runs { .. }) {
            said.push(("gives nothing an observer shows".into(), Color32::GRAY));
        }
        if r.has_focus() {
            let held = if held { " · worlds held (P)" } else { "" };
            said.push((format!("flying at {speed:.1}/s · Esc gives the keyboard back{held}"), Color32::LIGHT_GRAY));
        }
        // A failure is said whatever is hidden.
        let failed = matches!(state, State::Failed(_));
        if overlays || failed {
            let mut y = rect.min.y + 4.0;
            for (line, colour) in said {
                let galley = painter.layout(line, FontId::monospace(12.0 * super::text_scale(ui)), colour, (rect.width() - 16.0).max(40.0));
                let back = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, y), galley.size() + Vec2::new(8.0, 4.0));
                painter.rect_filled(back, 2.0, Color32::from_black_alpha(170));
                painter.galley(back.min + Vec2::new(4.0, 2.0), galley, colour);
                y = back.max.y + 1.0;
            }
            if failed {
                let at = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, y + 2.0), Vec2::new(80.0, 22.0));
                if ui.put(at, egui::Button::new("↻ restart")).clicked() {
                    editor.push(Command::Restart(Which::Id(tile.graph)));
                }
            }
        }
        let edge = if r.has_focus() { Stroke::new(2.0, Color32::from_rgb(120, 170, 255)) } else { Stroke::new(1.0, Color32::from_gray(50)) };
        painter.rect_stroke(rect, 0.0, edge, StrokeKind::Inside);
    }
}
