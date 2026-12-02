//! The editor: graphs built, run, flown and looked into in a window. The graph is the document;
//! several may be open, each running in a renderer of its own.
//!
//! The document ([`doc`]) and the session running it ([`session`]) know no UI. The UI ([`ui`])
//! draws them and pushes commands ([`command`]); the editor ([`editor`]) makes them once a
//! frame. A script ([`script`]) plays the same commands.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub mod boundary;
pub mod choose;
pub mod command;
pub mod describe;
pub mod doc;
pub mod editor;
pub mod gesture;
pub mod layout;
pub mod prefs;
pub mod scene;
pub mod script;
pub mod session;
pub mod ui;
pub mod values;

use command::Command;
use editor::Editor;
use script::{Act, Script};

/// The variable naming a script to play.
const SCRIPT: &str = "MR_EDITOR_SCRIPT";
/// The variable saying after how many seconds to close.
const SECONDS: &str = "MR_EDITOR_SECONDS";

/// The window's content: the editor, its UI and the script played.
pub struct App {
    pub editor: Editor,
    ui: ui::Ui,
    script: Option<Script>,
    close_at: Option<Instant>,
}

impl App {
    /// With the graphs at `paths` open.
    pub fn new(paths: &[String], script: Option<Script>) -> App {
        let mut editor = Editor::default();
        for path in paths {
            editor.push(Command::Open { path: path.clone(), beside: false });
        }
        App { editor, ui: ui::Ui::default(), script, close_at: None }
    }

    /// Whether a script is played: what it opens and sizes is not kept.
    fn scripted(&self) -> bool {
        self.script.is_some()
    }

    /// Takes the pictures asked for, plays the script, makes the commands and lets the
    /// sessions go on.
    pub fn logic(&mut self, ctx: &egui::Context) {
        if let Some(script) = &mut self.script {
            for (path, image) in ui::shots(ctx) {
                script.shot();
                match save_png(&path, &image) {
                    Ok(()) => self.editor.say("", format!("saved {}", path.display())),
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        self.editor.say("", format!("{}: {e}", path.display()));
                    }
                }
            }
            for act in script.frame(self.editor.compiled()) {
                match act {
                    Act::Command(c) => self.editor.push(c),
                    Act::Shot(path) => ui::shoot(ctx, path),
                }
            }
        }
        if self.close_at.is_some_and(|t| Instant::now() >= t) {
            self.editor.push(Command::Leave);
        }
        for why in self.editor.frame() {
            if self.scripted() {
                eprintln!("the script: {why}");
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
        App::logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if !self.scripted() {
            prefs::keep_recent(storage, &self.editor.recent);
        }
    }

    fn persist_egui_memory(&self) -> bool {
        !self.scripted()
    }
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

/// Opens the editor with the graphs at `paths`; returns when it is closed.
pub fn run(paths: &[String]) -> Result<(), String> {
    let script = scripted()?;
    let seconds = std::env::var(SECONDS).ok().map(|s| s.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0).ok_or(format!("bad {SECONDS}={s}")));
    let close_at = seconds.transpose()?.map(|s| Instant::now() + Duration::from_secs_f64(s));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("MultiRenderer").with_app_id("multirenderer").with_inner_size([1600.0, 950.0]),
        persist_window: script.is_none(),
        persistence_path: prefs::path(),
        ..Default::default()
    };
    let mut app = App { close_at, ..App::new(paths, script) };
    let made = Box::new(move |cc: &eframe::CreationContext| {
        if let Some(storage) = cc.storage.filter(|_| !app.scripted()) {
            app.editor.recent = prefs::recent(storage);
        }
        Ok(Box::new(app) as Box<dyn eframe::App>)
    });
    eframe::run_native("multirenderer", options, made).map_err(|e| format!("cannot open a window: {e}"))
}
