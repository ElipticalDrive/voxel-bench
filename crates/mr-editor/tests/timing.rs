//! The editor's tests whose pass or fail is a bound on wall time. They share a binary that
//! `scripts/check.py` runs alone, its tests one at a time, after the others: a neighbour
//! busy beside them lengthens what they measure.
use std::time::{Duration, Instant};

use egui::vec2;
use mr_editor::{App, command::Command, doc::Timing, session::Launch};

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
    // Over the bound it tries on, to 40 pictures: other work on the machine lengthens frames for
    // a while, a window that waits for its picture is over the bound at every one.
    for look in ["table", "image"].into_iter().cycle().take(80) {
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
            if worst.len() >= 4 && worst.iter().any(|w| *w < FRAME) {
                break;
            }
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
