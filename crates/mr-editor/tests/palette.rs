//! The palette through the editor's commands: it lists every command of the script's table,
//! words typed narrow it, a command runs through it, and one with arguments is completed from
//! the choices offered with the effect of its script line.
use mr_editor::{
    App,
    choose::{self, Choice, Group},
    command::{Asked, Command},
    editor::Editor,
    palette::{self, AS_IT_IS},
    script::COMMANDS,
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn make(e: &mut Editor, line: &str) {
    e.push(Command::parse(line).unwrap());
    assert_eq!(e.settle(), Vec::<String>::new(), "{line}");
}

/// What the open palette lists, `typed` in its filter, as the picker draws it.
fn listed(e: &Editor, typed: &str) -> Vec<Group> {
    let Some((_, ask)) = &e.asked else { panic!("no picker is open") };
    let Asked::Pick(choice @ Choice::Palette { .. }) = &ask.asked else { panic!("not the palette: {ask:?}") };
    choose::filtered(&e.groups(typed, choice), typed)
}

fn keys(groups: &[Group]) -> Vec<String> {
    groups.iter().flat_map(|g| &g.entries).map(|e| e.key.clone()).collect()
}

#[test]
fn the_palette_lists_every_command_narrows_by_words_and_runs_them_whole() {
    let mut app = App::new(&[], None);
    let e = &mut app.editor;
    make(e, "palette");
    let all = listed(e, "");
    assert_eq!(keys(&all), COMMANDS.iter().map(|c| c.0.to_string()).collect::<Vec<_>>());
    let undo = all[0].entries.iter().find(|x| x.key == "undo").unwrap();
    assert_eq!((undo.no.as_deref(), &undo.marks[..]), (Some("nothing to undo"), &["Ctrl+Z".to_string()][..]), "{undo:?}");
    // Every key it shows is that of an entry of the Keys table running the command.
    for x in &all[0].entries {
        let runs: Vec<String> = mr_editor::ui::keys::ALL.iter().filter(|g| g.runs.contains(&x.key.as_str())).map(|g| g.names()).collect();
        assert_eq!(x.marks, runs, "{}", x.key);
    }
    assert!(all[0].entries.iter().filter(|x| !x.marks.is_empty()).count() > 20);
    // Words typed narrow it: each entry left has them in its words.
    let narrowed = keys(&listed(e, "dock pane"));
    assert!(narrowed.contains(&"dock".to_string()) && narrowed.len() < 5, "{narrowed:?}");

    // A command without arguments runs through it as its line does.
    let before = e.docks.text();
    make(e, "choose swap");
    assert!(e.asked.is_none());
    assert_ne!(e.docks.text(), before);
    make(e, "swap");
    assert_eq!(e.docks.text(), before);

    // One with arguments asks for each in turn among the choices the editor knows.
    make(e, "palette");
    make(e, "choose dock");
    let panes = keys(&listed(e, ""));
    assert!(panes.contains(&"text".to_string()) && panes.contains(&"keys".to_string()), "{panes:?}");
    make(e, "choose text");
    assert_eq!(keys(&listed(e, "")), ["centre", "left", "right", "right-lower", "bottom", "window"]);
    make(e, "choose right-lower");
    assert!(e.asked.is_none());
    let by_palette = e.docks.text();
    let mut other = App::new(&[], None);
    make(&mut other.editor, "dock text right-lower");
    assert_eq!(by_palette, other.editor.docks.text());
    // The words a command takes, and an optional argument left out.
    make(e, "palette collapse");
    assert_eq!(keys(&listed(e, "")), ["left", "right", "bottom"]);
    make(e, "palette paste");
    assert_eq!(keys(&listed(e, "")), [AS_IT_IS]);
    assert!(palette::args("ITEM X Y or -").iter().map(|a| &a.word).eq(["ITEM", "X", "Y"]));
}

#[test]
fn the_palette_offers_the_shown_graphs_nodes_and_a_nodes_knobs() {
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    let e = &mut app.editor;
    let graph = e.shown().unwrap().doc.graph().clone();
    let node = graph.nodes.iter().find(|n| e.library.component(&n.component).is_some_and(|a| !a.knobs.is_empty())).unwrap();
    let knobs: Vec<String> = e.library.component(&node.component).unwrap().knobs.iter().map(|k| k.name.to_string()).collect();
    make(e, "palette knob");
    assert_eq!(keys(&listed(e, "")), graph.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>());
    make(e, &format!("choose {}", node.id));
    assert_eq!(keys(&listed(e, "")), knobs);
    // What is typed is offered too, and the line made as the script makes it.
    make(e, &format!("choose {}", knobs[0]));
    assert_eq!((keys(&listed(e, "")), keys(&listed(e, "7"))), (vec!["-".to_string()], vec!["7".to_string()]));
    make(e, "choose 7");
    let mut other = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    make(&mut other.editor, &format!("knob {} {} 7", node.id, knobs[0]));
    assert_eq!(e.shown().unwrap().doc.text(), other.editor.shown().unwrap().doc.text());
}
