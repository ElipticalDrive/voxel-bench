//! Keys: the window's shortcuts, and flying from a tile that has the keyboard.
use egui::{Event, Key, KeyboardShortcut, Modifiers};

use crate::{
    command::{Command, Pane, Which},
    editor::Editor,
};

/// The window's shortcuts; `flying`: a tile has the keyboard (its keys are its own).
pub fn shortcuts(editor: &mut Editor, ctx: &egui::Context, flying: bool) {
    let typing = ctx.egui_wants_keyboard_input();
    let pressed = |m: Modifiers, k| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
    if !flying && pressed(Modifiers::COMMAND, Key::S) {
        match editor.shown().is_some_and(|o| o.doc.path.is_some()) {
            true => editor.push(Command::Save),
            // No file yet: Save as asks for one.
            false => {
                ctx.data_mut(|d| d.insert_temp(super::toolbar::SAVE_AS.into(), true));
            }
        }
    }
    if pressed(Modifiers::NONE, Key::F5) {
        editor.push(Command::Restart(Which::Shown));
    }
    if pressed(Modifiers::NONE, Key::F11) {
        editor.push(Command::Fullscreen(!editor.view.fullscreen));
    }
    // A text being edited has its own undo.
    if !typing {
        if !flying && editor.shown().is_some_and(|o| !o.selected.is_empty()) && pressed(Modifiers::NONE, Key::Delete) {
            editor.push(Command::Delete);
        }
        if !flying && editor.panes.contains(&Pane::Graph) {
            // The window gives copying and pasting as what they are, not as keys.
            for e in ctx.input(|i| i.events.clone()) {
                match e {
                    Event::Copy if editor.shown().is_some_and(|o| !o.selected.is_empty()) => editor.push(Command::Copy),
                    Event::Paste(text) => editor.push(Command::Paste { text: Some(text), at: None }),
                    _ => {}
                }
            }
            if pressed(Modifiers::COMMAND, Key::D) {
                editor.push(Command::Duplicate);
            }
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            editor.push(Command::Redo);
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            editor.push(Command::Undo);
        }
    }
}

/// The keys of the tile that has the keyboard, of graph `id`, the `tiles` of the view counted.
/// Whether it keeps the keyboard.
pub fn tile(editor: &mut Editor, ui: &egui::Ui, id: u64, tiles: usize) -> bool {
    let mut keep = true;
    let (dt, modifiers, pressed, down) = ui.input(|i| {
        let held = |k| i.key_down(k) as i32 as f64;
        let axis = |a, b| held(a) - held(b);
        let go = [axis(Key::W, Key::S), axis(Key::D, Key::A), held(Key::Space) - i.modifiers.shift as i32 as f64];
        let turn = [axis(Key::ArrowRight, Key::ArrowLeft), axis(Key::ArrowUp, Key::ArrowDown)];
        let keys = [Key::Escape, Key::Tab, Key::R, Key::Z, Key::O, Key::P];
        let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        let pressed: Vec<Key> = keys.into_iter().filter(|k| i.key_pressed(*k)).collect();
        let digit = digits.iter().position(|k| i.key_pressed(*k));
        (i.stable_dt.min(0.1) as f64, i.modifiers, (pressed, digit), (go, turn))
    });
    let (go, turn) = down;
    if go != [0.0; 3] || turn != [0.0; 2] {
        let length = go.iter().map(|g| g * g).sum::<f64>().sqrt().max(1.0);
        let far = editor.speed * dt * if modifiers.ctrl { 5.0 } else { 1.0 } / length;
        editor.push(Command::Fly { go: go.map(|g| g * far), turn: turn.map(|t| t * 1.8 * dt) });
    }
    let (keys, digit) = pressed;
    if let Some(n) = digit.filter(|n| *n < tiles) {
        editor.push(Command::Large(if editor.view.large == Some(n) { None } else { Some(n) }));
    }
    for k in keys {
        match k {
            Key::Escape if editor.view.fullscreen => editor.push(Command::Fullscreen(false)),
            Key::Escape if editor.view.large.is_some() => editor.push(Command::Large(None)),
            Key::Escape => keep = false,
            Key::Tab => editor.push(Command::Large(Some(editor.view.large.map_or(0, |n| (n + 1) % tiles.max(1))))),
            Key::R => editor.push(Command::Restart(Which::Id(id))),
            Key::Z if !modifiers.command => editor.push(Command::Exact(!editor.view.exact)),
            Key::O => editor.push(Command::Overlays(!editor.view.overlays)),
            Key::P => editor.push(Command::Hold(!editor.held)),
            _ => {}
        }
    }
    keep
}
