//! What is kept between sessions, in the user's configuration directory (`multirenderer/`):
//! the files opened last and, by eframe, the window's place and the panes' sizes.
use std::path::PathBuf;

const RECENT: &str = "recent";

/// The file it is kept in; `None`: no configuration directory is known.
pub fn path() -> Option<PathBuf> {
    let dir = |v: &str| std::env::var_os(v).filter(|d| !d.is_empty()).map(PathBuf::from);
    let config = match cfg!(windows) {
        true => dir("APPDATA"),
        false => dir("XDG_CONFIG_HOME").or_else(|| Some(dir("HOME")?.join(".config"))),
    };
    Some(config?.join("multirenderer").join("editor.ron"))
}

pub fn recent(storage: &dyn eframe::Storage) -> Vec<PathBuf> {
    storage.get_string(RECENT).map_or(vec![], |s| s.lines().map(PathBuf::from).collect())
}

pub fn keep_recent(storage: &mut dyn eframe::Storage, recent: &[PathBuf]) {
    let lines: Vec<String> = recent.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    storage.set_string(RECENT, lines.join("\n"));
}
