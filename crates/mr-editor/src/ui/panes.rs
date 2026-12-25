//! The panes, in one table: what each is called, where it starts and how it is drawn.
use super::Ui;
use crate::{
    docks::{Group, Place},
    editor::Editor,
};

/// A pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    /// One of the table, by its name.
    Of(&'static str),
    /// A value taken out of the View, by its number ([`Editor::taken`]).
    View(u32),
}

pub struct About {
    pub pane: Pane,
    pub icon: &'static str,
    pub title: &'static str,
    pub doc: &'static str,
    /// Where it is at the first start.
    pub home: Place,
    /// Drawn to its rectangle's edges.
    pub bare: bool,
    /// The size of a window of its own.
    pub window: [f32; 2],
    pub draw: fn(&mut Ui, &mut Editor, &mut egui::Ui, Pane),
}

pub(crate) static PANES: &[About] = &[
    About {
        pane: Pane::GRAPH,
        icon: "✏",
        title: "Graph",
        doc: "the shown program's canvas or, by the switch above it, its text",
        home: Place::Centre,
        bare: true,
        window: [1200.0, 800.0],
        draw: |u, e, ui, _| u.graph(e, ui),
    },
    About {
        pane: Pane::VIEW,
        icon: "👁",
        title: "View",
        doc: "what the open programs give, flown through",
        home: Place::Group(Group::Right),
        bare: true,
        window: [1000.0, 640.0],
        draw: |u, e, ui, p| u.view(e, ui, p),
    },
    About {
        pane: Pane::Of("inspector"),
        icon: "🔍",
        title: "Inspector",
        doc: "what is selected, in full",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |u, e, ui, _| u.inspector.draw(e, ui),
    },
    About {
        pane: Pane::Of("knobs"),
        icon: "🎛",
        title: "Knobs",
        doc: "every knob of the shown program, by node, with a filter",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |u, e, ui, _| u.settings.draw(e, ui),
    },
    About {
        pane: Pane::Of("chain"),
        icon: "⛓",
        title: "Post effects",
        doc: "the chain of post effects run after the programs, with their knobs: the editor's setting",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |u, e, ui, _| u.chain.draw(e, ui),
    },
    About {
        pane: Pane::Of("status"),
        icon: "📈",
        title: "Status",
        doc: "how every open program runs: speed, placement, builds",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [760.0, 860.0],
        draw: |_, e, ui, _| super::status::pane(e, ui),
    },
    About {
        pane: Pane::Of("keys"),
        icon: "❓",
        title: "Keys",
        doc: "every key and mouse gesture",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |_, _, ui, _| super::keys::pane(ui),
    },
    About {
        pane: Pane::Of("library"),
        icon: "📚",
        title: "Library",
        doc: "what there is: components, edge types, APIs, worlds",
        home: Place::Group(Group::Left),
        bare: false,
        window: [640.0, 860.0],
        draw: |u, e, ui, _| u.library.draw(e, ui),
    },
    About {
        pane: Pane::Of("text"),
        icon: "📄",
        title: "Text",
        doc: "the shown program's source, and why it does not build",
        home: Place::Group(Group::Left),
        bare: false,
        window: [640.0, 760.0],
        draw: |u, e, ui, _| u.text(e, ui),
    },
    About {
        pane: Pane::Of("log"),
        icon: "📜",
        title: "Log",
        doc: "what happened, with its time and program",
        home: Place::Group(Group::Bottom),
        bare: false,
        window: [900.0, 260.0],
        draw: |_, e, ui, _| super::log::draw(e, ui),
    },
    About { pane: Pane::Of("cost"), icon: "🔥", title: "Cost", doc: "what the shown program's frame costs, row by row: functions, the rest, unaccounted", home: Place::Group(Group::RightLower), bare: false, window: [640.0, 760.0], draw: |_, e, ui, _| super::cost::pane(e, ui) },
    About { pane: Pane::Of("inputs"), icon: "📥", title: "Inputs", doc: "every input node of the shown program, its fields, world and settings, with a filter", home: Place::Group(Group::RightLower), bare: false, window: [520.0, 760.0], draw: |u, e, ui, _| u.inputs.draw(e, ui) },
    About { pane: Pane::Of("explain"), icon: "💡", title: "Explain", doc: "what the pointer is over, else what is selected, in sentences; with neither, what each mark of the canvas means", home: Place::Group(Group::RightLower), bare: false, window: [560.0, 760.0], draw: |_, e, ui, _| super::explain::pane(e, ui) },
];

/// What every value taken out of the View is as a pane; which it is, the editor says
/// ([`Editor::title`]).
static TAKEN: About = About {
    pane: Pane::View(0),
    icon: "👁",
    title: "A value",
    doc: "a value taken out of the View, in a pane of its own",
    home: Place::Group(Group::RightLower),
    bare: true,
    window: [1000.0, 640.0],
    draw: |u, e, ui, p| u.view(e, ui, p),
};

impl Pane {
    pub const GRAPH: Pane = Pane::Of("graph");
    pub const VIEW: Pane = Pane::Of("view");

    /// Those of the table.
    pub fn all() -> impl Iterator<Item = Pane> {
        PANES.iter().map(|a| a.pane)
    }

    pub fn named(name: &str) -> Option<Pane> {
        Pane::all().find(|p| p.name() == name)
    }

    /// Its name in the table; of a value taken out, what every one is.
    pub fn name(self) -> &'static str {
        match self {
            Pane::Of(name) => name,
            Pane::View(_) => TAKEN.title,
        }
    }

    pub fn about(self) -> &'static About {
        match self {
            Pane::Of(_) => PANES.iter().find(|a| a.pane == self).expect("a pane is in the table"),
            Pane::View(_) => &TAKEN,
        }
    }

    pub fn label(self) -> String {
        format!("{} {}", self.about().icon, self.about().title)
    }
}
