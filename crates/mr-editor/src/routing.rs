//! The wires' ways kept between frames: routed again only when the boxes or the wires changed
//! (the key: everything `layout::route` reads), on a thread of its own, a frame waiting for it
//! only `WAIT`. Until it answers, the wires whose ends stayed keep their last ways and the
//! others go a plain way, level and upright. A routing under way is given up when a newer one
//! is asked.
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use crate::layout::{MARGIN, Rect, route, route_unless};

pub type Ends = [[f32; 2]; 2];
pub type Way = Vec<[f32; 2]>;

/// How long a frame waits for its routing before it draws the plain ways.
pub(crate) const WAIT: Duration = Duration::from_millis(3);

/// A routing done: what it read, the ways.
type Routed = (Key, Vec<Way>);

/// A routing asked: its number, what it reads.
type Asked = (u64, Key);

/// What a routing read.
#[derive(Clone, PartialEq, Debug)]
struct Key {
    boxes: Vec<Rect>,
    wires: Vec<Ends>,
}

/// The ways of the last routing done, and the routing under way.
#[derive(Default)]
pub struct Router {
    done: Option<(Key, Vec<Way>)>,
    asked: Option<Key>,
    worker: Option<(Sender<Asked>, Receiver<Routed>)>,
    /// The routing asked last: an older one under way gives up.
    latest: Arc<AtomicU64>,
    /// What the last call did on the caller's thread: values of keys and ways copied or
    /// compared, and routings (only when the worker is gone).
    pub work: usize,
    pub routed_here: usize,
}

/// A plain way from `w`'s start to its end: out by a margin, across halfway, along, in.
fn plain(w: &Ends) -> Way {
    let ([s, e], m) = (*w, MARGIN);
    let (a, b) = ([s[0] + m, s[1]], [e[0] - m, e[1]]);
    let mid = (a[0] + b[0]) / 2.0;
    let mut way = vec![s, a];
    if a[0] <= b[0] {
        way.extend([[mid, a[1]], [mid, b[1]]]);
    } else {
        let y = (a[1] + b[1]) / 2.0;
        way.extend([[a[0], y], [b[0], y]]);
    }
    way.extend([b, e]);
    way.dedup();
    way
}

impl Router {
    /// The ways of `wires` past `boxes`, as `layout::route` gives them once it has answered.
    pub fn ways(&mut self, boxes: &[Rect], wires: &[Ends]) -> Vec<Way> {
        let size = boxes.len() + wires.len();
        let points = |ways: &[Way]| ways.iter().map(Vec::len).sum::<usize>();
        let key = Key { boxes: boxes.to_vec(), wires: wires.to_vec() };
        self.work = size;
        self.routed_here = 0;
        self.receive(None);
        if let Some((k, ways)) = &self.done
            && *k == key
        {
            self.work += size + points(ways);
            return ways.clone();
        }
        if self.asked.as_ref() != Some(&key) {
            let latest = self.latest.clone();
            let (send, _) = self.worker.get_or_insert_with(|| {
                let (ask, asked) = channel::<Asked>();
                let (tell, told) = channel();
                thread::spawn(move || {
                    while let Ok(mut k) = asked.recv() {
                        // Only the latest asked is routed.
                        while let Ok(later) = asked.try_recv() {
                            k = later;
                        }
                        let (n, k) = k;
                        let Some(ways) = route_unless(&k.boxes, &k.wires, &|| latest.load(Ordering::Relaxed) != n) else { continue };
                        if tell.send((k, ways)).is_err() {
                            return;
                        }
                    }
                });
                (ask, told)
            });
            let n = self.latest.fetch_add(1, Ordering::Relaxed) + 1;
            if send.send((n, key.clone())).is_err() {
                self.worker = None;
                self.routed_here = 1;
                return route(boxes, wires);
            }
            self.work += 2 * size;
            self.asked = Some(key.clone());
        }
        self.receive(Some(WAIT));
        self.work += size;
        let ways: Vec<Way> = match &self.done {
            Some((k, ways)) if *k == key => ways.clone(),
            done => wires
                .iter()
                .enumerate()
                .map(|(i, w)| match done {
                    Some((k, ways)) if k.wires.get(i) == Some(w) => ways[i].clone(),
                    _ => plain(w),
                })
                .collect(),
        };
        self.work += 2 * points(&ways);
        ways
    }

    /// Whether a routing is under way (a frame more will show it).
    pub fn pending(&self) -> bool {
        self.asked.is_some()
    }

    /// Takes the answers come, waiting `wait` for the one asked last.
    fn receive(&mut self, wait: Option<Duration>) {
        let Some((_, told)) = &self.worker else { return };
        let until = wait.map(|w| Instant::now() + w);
        loop {
            let got = match until {
                Some(t) if self.asked.is_some() => {
                    told.recv_timeout(t.saturating_duration_since(Instant::now())).map_err(|e| e == RecvTimeoutError::Disconnected)
                }
                _ => told.try_recv().map_err(|e| e == TryRecvError::Disconnected),
            };
            match got {
                Ok((k, ways)) => {
                    if self.asked.as_ref() == Some(&k) {
                        self.asked = None;
                    }
                    self.done = Some((k, ways));
                }
                Err(gone) => {
                    if gone {
                        (self.worker, self.asked) = (None, None);
                    }
                    return;
                }
            }
        }
    }
}
