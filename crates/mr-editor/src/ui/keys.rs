//! Keys and mouse gestures: one table, which what makes them reads and the Keys pane lists; the
//! window's shortcuts, and flying from a tile that has the keyboard.
use egui::{Context, Event, InputState, Key, KeyboardShortcut, Modifiers, PointerButton, Response, RichText, ScrollArea};

use super::{BLUE, panes::Pane};
use crate::{
    command::{Command, Which},
    editor::Editor,
    prefs::Scales,
};

/// Where a gesture is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Window,
    Panes,
    Canvas,
    View,
    Rows,
    Picker,
    Text,
    Lists,
}

impl On {
    const ALL: [(On, &'static str); 8] = [
        (On::Window, "everywhere"),
        (On::Panes, "panes"),
        (On::Canvas, "the graph's canvas"),
        (On::View, "a tile of the view"),
        (On::Rows, "values and names typed"),
        (On::Picker, "a picker"),
        (On::Text, "the graph's text"),
        (On::Lists, "the status, the library, the log"),
    ];
}

/// Where within its place a gesture is made: on the canvas, what the pointer is over. A
/// gesture of none is made anywhere in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Node,
    Port,
    Wire,
    Background,
    /// While a wire is dragged.
    Dragged,
    /// While it has the keyboard.
    Keyboard,
    /// A pane's tab, a dock's strip, the gap beside a dock.
    Tab,
    Strip,
    Gap,
    /// A value's row, its mark; while a value is typed.
    Row,
    Mark,
    Typing,
    /// In a list, a name naming a node or edge; a component of the library.
    Named,
    Component,
}

/// One way to make a gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    Key(Modifiers, Key),
    Modifier(Modifiers),
    Click(Modifiers, PointerButton),
    DoubleClick(PointerButton),
    Drag(Modifiers, PointerButton),
    Wheel,
    Pinch,
    /// The pointer rests there.
    Rest,
    /// What the system calls copying, pasting.
    Copy,
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gesture {
    pub on: On,
    /// Where within `on`; none: anywhere there.
    pub at: &'static [At],
    pub by: &'static [By],
    pub doc: &'static str,
    /// The commands of the script's table it runs, where it runs one.
    pub runs: &'static [&'static str],
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const COMMAND: Modifiers = Modifiers::COMMAND;
const LEFT: PointerButton = PointerButton::Primary;
const RIGHT: PointerButton = PointerButton::Secondary;
const MIDDLE: PointerButton = PointerButton::Middle;

macro_rules! gestures {
    ($($name:ident: $on:ident $(($($at:ident),*))? [$($by:expr),*] $doc:literal $(=> $($runs:literal),+)?;)*) => {
        $(pub const $name: Gesture = Gesture {
            on: On::$on, at: &[$($(At::$at),*)?], by: &[$($by),*], doc: $doc, runs: &[$($($runs),+)?]
        };)*
        /// Every gesture.
        pub const ALL: &[Gesture] = &[$($name),*];
    };
}

gestures! {
    SAVE: Window [By::Key(COMMAND, Key::S)] "save the shown graph (not while a tile has the keyboard)" => "save";
    UNDO: Window [By::Key(COMMAND, Key::Z)] "undo" => "undo";
    REDO: Window [By::Key(COMMAND.plus(SHIFT), Key::Z), By::Key(COMMAND, Key::Y)] "redo" => "redo";
    RESTART: Window [By::Key(NONE, Key::F5)] "restart the shown graph's renderer" => "restart";
    WORLDS: Window [By::Key(COMMAND, Key::W)] "pick the world feeding the shown graph's inputs" => "world";
    PAUSE: Window [By::Key(COMMAND, Key::P)] "pause every renderer (no frames, edits wait), or run it again" => "pause", "run";
    FULLSCREEN: Window [By::Key(NONE, Key::F11)] "the active pane (pressed in last) fullscreen, or not" => "fullscreen";
    LARGER: Window [By::Key(COMMAND, Key::Plus), By::Key(COMMAND, Key::Equals)] "a larger interface" => "scale";
    SMALLER: Window [By::Key(COMMAND, Key::Minus)] "a smaller interface" => "scale";
    UNSCALED: Window [By::Key(COMMAND, Key::Num0)] "the interface at its own size" => "scale";
    PALETTE: Window [By::Key(COMMAND, Key::K)] "the palette: every command, found by words typed" => "palette";

    MOVE_PANE: Panes (Tab) [By::Drag(NONE, LEFT)] "a tab: among the tabs of its group or another; to another dock; over the centre, into a window of its own" => "tab", "dock";
    PANE_MENU: Panes (Tab) [By::Click(NONE, RIGHT)] "a tab: where its pane can go";
    PEEK: Panes (Strip) [By::Rest] "a dock's strip: shows the dock until the pointer leaves";
    OPEN_DOCK: Panes (Strip) [By::Click(NONE, LEFT)] "a dock's strip: opens the dock" => "collapse";
    SIZE_DOCK: Panes (Gap) [By::Drag(NONE, LEFT)] "the gap beside a dock: its size" => "dock-size";

    PICK: Canvas (Node, Wire, Background) [By::Click(NONE, LEFT)] "select a node or wire; on the background, none" => "pick";
    PICK_ALSO: Canvas (Node, Wire) [By::Click(SHIFT, LEFT)] "select it too, or not any more" => "pick-also";
    PICK_ALL: Canvas (Background) [By::Drag(SHIFT, LEFT)] "on the background: select what a rectangle holds";
    PAN: Canvas (Background) [By::Drag(NONE, LEFT), By::Drag(NONE, MIDDLE), By::Drag(NONE, RIGHT)] "on the background: move the view" => "look";
    ZOOM: Canvas [By::Wheel, By::Pinch] "zoom about the pointer" => "zoom";
    FIT: Canvas (Background) [By::DoubleClick(LEFT)] "on the background: the whole graph" => "fit";
    MOVE_NODE: Canvas (Node) [By::Drag(NONE, LEFT)] "a node: move it and what is selected with it" => "move";
    RENAME: Canvas (Node) [By::DoubleClick(LEFT)] "a node: rename it" => "rename-node";
    WIRE: Canvas (Port) [By::Drag(NONE, LEFT)] "from a port or a wire's end: bind, rebind; dropped on nothing, unbind or a new node";
    DROP_WIRE: Canvas (Dragged) [By::Key(NONE, Key::Escape)] "let go of the wire dragged";
    MENU: Canvas (Node, Wire, Port, Background) [By::Click(NONE, RIGHT)] "what can be done with a node, wire, port or the background" => "menu";
    DELETE: Canvas [By::Key(NONE, Key::Delete)] "remove what is selected" => "delete";
    COPY: Canvas [By::Copy] "copy what is selected" => "copy";
    PASTE: Canvas [By::Paste] "paste what was copied" => "paste";
    DUPLICATE: Canvas [By::Key(COMMAND, Key::D)] "another of what is selected" => "duplicate";

    FLY: View [By::Click(NONE, LEFT)] "gives the tile the keyboard, for the keys below";
    LOOK: View [By::Drag(NONE, LEFT), By::Drag(NONE, RIGHT), By::Drag(NONE, MIDDLE)] "look around";
    SPEED: View [By::Wheel] "the speed flown at" => "speed";
    AHEAD: View (Keyboard) [By::Key(NONE, Key::W)] "fly ahead" => "fly";
    BACK: View (Keyboard) [By::Key(NONE, Key::S)] "fly backwards" => "fly";
    TO_LEFT: View (Keyboard) [By::Key(NONE, Key::A)] "fly to the left" => "fly";
    TO_RIGHT: View (Keyboard) [By::Key(NONE, Key::D)] "fly to the right" => "fly";
    UP: View (Keyboard) [By::Key(NONE, Key::Space)] "fly up" => "fly";
    DOWN: View (Keyboard) [By::Modifier(SHIFT)] "fly down" => "fly";
    FASTER: View (Keyboard) [By::Modifier(Modifiers::CTRL)] "held: five times as fast";
    TURN_LEFT: View (Keyboard) [By::Key(NONE, Key::ArrowLeft)] "turn left" => "fly";
    TURN_RIGHT: View (Keyboard) [By::Key(NONE, Key::ArrowRight)] "turn right" => "fly";
    TURN_UP: View (Keyboard) [By::Key(NONE, Key::ArrowUp)] "look up" => "fly";
    TURN_DOWN: View (Keyboard) [By::Key(NONE, Key::ArrowDown)] "look down" => "fly";
    LARGE: View (Keyboard) [
        By::Key(NONE, Key::Num1), By::Key(NONE, Key::Num2), By::Key(NONE, Key::Num3),
        By::Key(NONE, Key::Num4), By::Key(NONE, Key::Num5), By::Key(NONE, Key::Num6),
        By::Key(NONE, Key::Num7), By::Key(NONE, Key::Num8), By::Key(NONE, Key::Num9)
    ] "that tile large, or all" => "large";
    NEXT: View (Keyboard) [By::Key(NONE, Key::Tab)] "the next tile large" => "large";
    EXACT: View (Keyboard) [By::Key(NONE, Key::Z)] "one frame pixel per screen pixel, or scaled to fit" => "exact";
    OVERLAYS: View (Keyboard) [By::Key(NONE, Key::O)] "the tiles' texts, or not" => "overlays";
    HOLD: View (Keyboard) [By::Key(NONE, Key::P)] "hold the worlds' values, or let them go on" => "hold";
    CHECK: View (Keyboard) [By::Key(NONE, Key::C)] "check the frame shown against the reference renderer" => "check";
    RESTART_TILE: View (Keyboard) [By::Key(NONE, Key::R)] "restart the tile's renderer" => "restart";
    LEAVE: View (Keyboard) [By::Key(NONE, Key::Escape)] "leave fullscreen, the large tile, then give the keyboard back" => "dismiss";

    TYPE: Rows (Row) [By::Click(NONE, LEFT)] "type a value, or change it where there are few";
    SWITCH: Rows (Mark) [By::Click(NONE, LEFT)] "a field's mark: typed, or what drives it";
    TAKE: Rows (Typing) [By::Key(NONE, Key::Enter)] "set what was typed (so does a click elsewhere)";
    CANCEL: Rows (Typing) [By::Key(NONE, Key::Escape)] "leave it as it was";
    DEFAULT: Rows (Row) [By::Click(NONE, RIGHT)] "back to its default";

    NEXT_ENTRY: Picker [By::Key(NONE, Key::ArrowDown)] "the next entry";
    LAST_ENTRY: Picker [By::Key(NONE, Key::ArrowUp)] "the one before";
    PAGE_DOWN: Picker [By::Key(NONE, Key::PageDown)] "a page on";
    PAGE_UP: Picker [By::Key(NONE, Key::PageUp)] "a page back";
    FOLD: Picker [By::Key(NONE, Key::ArrowLeft)] "in the tree of graph files: fold the branch (at a file, its branch)";
    UNFOLD: Picker [By::Key(NONE, Key::ArrowRight)] "in the tree of graph files: open the branch";
    CHOOSE: Picker [By::Key(NONE, Key::Enter), By::Click(NONE, LEFT)] "pick the entry" => "choose";
    CLOSE: Picker [By::Key(NONE, Key::Escape)] "close it";

    GO_TO: Lists (Named) [By::Click(NONE, LEFT)] "a node's or edge's name, a line of the log naming one: select it on the canvas" => "pick";
    ADD: Lists (Component) [By::Drag(NONE, LEFT)] "a component of the library: onto the canvas, a node of it there" => "add-at";

    APPLY: Text [By::Key(COMMAND, Key::Enter)] "the graph as the text says, as one edit" => "replace";
}

impl By {
    fn name(&self) -> String {
        let with = |m: &Modifiers| {
            let names = [(m.ctrl || m.command, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")];
            names.iter().filter(|n| n.0).map(|n| n.1).collect::<String>()
        };
        let button = |b: &PointerButton| match b {
            PointerButton::Primary => "left",
            PointerButton::Secondary => "right",
            PointerButton::Middle => "middle",
            _ => "another",
        };
        match self {
            By::Key(m, k) => format!("{}{}", with(m), k.name()),
            By::Modifier(m) => with(m).trim_end_matches('+').into(),
            By::Click(m, b) => format!("{}{} click", with(m), button(b)),
            By::DoubleClick(b) => format!("{} double click", button(b)),
            By::Drag(m, b) => format!("{}{} drag", with(m), button(b)),
            By::Wheel => "wheel".into(),
            By::Pinch => "pinch".into(),
            By::Rest => "rest".into(),
            By::Copy => "Ctrl+C".into(),
            By::Paste => "Ctrl+V".into(),
        }
    }
}

impl By {
    /// What is held with it: Shift, Alt, Ctrl (Command as Ctrl).
    fn held(&self) -> [bool; 3] {
        let of = |m: &Modifiers| [m.shift, m.alt, m.ctrl || m.command];
        match self {
            By::Key(m, _) | By::Modifier(m) | By::Click(m, _) | By::Drag(m, _) => of(m),
            By::Copy | By::Paste => of(&COMMAND),
            _ => [false; 3],
        }
    }
}

/// The modifiers in the order [`By::held`] gives them, by name.
const HELD: [&str; 3] = ["Shift", "Alt", "Ctrl"];

/// The gestures of `on` made where `now` holds (a gesture of no place: anywhere there, but
/// while a wire is dragged), each with its ways made with what `mods` holds, in words ("left
/// click: select it"); then the modifiers that would make others there.
pub(crate) fn here(on: On, now: &[At], mods: Modifiers) -> (Vec<String>, Vec<&'static str>) {
    let held = |b: &By| b.held() == [mods.shift, mods.alt, mods.ctrl || mods.command];
    let place = |g: &&Gesture| g.at.is_empty() && !now.contains(&At::Dragged) || g.at.iter().any(|a| now.contains(a));
    // What is held with a modifier makes the window's gestures too.
    let any = mods.shift || mods.alt || mods.ctrl || mods.command;
    let all = ALL.iter().filter(|g| place(g) && g.on == on || any && g.on == On::Window);
    let mut said = vec![];
    let mut more = [false; 3];
    for g in all {
        let ways: Vec<String> = g.by.iter().filter(|b| held(b)).map(By::name).collect();
        if !ways.is_empty() {
            said.push(format!("{}: {}", ways.join(", "), g.doc));
        }
        g.by.iter().filter(|b| !held(b) && g.on == on).for_each(|b| b.held().iter().enumerate().for_each(|(i, h)| more[i] |= h));
    }
    (said, HELD.iter().zip(more).filter(|h| h.1).map(|h| *h.0).collect())
}

/// The keys and gestures running the script's command `name`, in words: those of every entry
/// of [`ALL`] naming it.
pub fn of(name: &str) -> Vec<String> {
    ALL.iter().filter(|g| g.runs.contains(&name)).map(Gesture::names).collect()
}

impl Gesture {
    /// Its keys and mouse buttons, in words.
    pub fn names(&self) -> String {
        self.by.iter().map(By::name).collect::<Vec<_>>().join(", ")
    }

    /// Its key was pressed, and is nobody else's then.
    pub fn taken(&self, ctx: &Context) -> bool {
        let take = |b: &By| match b {
            By::Key(m, k) => ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(*m, *k))),
            _ => false,
        };
        self.by.iter().any(take)
    }

    /// Which of its keys was pressed.
    pub(crate) fn which(&self, i: &InputState) -> Option<usize> {
        self.by.iter().position(|b| matches!(b, By::Key(m, k) if i.key_pressed(*k) && i.modifiers.command == m.command))
    }

    /// Its key was pressed.
    pub(crate) fn pressed(&self, i: &InputState) -> bool {
        self.which(i).is_some()
    }

    /// Its key is down: 1, else 0.
    pub fn held(&self, i: &InputState) -> f64 {
        let down = |b: &By| match b {
            By::Key(_, k) => i.key_down(*k),
            By::Modifier(m) => i.modifiers.contains(*m),
            _ => false,
        };
        self.by.iter().any(down) as i32 as f64
    }

    /// Its click or double click on `r`.
    pub fn clicked(&self, r: &Response) -> bool {
        let shift = r.ctx.input(|i| i.modifiers.shift);
        self.by.iter().any(|b| match b {
            By::Click(m, b) => r.clicked_by(*b) && m.shift == shift,
            By::DoubleClick(b) => r.double_clicked_by(*b),
            _ => false,
        })
    }

    /// Its click on `r`, whatever is held with it.
    pub(crate) fn clicked_at_all(&self, r: &Response) -> bool {
        self.by.iter().any(|b| matches!(b, By::Click(_, b) if r.clicked_by(*b)))
    }

    fn drags(&self, r: &Response, is: impl Fn(PointerButton) -> bool) -> bool {
        let shift = r.ctx.input(|i| i.modifiers.shift);
        self.by.iter().any(|b| matches!(b, By::Drag(m, b) if is(*b) && (!m.shift || shift)))
    }

    /// Its drag of `r` started.
    pub(crate) fn started(&self, r: &Response) -> bool {
        self.drags(r, |b| r.drag_started_by(b))
    }

    /// `r` is dragged so.
    pub(crate) fn dragged(&self, r: &Response) -> bool {
        self.drags(r, |b| r.dragged_by(b))
    }

    /// The wheel's turn.
    pub(crate) fn turned(&self, i: &InputState) -> f32 {
        if self.by.contains(&By::Wheel) { i.smooth_scroll_delta.y } else { 0.0 }
    }

    /// The factor pinched by.
    pub(crate) fn pinched(&self, i: &InputState) -> f32 {
        if self.by.contains(&By::Pinch) { i.zoom_delta() } else { 1.0 }
    }

    /// The text of a copy or paste among `events` (a copy's is empty).
    fn given(&self, events: &[Event]) -> Option<String> {
        events.iter().find_map(|e| match e {
            Event::Copy if self.by.contains(&By::Copy) => Some(String::new()),
            Event::Paste(text) if self.by.contains(&By::Paste) => Some(text.clone()),
            _ => None,
        })
    }
}

/// The Keys pane.
pub fn pane(ui: &mut egui::Ui) {
    ScrollArea::vertical().id_salt("keys").auto_shrink(false).show(ui, |ui| {
        for (on, name) in On::ALL {
            ui.add_space(4.0);
            ui.label(RichText::new(name).strong().color(BLUE));
            for g in ALL.iter().filter(|g| g.on == on) {
                ui.horizontal_top(|ui| {
                    let wide = 150.0 * super::text_scale(ui);
                    let names = egui::Label::new(RichText::new(g.names()).strong()).wrap();
                    ui.allocate_ui_with_layout([wide, 0.0].into(), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(wide);
                        ui.add(names);
                    });
                    ui.add(egui::Label::new(g.doc).wrap());
                });
            }
        }
    });
}

/// The window's shortcuts; `flying`: a tile has the keyboard (its keys are its own).
pub(crate) fn shortcuts(editor: &mut Editor, ctx: &Context, flying: bool) {
    let typing = ctx.egui_wants_keyboard_input();
    if !flying && SAVE.taken(ctx) {
        match editor.shown().is_some_and(|o| o.doc.path.is_some()) {
            true => editor.push(Command::Save),
            // No file yet: Save as asks for one.
            false => {
                ctx.data_mut(|d| d.insert_temp(super::toolbar::SAVE_AS.into(), "new.graph".to_string()));
            }
        }
    }
    if RESTART.taken(ctx) {
        editor.push(Command::Restart(Which::Shown));
    }
    if !flying && WORLDS.taken(ctx) && editor.shown().is_some() {
        editor.push(Command::Ask(crate::command::Ask::pick(crate::choose::Choice::Worlds, None)));
    }
    if !flying && PALETTE.taken(ctx) { editor.push(crate::palette::open()); }
    if PAUSE.taken(ctx) {
        editor.push(Command::Pause(!editor.paused));
    }
    if FULLSCREEN.taken(ctx) {
        editor.push(Command::Fullscreen(!editor.view.fullscreen));
    }
    let scale = editor.scales.interface;
    let to = |by: f32| ((scale + by) * 10.0).round() / 10.0;
    for (gesture, to) in [(LARGER, to(0.1)), (SMALLER, to(-0.1)), (UNSCALED, 1.0)] {
        if gesture.taken(ctx) {
            editor.push(Command::Scale(to.clamp(*Scales::RANGE.start(), *Scales::RANGE.end())));
        }
    }
    // A text being edited has its own undo.
    if !typing {
        let selected = editor.shown().is_some_and(|o| !o.selected.is_empty());
        if !flying && selected && DELETE.taken(ctx) {
            editor.push(Command::Delete);
        }
        if !flying && editor.docks.visible(Pane::GRAPH) {
            // The window gives copying and pasting as what they are, not as keys.
            let events = ctx.input(|i| i.events.clone());
            if selected && COPY.given(&events).is_some() {
                editor.push(Command::Copy);
            }
            if let Some(text) = PASTE.given(&events) {
                editor.push(Command::Paste { text: Some(text), at: None });
            }
            if DUPLICATE.taken(ctx) {
                editor.push(Command::Duplicate);
            }
        }
        if REDO.taken(ctx) {
            editor.push(Command::Redo);
        } else if UNDO.taken(ctx) {
            editor.push(Command::Undo);
        }
    }
}

/// The keys of the tile that has the keyboard, of graph `id`, the `tiles` of the view counted.
/// Whether it keeps the keyboard.
pub fn tile(editor: &mut Editor, ui: &egui::Ui, id: u64, tiles: usize) -> bool {
    ui.input(|i| {
        let axis = |a: Gesture, b: Gesture| a.held(i) - b.held(i);
        let go = [axis(AHEAD, BACK), axis(TO_RIGHT, TO_LEFT), axis(UP, DOWN)];
        let turn = [axis(TURN_RIGHT, TURN_LEFT), axis(TURN_UP, TURN_DOWN)];
        if go != [0.0; 3] || turn != [0.0; 2] {
            let dt = i.stable_dt.min(0.1) as f64;
            let length = go.iter().map(|g| g * g).sum::<f64>().sqrt().max(1.0);
            let far = editor.speed * dt * if FASTER.held(i) > 0.0 { 5.0 } else { 1.0 } / length;
            editor.push(Command::Fly { go: go.map(|g| g * far), turn: turn.map(|t| t * 1.8 * dt) });
        }
        if let Some(n) = LARGE.which(i).filter(|n| *n < tiles) {
            editor.push(Command::Large(if editor.view.large == Some(n) { None } else { Some(n) }));
        }
        if NEXT.pressed(i) {
            editor.push(Command::Large(Some(editor.view.large.map_or(0, |n| (n + 1) % tiles.max(1)))));
        }
        if RESTART_TILE.pressed(i) {
            editor.push(Command::Restart(Which::Id(id)));
        }
        if CHECK.pressed(i) {
            editor.push(Command::CheckNow(Which::Id(id)));
        }
        if EXACT.pressed(i) {
            editor.push(Command::Exact(!editor.view.exact));
        }
        if OVERLAYS.pressed(i) {
            editor.push(Command::Overlays(!editor.view.overlays));
        }
        if HOLD.pressed(i) {
            editor.push(Command::Hold(!editor.held));
        }
        match LEAVE.pressed(i) {
            true if editor.view.fullscreen => editor.push(Command::Fullscreen(false)),
            true if editor.view.large.is_some() => editor.push(Command::Large(None)),
            leaves => return !leaves,
        }
        true
    })
}
