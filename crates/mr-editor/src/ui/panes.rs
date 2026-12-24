//! The panes, in one table: what each is called, where it starts and how it is drawn.
use super::Ui;
use crate::{
    docks::{Group, Place},
    editor::Editor,
};

/// A pane, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pane(&'static str);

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
    pub draw: fn(&mut Ui, &mut Editor, &mut egui::Ui),
}

pub(crate) static PANES: &[About] = &[
    About {
        pane: Pane::GRAPH,
        icon: "✏",
        title: "Graph",
        doc: "the shown graph's canvas or, by the switch above it, its text",
        home: Place::Centre,
        bare: true,
        window: [1200.0, 800.0],
        draw: |u, e, ui| u.graph(e, ui),
    },
    About {
        pane: Pane::VIEW,
        icon: "👁",
        title: "View",
        doc: "what the open graphs give, flown through",
        home: Place::Group(Group::Right),
        bare: true,
        window: [1000.0, 640.0],
        draw: |u, e, ui| u.view(e, ui),
    },
    About {
        pane: Pane("inspector"),
        icon: "🔍",
        title: "Inspector",
        doc: "what is selected, in full",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |u, e, ui| u.inspector.draw(e, ui),
    },
    About {
        pane: Pane("knobs"),
        icon: "🎛",
        title: "Knobs",
        doc: "every knob of the shown graph, by node, with a filter",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |u, e, ui| u.settings.draw(e, ui),
    },
    About {
        pane: Pane("chain"),
        icon: "⛓",
        title: "Post effects",
        doc: "the chain of post effects run after the graphs, with their knobs: the editor's setting",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |u, e, ui| u.chain.draw(e, ui),
    },
    About {
        pane: Pane("status"),
        icon: "📈",
        title: "Status",
        doc: "how every open graph runs: speed, placement, builds, checks",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [760.0, 860.0],
        draw: |_, e, ui| super::status::pane(e, ui),
    },
    About {
        pane: Pane("keys"),
        icon: "❓",
        title: "Keys",
        doc: "every key and mouse gesture",
        home: Place::Group(Group::RightLower),
        bare: false,
        window: [520.0, 760.0],
        draw: |_, _, ui| super::keys::pane(ui),
    },
    About {
        pane: Pane("library"),
        icon: "📚",
        title: "Library",
        doc: "what there is: components, edge types, APIs, worlds",
        home: Place::Group(Group::Left),
        bare: false,
        window: [640.0, 860.0],
        draw: |u, e, ui| u.library.draw(e, ui),
    },
    About {
        pane: Pane("text"),
        icon: "📄",
        title: "Text",
        doc: "the shown graph's program's source, and why it does not build",
        home: Place::Group(Group::Left),
        bare: false,
        window: [640.0, 760.0],
        draw: |u, e, ui| u.text(e, ui),
    },
    About {
        pane: Pane("log"),
        icon: "📜",
        title: "Log",
        doc: "what happened, with its time and graph",
        home: Place::Group(Group::Bottom),
        bare: false,
        window: [900.0, 260.0],
        draw: |_, e, ui| super::log::draw(e, ui),
    },
    About { pane: Pane("cost"), icon: "🔥", title: "Cost", doc: "what the shown graph's frame costs, row by row: functions, the rest, unaccounted", home: Place::Group(Group::RightLower), bare: false, window: [640.0, 760.0], draw: |_, e, ui| super::cost::pane(e, ui) },
    About { pane: Pane("inputs"), icon: "📥", title: "Inputs", doc: "every input node of the shown graph, its fields, world and settings, with a filter", home: Place::Group(Group::RightLower), bare: false, window: [520.0, 760.0], draw: |u, e, ui| u.inputs.draw(e, ui) },
    About { pane: Pane("explain"), icon: "💡", title: "Explain", doc: "what the pointer is over, else what is selected, in sentences; with neither, what each mark of the canvas means", home: Place::Group(Group::RightLower), bare: false, window: [560.0, 760.0], draw: |_, e, ui| super::explain::pane(e, ui) },
];

impl Pane {
    pub const GRAPH: Pane = Pane("graph");
    pub const VIEW: Pane = Pane("view");

    pub fn all() -> impl Iterator<Item = Pane> {
        PANES.iter().map(|a| a.pane)
    }

    pub fn named(name: &str) -> Option<Pane> {
        Pane::all().find(|p| p.0 == name)
    }

    pub fn name(self) -> &'static str {
        self.0
    }

    pub fn about(self) -> &'static About {
        PANES.iter().find(|a| a.pane == self).expect("a pane is in the table")
    }

    pub fn label(self) -> String {
        format!("{} {}", self.about().icon, self.about().title)
    }
}
