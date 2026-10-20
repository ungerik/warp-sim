//! The render outputs: the PNG still and the probe-ray dump. Both are pure
//! functions of their inputs, so a resumed render writes the same bytes as
//! an uninterrupted one.

use oracle::{PixelRecord, Settings};
use render::AdapterSummary;
use scene::RevisionId;
use serde::Serialize;

/// PNG text keyword carrying the scene revision id (hex).
pub const REVISION_KEY: &str = "warp-sim:revision";
/// PNG text keyword carrying the scene file name.
pub const SCENE_KEY: &str = "warp-sim:scene";
/// The `Software` text value.
pub const SOFTWARE: &str = concat!("warp-sim ", env!("CARGO_PKG_VERSION"));

/// PNG text keyword naming the ladder column of a GPU still (`gpu`).
pub const COLUMN_KEY: &str = "warp-sim:column";
/// PNG text keyword carrying the GPU adapter of a GPU still.
pub const ADAPTER_KEY: &str = "warp-sim:adapter";
/// Text chunk of a GPU column's PNG: the file name of the PNG it belongs
/// next to, so `out.gpu.png` of `-o out` is not taken for that of
/// `-o out.png`.
pub const BESIDE_KEY: &str = "warp-sim:beside";

/// Encodes an 8-bit sRGB RGBA PNG with the revision, scene and software
/// text chunks (tEXt; iTXt for a scene name outside Latin-1).
pub fn png_bytes(
    rgba: &[u8],
    width: u32,
    height: u32,
    revision: &RevisionId,
    scene_name: &str,
) -> Result<Vec<u8>, png::EncodingError> {
    png_bytes_with(rgba, width, height, revision, scene_name, &[])
}

/// [`png_bytes`] with `extra` (keyword, text) chunks after the scene's,
/// iTXt where the text is outside Latin-1.
pub fn png_bytes_with(
    rgba: &[u8],
    width: u32,
    height: u32,
    revision: &RevisionId,
    scene_name: &str,
    extra: &[(&str, &str)],
) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder.add_text_chunk(REVISION_KEY.to_owned(), revision.to_string())?;
    for (keyword, text) in std::iter::once((SCENE_KEY, scene_name)).chain(extra.iter().copied()) {
        if text.chars().all(|c| u32::from(c) <= 0xff) {
            encoder.add_text_chunk(keyword.to_owned(), text.to_owned())?;
        } else {
            encoder.add_itxt_chunk(keyword.to_owned(), text.to_owned())?;
        }
    }
    encoder.add_text_chunk("Software".to_owned(), SOFTWARE.to_owned())?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(bytes)
}

/// Everything in the probe dump besides the probes. `S` is the column's
/// integrator settings: `oracle::Settings` or `render::GpuSettings`.
pub struct DumpHeader<'a, S = Settings> {
    pub revision: &'a RevisionId,
    pub scene_name: &'a str,
    pub width: u32,
    pub height: u32,
    pub settings: &'a S,
    /// The GPU column's adapter; absent from the oracle's dump.
    pub adapter: Option<&'a AdapterSummary>,
    /// The GPU column's: the file name of the PNG it belongs next to;
    /// absent from the oracle's dump.
    pub beside: Option<&'a str>,
}

#[derive(Serialize)]
struct Dump<'a, S> {
    revision: String,
    scene: &'a str,
    width: u32,
    height: u32,
    settings: &'a S,
    #[serde(skip_serializing_if = "Option::is_none")]
    adapter: Option<&'a AdapterSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    beside: Option<&'a str>,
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
pub fn probe_dump_bytes<S: Serialize>(
    header: &DumpHeader<'_, S>,
    probes: &[(u32, u32, PixelRecord)],
) -> serde_json::Result<Vec<u8>> {
    let dump = Dump {
        revision: header.revision.to_string(),
        scene: header.scene_name,
        width: header.width,
        height: header.height,
        settings: header.settings,
        adapter: header.adapter,
        beside: header.beside,
        probes: probes
            .iter()
            .map(|(px, py, record)| Probe {
                px: *px,
                py: *py,
                record,
            })
            .collect(),
    };
    // Non-finite floats become null.
    let mut bytes = serde_json::to_vec_pretty(&dump)?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::record_for;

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

    /// GPU stills carry their column and adapter after the scene chunk.
    #[test]
    fn extra_text_chunks_follow_the_scene() {
        let bytes = png_bytes_with(
            &[0; 4],
            1,
            1,
            &revision(),
            "s.json",
            &[(COLUMN_KEY, "gpu"), (ADAPTER_KEY, "GPU ψ")],
        )
        .unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let latin1: Vec<_> = reader
            .info()
            .uncompressed_latin1_text
            .iter()
            .map(|t| t.keyword.as_str())
            .collect();
        assert_eq!(latin1, [REVISION_KEY, SCENE_KEY, COLUMN_KEY, "Software"]);
        let itxt = &reader.info().utf8_text;
        assert_eq!(
            (
                itxt[0].keyword.as_str(),
                itxt[0].get_text().unwrap().as_str()
            ),
            (ADAPTER_KEY, "GPU ψ")
        );
    }

    /// The GPU dump has its own settings and the adapter before the probes.
    #[test]
    fn gpu_probe_dump_names_its_adapter() {
        let settings = render::GpuSettings::default();
        let adapter = AdapterSummary {
            name: "Test GPU".into(),
            backend: "Metal".into(),
            device_type: "IntegratedGpu".into(),
        };
        let header = DumpHeader {
            revision: &revision(),
            scene_name: "s.json",
            width: 32,
            height: 18,
            settings: &settings,
            adapter: Some(&adapter),
            beside: Some("still.png"),
        };
        let bytes = probe_dump_bytes(&header, &[(1, 2, record_for(1, 2))]).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["adapter"]["name"], "Test GPU");
        assert_eq!(value["settings"]["rtol"], 1e-6);
        assert_eq!(value["settings"]["max_steps"], 100_000);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.find("\"adapter\"").unwrap() < text.find("\"probes\"").unwrap());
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
            adapter: None,
            beside: None,
        };
        let probes = vec![(1, 2, record_for(1, 2)), (1, 2, record_for(1, 2))];
        let bytes = probe_dump_bytes(&header, &probes).unwrap();
        assert_eq!(bytes, probe_dump_bytes(&header, &probes).unwrap());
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
