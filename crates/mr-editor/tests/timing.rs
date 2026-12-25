//! The editor's tests whose pass or fail is a bound on wall time. They share a binary that
//! `scripts/check.py` runs alone, its tests one at a time, after the others: a neighbour
//! busy beside them lengthens what they measure.
use std::time::{Duration, Instant};

use egui::vec2;
use mr_editor::{App, command::Command, describe::Described, doc::{Document, Layout, Timing}, layout};
use mr_editor::session::Launch;
use mr_editor::layout::route;

use crate::common;
use common::*;

/// How long a frame of the window may take.
const FRAME: Duration = Duration::from_millis(30);

/// A frame of many pixels is made into a picture beside the window: the frames drawn meanwhile,
/// and the one it is taken in, are as short as any.
#[test]
fn a_large_frame_is_shown_without_the_window_waiting() {
    let mut h = Hand::new("spine", "");
    h.size = vec2(6000.0, 4500.0);
    h.run("dock view centre");
    h.settle();
    let pixels = |h: &Hand| h.app.editor.graphs[0].session.outputs().first().and_then(|o| o.extent).map_or(0, |[x, y]| x as u64 * y as u64);
    while pixels(&h) < 10_000_000 {
        std::thread::sleep(Duration::from_millis(20));
        h.frames(1);
    }
    h.run("pause");
    h.frames(60);
    let output = h.app.editor.graphs[0].session.outputs()[0].name.clone();
    let mut worst: Vec<Duration> = vec![];
    for look in ["table", "image", "table", "image", "table", "image", "table", "image"] {
        h.app.editor.push(Command::parse(&format!("show-as {output} {look}")).unwrap());
        let mut most = Duration::ZERO;
        for _ in 0..40 {
            let t = Instant::now();
            h.frame(vec![]);
            most = most.max(t.elapsed());
            std::thread::sleep(Duration::from_millis(5));
        }
        if look == "image" {
            worst.push(most);
        }
    }
    // The least of them: what else the machine does lengthens some.
    let least = *worst.iter().min().unwrap();
    assert!(least < FRAME, "{worst:?}");
}

/// The window is gone at once, its renderer in the middle of a frame: a frame the test holds
/// there, a gate on an edge inside the frame holding every piece back for longer than the
/// window is open, and closing right after a frame ended, so the next has just begun.
#[test]
fn closing_does_not_wait_for_a_renderer() {
    let g = mr_testing::structure("reference");
    let e = g.edges.iter().find(|e| e.fuse.is_none() && Timing::of(e) == Timing::InFrame).unwrap();
    let (a, b) = (&e.from, &e.to);
    let mut h = Hand::new("reference", &format!("add-gate {a} {b}\ngate-knob {a} {b} 0 latency 1000"));
    h.settle();
    let t = Instant::now();
    while h.app.editor.graphs[0].session.counts().1 == 0 || t.elapsed() < Duration::from_millis(500) {
        h.frames(1);
    }
    // A frame is given at the end of a second's holding: the next one begins at once.
    let seen = h.app.editor.graphs[0].session.counts().1;
    while h.app.editor.graphs[0].session.counts().1 == seen {
        h.frame(vec![]);
    }
    let mut app = std::mem::replace(&mut h.app, App::new(&[], None, Launch::TestThread));
    let leaving = app.editor.hand_over();
    let t = Instant::now();
    drop(app);
    let closed = t.elapsed();
    let t = Instant::now();
    leaving.wait();
    assert!(closed < Duration::from_millis(100), "{closed:?}");
    assert!(t.elapsed() > closed, "no frame was under way");
}

#[test]
fn routing_a_shipped_program_is_fast_enough_for_every_frame_of_a_drag() {
    // Every frame while dragging: well inside one.
    const BOUND: Duration = Duration::from_millis(4);
    let library = Described::new(&mr_parts::library());
    let mut slowest = Duration::ZERO;
    for path in shipped() {
        let g = Document::open(&path).unwrap().graph().clone();
        let s = scene(&g, &Layout::default(), &library, &[]);
        let ways: Vec<Vec<[f32; 2]>> = s.lines.iter().map(|l| l.way.clone()).collect();
        let boxes: Vec<layout::Rect> = s.nodes.iter().map(|n| [n.at, [n.at[0] + n.size[0], n.at[1] + n.size[1]]]).collect();
        let wires: Vec<[[f32; 2]; 2]> = s.lines.iter().map(|l| [l.start, l.end]).collect();
        // The quickest of the runs: what the routing costs, not how busy the machine is, so
        // it is tried on where the first ones are over the bound.
        let mut quickest = Duration::MAX;
        for n in 0..400 {
            if n >= 20 && quickest < BOUND {
                break;
            }
            let at = Instant::now();
            assert_eq!(layout::route(&boxes, &wires), ways);
            quickest = quickest.min(at.elapsed());
        }
        slowest = slowest.max(quickest);
    }
    println!("slowest route {slowest:?}");
    assert!(slowest < BOUND, "{slowest:?}");
}

#[test]
fn routing_is_fast() {
    let (boxes, wires) = strewn(7, 40, 60);
    // The quickest of several runs: a machine busy with other work slows any one run many
    // times over (a single run of 80 ms alone took over 500 ms beside four full checks), and
    // the quickest is the one least disturbed.
    let mut took = Duration::MAX;
    for _ in 0..8 {
        let at = Instant::now();
        let ways = route(&boxes, &wires);
        took = took.min(at.elapsed());
        assert_eq!(ways.len(), 60);
        if took.as_millis() < 500 {
            break;
        }
    }
    println!("40 boxes, 60 wires: {took:?}");
    assert!(took.as_millis() < 500, "the quickest of 8 runs: {took:?}");
}
