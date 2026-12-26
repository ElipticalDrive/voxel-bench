//! A test pattern by which an eye judges a display and the window on it, drawn as any picture is
//! ([`Surface::draw`]): letters above white, steps around it, letters below it.
use std::{num::NonZeroU32, sync::Arc};

use mr_parts::{
    display::WHITE_POINT,
    image::{Rgb, Seen},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::surface::Surface;

/// What to look for, said as the pattern opens.
const SAID: &str = "\
top:    HDR, at 1.5 times white on 4 times white: read only where light above white is shown
middle: steps of 0.5, 0.7, 1, 1.4, 2, 2.8 and 4 times white: in SDR the last five are one
bottom: SDR, at half of white on white: always read; its ground is the white of the desktop's windows
Esc closes it";

/// The pattern's width and height, in its own pixels.
const SIZE: [u32; 2] = [28, 28];
/// The rows of the letters' two bands, above and below the steps between them.
const BAND: u32 = 11;

/// The letters, 5 wide and 7 high, a row a number of 5 bits.
const H: [u8; 7] = [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001];
const D: [u8; 7] = [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110];
const R: [u8; 7] = [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001];
const S: [u8; 7] = [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110];

/// Whether `word` covers the pixel `x`, `y` of its band, standing in the middle of it.
fn covers(word: [[u8; 7]; 3], x: u32, y: u32) -> bool {
    let (Some(x), Some(y)) = (x.checked_sub(5), y.checked_sub(2)) else { return false };
    let (letter, column) = ((x / 6) as usize, x % 6);
    letter < 3 && column < 5 && y < 7 && word[letter][y as usize] >> (4 - column) & 1 == 1
}

/// The pattern's light at the pixel `x`, `y`, 1.0 being white.
fn light(x: u32, y: u32) -> f32 {
    if y < BAND {
        if covers([H, D, R], x, y) { 1.5 } else { 4.0 }
    } else if y < SIZE[1] - BAND {
        0.5 * 2f32.powf((x / 4) as f32 / 2.0)
    } else if covers([S, D, R], x, y - (SIZE[1] - BAND)) {
        0.5
    } else {
        1.0
    }
}

/// The pattern as a picture.
fn seen() -> Seen<'static> {
    let [w, h] = SIZE;
    Seen { w, h, colours: Box::new((0..h).flat_map(move |y| (0..w).map(move |x| Rgb([light(x, y); 3])))) }
}

struct Shown {
    headroom: Option<u32>,
    window: Option<(Arc<Window>, Surface)>,
    /// Why it could not be shown.
    failed: Option<String>,
}

impl ApplicationHandler for Shown {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes().with_title("multirenderer: test pattern").with_inner_size(LogicalSize::new(560.0, 560.0));
        let made = event_loop.create_window(attributes).map_err(|e| e.to_string()).and_then(|w| {
            let w = Arc::new(w);
            Ok((w.clone(), Surface::of(&w, self.headroom)?))
        });
        match made {
            Ok(made) => {
                made.0.request_redraw();
                self.window = Some(made);
            }
            Err(why) => {
                self.failed = Some(format!("cannot open a window: {why}"));
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some((window, surface)) = &mut self.window else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && event.physical_key == PhysicalKey::Code(KeyCode::Escape) {
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(_) => window.request_redraw(),
            WindowEvent::RedrawRequested => {
                let size = window.inner_size();
                let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
                if !surface.draw(seen(), WHITE_POINT, [w, h]) {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Opens a window showing the pattern, the user's setting of the headroom `headroom`; returns when
/// it is closed.
pub fn show(headroom: Option<u32>) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("cannot open a window: {e}"))?;
    println!("{SAID}");
    let mut shown = Shown { headroom, window: None, failed: None };
    event_loop.run_app(&mut shown).map_err(|e| e.to_string())?;
    shown.failed.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mr_parts::display::{Curve, Display};

    /// The word above white is read only where the display shows light above white, the word below
    /// it everywhere, and the steps are told apart as far as the display goes.
    #[test]
    fn the_pattern_tells_a_display_of_light_above_white() {
        let codes = |headroom| seen().on::<u16>(&Display { curve: Curve::Linear, headroom }, WHITE_POINT).rgb;
        let different = |rgb: &[[u16; 3]], rows: std::ops::Range<u32>| {
            let of = &rgb[(rows.start * SIZE[0]) as usize..(rows.end * SIZE[0]) as usize];
            of.iter().collect::<std::collections::BTreeSet<_>>().len()
        };
        for (headroom, [above, steps]) in [(0, [1, 3]), (1, [2, 5]), (2, [2, 7])] {
            let rgb = codes(headroom);
            let (top, bottom) = (0..BAND, SIZE[1] - BAND..SIZE[1]);
            let got = [top.clone(), top.end..bottom.start, bottom].map(|rows| different(&rgb, rows));
            assert_eq!(got, [above, steps, 2], "{headroom} bits above white");
        }
        // The word stands whole in its band: H's two posts, D's and R's first.
        let row = |y| (0..SIZE[0]).filter(|&x| light(x, y) == 1.5).collect::<Vec<_>>();
        assert_eq!((row(1), row(3), row(9)), (vec![], vec![5, 9, 11, 15, 17, 21], vec![]));
    }
}
