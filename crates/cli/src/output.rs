//! The render outputs: the PNG still and the probe-ray dump. Both are pure
//! functions of their inputs, so a resumed render writes the same bytes as
//! an uninterrupted one.

use oracle::{PixelRecord, Settings};
use scene::RevisionId;
use serde::Serialize;

/// PNG text keyword carrying the scene revision id (hex).
pub const REVISION_KEY: &str = "warp-sim:revision";
/// PNG text keyword carrying the scene file name.
pub const SCENE_KEY: &str = "warp-sim:scene";
/// The `Software` text value.
pub const SOFTWARE: &str = concat!("warp-sim ", env!("CARGO_PKG_VERSION"));

/// Encodes an 8-bit sRGB RGBA PNG with the revision, scene and software
/// text chunks (tEXt; iTXt for a scene name outside Latin-1).
pub fn png_bytes(
    rgba: &[u8],
    width: u32,
    height: u32,
    revision: &RevisionId,
    scene_name: &str,
) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder.add_text_chunk(REVISION_KEY.to_owned(), revision.to_string())?;
    if scene_name.chars().all(|c| u32::from(c) <= 0xff) {
        encoder.add_text_chunk(SCENE_KEY.to_owned(), scene_name.to_owned())?;
    } else {
        encoder.add_itxt_chunk(SCENE_KEY.to_owned(), scene_name.to_owned())?;
    }
    encoder.add_text_chunk("Software".to_owned(), SOFTWARE.to_owned())?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(bytes)
}

/// Everything in the probe dump besides the probes.
pub struct DumpHeader<'a> {
    pub revision: &'a RevisionId,
    pub scene_name: &'a str,
    pub width: u32,
    pub height: u32,
    pub settings: &'a Settings,
}

#[derive(Serialize)]
struct Dump<'a> {
    revision: String,
    scene: &'a str,
    width: u32,
    height: u32,
    settings: &'a Settings,
    probes: Vec<Probe<'a>>,
}

#[derive(Serialize)]
struct Probe<'a> {
    px: u32,
    py: u32,
    #[serde(flatten)]
    record: &'a PixelRecord,
}

/// The probe dump: pretty JSON with a fixed key order (struct field order)
/// and every float in shortest round-trip form, so the bytes are a
/// checksum-able function of the records. One entry per
/// `oracle::probe_pixels` pixel, in that order (duplicates kept).
pub fn probe_dump_bytes(header: &DumpHeader<'_>, probes: &[(u32, u32, PixelRecord)]) -> Vec<u8> {
    let dump = Dump {
        revision: header.revision.to_string(),
        scene: header.scene_name,
        width: header.width,
        height: header.height,
        settings: header.settings,
        probes: probes
            .iter()
            .map(|(px, py, record)| Probe {
                px: *px,
                py: *py,
                record,
            })
            .collect(),
    };
    // Serialising plain data into a Vec cannot fail; non-finite floats
    // become null.
    let mut bytes = serde_json::to_vec_pretty(&dump).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkpoint::tests::record_for;

    fn revision() -> RevisionId {
        RevisionId([0xab; 32])
    }

    #[test]
    fn png_has_pixels_and_text_chunks() {
        let (w, h) = (3u32, 2u32);
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| i as u8).collect();
        let bytes = png_bytes(&rgba, w, h, &revision(), "scene.json").unwrap();
        assert_eq!(
            bytes,
            png_bytes(&rgba, w, h, &revision(), "scene.json").unwrap()
        );

        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((frame.width, frame.height), (w, h));
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        assert_eq!(&pixels[..frame.buffer_size()], &rgba[..]);
        let texts: Vec<(String, String)> = reader
            .info()
            .uncompressed_latin1_text
            .iter()
            .map(|t| (t.keyword.clone(), t.text.clone()))
            .collect();
        assert_eq!(
            texts,
            [
                (REVISION_KEY.to_owned(), "ab".repeat(32)),
                (SCENE_KEY.to_owned(), "scene.json".to_owned()),
                ("Software".to_owned(), SOFTWARE.to_owned()),
            ]
        );
    }

    #[test]
    fn non_latin1_scene_names_use_itxt() {
        let bytes = png_bytes(&[0; 4], 1, 1, &revision(), "szene-ψ.json").unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let itxt = &reader.info().utf8_text;
        assert_eq!(itxt.len(), 1);
        assert_eq!(itxt[0].keyword, SCENE_KEY);
        assert_eq!(itxt[0].get_text().unwrap(), "szene-ψ.json");
    }

    #[test]
    fn probe_dump_has_fixed_layout() {
        let settings = Settings::default();
        let header = DumpHeader {
            revision: &revision(),
            scene_name: "s.json",
            width: 32,
            height: 18,
            settings: &settings,
        };
        let probes = vec![(1, 2, record_for(1, 2)), (1, 2, record_for(1, 2))];
        let bytes = probe_dump_bytes(&header, &probes);
        assert_eq!(bytes, probe_dump_bytes(&header, &probes));
        let text = String::from_utf8(bytes).unwrap();
        let keys: Vec<&str> = text
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix('"')?
                    .split_once("\":")
                    .map(|(k, _)| k)
            })
            .collect();
        assert_eq!(
            &keys[..18],
            [
                "revision",
                "scene",
                "width",
                "height",
                "settings",
                "r_sky",
                "capture_delta",
                "rtol",
                "atol",
                "max_steps",
                "null_tolerance",
                "probes",
                "px",
                "py",
                "class",
                "steps",
                "rhs_evaluations",
                "exit_direction"
            ]
        );
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["probes"].as_array().unwrap().len(), 2);
        let record = &value["probes"][0];
        assert_eq!(
            record["travel_time"].as_f64(),
            Some(record_for(1, 2).travel_time)
        );
        assert_eq!(record["final_momentum"][3].as_f64(), Some(-0.0));
        assert!(text.ends_with("}\n"));
    }
}
