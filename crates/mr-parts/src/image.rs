//! An image the program outside shows or saves: 8-bit RGB, row by row from the top left; and
//! the linear colour fields hold.
use std::{fs, io, path::Path};

/// A linear colour, nominally 0..1 per channel.
pub type Rgb = mr_core::Vec3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<[u8; 3]>,
}

impl Image {
    /// Of linear colours, row by row, each channel clamped to 0..1 and rounded to 8 bits.
    pub fn of(w: u32, h: u32, colours: impl Iterator<Item = Rgb>) -> Image {
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        Image { w, h, rgb: colours.map(|c| [byte(c[0]), byte(c[1]), byte(c[2])]).collect() }
    }

    /// Saves as binary PPM.
    pub fn save_ppm(&self, path: &Path) -> io::Result<()> {
        let mut bytes = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        bytes.extend(self.rgb.iter().flatten());
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, bytes)
    }

    /// The share of pixels equal to `other`'s, 0..1; 0 when the sizes differ. The first, crude
    /// measure of ideal-ness against a reference.
    pub fn matching(&self, other: &Image) -> f64 {
        if (self.w, self.h) != (other.w, other.h) || self.rgb.is_empty() {
            return 0.0;
        }
        let same = self.rgb.iter().zip(&other.rgb).filter(|(a, b)| a == b).count();
        same as f64 / self.rgb.len() as f64
    }
}
