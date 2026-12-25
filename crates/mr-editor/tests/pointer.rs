//! The editor by its pointer and keys, without a window: the canvas panned, zoomed, its nodes
//! dragged, selected and renamed, its menus with every entry, wires and the picker, copying,
//! values typed, a tile flown by every key, saving, tabs, the question before unsaved edits are
//! dropped, the units' strip.
use std::{
    fs,
    path::PathBuf,
    time::Duration,
};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use mr_editor::{
    command::{Asked, Camera, Command, Of},
    choose::Choice,
    doc::{FUSIONS, Item, Timing, row_label},
    docks::{self, Group, Place},
    session::State,
    ui::panes::Pane,
};


use crate::common;
use common::*;


/// A fit keeps what is drawn readable, a larger program from its inputs on.
#[test]
fn a_fit_stays_readable() {
    let mut h = Hand::new("spine-mesh", "wait compiled");
    h.settle();
    for share in [0.2, 0.5, 0.7] {
        h.run(&format!("dock-size right {share}"));
        h.run("fit");
        // Below 0.75 the body's text would be lower than at that zoom.
        let name = h.find(&h.component("tris"));
        assert!(name.height() > 6.0 && name.min.x > 0.0, "{share}: {name:?}");
        for input in ["world", "mesh", "view"] {
            assert!(h.find(input).min.x > 12.0, "{share}: {input}");
        }
    }
}

/// Nothing is there at the canvas's bottom.
const EMPTY: Pos2 = pos2(600.0, 730.0);
/// Every other pane out of the canvas's way.
const CANVAS: &str = "collapse right on\nwait compiled";

fn node(name: &str) -> Item {
    Item::Node(name.into())
}

/// A node of the spine, found by the program's shape.
fn spine(find: for<'a> fn(&'a mr_core::BuiltStructure) -> &'a mr_core::structure::NodeSpec) -> mr_core::structure::NodeSpec {
    find(&mr_testing::structure("spine")).clone()
}

/// The spine's rays, walk, camera and storage.
fn prim_id() -> String {
    spine(mr_testing::rays).id
}

fn walk_id() -> String {
    spine(mr_testing::walk).id
}

fn cam_id() -> String {
    spine(mr_testing::unfed).id
}

fn store_id() -> String {
    spine(mr_testing::storage).id
}

#[test]
fn the_canvas_is_panned_and_zoomed_about_the_pointer() {
    // The rays: found by the program's shape.
    let prim = mr_testing::rays(&mr_testing::structure("spine")).id.clone();
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    for by in [LEFT, MIDDLE, RIGHT] {
        let was = h.find(&prim).center();
        h.drag(EMPTY, EMPTY + vec2(50.0, -20.0), by);
        let moved = h.find(&prim).center() - was;
        assert!((moved - vec2(50.0, -20.0)).length() < 2.0, "{by:?}: {moved:?}");
        assert!(h.asked().is_none(), "{by:?}");
    }
    // What is under the pointer stays there, in every form; the zoom goes both ways.
    for by in [150.0, -300.0, -100.0, -100.0, -100.0, 100.0, 100.0, 300.0] {
        let p = h.find(&prim).center();
        let was = h.zoom();
        h.wheel(p, by);
        assert!((h.zoom() > was) == (by > 0.0), "{by}: {was} to {}", h.zoom());
        // Its title may stand elsewhere in it in another form.
        let node = h.node_box(&prim).shrink(14.0);
        assert!(node.contains(p), "{by}: {p:?} is not on {node:?} at {}", h.zoom());
    }
    h.double(EMPTY);
    assert_eq!(h.camera(), Camera::Fit);
    // Scrolling elsewhere zooms nothing.
    h.wheel(pos2(600.0, 10.0), 100.0);
    assert_eq!(h.camera(), Camera::Fit);
}

#[test]
fn nodes_are_selected_and_dragged() {
    // The rays: found by the program's shape.
    let prim = mr_testing::rays(&mr_testing::structure("spine")).id.clone();
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let p = h.find(&prim).center();
    h.click(p);
    assert_eq!(h.selected(), [node(&prim)]);
    h.mods = Modifiers::SHIFT;
    let w = h.find(&walk_id()).center();
    h.click(w);
    assert_eq!(h.selected(), [node(&prim), node(&walk_id())]);
    h.click(w);
    assert_eq!(h.selected(), [node(&prim)]);
    h.mods = Modifiers::NONE;
    h.click(EMPTY);
    assert!(h.selected().is_empty());
    // Dragged alone.
    let cam = h.find(&cam_id()).center();
    h.drag(p, p + vec2(40.0, -60.0), LEFT);
    assert!((h.find(&prim).center() - p - vec2(40.0, -60.0)).length() < 2.0);
    assert!((h.find(&cam_id()).center() - cam).length() < 2.0);
    let layout = |h: &Hand| h.app.editor.shown().unwrap().doc.layout.clone();
    assert_eq!(layout(&h).moved.iter().map(|m| m.0.clone()).collect::<Vec<_>>(), [node(&prim)]);
    // A rectangle with Shift, what it holds goes along with one of it.
    h.run("tidy");
    h.click(EMPTY);
    let (cam, store) = (h.find(&cam_id()), h.find(&store_id()));
    h.mods = Modifiers::SHIFT;
    let from = pos2(cam.min.x - 20.0, cam.min.y - 25.0);
    h.drag(from, pos2(store.max.x + 6.0, store.max.y + 4.0), LEFT);
    h.mods = Modifiers::NONE;
    let picked = h.selected();
    assert!(picked.contains(&node(&cam_id())) && picked.contains(&node(&store_id())) && !picked.contains(&node(&walk_id())), "{picked:?}");
    let (cam, store) = (h.find(&cam_id()).center(), h.find(&store_id()).center());
    h.drag(cam, cam + vec2(10.0, -50.0), LEFT);
    assert!((h.find(&cam_id()).center() - cam - vec2(10.0, -50.0)).length() < 2.0);
    assert!((h.find(&store_id()).center() - store - vec2(10.0, -50.0)).length() < 2.0);
    // A fold is opened by a click.
    let fold = h.texts.iter().find(|t| t.0.starts_with("⏵ flown")).unwrap().1.center();
    h.click(fold);
    assert!(!layout(&h).is_folded(&Item::Input("view".into())) && h.seen("fov").is_some());
}

#[test]
fn a_double_click_renames() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let has = |h: &Hand, n: &str| h.graph().nodes.iter().any(|m| m.id == n);
    let p = h.find(&walk_id()).center();
    h.double(p);
    h.write("er");
    h.key(Key::Enter);
    assert!(has(&h, &format!("{}er", walk_id())) && !has(&h, &walk_id()), "{}", h.text());
    h.settle();
    let p = h.find(&format!("{}er", walk_id())).center();
    h.double(p);
    h.write("s");
    h.key(Key::Escape);
    assert!(has(&h, &format!("{}er", walk_id())), "{}", h.text());
    // Left for something else, what was typed is taken.
    h.double(p);
    h.write("s");
    h.click(EMPTY);
    assert!(has(&h, &format!("{}ers", walk_id())), "{}", h.text());
    h.settle();
    let p = h.find("world").center();
    h.double(p);
    h.write("s");
    h.key(Key::Enter);
    assert!(h.graph().inputs.iter().any(|i| i.name == "worlds"));
}

#[test]
fn the_menus_of_background_and_node_do_what_they_say() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let was = h.text();
    let undo = |h: &mut Hand| {
        h.run("undo");
        h.settle();
        assert_eq!(h.text(), was);
    };
    // The background: pickers, pasting.
    for (entry, picks) in [("add a node ⏵", 0), ("add an input node ⏵", 1), ("add an output node ⏵", 2)] {
        h.menu(EMPTY);
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Background(_)))), "{:?}", h.asked());
        h.press(entry);
        let right = match h.asked() {
            Some(Asked::Pick(Choice::Node { wire: None, .. })) => picks == 0,
            Some(Asked::Pick(Choice::Input { .. })) => picks == 1,
            Some(Asked::Pick(Choice::Output { .. })) => picks == 2,
            _ => false,
        };
        assert!(right, "{entry}: {:?}", h.asked());
        h.key(Key::Enter);
        assert!(h.asked().is_none());
        assert_ne!(h.text(), was, "{entry}");
        undo(&mut h);
    }
    // Pasting: what was copied, source lines; nothing was.
    h.menu(EMPTY);
    h.press("paste");
    assert_eq!(h.text(), was);
    // A node's.
    let menu = |h: &mut Hand, n: &str| {
        let p = h.find(n).center();
        h.menu(p);
        assert_eq!(h.asked(), Some(&Asked::Menu(Of::Item(node(n)))));
    };
    for (entry, filter) in [(format!("component: {} ⏵", spine(mr_testing::walk).component), "ray"), ("unit: the default one ⏵".into(), ""), ("API: not stated ⏵".into(), "")] {
        menu(&mut h, &walk_id());
        h.press(&entry);
        assert!(matches!(h.asked(), Some(Asked::Pick(_))), "{entry}");
        h.write(filter);
        h.key(Key::Escape);
        assert!(h.asked().is_none() && h.text() == was, "{entry}");
    }
    menu(&mut h, &walk_id());
    h.press("rename");
    h.write("er");
    h.key(Key::Enter);
    assert!(h.graph().nodes.iter().any(|n| n.id == format!("{}er", walk_id())), "{}", h.text());
    undo(&mut h);
    menu(&mut h, &walk_id());
    h.press("copy");
    menu(&mut h, &walk_id());
    h.press("duplicate");
    assert_eq!(h.graph().nodes.len(), 6);
    undo(&mut h);
    menu(&mut h, &walk_id());
    h.press("remove");
    assert!(!h.graph().nodes.iter().any(|n| n.id == walk_id()));
    undo(&mut h);
    // An input's, an output's.
    let p = h.find("view").center();
    h.menu(p);
    h.press("type ⏵");
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::InputType { .. }))), "{:?}", h.asked());
    h.key(Key::Escape);
    let p = h.find("image").center();
    h.menu(p);
    h.press("shows ⏵");
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::OutputFrom { .. }))), "{:?}", h.asked());
    h.key(Key::Escape);
    let p = h.find("image").center();
    h.menu(p);
    h.press("remove");
    assert!(h.graph().outputs.is_empty());
    undo(&mut h);
    // A menu clicked past closes, doing nothing.
    menu(&mut h, &walk_id());
    h.click(EMPTY);
    assert!(h.asked().is_none() && h.text() == was);
}

#[test]
fn the_menus_of_edge_and_port_do_what_they_say() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let was = h.text();
    let edge = |h: &Hand| h.graph().edges.iter().find(|e| e.to.node == "shade" && e.to.port == "hits").unwrap().clone();
    let menu = |h: &mut Hand| {
        // The wire is under its badge.
        let a = h.output(&prim_id(), "hits");
        let b = h.input("shade", "hits");
        h.menu(a.lerp(b, 0.5));
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Item(Item::Edge(e)))) if e.to.node == "shade" && e.to.port == "hits"), "{:?}", h.asked());
    };
    let undo = |h: &mut Hand| {
        h.run("undo");
        h.settle();
        assert_eq!(h.text(), was);
    };
    // The entries are the script's tables, row by row in order; each sets its row's value.
    let labels = |rows: Vec<(&str, &str)>| rows.into_iter().map(|(w, l)| row_label(w, l)).collect::<Vec<_>>();
    let timings = labels(Timing::ALL.iter().map(|t| (t.1, t.2)).collect());
    let fusions = labels(FUSIONS.iter().map(|f| (f.1, f.2)).collect());
    menu(&mut h);
    let shown = h.texts.iter().map(|t| &t.0).filter(|t| timings.contains(t) || fusions.contains(t)).collect::<Vec<_>>();
    assert_eq!(shown, timings.iter().chain(&fusions).collect::<Vec<_>>());
    h.key(Key::Escape);
    let choose = |h: &mut Hand, entry: &str| {
        menu(h);
        h.press(entry);
        let now = edge(h);
        h.key(Key::Escape);
        assert!(h.asked().is_none(), "{entry}");
        if h.text() != was {
            undo(h);
        }
        now
    };
    for (row, entry) in Timing::ALL.iter().zip(&timings) {
        assert_eq!(Timing::of(&choose(&mut h, entry)), row.0, "{entry}");
    }
    for (row, entry) in FUSIONS.iter().zip(&fusions) {
        assert_eq!(choose(&mut h, entry).fuse, row.0, "{entry}");
    }
    menu(&mut h);
    h.press("add a gate");
    assert_eq!(edge(&h).gates.len(), 1);
    h.key(Key::Escape);
    undo(&mut h);
    menu(&mut h);
    h.press("not observed");
    h.write("seen");
    h.key(Key::Enter);
    assert_eq!(edge(&h).observe.as_deref(), Some("seen"));
    h.key(Key::Escape);
    undo(&mut h);
    menu(&mut h);
    h.press("show in the view");
    assert!(edge(&h).observe.is_some());
    assert!(h.asked().is_none());
    // It opened the view's dock, which lies over the canvas.
    assert!(h.app.editor.docks.visible(Pane::VIEW));
    h.run("collapse right on");
    undo(&mut h);
    menu(&mut h);
    h.press("remove");
    assert!(!h.graph().edges.iter().any(|e| e.to.node == "shade" && e.to.port == "hits"));
    undo(&mut h);
    // A wire's click picks it; Delete removes it.
    let (a, b) = (h.output(&prim_id(), "hits"), h.input("shade", "hits"));
    h.click(a.lerp(b, 0.5));
    assert!(matches!(h.selected().as_slice(), [Item::Edge(_)]));
    h.key(Key::Delete);
    assert!(!h.graph().edges.iter().any(|e| e.to.port == "hits"));
    undo(&mut h);
    // Ports: by their dot, by their name.
    let dot = h.output(&prim_id(), "hits");
    let name = h.near(&prim_id(), "hits").center();
    for p in [dot, name] {
        h.menu(p);
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Port { output: true, .. }))), "{:?}", h.asked());
        h.press("output");
        assert_eq!(h.graph().outputs.len(), 2);
        undo(&mut h);
    }
    h.menu(dot);
    h.press("show in the view");
    assert!(h.graph().edges.iter().any(|e| e.observe.is_some()) || h.graph().outputs.len() > 1);
    h.run("collapse right on");
    undo(&mut h);
    h.menu(dot);
    h.press("unbind shade.hits");
    assert!(!h.graph().edges.iter().any(|e| e.to.port == "hits"));
    undo(&mut h);
    let dot = h.input("shade", "hits");
    h.menu(dot);
    assert!(matches!(h.asked(), Some(Asked::Menu(Of::Port { output: false, .. }))), "{:?}", h.asked());
    h.press(&format!("unbind {}.hits", prim_id()));
    assert!(!h.graph().edges.iter().any(|e| e.to.port == "hits"));
    undo(&mut h);
}

#[test]
fn wires_are_dragged_and_the_picker_goes_by_keys() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let was = h.text();
    // Port to port: cam's view unbound, bound again from the input.
    h.run("unbind view cam.view");
    h.settle();
    let from = {
        let v = h.find("view");
        // The input node's dot is on its right side, at its header's middle.
        let boxed = h.texts.iter().find(|t| t.0.starts_with("⏵ flown")).unwrap().1;
        pos2(boxed.max.x + 10.0, v.max.y + 1.0)
    };
    let to = h.input(&cam_id(), "view");
    h.drag(from, to, LEFT);
    assert!(h.graph().edges.iter().any(|e| e.from.node == "view" && e.to.node == cam_id()), "{}", h.text());
    h.run("undo");
    h.run("undo");
    h.settle();
    assert_eq!(h.text(), was);
    // Dropped on a port that does not fit: nothing, said why beside the pointer.
    let (carried, taken) = (h.edge_from(&cam_id()), h.edge_from("world"));
    let (a, b) = (h.output(&cam_id(), &carried.from.port), h.input(&taken.to.node, &taken.to.port));
    h.drag(a, b, LEFT);
    assert_eq!(h.text(), was);
    // Dropped on empty canvas: the picker of what takes it.
    h.drag(a, EMPTY, LEFT);
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::Node { wire: Some(_), .. }))), "{:?}", h.asked());
    // Escape closes it, nothing made.
    h.key(Key::Escape);
    assert!(h.asked().is_none());
    assert_eq!(h.text(), was);
    // Arrows and Enter.
    h.drag(a, EMPTY, LEFT);
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.key(Key::ArrowUp);
    h.key(Key::Enter);
    assert!(h.asked().is_none());
    let made = h.graph().nodes.last().unwrap().clone();
    assert_eq!(h.graph().nodes.len(), 6);
    assert!(h.graph().edges.iter().any(|e| e.from.node == cam_id() && e.to.node == made.id), "{}", h.text());
    h.run("undo");
    h.settle();
    assert_eq!(h.text(), was);
    // Filtered; a click picks.
    h.menu(EMPTY);
    h.press("add a node ⏵");
    let stored = h.component(&store_id());
    h.write(&stored);
    h.press(&stored);
    assert_eq!(h.graph().nodes.last().unwrap().component, stored);
    // Escape while a wire is dragged lets it go.
    h.run("undo");
    h.settle();
    let a = h.output(&cam_id(), &carried.from.port);
    h.time += 1.0;
    h.at(a);
    h.button(a, LEFT, true);
    h.at(a + vec2(60.0, 60.0));
    h.frames(2);
    assert!(h.app.editor.drag.is_some());
    h.key(Key::Escape);
    assert!(h.app.editor.drag.is_none());
    h.button(EMPTY, LEFT, false);
    h.frames(3);
    assert!(h.asked().is_none());
    assert_eq!(h.text(), was);
}

#[test]
fn copied_pasted_duplicated_and_deleted_by_keys() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let was = h.text();
    let p = h.find(&walk_id()).center();
    h.click(p);
    // Copied: the source lines that made it; pasted into the source, undone.
    h.frame(vec![Event::Copy]);
    h.frames(2);
    h.run("paste");
    h.frames(6);
    assert_ne!(h.text(), was, "{:?}", h.app.editor.refused);
    h.ctrl(Key::Z);
    assert_eq!(h.text(), was);
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.ctrl(Key::D);
    assert_eq!(h.graph().nodes.len(), 6, "{}", h.text());
    h.ctrl(Key::Z);
    h.ctrl(Key::Y);
    assert_eq!(h.graph().nodes.len(), 6);
    h.ctrl(Key::Z);
    assert_eq!(h.text(), was);
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.key(Key::Delete);
    assert_eq!(h.graph().nodes.len(), 4);
    h.ctrl(Key::Z);
    assert_eq!(h.text(), was);
}

#[test]
fn a_value_is_typed_taken_and_put_back() {
    let mut h = Hand::new("spine", &format!("zoom 1.2 node {}\n{CANVAS}", prim_id()));
    h.settle();
    let value = |h: &Hand| {
        // The value left of its name.
        let name = h.find("tmax");
        pos2(name.min.x - 40.0, name.center().y)
    };
    let knobs = |h: &Hand| h.graph().nodes.iter().find(|n| n.id == prim_id()).unwrap().knobs.clone();
    let typed = |h: &mut Hand, text: &str| {
        let p = value(h);
        h.click(p);
        h.write(text);
    };
    typed(&mut h, "7");
    h.key(Key::Enter);
    assert_eq!(knobs(&h), [("tmax".to_string(), 7.0)]);
    typed(&mut h, "9");
    h.key(Key::Escape);
    assert_eq!(knobs(&h), [("tmax".to_string(), 7.0)]);
    // A click elsewhere takes it.
    typed(&mut h, "9");
    h.click(EMPTY);
    assert_eq!(knobs(&h), [("tmax".to_string(), 9.0)]);
    // Back to its default, by the value and by its name.
    let p = value(&h);
    h.menu(p);
    h.press("back to default");
    assert!(knobs(&h).is_empty(), "{}", h.text());
    typed(&mut h, "9");
    h.key(Key::Enter);
    let p = h.find("tmax").center();
    h.menu(p);
    h.press("back to default");
    assert!(knobs(&h).is_empty());
}

#[test]
fn a_tile_is_flown_by_every_key() {
    let mut h = Hand::new("spine", "wait compiled");
    h.settle();
    let tile = pos2(1000.0, 300.0);
    let pose = |h: &Hand| h.app.editor.pose.unwrap();
    let eye = pose(&h).eye;
    h.hold(Key::W, 4);
    assert_eq!(pose(&h).eye, eye, "no tile has the keyboard");
    h.click(tile);
    assert!(h.seen("flying at 12.0/s · Esc gives the keyboard back").is_some() || h.texts.iter().any(|t| t.0.starts_with("flying at")));
    // Where it goes and turns.
    let gone = |h: &mut Hand, key: Option<Key>, mods: Modifiers| -> ([f64; 3], f64, f64) {
        let was = pose(h);
        h.mods = mods;
        match key {
            Some(k) => h.hold(k, 5),
            None => h.frames(5),
        }
        h.mods = Modifiers::NONE;
        h.frames(2);
        let now = pose(h);
        let d = [0, 1, 2].map(|i| now.eye[i] - was.eye[i]);
        (d, now.yaw - was.yaw, now.pitch - was.pitch)
    };
    let length = |d: [f64; 3]| d.iter().map(|v| v * v).sum::<f64>().sqrt();
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let (w, ..) = gone(&mut h, Some(Key::W), Modifiers::NONE);
    let (s, ..) = gone(&mut h, Some(Key::S), Modifiers::NONE);
    let (a, ..) = gone(&mut h, Some(Key::A), Modifiers::NONE);
    let (d, ..) = gone(&mut h, Some(Key::D), Modifiers::NONE);
    let (up, ..) = gone(&mut h, Some(Key::Space), Modifiers::NONE);
    let (down, ..) = gone(&mut h, None, Modifiers::SHIFT);
    for (one, other) in [(w, s), (a, d), (up, down)] {
        assert!(length(one) > 0.0 && dot(one, other) < 0.0, "{one:?} {other:?}");
    }
    assert!(up[1] > 0.0 && down[1] < 0.0);
    let (fast, ..) = gone(&mut h, Some(Key::W), CTRL);
    assert!(length(fast) > 3.0 * length(w), "{fast:?} {w:?}");
    let fastback = gone(&mut h, Some(Key::S), CTRL).0;
    assert!(dot(fastback, w) < 0.0 && length(fastback) > 3.0 * length(w), "{fastback:?}");
    assert!(!h.app.editor.shown().unwrap().doc.dirty());
    let turns = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown].map(|k| gone(&mut h, Some(k), Modifiers::NONE));
    assert!(turns[0].1 * turns[1].1 < 0.0 && turns[2].2 * turns[3].2 < 0.0, "{turns:?}");
    // Looking by dragging, the speed by the wheel.
    let yaw = pose(&h).yaw;
    h.drag(tile, tile + vec2(60.0, 0.0), LEFT);
    assert_ne!(pose(&h).yaw, yaw);
    let speed = h.app.editor.speed;
    h.wheel(tile, 80.0);
    assert!(h.app.editor.speed > speed);
    // The others.
    let view = |h: &Hand| (h.app.editor.view.large, h.app.editor.view.exact, h.app.editor.view.overlays, h.app.editor.held);
    h.key(Key::Num1);
    assert_eq!(view(&h).0, Some(0));
    h.key(Key::Num1);
    assert_eq!(view(&h).0, None);
    h.key(Key::Tab);
    assert_eq!(view(&h).0, Some(0));
    h.key(Key::Escape);
    assert_eq!(view(&h).0, None);
    assert!(h.seen("flying at").is_some() || h.texts.iter().any(|t| t.0.starts_with("flying at")));
    let was = view(&h);
    [Key::Z, Key::O, Key::P].iter().for_each(|k| h.key(*k));
    let now = view(&h);
    assert_eq!((now.1, now.2, now.3), (!was.1, !was.2, !was.3));
    [Key::Z, Key::O, Key::P].iter().for_each(|k| h.key(*k));
    let started = h.app.editor.shown().unwrap().session.counts().0;
    h.key(Key::R);
    assert_eq!(h.app.editor.shown().unwrap().session.counts().0, started + 1);
    h.settle();
    // Escape gives the keyboard back.
    h.key(Key::Escape);
    let eye = pose(&h).eye;
    h.hold(Key::W, 4);
    assert_eq!(pose(&h).eye, eye);
    assert!(!h.texts.iter().any(|t| t.0.starts_with("flying at")));
}

#[test]
fn saving_is_by_ctrl_s_unless_a_tile_has_the_keyboard() {
    let mut h = Hand::own("spine", "wait compiled");
    h.settle();
    let file = h.file.clone();
    let disk = || fs::read_to_string(&file).unwrap();
    let was = disk();
    h.run(&format!("knob {} tmax 5", prim_id()));
    h.ctrl(Key::S);
    assert!(disk().contains("\"tmax\", 5") && !h.app.editor.shown().unwrap().doc.dirty());
    h.run(&format!("knob {} tmax 6", prim_id()));
    let eye = h.app.editor.pose.unwrap().eye;
    h.click(pos2(1000.0, 300.0));
    h.mods = CTRL;
    h.hold(Key::S, 4);
    h.mods = Modifiers::NONE;
    h.frames(2);
    assert!(disk().contains("\"tmax\", 5") && h.app.editor.pose.unwrap().eye != eye);
    h.key(Key::Escape);
    h.ctrl(Key::S);
    assert!(disk().contains("\"tmax\", 6") && disk() != was);
}

#[test]
fn unsaved_edits_are_asked_about() {
    let mut h = Hand::own("spine", "wait compiled");
    h.settle();
    let file = h.file.clone();
    let disk = || fs::read_to_string(&file).unwrap();
    let was = disk();
    h.run(&format!("knob {} tmax 5", prim_id()));
    // Cancelled, and by Escape: still open, unsaved.
    let close = |h: &mut Hand| {
        let p = h.find("✖").center();
        h.click(p);
        assert!(h.seen("Unsaved edits").is_some());
    };
    close(&mut h);
    h.press("Cancel");
    assert!(h.seen("Unsaved edits").is_none() && h.app.editor.graphs.len() == 1 && disk() == was);
    close(&mut h);
    h.key(Key::Escape);
    assert!(h.seen("Unsaved edits").is_none() && h.app.editor.graphs.len() == 1 && disk() == was);
    close(&mut h);
    h.press("Save");
    assert!(h.app.editor.graphs.is_empty() && disk().contains("\"tmax\", 5"));
    // Discarded.
    h.app.editor.push(Command::Open { path: file.to_string_lossy().into_owned(), beside: false });
    h.frames(3);
    h.settle();
    h.run(&format!("knob {} tmax 6", prim_id()));
    close(&mut h);
    h.press("Discard");
    assert!(h.app.editor.graphs.is_empty() && disk().contains("\"tmax\", 5"));
    // Quitting asks the same.
    h.app.editor.push(Command::Open { path: file.to_string_lossy().into_owned(), beside: false });
    h.frames(3);
    h.run(&format!("knob {} tmax 6", prim_id()));
    h.app.editor.push(Command::Quit);
    h.frames(5);
    assert!(h.seen("Unsaved edits").is_some() && !h.app.editor.leave);
    h.press("Cancel");
    assert!(!h.app.editor.leave && h.seen("Unsaved edits").is_none());
    h.app.editor.push(Command::Quit);
    h.frames(5);
    h.press("Discard");
    assert!(h.app.editor.leave && disk().contains("\"tmax\", 5"));
}

#[test]
fn tabs_go_to_docks_and_the_centre() {
    let mut h = Hand::new("spine", "wait compiled");
    h.settle();
    let pane = |n: &str| Pane::named(n).unwrap();
    let to = |h: &mut Hand, n: &str, p: Pos2| {
        let from = h.find(pane(n).label().as_str()).center();
        h.drag(from, p, LEFT);
        h.app.editor.docks.place(pane(n))
    };
    assert_eq!(to(&mut h, "inspector", pos2(3.0, 300.0)), Place::Group(Group::Left));
    h.run("collapse left off");
    assert_eq!(to(&mut h, "inspector", pos2(1000.0, 200.0)), Place::Group(Group::Right));
    // Over the centre's pane: a window of its own. With none there: the centre.
    h.run("dock graph left");
    assert_eq!(to(&mut h, "inspector", pos2(600.0, 400.0)), Place::Centre);
    // Back in a dock by its tab's menu.
    let tab = h.find(pane("inspector").label().as_str()).center();
    h.menu(tab);
    assert!(h.texts.iter().any(|t| t.0.contains("Open in a window of its own")));
}

#[test]
fn a_unit_wraps_whole() {
    let mut h = Hand::new("spine", "collapse right on\nwait compiled");
    h.size = vec2(700.0, 800.0);
    for k in ["gpu", "second", "third", "fourth", "fifth"] {
        h.app.editor.push(Command::parse(&format!("add-unit {k} gpu")).unwrap());
    }
    h.frames(10);
    let names: Vec<&str> = vec!["gpu", "second", "third", "fourth", "fifth"];
    let mut rows = vec![];
    for k in names {
        let name = h.find(&format!("unit {k}"));
        // Its devices are right of its name, on its line.
        let devices = h.texts.iter().filter(|t| t.0 == "= gpu" && t.1.min.x > name.max.x && (t.1.center().y - name.center().y).abs() < 6.0);
        assert!(devices.count() > 0, "{k}");
        rows.push(name.center().y.round() as i32);
    }
    rows.dedup();
    assert!(rows.len() > 1, "{rows:?}");
}

/// A button that asks for a choice does so also while a menu is open (the click closes it). The
/// programs' window is a window of its own: the editor's buttons stay beside it.
#[test]
fn a_button_works_while_a_picker_or_menu_is_open() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let file = |h: &Hand| match h.asked() {
        Some(Asked::Pick(Choice::File { beside })) => Some(*beside),
        _ => None,
    };
    for (button, beside) in [("📂 Open", false), ("+", true)] {
        h.menu(EMPTY);
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Background(_)))));
        h.press(button);
        assert_eq!(file(&h), Some(beside), "{button}");
        h.run("dismiss");
    }
    // Beside it, where nothing is asked: none is open.
    h.menu(EMPTY);
    h.click(EMPTY - vec2(200.0, 0.0));
    assert!(h.asked().is_none());
}

/// The bars between the panes: pressed they stay, dragged they go as far as the pointer, from
/// wherever they were taken; only pointed at, they do nothing.
#[test]
fn the_bars_between_panes_go_with_the_pointer() {
    let mut h = Hand::new("spine", "wait compiled\nshow log\ndock inspector left");
    h.settle();
    const SIDES: [docks::Side; 3] = [docks::Side::Left, docks::Side::Right, docks::Side::Bottom];
    let sizes = |h: &Hand| {
        let d = &h.app.editor.docks;
        [d.size(SIDES[0]), d.size(SIDES[1]), d.size(SIDES[2]), d.split()]
    };
    let pointed = |h: &mut Hand, from: Pos2, along: Vec2, icon: egui::CursorIcon| {
        // The bar's places, by the cursor over them.
        (0..1200).map(|k| from + along * (k as f32)).filter(|p| {
            h.at(*p);
            h.cursor == icon
        }).collect::<Vec<_>>()
    };
    use egui::CursorIcon::{ResizeHorizontal, ResizeVertical};
    let was = sizes(&h);
    let across = pointed(&mut h, pos2(0.0, 300.0), vec2(1.0, 0.0), ResizeHorizontal);
    let down = pointed(&mut h, pos2(600.0, 0.0), vec2(0.0, 1.0), ResizeVertical);
    let split = pointed(&mut h, pos2(1000.0, 0.0), vec2(0.0, 1.0), ResizeVertical);
    assert_eq!(sizes(&h), was, "pointed at");
    let left: Vec<Pos2> = across.iter().copied().filter(|p| p.x < 500.0).collect();
    let right: Vec<Pos2> = across.iter().copied().filter(|p| p.x > 500.0).collect();
    let split: Vec<Pos2> = split.into_iter().filter(|p| p.y < 500.0).collect();
    let width = 1200.0;
    let mut moved = vec![];
    for (which, places, by) in [(0, &left, vec2(30.0, 0.0)), (1, &right, vec2(-30.0, 0.0)), (2, &down, vec2(0.0, -30.0)), (3, &split, vec2(0.0, 30.0))] {
        for p in [places[0], places[places.len() / 2], places[places.len() - 1]] {
            let was = sizes(&h);
            h.at(p);
            h.button(p, LEFT, true);
            h.frames(3);
            assert!((sizes(&h)[which] - was[which]).abs() < 1e-3, "{which} pressed at {p:?}: {was:?} {:?}", sizes(&h));
            h.button(p, LEFT, false);
            h.frames(2);
            let was = sizes(&h);
            h.drag(p, p + by, LEFT);
            let by_now = sizes(&h)[which] - was[which];
            moved.push(by_now);
            assert!(by_now > 0.0, "{which}");
            if which < 2 {
                assert!((by_now * width - 30.0).abs() < 1.5, "{which} dragged at {p:?}: {}", by_now * width);
            }
            h.drag(p + by, p, LEFT);
            assert!((sizes(&h)[which] - was[which]).abs() < 2e-3, "{which} back: {was:?} {:?}", sizes(&h));
        }
    }
    assert_eq!(moved.len(), 12);
}

/// Beside the plot of the frames' times nothing offers to be dragged: it is not zoomed.
#[test]
fn the_plot_of_times_offers_no_drag() {
    let mut h = Hand::new("spine", "wait compiled\nshow status");
    h.settle();
    let icons: Vec<egui::CursorIcon> = (450..800).map(|y| {
        h.at(pos2(1150.0, y as f32));
        h.cursor
    }).collect();
    let plot = icons.iter().position(|c| *c == egui::CursorIcon::Crosshair).expect("no plot");
    assert!(!icons[plot..].iter().any(|c| matches!(c, egui::CursorIcon::ResizeHorizontal | egui::CursorIcon::ResizeVertical)));
}

/// The question where to save is closed by Escape and by a click beside it, as the others are.
#[test]
fn the_question_where_to_save_is_left() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    for by_key in [true, false] {
        h.press("Save as");
        assert!(h.seen("Cancel").is_some());
        match by_key {
            true => h.key(Key::Escape),
            false => h.click(pos2(20.0, 780.0)),
        }
        h.frames(3);
        assert!(h.seen("Cancel").is_none(), "{by_key}");
    }
}

/// A value of several modes is clicked for the list of them; its right click offers its default.
#[test]
fn a_value_of_modes_opens_its_list() {
    let mut h = Hand::new("spine", "wait compiled\nshow inspector");
    h.settle();
    let builds = |h: &Hand| h.app.editor.shown().unwrap().around.options.builds;
    h.press("background");
    assert!(h.seen("wait").is_some(), "no list");
    h.press("wait");
    assert_eq!(builds(&h), mr_core::Builds::Wait);
    let p = h.top("wait");
    h.menu(p);
    h.press("back to default");
    assert_eq!(builds(&h), mr_core::Builds::Background);
}

/// The inspector says where the program made the selected node.
#[test]
fn the_inspector_says_where_a_node_was_made() {
    let mut h = Hand::new("spine", "wait compiled\nshow inspector");
    h.settle();
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.run("open spine");
    h.settle();
    let p = h.find(&walk_id()).center();
    h.click(p);
    let g = h.graph();
    let made = g.nodes.iter().find(|n| n.id == walk_id()).unwrap().places.made.expect("a program's node");
    assert!(h.seen(&format!("at {made}")).is_some(), "not said: {made}");
}

/// A renderer's source not built in opens as the worker of its host reports what it builds,
/// each node made at its line there.
#[test]
fn a_source_opens_as_its_host_reports_it() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../mr-parts/tests/sources/small.rs");
    let text = std::fs::read_to_string(&source).unwrap();
    let line = text.lines().position(|l| l.contains("s.node(\"face_raster\")")).unwrap() as u32 + 1;
    // The host is built before the harness's clock starts: the editor then finds it cached.
    mr_parts::host::build(&source).unwrap_or_else(|e| panic!("{e:?}"));
    let mut h = Hand::new("spine", "wait compiled\nshow inspector");
    h.run(&format!("open {}", source.display()));
    h.settle();
    let g = h.graph();
    let made = g.nodes.iter().find(|n| n.component == "face_raster").and_then(|n| n.places.made);
    let made = made.expect("the source's node, made there");
    assert!(made.file.ends_with("sources/small.rs") && made.line == line, "{made:?}");
}

/// A node's box changes size when a program lands: the harness's frames wait for it, so a place
/// read after an edit is where the box stays.
#[test]
fn a_place_read_after_an_edit_is_where_the_box_stays() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.ctrl(Key::D);
    h.ctrl(Key::Z);
    let read = h.find(&walk_id());
    h.settle();
    assert_eq!(h.find(&walk_id()), read);
}

/// The Knobs pane lists every node with its knobs; a value typed there is the same edit as on
/// the canvas (undone alike), and the filter keeps what has its words.
#[test]
fn every_knob_is_in_the_knobs_pane() {
    let mut h = Hand::new("spine", "wait compiled\nshow knobs");
    h.settle();
    // The texts painted together under the pane's filter: the pane.
    let f = h.find("filter: node, component or knob");
    let pane = |h: &Hand| -> Vec<(String, Rect)> {
        let inside = |t: &&(String, Rect)| t.1.min.y > f.max.y && t.1.min.x >= f.min.x - 10.0;
        h.texts.iter().skip_while(|t| !inside(t)).take_while(inside).cloned().collect()
    };
    let has = |h: &Hand, text: &str| pane(h).iter().any(|t| t.0 == text);
    let g = h.graph();
    for n in &g.nodes {
        let knobs = h.app.editor.library.node(&g, n).component.map_or(0, |c| c.knobs.len());
        assert_eq!(has(&h, &n.id) && has(&h, &n.component), knobs > 0, "{}", n.id);
    }
    let knobs = |h: &Hand| h.graph().nodes.iter().find(|n| n.id == prim_id()).unwrap().knobs.clone();
    let name = pane(&h).into_iter().find(|t| t.0 == "tmax").unwrap().1;
    h.click(pos2(name.min.x - 40.0, name.center().y));
    h.write("7");
    h.key(Key::Enter);
    assert_eq!(knobs(&h), [("tmax".to_string(), 7.0)]);
    h.ctrl(Key::Z);
    assert!(knobs(&h).is_empty(), "{}", h.text());
    // A filter none has: nothing; the knob's name: it alone.
    h.click(f.center());
    h.write("nothing-has-this");
    assert!(!has(&h, &prim_id()) && has(&h, "No knob is as the filter says."));
}

/// A tab dragged onto another's left half goes before it, onto its right half after it, in its
/// own group or another.
#[test]
fn tabs_are_dragged_into_another_order() {
    let mut h = Hand::new("spine", "wait compiled");
    h.settle();
    let pane = |n: &str| Pane::named(n).unwrap();
    let names = |h: &Hand, g| h.app.editor.docks.tabs(g).panes.iter().map(|p| p.name()).collect::<Vec<_>>();
    let tab = |h: &Hand, n: &str| h.find(pane(n).label().as_str());
    let first = names(&h, Group::RightLower)[0];
    let keys = tab(&h, "keys").center();
    let onto = tab(&h, first);
    h.drag(keys, pos2(onto.min.x + 3.0, onto.center().y), LEFT);
    assert_eq!(names(&h, Group::RightLower)[..2], ["keys", first]);
    let keys = tab(&h, "keys").center();
    let onto = tab(&h, first);
    h.drag(keys, pos2(onto.max.x - 3.0, onto.center().y), LEFT);
    assert_eq!(names(&h, Group::RightLower)[..2], [first, "keys"]);
    // Into the upper group, before its tab.
    let keys = tab(&h, "keys").center();
    let onto = tab(&h, "view");
    h.drag(keys, pos2(onto.min.x + 3.0, onto.center().y), LEFT);
    assert_eq!(names(&h, Group::Right), ["keys", "view"]);
}

/// 📂 Open, a node type typed, Enter: the first program listed with a node of it opens (a
/// shipped one, as a copy).
#[test]
fn the_open_picker_opens_the_first_program_typed_for() {
    let library = mr_editor::describe::Described::new(&mr_parts::library());
    let ty_of = |n: &mr_core::structure::NodeSpec| library.component(&n.component).and_then(|a| a.node_type).map(|t| t.0.to_string());
    let shipped = shipped();
    let graphs: Vec<(PathBuf, mr_core::BuiltStructure)> = shipped.iter().map(|p| (p.clone(), mr_editor::choose::head(p).unwrap().graph)).collect();
    let has = |g: &mr_core::BuiltStructure, ty: &str| g.nodes.iter().any(|n| ty_of(n).as_deref() == Some(ty));
    // A node type the spine has not whose name no description of a file without it holds.
    let spine = mr_testing::structure("spine");
    let types: std::collections::BTreeSet<String> = graphs.iter().flat_map(|g| g.1.nodes.iter().filter_map(ty_of)).collect();
    let said = |ty: &str| graphs.iter().any(|(p, g)| !has(g, ty) && common::program_text(&p.to_string_lossy()).to_lowercase().contains(&ty.to_lowercase()));
    let ty = types.iter().find(|t| !has(&spine, t) && !said(t)).expect("a node type to type").clone();
    let mut h = Hand::new("spine", "");
    h.click(h.find("📂 Open").center());
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::File { .. }))));
    h.write(&ty);
    for _ in 0..200 {
        if h.app.editor.heads.len() >= shipped.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.frames(1);
    }
    h.frames(2);
    h.key(Key::Enter);
    h.frames(4);
    let doc = &h.app.editor.shown().unwrap().doc;
    assert_eq!(doc.path, None, "{ty}");
    // The first listed is the first of the tree of kinds, whichever file that is: one with the type.
    assert!(graphs.iter().any(|g| has(&g.1, &ty) && &g.1 == doc.graph()), "{ty}");
}

/// The hint line names what the pointer is over and lists what the Keys table has for it,
/// held keys and a drag change it, an empty graph says how to begin, the preference hides it.
#[test]
fn the_hint_line_says_what_can_be_done_where_the_pointer_is() {
    use mr_editor::ui::keys::{self, At, On};
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    // The line painted that starts with `what`.
    let line = |h: &Hand, what: &str| h.texts.iter().map(|t| t.0.clone()).find(|t| t.starts_with(what)).unwrap_or_else(|| panic!("no line of `{what}` in {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>()));
    // Each gesture the table has there, made with nothing held, by its words.
    let lists = |said: &str, at: At| {
        let there = keys::ALL.iter().filter(|g| g.on == On::Canvas && (g.at.is_empty() || g.at.contains(&at)) && !g.at.contains(&At::Dragged));
        let plain = there.filter(|g| g.by.iter().any(|b| !matches!(b, keys::By::Key(m, _) | keys::By::Click(m, _) | keys::By::Drag(m, _) if !m.is_none()) && !matches!(b, keys::By::Copy | keys::By::Paste)));
        for g in plain {
            assert!(said.contains(g.doc), "{at:?}: no `{}` in `{said}`", g.doc);
        }
    };
    let cam = cam_id();
    h.at(h.find(&cam).center());
    h.frames(2);
    lists(&line(&h, &format!("node {cam}")), At::Node);
    let carried = h.edge_from(&cam);
    let out = h.output(&cam, &carried.from.port);
    h.at(out);
    h.frames(2);
    lists(&line(&h, &format!("output port {}", carried.from.port)), At::Port);
    // Cam's wire: sought up and down from its ends' middle.
    let mid = out.lerp(h.input(&carried.to.node, &carried.to.port), 0.5);
    for dy in (0..100).map(|k| if k % 2 == 0 { k * 2 } else { -k * 2 }) {
        h.at(mid + vec2(0.0, dy as f32));
        if h.texts.iter().any(|t| t.0.starts_with("a wire")) {
            break;
        }
    }
    lists(&line(&h, "a wire"), At::Wire);
    h.at(EMPTY);
    h.frames(2);
    let back = line(&h, "the background");
    lists(&back, At::Background);
    assert!(back.contains("hold Shift"), "{back}");
    // Shift held: what it does there.
    h.mods = Modifiers::SHIFT;
    h.frames(2);
    assert!(line(&h, "the background").contains(keys::PICK_ALL.doc));
    h.mods = Modifiers::NONE;
    // Dragging from the output port: over nothing a new node, over a port that does not fit why.
    h.time += 1.0;
    h.at(out);
    h.button(out, LEFT, true);
    h.at(out + vec2(40.0, 40.0));
    h.at(EMPTY);
    h.frames(2);
    let dragging = line(&h, "the background");
    assert!(dragging.contains("let go: a new node taking it") && dragging.contains(keys::DROP_WIRE.doc), "{dragging}");
    let taken = h.edge_from("world");
    h.at(h.input(&taken.to.node, &taken.to.port));
    h.frames(2);
    assert!(line(&h, &format!("input port {}", taken.to.port)).contains("does not fit: carries"));
    h.key(Key::Escape);
    h.button(EMPTY, LEFT, false);
    h.frames(3);
    // Over a tile of the view: what the pointer does there; its keys once it has the keyboard.
    h.run("collapse right off");
    h.frames(2);
    let tile = pos2(1000.0, 300.0);
    h.at(tile);
    h.frames(2);
    let over = line(&h, "a tile of the view");
    assert!(over.contains(keys::LOOK.doc) && !over.contains(keys::AHEAD.doc), "{over}");
    h.click(tile);
    let flying = line(&h, "a tile of the view");
    assert!(flying.contains(keys::AHEAD.doc) && flying.contains(keys::LEAVE.doc), "{flying}");
    h.key(Key::Escape);
    h.run("collapse right on");
    // A tab, resting under the pointer, lists the table's gestures of a tab.
    h.at(h.find("✏ Graph").center());
    h.frames(60);
    assert!(h.texts.iter().any(|t| t.0.contains(&format!("{}: {}", keys::MOVE_PANE.names(), keys::MOVE_PANE.doc))), "{:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    // A knob's row (the first painted, on the canvas or in the Knobs pane): its gestures.
    h.run("collapse right off");
    h.run("front knobs");
    h.frames(2);
    let knob = h.texts.iter().find(|t| t.0 == "tmax").map(|t| t.1).unwrap();
    h.at(knob.center());
    h.frames(2);
    let row = line(&h, "the row of tmax");
    assert!(row.contains(keys::TYPE.doc) && row.contains(keys::DEFAULT.doc) && !row.contains(keys::TAKE.doc), "{row}");
    h.run("collapse right on");
    // A picker's entry: the table's gestures of a picker.
    h.run("palette");
    h.frames(3);
    let (name, spec, _) = mr_editor::script::COMMANDS.iter().find(|c| c.0 == "open").unwrap();
    let text = format!("{name} {spec}");
    h.at(h.find(&text).center());
    h.frames(2);
    let entry = line(&h, &format!("{text}  ·  "));
    assert!(entry.contains(keys::CHOOSE.doc) && entry.contains(keys::CLOSE.doc), "{entry}");
    h.key(Key::Escape);
    // Hidden by the preference.
    h.run("hints off");
    h.at(EMPTY);
    h.frames(2);
    assert!(!h.texts.iter().any(|t| t.0.starts_with("the background")));
    // A new program says how to begin.
    h.run("new");
    h.frames(3);
    let begin = line(&h, "An empty graph");
    assert!(begin.contains(keys::MENU.doc) && begin.contains(keys::ADD.doc), "{begin}");
    // Panes with nothing to list say how it gets there.
    h.run("collapse right off");
    h.run("collapse bottom off");
    for (pane, said) in [("knobs", "add a node"), ("inputs", "add an input node")] {
        h.run(&format!("front {pane}"));
        h.frames(2);
        let reached = format!("{} on the canvas's background: {said})", keys::MENU.names());
        assert!(h.texts.iter().any(|t| t.0.contains(&reached)), "{pane}: {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    }
}

/// The Explain pane says what the pointer is over, not the selection: a node, a port, a wire, a
/// value's row; the selection again once the pointer is over nothing.
#[test]
fn the_explain_pane_says_what_the_pointer_is_over() {
    let prim = prim_id();
    let mut h = Hand::new("spine", &format!("zoom 1.2 node {prim}\nshow explain\npick node {prim}\nwait compiled"));
    h.settle();
    let says = |h: &Hand, what: &str| h.texts.iter().any(|t| t.0.starts_with(what));
    let shown = |h: &Hand| h.texts.iter().map(|t| t.0.clone()).collect::<Vec<_>>();
    let selected = format!("Node `{prim}` is a");
    h.at(EMPTY);
    h.frames(2);
    assert!(says(&h, &selected), "the selection: {:?}", shown(&h));
    let cam = walk_id();
    let pointed = format!("Node `{cam}` is a");
    h.at(h.find(&cam).center());
    h.frames(2);
    assert!(says(&h, &pointed) && !says(&h, &selected), "{:?}", shown(&h));
    let carried = h.edge_from(&cam);
    let out = h.output(&cam, &carried.from.port);
    h.at(out);
    h.frames(2);
    assert!(says(&h, &format!("Output `{}` gives", carried.from.port)) && !says(&h, &pointed), "{:?}", shown(&h));
    let mid = out.lerp(h.input(&carried.to.node, &carried.to.port), 0.5);
    for dy in (0..100).map(|k| if k % 2 == 0 { k * 2 } else { -k * 2 }) {
        h.at(mid + vec2(0.0, dy as f32));
        if says(&h, "The wire from") {
            break;
        }
    }
    assert!(says(&h, "The wire from"), "{:?}", shown(&h));
    let name = h.find("tmax");
    h.at(pos2(name.min.x - 40.0, name.center().y));
    h.frames(2);
    assert!(says(&h, "Value `tmax` =") && !says(&h, &selected), "{:?}", shown(&h));
    h.at(EMPTY);
    h.frames(2);
    assert!(says(&h, &selected), "{:?}", shown(&h));
}

/// The outputs the program shown is asked for, once they are `want`.
fn asked_for(h: &mut Hand, want: &[&str], when: &str) {
    let asked = |h: &Hand| h.app.editor.shown().unwrap().session.status().and_then(|s| s.asking.asked.clone());
    for _ in 0..500 {
        if asked(h).is_some_and(|a| a == want) {
            return;
        }
        h.frames(1);
    }
    panic!("{when}: asked for {:?}, not {want:?}", asked(h));
}

/// What is drawn is what is asked for: the view behind another tab or in a collapsed dock, the
/// program is asked for no output; drawn again (brought in front, its dock peeked, a window of
/// its own), for those the view shows.
#[test]
fn a_program_is_asked_for_what_is_drawn() {
    let mut h = Hand::new("spine", "wait compiled");
    h.settle();
    asked_for(&mut h, &["image"], "the view in front");
    h.run("tab keys right 0");
    assert!(!h.app.editor.docks.visible(Pane::VIEW));
    asked_for(&mut h, &[], "the keys in front of the view");
    h.run("tab view right 0");
    asked_for(&mut h, &["image"], "the view in front again");
    h.run("collapse right on");
    asked_for(&mut h, &[], "its dock collapsed");
    let strip = pos2(h.size.x - 4.0, h.size.y / 2.0);
    (0..40).for_each(|_| h.at(strip));
    asked_for(&mut h, &["image"], "its dock peeked");
    h.at(EMPTY);
    asked_for(&mut h, &[], "the peek over");
    h.run("dock view window");
    asked_for(&mut h, &["image"], "a window of its own");
}

/// Over a name in the Status, Log or Cost list (a node's, an edge's, a line naming one), the hint
/// line names it and lists what the Keys table has for a list's name.
#[test]
fn the_hint_line_over_a_collapsed_docks_strip_and_the_dock_peeked() {
    use mr_editor::ui::keys::{self, At, On};
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let docs: Vec<_> = keys::ALL.iter().filter(|g| g.on == On::Panes && g.at.contains(&At::Strip)).map(|g| g.doc).collect();
    assert!(docs.len() >= 2, "{docs:?}");
    // The pointer rests on the right dock's strip until the dock peeks open.
    let strip = pos2(h.size.x - 4.0, h.size.y / 2.0);
    (0..40).for_each(|_| h.at(strip));
    let line = h.texts.iter().find(|t| t.0.starts_with("the right dock, collapsed: ")).map(|t| t.0.clone());
    let line = line.unwrap_or_else(|| panic!("no hint line over the peeked dock in {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>()));
    let panes = h.app.editor.docks.tabs(mr_editor::docks::Group::Right).panes.clone();
    assert!(panes.iter().all(|p| line.contains(&p.label())), "{line}");
    assert!(docs.iter().all(|d| line.contains(d)), "{line}");
    // The keys of the command a click on the strip runs are among them.
    assert!(keys::of("collapse").iter().all(|k| line.contains(k.as_str())), "{line}");
}

#[test]
fn the_hint_line_over_a_name_in_the_status_log_and_cost_lists() {
    use mr_editor::ui::keys::{self, At, On};
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let removed = cam_id();
    h.run(&format!("remove-node {removed}"));
    h.run("collapse right off");
    h.run("collapse bottom off");
    let docs: Vec<_> = keys::ALL.iter().filter(|g| g.on == On::Lists && g.at.contains(&At::Named)).map(|g| g.doc).collect();
    assert!(!docs.is_empty());
    let mut found = vec![];
    for pane in ["status", "log", "cost"] {
        h.run(&format!("front {pane}"));
        h.frames(3);
        let names: Vec<_> = h.texts.iter().filter(|t| t.1.min.x > 0.0).cloned().collect();
        for (text, at) in names {
            h.at(at.center());
            h.frames(2);
            let said = format!("{text}  ·  ");
            if let Some(line) = h.texts.iter().find(|t| t.0.starts_with(&said)) {
                assert!(docs.iter().all(|d| line.0.contains(d)), "{pane}: {}", line.0);
                found.push(pane);
                break;
            }
        }
    }
    assert_eq!(found, ["status", "log", "cost"], "a name with its hint line in every list");
}

/// A mark's look is looked for only on the thing it marks: a stroke of its colour and width
/// elsewhere in the frame does not count.
#[test]
fn a_mark_is_looked_for_on_its_thing_alone() {
    let look = mr_editor::explain::look(mr_editor::explain::Key::Building);
    let thing = Rect::from_min_size(pos2(100.0, 100.0), vec2(80.0, 40.0));
    let stroke = |at: Rect| Painted { bounds: at, fill: None, stroke: Some((look.line, look.width)), text: None };
    let words = Painted { bounds: thing.shrink(10.0), fill: None, stroke: None, text: Some(("w".into(), vec![look.words])) };
    let elsewhere = [words.clone(), stroke(thing.translate(vec2(400.0, 0.0)))];
    assert_eq!(Painted::lacks(&elsewhere, &look, 1.0, thing).len(), 1, "a stroke outside the thing was counted");
    assert!(Painted::lacks(&elsewhere, &look, 1.0, thing.translate(vec2(400.0, 0.0))).len() == 1, "words outside the thing were counted");
    assert!(Painted::lacks(&[words, stroke(thing)], &look, 1.0, thing).is_empty(), "the thing's own stroke and words not counted");
}

/// Every mark of the table is painted as its row says, by a scripted state of the editor: the
/// draw list of a frame holds a stroke, words or a fill of each colour the row's look states
/// (and a stroke of its width, or filled dots of its dots' size); the test fails for a mark no state here reaches.
#[test]
fn every_mark_is_painted_as_its_row_says() {
    use mr_editor::explain::{Key as Mark, MARKS};
    let mut shown: Vec<Mark> = vec![];
    let mut problems: Vec<(Mark, String)> = vec![];
    let mut check = |h: &Hand, scene: &str, keys: &[Mark], on: Rect| {
        for k in keys {
            let lacks = Painted::lacks(&h.shapes, &mr_editor::explain::look(*k), 1.0, on);
            if !lacks.is_empty() {
                problems.push((*k, format!("{k:?} in {scene}: lacks {lacks:?}")));
            }
            shown.push(*k);
        }
    };
    let prim = prim_id();
    let mut h = Hand::new("spine", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let cam = cam_id();
    let carried = h.edge_from(&cam);
    check(&h, "a program at rest", &[Mark::InFrame, Mark::Arrow], h.wire_box((&carried.from.node, &carried.from.port), (&carried.to.node, &carried.to.port)));
    check(&h, "a program at rest", &[Mark::Fold, Mark::KnobDefault], h.node_box(&prim));
    h.run(&format!("pick node {prim}"));
    h.settle();
    check(&h, "a node picked", &[Mark::Picked], h.node_box(&prim));
    h.at(h.find(&cam).center());
    h.frames(2);
    check(&h, "a node pointed at", &[Mark::Hovered], h.node_box(&cam));
    // A wire dragged from an output over an input that takes it, then one that does not.
    let taken = h.edge_from("world");
    let (a, fit) = (h.output(&cam, &carried.from.port), h.input(&carried.to.node, &carried.to.port));
    h.time += 1.0;
    h.at(a);
    h.button(a, LEFT, true);
    h.at(a + vec2(40.0, 40.0));
    h.frames(2);
    check(&h, "a wire dragged", &[Mark::Dragged], Rect::from_two_pos(a, a + vec2(40.0, 40.0)).expand(8.0));
    check(&h, "a wire dragged", &[Mark::Target], h.port_box(&carried.to.node, &carried.to.port));
    check(&h, "a wire dragged", &[Mark::Unfitting], h.port_box(&taken.to.node, &taken.to.port));
    // Words beside the dragged wire's end: what is around the pointer.
    let beside = |p: Pos2| Rect::from_center_size(p, vec2(240.0, 80.0));
    let refusing = h.input(&taken.to.node, &taken.to.port);
    h.at(refusing);
    h.frames(2);
    check(&h, "a wire dragged over a port that refuses it", &[Mark::DropRefused], beside(refusing));
    h.at(fit);
    h.frames(2);
    h.at(EMPTY);
    h.frames(2);
    check(&h, "a wire dragged over the background", &[Mark::DropSaid], beside(EMPTY));
    h.key(Key::Escape);
    h.button(EMPTY, LEFT, false);
    h.frames(3);
    h.at(fit);
    h.frames(2);
    check(&h, "the pointer over a port, no wire dragged", &[Mark::PortHovered], h.port_box(&carried.to.node, &carried.to.port));
    // A box dragged on the background.
    h.time += 1.0;
    h.at(EMPTY);
    h.mods = Modifiers::SHIFT;
    h.button(EMPTY, LEFT, true);
    (1..=4).for_each(|k| h.at(EMPTY + vec2(30.0, -20.0) * k as f32));
    h.frames(1);
    check(&h, "a box dragged", &[Mark::Lasso], Rect::from_two_pos(EMPTY, EMPTY + vec2(120.0, -80.0)));
    h.button(EMPTY, LEFT, false);
    h.mods = Modifiers::NONE;
    h.frames(3);
    // A port with nothing bound.
    h.run(&format!("unbind view {cam}.view"));
    h.settle();
    check(&h, "an input unbound", &[Mark::Needed], h.port_box(&cam, "view"));
    h.run(&format!("on {prim} 0"));
    h.settle();
    check(&h, "a node with devices stated", &[Mark::Chip], h.node_box(&prim));
    // Marks reached by a state a script makes of a fresh copy of the spine, by the commands of the
    // row, one line each: the draw list of the settled frame must hold each mark of the row as
    // its look says, on the thing the row names.
    type On = fn(&Hand) -> Rect;
    let both: On = |h| h.node_box("cam").union(h.node_box("prim"));
    let wire: On = |h| {
        let edges = h.graph().edges;
        let e = edges.iter().find(|e| e.from.node == cam_id() && e.to.node == prim_id()).unwrap();
        h.wire_box((&e.from.node, &e.from.port), (&e.to.node, &e.to.port))
    };
    let node: On = |h| h.node_box("prim");
    let by_script: &[(&[Mark], &[&str], On)] = &[
        (&[Mark::Typed, Mark::Undeclared, Mark::NodeWrong, Mark::Wrong], &["bind cam.nowhere prim.nothing", "save"], both),
        (&[Mark::Late], &["timing cam.camera prim.camera late"], wire),
        (&[Mark::Async], &["timing cam.camera prim.camera async"], wire),
        (&[Mark::Selected], &["pick edge cam.camera prim.camera"], wire),
        (&[Mark::KnobChanged], &["knob prim tmax 500"], node),
        (&[Mark::Gates], &["add-gate cam.camera prim.camera"], wire),
        (&[Mark::Observed], &["observe cam.camera prim.camera seen"], wire),
        (&[Mark::Fusion, Mark::Outcome], &["fusion cam.camera prim.camera fuse"], wire),
        (&[Mark::Dropped], &["unbind world store.changes", "unbind world shade.materials", "unbind world shade.sky"], |h| h.node_box("world")),
        (&[Mark::Unit], &["add-unit k0 0", "unit prim k0"], node),
        (&[Mark::Nowhere], &["add-unit k0 nodevice", "save"], |h| h.window()),
    ];
    for (keys, lines, on) in by_script {
        // What is wrong is said by the build of the source saved, in a file of the test's own.
        let saved = lines.contains(&"save");
        let mut h = if saved { Hand::own("spine", &format!("{CANVAS}\nzoom 1")) } else { Hand::new("spine", &format!("{CANVAS}\nzoom 1")) };
        h.settle();
        lines.iter().for_each(|l| h.run(l));
        h.settle();
        for _ in 0..20000 {
            if !saved || !h.app.editor.shown().unwrap().session.reasons().is_empty() {
                break;
            }
            h.frame(vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        check(&h, &lines.join("; "), keys, on(&h));
    }
    // A value typed into a knob's row that is no number: clicked, typed and taken, as a user does.
    let mut h = Hand::new("spine", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let name = h.near(&prim, "tmax");
    h.click(pos2(name.min.x - 40.0, name.center().y));
    h.write("nonsense");
    h.key(Key::Enter);
    check(&h, "a value typed that is no number", &[Mark::RowRefused], h.row_box(&prim, "tmax"));
    // A program that fails: columns' march refuses a camera that is not level (the spine's does
    // not), as tests/inside.rs sets the pose. The view is drawn: what is drawn nowhere is not
    // asked for, so its march would not run, nor fail.
    let mut h = Hand::new("columns", &format!("{CANVAS}\nzoom 1"));
    h.run("collapse right off");
    h.settle();
    let level = h.app.editor.pose.unwrap();
    h.app.editor.pose = Some(mr_parts::flown::Pose { pitch: -0.5, ..level });
    let failed = |h: &Hand| matches!(h.app.editor.shown().unwrap().session.state(), State::Failed(_));
    for _ in 0..600 {
        if failed(&h) {
            break;
        }
        h.frames(1);
    }
    assert!(failed(&h), "columns' program did not fail");
    h.frames(3);
    let State::Failed(why) = h.app.editor.shown().unwrap().session.state() else { unreachable!() };
    let at = why.at.split('.').next().unwrap().to_string();
    check(&h, "a program that failed", &[Mark::FailedNode], h.node_box(&at));
    check(&h, "a program that failed", &[Mark::Failed], h.window());
    // Inputs no shipped component declares: a node of the test's own component, `prim`'s with
    // an optional input and one of a group more, nothing bound to it.
    let mut h = Hand::new("spine", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let mut library = mr_parts::library();
    let component = h.graph().nodes.iter().find(|n| n.id == prim).unwrap().component.clone();
    let shipped = library.component(&component).unwrap();
    library.components_mut().push((
        "two_ways",
        mr_core::component_maker(move || {
            let mut c = shipped.clone();
            let like = c.inputs[0].clone();
            c.inputs.push(mr_core::Port { name: "maybe", ..like.clone() }.optional());
            c.inputs.push(mr_core::Port { name: "either", ..like }.one_of("pair"));
            c
        }),
    ));
    h.app.editor.library = mr_editor::describe::Described::new(&library);
    h.run("add-node ways two_ways");
    h.settle();
    check(&h, "a node with an optional input unbound", &[Mark::Optional], h.port_box("ways", "maybe"));
    check(&h, "a node with one of a group unbound", &[Mark::OneOf], h.port_box("ways", "either"));
    // Marks of what a program does as it runs, by a program and the commands of the row: frame by
    // frame until the state is there, the draw list of that frame holding each mark of the row on
    // the node in that state; the view drawn, as nothing runs for what is drawn nowhere.
    type Holds = fn(&Hand) -> Option<String>;
    fn ran(h: &Hand) -> Vec<(String, usize)> {
        let shown = h.app.editor.shown().unwrap();
        shown.session.status().map_or(vec![], |s| mr_editor::scene::ran(shown.doc.graph(), s))
    }
    let building: Holds = |h| h.app.editor.shown().unwrap().session.building().first().map(|b| b.split('.').next().unwrap().to_string());
    let rounds: Holds = |h| ran(h).into_iter().find(|n| n.1 > 1).map(|n| n.0);
    let unchanged: Holds = |h| ran(h).into_iter().find(|n| n.1 == 0).map(|n| n.0);
    let by_run: &[(&[Mark], &str, &[&str], Holds)] = &[
        (&[Mark::Building], "spine", &["option swap_checks 2"], building),
        (&[Mark::Rounds], "discover", &[], rounds),
        (&[Mark::Unchanged], "spine", &[], unchanged),
    ];
    for (keys, graph, lines, holds) in by_run {
        let mut h = Hand::new(graph, &format!("{CANVAS}\nzoom 1"));
        h.run("collapse right off");
        h.settle();
        lines.iter().for_each(|l| h.app.editor.push(Command::parse(l).unwrap()));
        for _ in 0..2000 {
            h.frame(vec![]);
            if holds(&h).is_some() {
                break;
            }
        }
        let held = holds(&h).unwrap_or_else(|| panic!("{keys:?}: {graph} with {lines:?} never in its state"));
        check(&h, &format!("{graph}; {}", lines.join("; ")), keys, h.node_box(&held));
    }
    for m in MARKS.iter() {
        assert!(shown.contains(&m.key), "{:?} is painted by no scene", m.key);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The switch above the graph pane, clicked, shows the canvas and the source in turn, the
/// document unchanged.
#[test]
fn the_switch_clicked_leaves_the_document_unchanged() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let doc = |h: &Hand| {
        let o = h.app.editor.shown().unwrap();
        (o.doc.text(), o.doc.version(), o.doc.dirty())
    };
    let before = doc(&h);
    assert!(!h.app.editor.shown().unwrap().as_text);
    for (label, as_text) in [("📄 text", true), ("✏ graph", false), ("📄 text", true)] {
        h.press(label);
        assert_eq!(h.app.editor.shown().unwrap().as_text, as_text, "{label}");
        assert_eq!(h.texts.iter().any(|t| t.0 == before.0), as_text, "{label}");
        assert_eq!(doc(&h), before, "{label}");
    }
}

/// The rectangles of the areas of the order `order` shown last frame: of tips at
/// `Order::Tooltip`, of menus and pickers at `Order::Foreground`.
fn areas(h: &Hand, order: egui::Order) -> Vec<Rect> {
    h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == order).filter_map(|l| m.area_rect(l.id)).collect())
}

/// Resting on the canvas's nodes, ports and wires paints no tip there: the hint line says it.
#[test]
fn a_tip_never_covers_the_canvas() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    let cam = cam_id();
    let carried = h.edge_from(&cam);
    let doc = h.app.editor.library.component(&h.component(&cam)).map(|c| c.doc.to_string()).unwrap_or_default();
    let out = h.output(&cam, &carried.from.port);
    let wire = out.lerp(h.input(&carried.to.node, &carried.to.port), 0.5);
    let canvas = Rect::from_min_max(pos2(0.0, h.find(&cam).min.y.min(wire.y) - 40.0), pos2(h.size.x, h.size.y));
    for (what, at, says) in [("node", h.find(&cam).center(), doc.clone()), ("port", out, format!("output port {}", carried.from.port))] {
        h.at(at);
        h.frames(60);
        let tips = areas(&h, egui::Order::Tooltip);
        assert!(tips.iter().all(|t| !t.intersects(canvas)), "{what}: a tip at {tips:?}");
        let first = says.lines().next().unwrap_or_default();
        assert!(h.texts.iter().any(|t| t.0.contains(first)), "{what}: no `{first}` in the hint line");
    }
    // Cam's wire: sought up and down from its ends' middle.
    for dy in (0..100).map(|k| if k % 2 == 0 { k * 2 } else { -k * 2 }) {
        h.at(wire + vec2(0.0, dy as f32));
        if h.texts.iter().any(|t| t.0.starts_with("a wire")) {
            break;
        }
    }
    h.frames(60);
    assert!(h.texts.iter().any(|t| t.0.starts_with("a wire")), "no wire in the hint line");
    let tips = areas(&h, egui::Order::Tooltip);
    assert!(tips.iter().all(|t| !t.intersects(canvas)), "wire: a tip at {tips:?}");
}

/// A row of a menu or picker has its tip beside the whole of it, over none of its rows.
#[test]
fn a_tip_in_a_menu_covers_none_of_its_rows() {
    let mut h = Hand::new("spine", CANVAS);
    h.settle();
    h.menu(EMPTY);
    h.press("add a node ⏵");
    let Some(Asked::Pick(choice)) = h.asked().cloned() else { panic!("no picker: {:?}", h.asked()) };
    let groups = h.app.editor.groups("", &choice);
    let entry = groups.iter().flat_map(|g| &g.entries).find(|e| !e.doc.is_empty() && h.seen(&e.text).is_some()).expect("an entry with a description, shown").clone();
    h.at(h.find(&entry.text).center());
    h.frames(60);
    let tips = areas(&h, egui::Order::Tooltip);
    let menus = areas(&h, egui::Order::Foreground);
    assert!(!tips.is_empty(), "no tip over {}", entry.text);
    assert!(!menus.is_empty());
    for t in &tips {
        assert!(menus.iter().all(|m| !t.intersects(*m)), "the tip {t:?} over the picker {menus:?}");
    }
}

/// Open shows the programs in a window of their own: typed for, one is opened by Enter and
/// by a double click, and the tab shows it; Escape closes it, opening nothing.
#[test]
fn the_programs_are_a_window_of_their_own() {
    let shipped = shipped();
    let spine = mr_testing::structure("spine");
    let other = shipped.iter().map(|p| (p.clone(), mr_editor::choose::head(p).unwrap().graph)).find(|g| g.1 != spine).expect("a program not the spine's");
    let stem = other.0.file_stem().unwrap().to_string_lossy().into_owned();
    let mut h = Hand::new("spine", "");
    let open = |h: &mut Hand| {
        h.click(h.find("📂 Open").center());
        assert!(matches!(h.asked(), Some(Asked::Pick(Choice::File { .. }))));
        assert!(h.seen("MultiRenderer: open").is_some(), "no window of programs");
    };
    // Escape: closed, nothing opened.
    open(&mut h);
    h.key(Key::Escape);
    h.frames(4);
    assert!(h.asked().is_none());
    assert!(h.seen("MultiRenderer: open").is_none());
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &spine);
    // Typed for and Enter.
    open(&mut h);
    h.write(&stem);
    for _ in 0..200 {
        if h.app.editor.heads.len() >= shipped.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.frames(1);
    }
    h.frames(2);
    h.key(Key::Enter);
    h.frames(4);
    assert!(h.asked().is_none());
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &other.1, "{stem}");
    assert!(h.texts.iter().any(|t| t.0.contains(&stem)), "no tab of {stem}");
    // A double click on its row.
    let file = h.file.display().to_string();
    h.run(&format!("open {file}"));
    h.frames(4);
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &spine);
    open(&mut h);
    h.write(&stem);
    h.frames(4);
    let title = h.find("MultiRenderer: open");
    // Its row names its file; within the window, under its title.
    let window = areas(&h, egui::Order::Middle).into_iter().find(|w| w.contains_rect(title)).expect("the window");
    let rows: Vec<_> = h.texts.iter().filter(|t| t.0 == stem && window.contains_rect(t.1) && t.1.min.y > title.max.y).collect();
    // The filter above the rows says the same.
    let row = rows.iter().max_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y)).unwrap_or_else(|| panic!("no row of {stem} in {:?}", h.texts)).1;
    h.click(row.center());
    assert!(matches!(h.asked(), Some(Asked::Pick(_))), "a click keys it, opening nothing");
    h.double(row.center());
    assert!(h.asked().is_none());
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &other.1, "{stem}");
}

/// A knob's row offers a slider over the range its component declares, and only then: a drag
/// past its right end sets the highest value of the range, a value typed past the range is kept
/// as typed. The sentences explaining a row say the range where one is declared, else none.
#[test]
fn a_knob_with_a_declared_range_offers_a_slider_over_it() {
    let mut h = Hand::new("spine", "wait compiled\nshow knobs");
    let lib = &h.app.editor.library;
    let ranged = |n: &str| lib.component(n).and_then(|c| c.knobs.iter().find(|k| k.range.is_some()).cloned());
    let (component, knob) = lib.components().iter().find_map(|(n, _)| ranged(n).map(|k| (n.to_string(), k))).expect("a knob declaring a range");
    let (low, high) = knob.range.unwrap();
    let g = h.graph();
    let prim = g.nodes.iter().find(|n| n.id == prim_id()).unwrap();
    assert!(lib.node(&g, prim).component.unwrap().knobs.iter().all(|k| k.range.is_none()));
    // The explaining sentences.
    let said = |decl| {
        let row = mr_editor::ui::knobs::Row { mark: "", marked: "", switch: false, value: knob.default, default: Some(knob.default), name: knob.name, doc: knob.doc, modes: knob.modes, decl, refused: &[] };
        mr_editor::explain::row(&row)
    };
    assert!(said(Some(&knob)).contains(&mr_editor::explain::range_said((low, high))), "{:?}", said(Some(&knob)));
    assert!(!said(None).iter().any(|s| s.contains("range")), "{:?}", said(None));
    let tip = mr_editor::ui::knobs::slider_tip(&knob);
    let tipped = |h: &Hand| h.texts.iter().any(|t| t.0.starts_with("drag over its range"));
    // A row without a range: the value's field and the name, nothing between.
    h.settle();
    let f = h.find("filter: node, component or knob");
    let name = |h: &Hand, text: &str| h.texts.iter().find(|t| t.0 == text && t.1.min.y > f.max.y && t.1.min.x >= f.min.x - 10.0).unwrap().1;
    let tmax = name(&h, "tmax");
    h.at(pos2(tmax.min.x - 20.0, tmax.center().y));
    h.frames(60);
    assert!(!tipped(&h));
    // A row with one: the slider between them.
    h.run(&format!("add-node ranged {component}"));
    h.click(f.center());
    h.write("ranged");
    h.settle();
    let at = name(&h, knob.name);
    let value = |h: &Hand| h.graph().nodes.iter().find(|n| n.id == "ranged").unwrap().knobs.iter().find(|k| k.0 == knob.name).map(|k| k.1);
    let slider = pos2(at.min.x - 30.0, at.center().y);
    h.at(slider);
    h.frames(60);
    assert!(h.texts.iter().any(|t| t.0 == tip), "{:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    h.drag(slider, pos2(at.min.x + 40.0, at.center().y), PointerButton::Primary);
    h.settle();
    assert_eq!(value(&h), Some(high));
    let past = high * 10.0 + 1.0;
    h.click(pos2(at.min.x - 100.0, at.center().y));
    h.write(&past.to_string());
    h.key(Key::Enter);
    h.settle();
    assert_eq!(value(&h), Some(past));
}

/// A slider walks its knob's range as the knob declares: the middle of a logarithmic range is
/// the geometric mean of its ends (10 of 1 to 100), of a linear one the arithmetic mean; a whole
/// knob sets whole values (8 of 1 to 64 in ratio), a knob of quarters quarters, its tip saying the
/// step; where a value is drawn is its place back; and the sentences explaining such a row say its
/// spacing, its step and the value read.
#[test]
fn a_slider_walks_a_logarithmic_range_in_ratio() {
    use mr_core::{KnobDecl, Spacing};
    use mr_editor::ui::knobs::{slid, slider_place};
    let log = KnobDecl { name: "size", default: 4.0, range: Some((1.0, 100.0)), spacing: Spacing::Logarithmic, ..KnobDecl::NONE };
    let even = KnobDecl { spacing: Spacing::Linear, ..log.clone() };
    let whole = KnobDecl { range: Some((1.0, 64.0)), step: 1.0, ..log.clone() };
    let stepped = KnobDecl { range: Some((0.0, 1.0)), step: 0.25, spacing: Spacing::Linear, ..log.clone() };
    assert_eq!([0.1, 0.2, 0.6, 1.0].map(|p| slid(&stepped, p)), [0.0, 0.25, 0.5, 1.0].map(Some));
    assert!(mr_editor::ui::knobs::slider_tip(&stepped).contains("in steps of 0.25"));
    assert_eq!([0.0, 0.5, 1.0].map(|p| slid(&log, p)), [1.0, 10.0, 100.0].map(Some));
    assert_eq!(slid(&log, 0.25), Some(3.16));
    assert_eq!(slid(&even, 0.5), Some(50.5));
    assert_eq!([0.0, 0.5, 0.6, 1.0].map(|p| slid(&whole, p)), [1.0, 8.0, 12.0, 64.0].map(Some));
    assert_eq!([0.5, 1000.0, -3.0].map(|v| slider_place(&log, v)), [0.0, 1.0, 0.0]);
    let row = mr_editor::ui::knobs::Row { mark: "", marked: "", switch: false, value: 4.4, default: Some(4.0), name: "size", doc: "", modes: &[], decl: Some(&whole), refused: &[] };
    let said = mr_editor::explain::row(&row);
    assert!(said.iter().any(|s| s.contains("geometric mean")) && said.iter().any(|s| s.contains("steps of 1") && s.contains("here 4.")), "{said:?}");
    assert!((slider_place(&log, 10.0) - 0.5).abs() < 1e-12);
}

/// A post effect needing what no output gives, but an edge of the structure carries: the chain
/// offers to add that output, and with it added the offer goes; nothing is added unasked.
#[test]
fn a_needed_output_an_edge_carries_is_offered() {
    let mut h = Hand::new("spine", "chain-add depth_of_field\nshow chain\nwait compiled");
    h.settle();
    let outputs = |h: &Hand| h.app.editor.shown().unwrap().doc.graph().outputs.iter().map(|o| (o.0.clone(), o.1.node.clone(), o.1.port.clone())).collect::<Vec<_>>();
    assert_eq!(outputs(&h).len(), 1);
    let offer = h.find("add output hits (prim.hits)").center();
    h.click(offer);
    h.settle();
    assert_eq!(outputs(&h)[1..], [("hits".to_string(), "prim".to_string(), "hits".to_string())]);
    assert!(!h.texts.iter().any(|t| t.0.starts_with("add output")), "{}", h.text());
}
