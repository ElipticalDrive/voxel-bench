//! An image the system shows or saves: 8-bit RGB, row by row from the top left.
use std::{fs, io, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<[u8; 3]>,
}

impl Image {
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
        let same = self
            .rgb
            .iter()
            .zip(&other.rgb)
            .filter(|(a, b)| a == b)
            .count();
        same as f64 / self.rgb.len() as f64
    }
}
