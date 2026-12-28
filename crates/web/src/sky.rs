//! The reader's own sky pictures, held in this page's memory and nowhere
//! else.
//!
//! ```text
//!  page: a file, a drop, the webcam ──► the browser decodes it (any format
//!        it knows, a photo's orientation applied) ──► RGBA
//!  set_sky_picture(name, width, height, RGBA) ──► PICTURES, by name
//!  scene JSON: sky.pattern.image.asset = name ──► attach() ──► the GPU job
//! ```
//!
//! The scene names the picture by the BLAKE3 hash of the file the reader
//! chose ([`sky_picture_name`]), exactly as a scene file on disk does, so
//! the page's revision id is the one `warp-sim render` computes for the same
//! scene with the same file in its `assets/` folder. The renderer takes the
//! name on trust here: the page hands over pixels, not the file.
//!
//! Nothing in this module, or behind it, can reach the network or the
//! browser's storage: pictures are wasm memory, gone with the page or with
//! [`forget_sky_pictures`].

use std::cell::RefCell;
use std::sync::Arc;

use diff::columns::JobInputs;
use render::environment::AssetBytes;
use render::{Sky, SkyPixels};
use wasm_bindgen::prelude::*;

/// Pictures kept: the one shown, and the one before it, which the view
/// still names until the page's next update.
const PICTURES_KEPT: usize = 2;

thread_local! {
    static PICTURES: RefCell<Vec<(String, Arc<SkyPixels>)>> = const { RefCell::new(Vec::new()) };
}

/// The name a scene gives the picture in `bytes`: their BLAKE3 hash, 64
/// lowercase hexadecimal digits.
#[wasm_bindgen]
pub fn sky_picture_name(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Keeps a decoded picture (`width * height * 4` bytes of sRGB RGBA) in the
/// page's memory for the scenes that name it. A picture older than the one
/// before it is dropped. Throws for a size or a byte count that is no
/// picture.
#[wasm_bindgen]
pub fn set_sky_picture(
    name: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Result<(), JsError> {
    keep(name, width, height, rgba).map_err(|err| JsError::new(&err))
}

fn keep(name: String, width: u32, height: u32, rgba: Vec<u8>) -> Result<(), String> {
    let pixels = Arc::new(SkyPixels::new(width, height, rgba)?);
    PICTURES.with_borrow_mut(|kept| {
        kept.retain(|(n, _)| *n != name);
        kept.push((name, pixels));
        if kept.len() > PICTURES_KEPT {
            kept.remove(0);
        }
    });
    Ok(())
}

/// Drops every picture the page handed over. A view that still shows one
/// keeps it until its next update.
#[wasm_bindgen]
pub fn forget_sky_pictures() {
    PICTURES.with_borrow_mut(Vec::clear);
}

/// Gives the inputs' picture sky, if they have one, the picture the page
/// handed over under its name, or else the file of that name among the
/// view's `assets` (in a browser a PNG only: the page decodes the rest).
pub(crate) fn attach(inputs: &mut JobInputs, assets: &AssetBytes) -> Result<(), String> {
    let Sky::Image(image) = &mut inputs.sky else {
        return Ok(());
    };
    let found = PICTURES.with_borrow(|kept| {
        kept.iter()
            .find(|(name, _)| *name == image.asset)
            .map(|(_, pixels)| pixels.clone())
    });
    match found {
        Some(pixels) => {
            image.pixels = Some(pixels);
            Ok(())
        }
        None => image
            .load(assets)
            .map_err(|err| format!("sky.pattern.image.asset: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::{Grounds, live_jobs};

    fn scene(asset: &str) -> String {
        let mut v: serde_json::Value =
            serde_json::from_str(include_str!("../../../site/public/demo/black-hole.json"))
                .unwrap();
        v["sky"]["pattern"] =
            serde_json::json!({"image": {"asset": asset, "projection": "mirrored"}});
        v.to_string()
    }

    /// A scene renders the picture the page handed over under the name it
    /// gives, the preview and the full image the same one; a name the page
    /// gave nothing for is a scene error; the third picture drops the
    /// first; and nothing is left after the reader's picture is forgotten.
    #[test]
    fn a_scene_shows_the_picture_the_page_handed_over() {
        forget_sky_pictures();
        let name = |i: u8| sky_picture_name(&[i]);
        let jobs = |i: u8| live_jobs(&scene(&name(i)), Some(10_000), &Grounds::default());
        assert!(jobs(1).unwrap_err().contains("sky.pattern.image.asset"));

        keep(name(1), 2, 1, vec![9; 8]).unwrap();
        let live = jobs(1).unwrap();
        let shown = |job: &render::GpuJob| job.sky.image().unwrap().pixels.clone().unwrap();
        assert!(Arc::ptr_eq(
            &shown(&live.full),
            &shown(live.preview.as_ref().unwrap())
        ));

        keep(name(2), 1, 1, vec![0; 4]).unwrap();
        assert!(jobs(1).is_ok(), "the picture before the newest stays");
        keep(name(3), 1, 1, vec![0; 4]).unwrap();
        assert!(jobs(1).is_err());
        assert!(jobs(3).is_ok());
        assert!(keep(name(4), 2, 2, vec![0; 4]).is_err());

        forget_sky_pictures();
        assert!(jobs(3).is_err());
    }
}
