//! The palette through the editor's commands: it lists every command of the script's table,
//! words typed narrow it, a command runs through it, and one with arguments is completed from
//! the choices offered with the effect of its script line.
use crate::common;

use common::make;
use mr_editor::{
    App,
    choose::{self, Choice, Group},
    command::{Asked, Command},
    editor::Editor,
    palette::{self, AS_IT_IS},
    script::COMMANDS,
};
use mr_editor::session::Launch;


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
    let mut app = App::new(&[], None, Launch::TestThread);
    let e = &mut app.editor;
    make(e, &["palette"]);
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
    make(e, &["choose swap"]);
    assert!(e.asked.is_none());
    assert_ne!(e.docks.text(), before);
    make(e, &["swap"]);
    assert_eq!(e.docks.text(), before);

    // One with arguments asks for each in turn among the choices the editor knows.
    make(e, &["palette"]);
    make(e, &["choose dock"]);
    let panes = keys(&listed(e, ""));
    assert!(panes.contains(&"text".to_string()) && panes.contains(&"keys".to_string()), "{panes:?}");
    make(e, &["choose text"]);
    assert_eq!(keys(&listed(e, "")), ["centre", "left", "right", "right-lower", "bottom", "window"]);
    make(e, &["choose right-lower"]);
    assert!(e.asked.is_none());
    let by_palette = e.docks.text();
    let mut other = App::new(&[], None, Launch::TestThread);
    make(&mut other.editor, &["dock text right-lower"]);
    assert_eq!(by_palette, other.editor.docks.text());
    // The words a command takes, and an optional argument left out.
    make(e, &["palette collapse"]);
    assert_eq!(keys(&listed(e, "")), ["left", "right", "bottom"]);
    make(e, &["palette tour"]);
    assert_eq!(keys(&listed(e, "")), ["do", "back", "leave", AS_IT_IS]);
    assert!(palette::args("ITEM X Y or -").iter().map(|a| &a.word).eq(["ITEM", "X", "Y"]));
}

#[test]
fn the_palette_offers_the_shown_programs_nodes_and_a_nodes_knobs() {
    let mut app = App::new(&[common::source("spine")], None, Launch::TestThread);
    let e = &mut app.editor;
    let graph = e.shown().unwrap().doc.graph().clone();
    let node = graph.nodes.iter().find(|n| e.library.component(&n.component).is_some_and(|a| !a.knobs.is_empty())).unwrap();
    let knobs: Vec<String> = e.library.component(&node.component).unwrap().knobs.iter().map(|k| k.name.to_string()).collect();
    make(e, &["palette knob"]);
    assert_eq!(keys(&listed(e, "")), graph.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>());
    make(e, &[&format!("choose {}", node.id)]);
    assert_eq!(keys(&listed(e, "")), knobs);
    // What is typed is offered too, and the line made as the script makes it.
    make(e, &[&format!("choose {}", knobs[0])]);
    assert_eq!((keys(&listed(e, "")), keys(&listed(e, "7"))), (vec!["-".to_string()], vec!["7".to_string()]));
    make(e, &["choose 7"]);
    let mut other = App::new(&[common::source("spine")], None, Launch::TestThread);
    make(&mut other.editor, &[&format!("knob {} {} 7", node.id, knobs[0])]);
    assert_eq!(e.shown().unwrap().doc.text(), other.editor.shown().unwrap().doc.text());
}

/// The words of the table standing for a value typed (a number, a path, a text, a new name), or
/// for a name whose kind the word alone does not say (`NAME`, `VALUE`: a node's knob and a
/// knob's mode, a world's setting, are offered after the node or world; others are new names).
const TYPED: &[&str] = &["PATH", "N", "SHARE", "X", "Y", "ZOOM", "WORDS", "FPS", "AHEAD", "RIGHT", "UP", "YAW", "PITCH", "NEW", "NAME", "VALUE", "TEXT", "W", "H", "SECONDS", "KEY", "TILE", "...", "filter", "N/compiled/SECONDS", "s"];

/// The arguments whose values the editor holds but the palette does not offer yet, each with why:
/// the fields of an output's value are known only once the program has given one; an edge's knobs
/// are its timing's, and the edge the first ports offered name is none or has no knobs; the
/// settings of `open` name nodes of a structure the program makes only once it is built (what the
/// file or the renderer's name stands for is known only then), so none are known before.
const NOT_OFFERED: &[(&str, &str)] = &[("max", "FIELD"), ("edge-knob", "KNOB"), ("open", "SETTING...")];

#[test]
fn every_argument_of_a_kind_the_editor_knows_is_offered_choices_in_a_loaded_program() {
    let mut app = App::new(&["faces raster.place=gpu shade.place=gpu".to_string()], None, Launch::TestThread);
    let e = &mut app.editor;
    for (name, spec, _) in COMMANDS {
        make(e, &[&format!("palette {name}")]);
        let args = palette::args(spec);
        for (at, arg) in args.iter().enumerate() {
            let offered: Vec<String> = keys(&listed(e, "")).into_iter().filter(|k| k != AS_IT_IS && k != "-").collect();
            let word = arg.word.as_str();
            assert!(TYPED.contains(&word) || NOT_OFFERED.contains(&(name, word)) || !offered.is_empty(), "`{name} {spec}`: nothing offered for {word}");
            // The last argument is never chosen: the command is not made (no file written).
            if at + 1 == args.len() {
                break;
            }
            let pick = offered.first().cloned().unwrap_or_else(|| "1".into());
            e.push(Command::parse(&format!("choose {pick}")).unwrap());
            e.settle();
            if e.asked.is_none() {
                break;
            }
        }
        if e.asked.is_some() {
            make(e, &["dismiss"]);
        }
    }
}

#[test]
fn the_palette_offers_a_knobs_modes_the_open_programs_and_the_logs_kinds() {
    let mut app = App::new(&["spine".to_string(), "columns march.place=gpu shade.place=gpu".to_string()], None, Launch::TestThread);
    let e = &mut app.editor;
    let graph = e.shown().unwrap().doc.graph().clone();
    let moded = |n: &&mr_core::structure::NodeSpec| e.library.component(&n.component).and_then(|a| a.knobs.iter().find(|k| !k.modes.is_empty()).cloned());
    let (node, knob) = graph.nodes.iter().find_map(|n| moded(&n).map(|k| (n.id.clone(), k))).expect("a node with a knob of modes");
    make(e, &[&format!("palette knob {node} {}", knob.name)]);
    let modes: Vec<String> = knob.modes.iter().map(|m| m.name.to_string()).chain(["-".to_string()]).collect();
    assert_eq!(keys(&listed(e, "")), modes);
    make(e, &["dismiss"]);
    make(e, &["palette select"]);
    let names: Vec<String> = e.graphs.iter().map(|o| o.name(&e.graphs)).collect();
    assert_eq!((keys(&listed(e, "")), names.len()), (names, 2));
    make(e, &["dismiss"]);
    make(e, &["palette log-kind"]);
    let kinds = listed(e, "");
    assert_eq!(keys(&kinds), mr_editor::said::Kind::ALL.iter().map(|k| k.name().to_string()).collect::<Vec<_>>());
    assert!(kinds[0].entries.iter().all(|x| !x.doc.is_empty()), "{kinds:?}");
}

/// `ask`, `menu` and `drag` offer each form of their tables (command::ASKS, MENUS, DRAGS) over
/// the loaded program, and each form offered is a command the editor takes.
#[test]
fn the_palette_offers_the_pickers_and_menus_of_the_loaded_program_each_a_command() {
    use mr_editor::command::{ASKS, DRAGS, MENUS};
    let mut app = App::new(&["faces raster.place=gpu shade.place=gpu".to_string()], None, Launch::TestThread);
    let e = &mut app.editor;
    for (name, table, after) in [("ask", ASKS, ""), ("menu", MENUS, ""), ("drag", DRAGS, " 10 20")] {
        make(e, &[&format!("palette {name}")]);
        let offered: Vec<String> = keys(&listed(e, "")).into_iter().filter(|k| k != AS_IT_IS).collect();
        make(e, &["dismiss"]);
        for (first, spec, _) in table.iter() {
            let ours = offered.iter().filter(|k| k.split(' ').next() == Some(*first)).count();
            assert!(ours > 0 || spec.contains(' ') || ["NEW", "X Y"].contains(spec), "`{name} {first} {spec}`: nothing offered");
        }
        for k in &offered {
            let line = format!("{name} {k}{after}");
            assert!(Command::parse(&line).is_ok(), "`{line}` offered, not taken: {:?}", Command::parse(&line).err());
        }
    }
    assert!(Command::parse("ask nothing").unwrap_err().contains("component"));
    assert!(Command::parse("menu nothing").unwrap_err().contains("background"));
    assert!(Command::parse("drag nothing 1 2").unwrap_err().contains("into"));
}
