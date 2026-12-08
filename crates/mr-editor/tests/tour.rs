//! The tour: the shipped one is played to a picture, goes on when a step is done by hand, and
//! names only what the library has.
use std::time::{Duration, Instant};

use mr_editor::{
    command::Command,
    editor::Editor,
    session::State,
    tour::{self, SHIPPED},
};

const SIZE: [u32; 2] = [64, 40];

fn make(e: &mut Editor, line: &str) {
    e.push(Command::parse(line).unwrap());
    assert_eq!(e.settle(), Vec::<String>::new(), "{line}");
}

fn at(e: &Editor) -> usize {
    e.tour.as_ref().unwrap().at
}

fn until(e: &mut Editor, what: &str, done: impl Fn(&Editor) -> bool) {
    let t = Instant::now();
    loop {
        e.graphs.iter_mut().for_each(|o| o.session.shown_at(SIZE));
        e.frame();
        if done(e) {
            return;
        }
        let state = e.shown().map_or(String::new(), |o| o.session.state().to_string());
        let state = format!("{state}; {}", e.lines().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" | "));
        assert!(t.elapsed() < Duration::from_secs(60), "{what}: {state}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn every_step_of_the_shipped_tour_parses_and_names_what_the_library_has() {
    let e = Editor::default();
    let steps = tour::parse(SHIPPED).unwrap();
    assert!(steps.len() > 3);
    for (n, s) in steps.iter().enumerate() {
        let unknown: Vec<_> = s.done.iter().flat_map(|d| d.unknown(&e.library)).collect();
        assert!(unknown.is_empty(), "step {}: {unknown:?}", n + 1);
        let words = tour::words(&s.say, &e.library);
        assert!(!words.contains('{'), "step {}: {words}", n + 1);
        for line in &s.lines {
            if let Some(w) = line.strip_prefix("worlds ") {
                assert!(e.library.worlds.iter().any(|x| x.name == w), "step {}: {line}", n + 1);
            }
        }
    }
    // A menu's entry named by its key reads as the menu's own label.
    assert_eq!(tour::words("choose \"{menu input}\"", &e.library), "choose \"add an input node\"");
    assert!(tour::parse("say words\ndo no-such-command\ndone runs").is_err());
    assert!(tour::parse("say words\ndone no-such-condition").is_err());
    assert!(tour::parse("say words\ndo new").is_err(), "a step with no condition");
}

#[test]
fn the_shipped_tour_done_for_the_user_ends_with_a_running_program_and_a_picture() {
    let mut e = Editor::default();
    make(&mut e, "tour");
    e.frame();
    assert!(e.shown().is_some_and(|o| tour::empty(o.doc.graph())));
    let count = e.tour.as_ref().unwrap().steps.len();
    while at(&e) < count {
        let n = at(&e);
        make(&mut e, "tour do");
        until(&mut e, &format!("step {} done", n + 1), |e| at(e) > n);
    }
    let open = e.shown().unwrap();
    assert!(matches!(open.session.state(), State::Runs { .. }), "{}", open.session.state());
    assert!(open.session.outputs().iter().any(|o| o.extent == Some(SIZE)));
    make(&mut e, "tour leave");
    assert!(e.tour.is_none());
}

#[test]
fn a_step_done_by_hand_lets_the_tour_go_on() {
    let mut e = Editor::default();
    make(&mut e, "tour");
    assert_eq!(at(&e), 0);
    make(&mut e, "add-input v camera data");
    assert_eq!(at(&e), 1, "an input of the type the step asks for, under a name of its own");
    make(&mut e, "add-node c pinhole_camera");
    assert_eq!(at(&e), 2);
    make(&mut e, "tour back");
    assert_eq!(at(&e), 1);
    make(&mut e, "move node c 40 40");
    make(&mut e, "bind v c.view");
    assert_eq!(at(&e), 3, "once the graph changes, the steps done are gone past again");
}
