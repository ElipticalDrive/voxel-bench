//! A value a program gives, as what a tile shows.
use std::collections::HashMap;

use mr_core::compile::Output;
use mr_parts::image::Image;

/// Which types an observer shows, each asked of the library once.
#[derive(Default)]
pub struct Shown(HashMap<String, bool>);

impl Shown {
    pub fn shows(&mut self, ty: &str) -> bool {
        match self.0.get(ty) {
            Some(s) => *s,
            None => {
                let s = mr_parts::shown(ty);
                self.0.insert(ty.into(), s);
                s
            }
        }
    }
}

/// `output` as a picture, or why there is none.
pub fn picture(output: &Output, extent: Option<[u32; 2]>) -> Result<Image, String> {
    mr_parts::show(output, extent).ok_or_else(|| format!("no observer of {} shows it (or it was written over no grid)", output.ty))
}
