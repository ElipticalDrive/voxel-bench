//! The editor: programs built, run, flown and looked into in a window. The program's source is the
//! document; several may be open, each running in a renderer of its own.
//!
//! The document ([`doc`]) and the session running it ([`session`]) know no UI. The UI ([`ui`])
//! draws them and pushes commands ([`command`]); the editor ([`editor`]) makes them once a
//! frame. A script ([`script`]) plays the same commands.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Every glyph or text drawn as a mark beside a program's lines, written once: a literal for
/// `concat!` (the rows of [`explain::MARKS`]) and the constants of [`explain`] drawn from.
macro_rules! glyph {
    (warning) => { "⚠" };
    (information) => { "ℹ" };
    (observed) => { "👁" };
    (open) => { "⏷" };
    (rounds) => { "↻" };
    (building) => { "◔ building" };
    (unchanged) => { "◌ unchanged" };
    (reads) => { "⬅" };
    (readers) => { "➡" };
    (folded) => { "⏵" };
    (opened) => { "▼" };
}

pub mod boundary;
pub mod catalogue;
pub mod chain;
pub mod choose;
pub mod command;
pub mod describe;
pub mod doc;
pub mod docks;
pub mod editor;
pub mod files;
pub mod gesture;
pub mod graphs;
pub mod icon;
pub mod kept;
pub mod prefs;
pub mod report;
pub mod said;
pub mod script;
pub mod session;
pub mod splice;
pub mod switched;
pub mod ui;
pub mod values;
pub mod window;
pub mod cost;
pub mod explain;
pub mod palette;
pub mod tour;

use command::Command;
use editor::Editor;
use mr_parts::paint::Turns;
use prefs::Store;
use said::{Kind, Said};
use script::{Act, Script};

/// The variable naming a script to play.
const SCRIPT: &str = "MR_EDITOR_SCRIPT";
/// Where eframe keeps the window's size and place.
const KEPT_WINDOW: &str = "window";
/// The variable saying after how many seconds to close.
const SECONDS: &str = "MR_EDITOR_SECONDS";

/// The window's content: the editor, its UI and the script played.
pub struct App {
    pub editor: Editor,
    ui: ui::Ui,
    script: Option<Script>,
    store: Option<Store>,
    close_at: Option<Instant>,
    /// Whether the window waits for the editor's answer to a close.
    closing: window::Closing,
    /// Whose turn it is to submit to the window's device.
    turns: Turns,
    /// The window is to be sized from its screen once the screen's size is known (no size of it
    /// is kept).
    pub sized_from_screen: bool,
}

/// The share of the screen a window opens at when no size of it is kept.
pub const SCREEN_SHARE: f32 = 0.8;

/// The size a window opens at on a screen of `monitor` points: a share of it, never larger than
/// it.
pub fn starting_size(monitor: egui::Vec2) -> egui::Vec2 {
    (monitor * SCREEN_SHARE).floor().min(monitor).max(egui::Vec2::ZERO)
}

impl App {
    /// With the programs at `paths` open, nothing kept; their renderers started by `launch`
    /// ([`session::Launch::default`]: in worker processes).
    pub fn new(paths: &[String], script: Option<Script>, launch: session::Launch) -> App {
        let mut editor = Editor::launched(launch);
        for path in paths {
            editor.push(Command::Open { path: path.clone(), beside: false });
        }
        // Before the window opens: its first frame has them.
        editor.settle();
        App { editor, ui: ui::Ui::default(), script, store: None, close_at: None, closing: Default::default(), turns: Turns::default(), sized_from_screen: false }
    }

    /// As it was left, with the programs at `paths` open in place of those that were, if any are
    /// named; kept in `dir` from then on; their renderers started by `launch`.
    pub fn kept(paths: &[String], script: Option<Script>, dir: PathBuf, launch: session::Launch) -> App {
        let mut app = App::new(&[], script, launch);
        let mut store = Store::at(dir);
        store.restore(&mut app.editor, paths);
        app.store = Some(store);
        app
    }

    /// Takes the pictures asked for, plays the script, makes the commands and lets the
    /// sessions go on.
    pub fn logic(&mut self, ctx: &egui::Context) {
        if let Some(script) = &mut self.script {
            for (path, image) in ui::shots(ctx) {
                script.shot();
                save_picture(&mut self.editor, "", path, image);
            }
            for act in script.frame(self.editor.compiled()) {
                match act {
                    Act::Command(c) => self.editor.push(c),
                    Act::Window([w, h]) => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h))),
                    Act::Shot(path) => ui::shoot(ctx, path),
                }
            }
        }
        if self.sized_from_screen
            && let Some(monitor) = ctx.input(|i| i.viewport().monitor_size).filter(|m| m.min_elem() > 0.0)
        {
            self.sized_from_screen = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(starting_size(monitor)));
        }
        if self.close_at.is_some_and(|t| Instant::now() >= t) {
            self.editor.push(Command::Leave);
        }
        for why in self.editor.frame() {
            if self.script.is_some() {
                eprintln!("the script: {why}");
            }
        }
        if self.editor.asking.is_some() {
            self.closing.set(false);
        }
        if let Some(store) = &mut self.store {
            match self.editor.leave {
                true => store.end(&mut self.editor),
                false => store.keep(&mut self.editor, false),
            }
        }
        if self.editor.leave {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let playing = self.script.as_ref().is_some_and(|s| !s.ended());
        if playing || self.editor.live() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Draws everything.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.ui.draw(&mut self.editor, ui);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Leaving waits for files written, which may be read back by the window's device first.
        self.turns.clone().without(|| App::logic(self, ctx));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn persist_egui_memory(&self) -> bool {
        self.store.is_some()
    }
}

/// Encodes `image` and writes it to `path` on a thread: said in the log of `graph` once
/// written, refused as a command is if it is not.
pub fn save_picture(editor: &mut Editor, graph: &str, path: PathBuf, image: impl Into<std::sync::Arc<egui::ColorImage>>) {
    let (graph, at, image) = (graph.to_string(), path.clone(), image.into());
    editor.files.put(&at, files::Way::Write, move || {
        let done = save_png(&path, &image).map_err(|e| format!("{}: {e}", path.display()));
        Box::new(move |e: &mut Editor| {
            done?;
            e.note(&graph, Said::new(Kind::File, "", format!("saved {}", path.display())));
            Ok(())
        }) as files::Then
    });
}

/// Saves the window's picture.
fn save_png(path: &std::path::Path, image: &egui::ColorImage) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = image.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    let written = encoder.write_header().and_then(|mut w| w.write_image_data(&rgb));
    written.map_err(|e| e.to_string())
}

/// The script the environment names.
fn scripted() -> Result<Option<Script>, String> {
    let Some(path) = std::env::var_os(SCRIPT).map(PathBuf::from) else {
        return Ok(None);
    };
    let said = |e: String| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(&path).map_err(|e| said(e.to_string()))?;
    Ok(Some(Script::new(script::parse(&text).map_err(said)?)))
}

/// Opens the editor with the programs at `paths`; returns when it is closed.
pub fn run(paths: &[String]) -> Result<(), String> {
    let script = scripted()?;
    let seconds = std::env::var(SECONDS).ok().map(|s| s.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0).ok_or(format!("bad {SECONDS}={s}")));
    let close_at = seconds.transpose()?.map(|s| Instant::now() + Duration::from_secs_f64(s));
    // A script keeps nothing, unless it is said where.
    let named = std::env::var_os(prefs::CONFIG).is_some_and(|d| !d.is_empty());
    let dir = prefs::dir_of(|v| std::env::var_os(v)).filter(|_| script.is_none() || named);
    let options = eframe::NativeOptions {
        viewport: icon::viewport("MultiRenderer").with_app_id("multirenderer").with_inner_size([1600.0, 950.0]),
        persist_window: dir.is_some(),
        persistence_path: dir.as_deref().map(prefs::eframe_file),
        wgpu_options: window::configuration(),
        ..Default::default()
    };
    let app = match dir {
        Some(dir) => App::kept(paths, script, dir, session::Launch::default()),
        None => App::new(paths, script, session::Launch::default()),
    };
    let mut app = App { close_at, ..app };
    // The window goes at once, whatever its renderers are at.
    let (leaving, closing, turns) = (app.editor.hand_over(), app.closing.clone(), app.turns.clone());
    let made = Box::new(move |cc: &eframe::CreationContext| {
        app.editor.window = cc.wgpu_render_state.clone().map(|state| window::Window::of(state, &app.turns));
        // A size kept wins; a script sizes its window itself.
        app.sized_from_screen = app.script.is_none() && cc.storage.is_none_or(|s| s.get_string(KEPT_WINDOW).is_none());
        Ok(Box::new(app) as Box<dyn eframe::App>)
    });
    let ran = window::open("multirenderer", options, made, closing, turns).map_err(|e| format!("cannot open a window: {e}"));
    leaving.wait();
    ran
}
