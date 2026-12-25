//! The view: a tile per output and observed edge of every open program that goes there, but for
//! those taken out of it, each in a pane of its own.
use eframe::wgpu;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureId, TextureOptions, Vec2};

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use mr_core::{Stored, compile::Output};
use mr_parts::{image::Image, sink::Sink};

use super::{Ui, keys, panes::Pane, tile};

use crate::{
    command::{Command, Which},
    editor::Editor,
    files::{Then, Way},
    kept::Asked,
    said::{Kind, Said},
    session::State,
    values::{self, Column, Legend, Look, Shown},
    window::{self, Placed, Window, wordless},
};

/// A tile's picture: made on a thread of its own, shown once it is.
#[derive(Default)]
pub struct Picture {
    shown: Option<Drawn>,
    /// The next one.
    asked: Asked<Made>,
    /// The frames shown no more: large, they are let go of by the thread making the next.
    spent: Vec<Arc<Vec<Output>>>,
    /// The window's device could not open what the program of this number gave ([`Session::counts`]):
    /// it is asked for as words.
    ///
    /// [`Session::counts`]: crate::session::Session::counts
    refused: Option<u64>,
    /// Why the value comes as words, as said last.
    said: Option<String>,
}

/// A picture where the UI draws it from.
enum Texture {
    /// Handed to the window, of pixels made here.
    Loaded(TextureHandle),
    /// Made on the window's device.
    Placed(Placed),
}

impl Texture {
    fn id(&self) -> TextureId {
        match self {
            Texture::Loaded(t) => t.id(),
            Texture::Placed(t) => t.id(),
        }
    }

    fn size(&self) -> Vec2 {
        match self {
            Texture::Loaded(t) => t.size_vec2(),
            Texture::Placed(t) => t.size(),
        }
    }
}

/// What a picture is made of: the session's frame it counts, the look and the ramp's typed maximum.
type Source = (u64, Look, Option<f64>);

/// The picture shown.
struct Drawn {
    texture: Option<Texture>,
    made: Source,
    outputs: Arc<Vec<Output>>,
    /// The field it shows.
    field: Option<(Column, Legend)>,
    /// Why there is none.
    not: Option<String>,
}

/// What a thread made of a value.
enum Painted {
    /// An image, and the field it shows.
    Pixels(egui::ColorImage, Option<(Column, Legend)>),
    /// On the window's device.
    There(wgpu::Texture),
    /// None: the value is shown otherwise.
    Otherwise,
    /// None yet: its shared memory was not opened, the picture before stays.
    Unopened,
}

/// A picture made.
struct Made {
    of: Source,
    outputs: Arc<Vec<Output>>,
    image: Result<Painted, String>,
    /// Why no picture of it was made on the window's device, where one was to be.
    refused: Option<String>,
}

impl Made {
    /// The picture `of` says of output `name` of `outputs`, `stored` its stored form, `size` its
    /// grid where its writer states none. Of a value in shared memory it is made by `window`, on
    /// its device, where it is the observer's and no `words` are needed; else its words are read
    /// back first, and are among [`Made::outputs`] then.
    fn of(of: Source, mut outputs: Arc<Vec<Output>>, (name, stored): (&str, &Stored), size: Option<[u32; 2]>, window: Option<&Window>, words: bool) -> Made {
        let mut refused = None;
        let at = outputs.iter().position(|o| o.name == name);
        if let Some(at) = at.filter(|&at| wordless(&outputs[at])) {
            if let (Some(w), Look::Image, false) = (window, &of.1, words) {
                match w.paint(&outputs[at], size) {
                    Ok(texture) => return Made { of, outputs, image: Ok(Painted::There(texture)), refused },
                    Err(why) => refused = Some(why),
                }
            }
            match window::worded(&outputs[at], window) {
                Ok(worded) => {
                    let mut all = outputs.to_vec();
                    all[at] = worded;
                    outputs = Arc::new(all);
                }
                Err(why) => return Made { of, outputs, image: Ok(Painted::Unopened), refused: refused.or(Some(why)) },
            }
        }
        let image = match at.map(|at| values::show(&outputs[at], stored, &of.1, of.2, size)) {
            Some(Ok(Shown::Image(image))) => Ok(Painted::Pixels(painted(image), None)),
            Some(Ok(Shown::Field { image, column, legend })) => Ok(Painted::Pixels(painted(image), Some((column, legend)))),
            Some(Ok(Shown::Table)) | None => Ok(Painted::Otherwise),
            Some(Err(why)) => Err(why),
        };
        Made { of, outputs, image, refused }
    }
}

fn painted(image: Image) -> egui::ColorImage {
    egui::ColorImage::from_rgb([image.w as usize, image.h as usize], image.rgb.as_flattened())
}

/// A tile being saved: it shows its value as it was until the window's picture came.
pub(crate) struct Saving {
    graph: u64,
    output: String,
    /// The frame it is of.
    outputs: Arc<Vec<Output>>,
    path: PathBuf,
    since: Instant,
    /// Its words are written and the window's picture asked for.
    drawn: bool,
}

/// A picture of the window is wanted of a tile at this place.
struct Wanted {
    rect: Rect,
    path: PathBuf,
}

/// How long the window's picture is waited for.
const PATIENCE: Duration = Duration::from_secs(3);

/// What a tile shows.
#[derive(Clone)]
enum Of {
    /// An output or observed edge: its name and type.
    Value(String, String),
    /// An observed edge of open functions, and why they are not shown.
    Open(String, String),
    /// A value taken out of the View none came of yet: its name.
    Awaited(String),
    Nothing,
}

/// One tile: a program, and a value its program gives.
struct Tile {
    graph: u64,
    name: String,
    of: Of,
}

impl Tile {
    fn value(&self) -> Option<&str> {
        match &self.of {
            Of::Value(name, _) => Some(name),
            _ => None,
        }
    }

    /// The name of what it shows, if it is of one value.
    fn label(&self) -> Option<&str> {
        match &self.of {
            Of::Value(name, _) | Of::Open(name, _) | Of::Awaited(name) => Some(name),
            Of::Nothing => None,
        }
    }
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
    /// Every tile of pane `pane`: of the View, those of the open programs not taken out of it;
    /// else the one of the value taken out.
    fn tiles(&mut self, editor: &Editor, pane: Pane) -> Vec<Tile> {
        let mut tiles = vec![];
        let taken = editor.taken(pane);
        for o in editor.graphs.iter().filter(|o| taken.is_none_or(|t| t.0.id == o.id)) {
            let name = o.name(&editor.graphs);
            let outputs = o.session.outputs();
            let here = |name: &str| taken.map_or(o.around.apart(name).is_none(), |t| t.1 == name);
            let viewed = |name: &str| o.around.viewed(name) && here(name);
            let shown: Vec<_> = outputs.iter().filter(|v| viewed(&v.name)).collect();
            let handles = o.session.status().map_or(&[][..], |s| &s.handles);
            let open: Vec<_> = handles.iter().filter(|h| viewed(&h.0)).collect();
            // All goes elsewhere, or is nothing to be shown: nothing but what is wrong is said.
            let elsewhere = !outputs.is_empty() && shown.is_empty();
            let runs = matches!(o.session.state(), State::Runs { .. } | State::Building | State::Compiling { .. });
            if let (true, Some((_, output))) = (shown.is_empty() && open.is_empty(), taken) {
                tiles.push(Tile { graph: o.id, name: name.clone(), of: Of::Awaited(output.into()) });
            } else if shown.is_empty() && open.is_empty() && !(elsewhere && runs) {
                tiles.push(Tile { graph: o.id, name: name.clone(), of: Of::Nothing });
            }
            for v in shown {
                tiles.push(Tile { graph: o.id, name: name.clone(), of: Of::Value(v.name.clone(), v.ty.clone()) });
            }
            for (edge, handle) in open {
                let why = handle.as_ref().map_or_else(Clone::clone, |()| "its functions are called by the program outside; there is no value to show".into());
                tiles.push(Tile { graph: o.id, name: name.clone(), of: Of::Open(edge.clone(), why) });
            }
        }
        tiles
    }

    /// Pane `pane`: the View, or a value taken out of it.
    pub fn view(&mut self, editor: &mut Editor, ui: &mut egui::Ui, pane: Pane) {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Color32::from_gray(18));
        ui.allocate_rect(all, Sense::hover());
        let tiles = self.tiles(editor, pane);
        // The tiles counted, one shown large, are the View's.
        let counted = pane == Pane::VIEW;
        let visible: Vec<usize> = match editor.view.large.filter(|_| counted) {
            Some(n) if n < tiles.len() => vec![n],
            _ => (0..tiles.len()).collect(),
        };
        // Of a program with no value yet there is nothing to name: whatever it gives is asked for.
        let of = |t: &Tile| match &t.of {
            Of::Value(name, _) | Of::Awaited(name) => Some((t.graph, Some(name.clone()))),
            Of::Open(..) => None,
            Of::Nothing => Some((t.graph, None)),
        };
        let drawn: Vec<_> = if !counted || visible.len() < tiles.len() {
            visible.iter().filter_map(|&i| of(&tiles[i])).collect()
        } else {
            editor.graphs.iter().map(|o| (o.id, None)).collect()
        };
        editor.view.drawn.get_or_insert_default().extend(drawn);
        if tiles.is_empty() {
            let why = match editor.graphs.is_empty() {
                true => "No program is open: 📂 Open",
                false if editor.docks.taken().is_empty() => "No output goes to the view",
                false => "Every output shown is in a pane of its own",
            };
            ui.painter().text(all.center(), Align2::CENTER_CENTER, why, FontId::proportional(18.0), Color32::GRAY);
            return;
        }
        let cols = columns(visible.len(), all.size());
        let size = all.size() / Vec2::new(cols as f32, visible.len().div_ceil(cols) as f32);
        for (k, &i) in visible.iter().enumerate() {
            let min = all.min + Vec2::new((k % cols) as f32, (k / cols) as f32) * size;
            let mut rect = Rect::from_min_size(min, size);
            if visible.len() > 1 {
                rect = rect.shrink(2.0);
            }
            let ppp = ui.ctx().pixels_per_point();
            let snap = |p: Pos2| (p * ppp).round() / ppp;
            let rect = Rect::from_min_max(snap(rect.min), snap(rect.max));
            // A program's frames are of the size of the tile of the first of its values drawn,
            // whatever pane that is in; those of a program whose frames are not shown stay of the
            // last.
            let open = editor.graphs.iter().find(|o| o.id == tiles[i].graph);
            let given = open.is_some_and(|o| !o.session.outputs().is_empty());
            if let Some(o) = open.filter(|_| tiles[i].value().is_some() || !given) {
                let pixels = (rect.size() * ppp).round();
                let at = o.doc.graph().outputs.iter().position(|g| Some(g.0.as_str()) == tiles[i].label()).unwrap_or(usize::MAX);
                let sized = self.sizes.entry(o.id).or_insert((at, [pixels.x as u32, pixels.y as u32]));
                if at < sized.0 {
                    *sized = (at, [pixels.x as u32, pixels.y as u32]);
                }
            }
            self.tile(editor, ui, &tiles[i], rect, counted.then_some((i, tiles.len())));
        }
    }

    /// `counted`: its number among the View's tiles, and theirs; none in a pane of its own.
    fn tile(&mut self, editor: &mut Editor, ui: &mut egui::Ui, tile: &Tile, rect: Rect, counted: Option<(usize, usize)>) {
        let label = tile.label();
        let id = ui.id().with(("tile", tile.graph, label));
        let r = ui.interact(rect, id, Sense::click_and_drag());
        if keys::FLY.clicked_at_all(&r) || keys::LOOK.started(&r) {
            r.request_focus();
        }
        if r.has_focus() {
            self.flying = true;
            let own = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, own));
            if !keys::tile(editor, ui, tile.graph, counted.map_or(0, |c| c.1)) {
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
        let mut did = vec![];
        let open = editor.graphs.iter().find(|o| o.id == tile.graph);
        let value = open.zip(tile.value()).and_then(|(o, name)| o.session.outputs().iter().find(|v| v.name == name).map(|v| (o, v)));
        // How it is shown, and its stored form.
        let shown = value.and_then(|(o, v)| {
            let stored = editor.library.value(v)?;
            let look = o.around.look(&v.name).cloned().unwrap_or_else(|| values::usual(v, &stored, editor.library.shows(&v.ty)));
            let max = if let Look::Field(f) = &look { o.around.max(&v.name, f) } else { None };
            Some((stored, look, max))
        });
        let tabled = shown.as_ref().is_some_and(|s| s.1 == Look::Table);
        if r.hovered() && !tabled {
            let wheel = ui.input(|i| keys::SPEED.turned(i));
            if wheel != 0.0 {
                did.push(Command::Speed((editor.speed * 1.1f64.powf(wheel as f64 / 40.0)).clamp(0.1, 10_000.0)));
            }
        }
        let overlays = editor.view.overlays;
        let exact = editor.view.exact;
        let speed = editor.speed;
        let held = editor.held;
        let Some(open) = editor.graphs.iter().find(|o| o.id == tile.graph) else { return };
        let session = &open.session;
        let painter = ui.painter_at(rect);
        let mut said = vec![];
        let mut line = match label {
            Some(name) => format!("{} · {name}", tile.name),
            None => tile.name.clone(),
        };
        if let Of::Value(_, ty) = &tile.of {
            line += &format!(" · {ty}");
            if let Some((fps, seconds)) = session.speed() {
                line += &format!("   {fps:.0} fps  {:.2} ms", seconds * 1e3);
            }
        }
        said.push((line, Color32::WHITE));
        if let Of::Open(_, why) = &tile.of {
            said.push((format!("cannot be shown: {why}"), super::ORANGE));
        }
        let key = value.map(|(_, v)| (tile.graph, v.name.clone()));
        if let Some(asked) = editor.view.to_save.take_if(|s| Some((s.0, &s.1)) == value.map(|(_, v)| (tile.graph, &v.name))) {
            // What is shown: a table shows the frame given, a picture the frame it was made of.
            let pictured = key.as_ref().filter(|_| !tabled).and_then(|k| self.pictures.get(k)).and_then(|p| p.shown.as_ref());
            let outputs = pictured.map_or_else(|| session.given(), |d| d.outputs.clone());
            self.saving = Some(Saving { graph: asked.0, output: asked.1, outputs, path: asked.2, since: Instant::now(), drawn: false });
        }
        let saving = self.saving.as_ref().filter(|s| Some((s.graph, s.output.as_str())) == key.as_ref().map(|k| (k.0, k.1.as_str())));
        let frozen = saving.map(|s| s.outputs.clone());
        let held_at = |f: &'_ Arc<Vec<Output>>| f.iter().position(|o| Some(o.name.as_str()) == tile.value());
        let value = value.map(|(_, v)| frozen.as_ref().and_then(|f| f.get(held_at(f)?)).unwrap_or(v));
        let mut pointed = None;
        // What of the value's way here is new: its words read back, a frame to ask for, why.
        let (mut worded, mut again, mut told, mut shared) = (None, false, None, None);
        if let (Some(v), Some((stored, look, max)), Some(key)) = (value, &shown, &key) {
            let ((program, frame), size) = (session.counts(), session.size());
            let pointed_by = editor.view.pointed.filter(|(t, _)| Some(*t) == counted.map(|c| c.0)).map(|p| p.1);
            let points = overlays && (pointed_by.is_some() || r.hover_pos().is_some() && !r.dragged());
            // The observer's picture alone is made of no words here.
            let words = *look != Look::Image || points || frozen.is_some();
            let picture = self.pictures.entry(key.clone()).or_default();
            if let Some(Made { of, outputs, image, refused }) = picture.asked.once() {
                let (mut texture, mut field, mut not) = match picture.shown.take() {
                    Some(d) => {
                        picture.spent.push(d.outputs);
                        (d.texture, d.field, None)
                    }
                    None => (None, None, None),
                };
                if let Some(why) = refused {
                    picture.refused = Some(program);
                    told = Some(why);
                }
                match image {
                    Ok(Painted::Pixels(image, shows)) => {
                        field = shows;
                        match &mut texture {
                            Some(Texture::Loaded(t)) => t.set(image, TextureOptions::NEAREST),
                            _ => texture = Some(Texture::Loaded(ui.ctx().load_texture(format!("{}/{}", key.0, key.1), image, TextureOptions::NEAREST))),
                        }
                    }
                    Ok(Painted::There(made)) => {
                        field = None;
                        match (&mut texture, &editor.window) {
                            (Some(Texture::Placed(t)), _) => t.set(&made),
                            (_, Some(w)) => texture = Some(Texture::Placed(Placed::new(w.clone(), &made))),
                            (_, None) => texture = None,
                        }
                    }
                    Ok(Painted::Otherwise) => (texture, field) = (None, None),
                    // The words come with the next frame, asked for though paused.
                    Ok(Painted::Unopened) => again = true,
                    Err(why) => (texture, field, not) = (None, None, Some(why)),
                }
                picture.shown = Some(Drawn { texture, made: of, outputs, field, not });
            }
            let refused = picture.refused == Some(program);
            let output = |d: &Drawn| d.outputs.iter().find(|o| o.name == v.name).cloned();
            let lacks = |d: &Drawn| words && !refused && output(d).is_some_and(|o| wordless(&o));
            let stale = picture.shown.as_ref().is_none_or(|p| (&p.made.1, p.made.2) != (look, *max) || p.made.0 != frame && frozen.is_none() || lacks(p));
            if stale {
                let of = (frame, look.clone(), *max);
                let outputs = frozen.clone().unwrap_or_else(|| session.given());
                let (name, stored, ctx, window) = (v.name.clone(), *stored, ui.ctx().clone(), editor.window.clone());
                let spent = std::mem::take(&mut picture.spent);
                picture.asked.ask(Some(Duration::ZERO), &editor.leaving, move || {
                    drop(spent);
                    let made = Made::of(of, outputs, (&name, &stored), size, window.as_deref(), words);
                    ctx.request_repaint();
                    made
                });
            }
            if !words && !refused && editor.window.as_ref().is_some_and(|w| w.shows(&v.ty)) {
                shared = Some((tile.graph, v.name.clone()));
            }
            told = told.or_else(|| v.instead.clone()).filter(|why| picture.said.as_ref() != Some(why));
            if told.is_some() {
                picture.said.clone_from(&told);
            }
            // Where it came without words, those read back with its picture, of the frame drawn.
            if wordless(v) {
                worded = picture.shown.as_ref().and_then(output).filter(|o| !wordless(o));
            }
            let v = worded.as_ref().unwrap_or(v);
            let drawn = picture.shown.as_ref();
            if let Some(why) = drawn.and_then(|d| d.not.as_ref()) {
                said.push((format!("not shown: {why}"), Color32::GRAY));
            }
            if let Some(texture) = drawn.filter(|_| *look != Look::Table).and_then(|d| d.texture.as_ref()) {
                let ppp = ui.ctx().pixels_per_point();
                let pixels = texture.size();
                let fit = (rect.size() / pixels).min_elem();
                let size = if exact { pixels / ppp } else { pixels * fit };
                let min = ((rect.center() - size / 2.0) * ppp).round() / ppp;
                let place = Rect::from_min_size(min, size);
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                painter.image(texture.id(), place, uv, Color32::WHITE);
                let under = r.hover_pos().filter(|at| place.contains(*at) && !r.dragged()).map(|at| {
                    let at = (at - place.min) / size * pixels;
                    [at.x as u32, at.y as u32]
                });
                let at = under.or(pointed_by);
                if let Some(at) = at
                    && let Some(e) = values::at(v, stored, at)
                {
                    let fields: Vec<_> = values::columns(stored).into_iter().map(|c| (c.of(e), c)).map(|(v, c)| (c, v)).collect();
                    let middle = min + (Vec2::new(at[0] as f32, at[1] as f32) + Vec2::splat(0.5)) / pixels * size;
                    pointed = Some((at, middle, fields));
                }
            }
        }
        let value = worded.as_ref().or(value);
        if let Some(paced) = session.paced() {
            said.push((paced, Color32::LIGHT_GRAY));
        }
        let state = session.state();
        // The run's state is marked on the picture.
        let mark = super::mark(&state, editor.paused);
        if let Some(name) = tile.value() {
            let features = session.status().and_then(|s| s.features.iter().find(|f| f.output == name));
            let left_out = features.map_or(vec![], |f| session.laid().left_out(f));
            if !left_out.is_empty() {
                said.push((format!("left out: {}", left_out.join(", ")), super::ORANGE));
            }
        } else if matches!((&tile.of, &state), (Of::Nothing, State::Runs { .. })) {
            said.push(("gives no value".into(), Color32::GRAY));
        }
        if r.has_focus() {
            let held = if held { " · worlds held (P)" } else { "" };
            said.push((format!("flying at {speed:.1}/s · Esc gives the keyboard back{held}"), Color32::LIGHT_GRAY));
        }
        // A failure is said whatever is hidden.
        let failed = matches!(state, State::Failed(_));
        let scale = super::text_scale(ui);
        let picture = key.as_ref().and_then(|k| self.pictures.get(k));
        let field = picture.and_then(|p| p.shown.as_ref()?.field.as_ref()).map(|(c, l)| (c, l));
        let picture_shown = picture.is_some_and(|p| p.shown.is_some());
        let mut y = rect.min.y + 4.0;
        if overlays || failed {
            let mut room = rect.width() - 16.0;
            if let (true, Some(v), Some((stored, look, _))) = (overlays, value, &shown) {
                let shows = tile::Shows { output: v, stored, image: editor.library.shows(&v.ty), look, field };
                let (commands, wide) = tile::menu(ui, rect, open, &shows);
                did.extend(commands);
                room -= wide + 8.0;
            }
            for (line, colour) in said {
                let galley = painter.layout(line, FontId::monospace(12.0 * scale), colour, room.max(40.0));
                let back = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, y), galley.size() + Vec2::new(8.0, 4.0));
                painter.rect_filled(back, 2.0, Color32::from_black_alpha(170));
                painter.galley(back.min + Vec2::new(4.0, 2.0), galley, colour);
                y = back.max.y + 1.0;
            }
            if failed {
                let at = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, y + 2.0), Vec2::new(80.0, 22.0));
                if ui.put(at, egui::Button::new("↻ restart")).clicked() {
                    did.push(Command::Restart(Which::Id(tile.graph)));
                }
                y = at.max.y + 2.0;
            }
        }
        if let (true, Some(v), Some((stored, ..))) = (tabled, value, &shown) {
            tile::table(ui, Rect::from_min_max(Pos2::new(rect.min.x, y + 3.0), rect.max), id.with("table"), v, stored);
        }
        if overlays {
            let marked = field.zip(pointed.as_ref()).and_then(|((c, _), p)| p.2.iter().find(|f| f.0 == *c).map(|f| f.1));
            let legend = field.map(|(c, l)| tile::legend(&painter, rect, c, l, marked, scale));
            if let Some((at, middle, fields)) = &pointed {
                painter.circle_stroke(*middle, 5.0, Stroke::new(2.5, Color32::BLACK));
                painter.circle_stroke(*middle, 5.0, Stroke::new(1.0, Color32::WHITE));
                tile::element(&painter, rect, *at, fields, field.map(|f| f.0.name.as_str()), legend, scale);
            }
        }
        // Not on a picture being saved: the window's picture of the tile is the saved one.
        if let Some(m) = mark.filter(|_| frozen.is_none()) {
            painter.rect_stroke(rect, 0.0, Stroke::new(3.0, m.colour), StrokeKind::Inside);
            let room = (rect.width() - 24.0).max(40.0);
            let galley = painter.layout(m.label, FontId::proportional(13.0 * scale), Color32::BLACK, room);
            let at = Pos2::new(rect.min.x + 6.0, rect.max.y - 6.0 - galley.size().y - 4.0);
            let back = Rect::from_min_size(at, galley.size() + Vec2::new(10.0, 4.0));
            painter.rect_filled(back, 3.0, m.colour);
            painter.galley(back.min + Vec2::new(5.0, 2.0), galley, Color32::BLACK);
        }
        let edge = if r.has_focus() { Stroke::new(2.0, Color32::from_rgb(120, 170, 255)) } else { Stroke::new(1.0, Color32::from_gray(50)) };
        painter.rect_stroke(rect, 0.0, edge, StrokeKind::Inside);
        if editor.hints && (r.contains_pointer() || r.has_focus()) {
            let at: &[keys::At] = if r.has_focus() { &[keys::At::Keyboard] } else { &[] };
            let what = format!("a tile of the view: {}", label.unwrap_or("no value"));
            super::hint::draw(ui, rect, keys::On::View, Some(&super::hint::Under::at(at, what)));
        }
        did.into_iter().for_each(|c| editor.push(c));
        editor.view.shared.extend(shared);
        editor.view.again.extend(again.then_some(tile.graph));
        if let (Some(why), Some(name)) = (told, tile.value()) {
            editor.note(&tile.name, Said::new(Kind::Other, name, format!("output {name} comes as words, not in the GPU's shared memory: {why}")));
        }
        if frozen.is_some() {
            let ready = tabled || picture_shown;
            self.save(editor, ui, rect, &tile.name, ready);
        }
    }

    /// Goes on saving the tile in `rect`: its words at once, its picture once the window's came.
    fn save(&mut self, editor: &mut Editor, ui: &egui::Ui, rect: Rect, graph: &str, ready: bool) {
        let Some(s) = &mut self.saving else { return };
        if !s.drawn && ready {
            s.drawn = true;
            let words = s.path.with_extension("words");
            let Some(output) = s.outputs.iter().find(|o| o.name == s.output) else { return };
            let of = output.extent.map_or(String::new(), |[w, h]| format!(" ({w} x {h})"));
            let (outputs, name, to, of_graph, window) = (s.outputs.clone(), s.output.clone(), words.clone(), graph.to_string(), editor.window.clone());
            editor.files.put(&words, Way::Write, move || {
                let output = outputs.iter().find(|o| o.name == name).expect("found");
                let done = window::worded(output, window.as_deref()).and_then(|o| mr_parts::sink::deliver(&o, &Sink::File(to.clone()), None));
                Box::new(move |e: &mut Editor| {
                    done?;
                    e.note(&of_graph, Said::new(Kind::File, "", format!("saved {}{of}", to.display())));
                    Ok(())
                }) as Then
            });
            let wanted = Wanted { rect, path: s.path.clone() };
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(wanted)));
        }
        ui.ctx().request_repaint();
        let shot = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { user_data, image, .. } => {
                    let wanted = user_data.data.as_ref()?.downcast_ref::<Wanted>()?;
                    (wanted.path == s.path).then(|| image.region(&wanted.rect, Some(i.pixels_per_point())))
                }
                _ => None,
            })
        });
        let done = match shot {
            Some(image) => {
                crate::save_picture(editor, graph, s.path.clone(), image);
                self.saving = None;
                return;
            }
            None if s.since.elapsed() > PATIENCE => format!("{}: the window gave no picture", s.path.display()),
            None => return,
        };
        editor.note(graph, Said::new(Kind::File, "", done));
        self.saving = None;
    }
}
