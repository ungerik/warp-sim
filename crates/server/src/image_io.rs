//! PNG encoding (with standard `warp-sim` metadata & `Software` chunks),
//! RFC 4648 base64 encoding, `RgbaCanvas` 2D drawing primitives, contact-sheet
//! compositing, and 2D diagnostic plot visualisers.

use layers::{NullGeodesicTrace, ParticleSetTrace, SliceOverlay};

use crate::error::EngineError;

/// Standard `Software` PNG text chunk value, matching `crates/cli/src/output.rs`.
pub const SOFTWARE_CHUNK: &str = concat!("warp-sim ", env!("CARGO_PKG_VERSION"));

/// Encodes row-major 8-bit sRGB RGBA bytes into PNG bytes with optional text
/// chunks plus the standard `Software` chunk.
pub fn encode_png(
    rgba: &[u8],
    width: u32,
    height: u32,
    text_chunks: &[(&str, &str)],
) -> Result<Vec<u8>, EngineError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut has_software = false;
    for &(keyword, text) in text_chunks {
        if keyword == "Software" {
            has_software = true;
        }
        add_text_chunk(&mut encoder, keyword, text)?;
    }
    if !has_software {
        add_text_chunk(&mut encoder, "Software", SOFTWARE_CHUNK)?;
    }
    let mut writer = encoder
        .write_header()
        .map_err(|e| EngineError::Runtime(format!("PNG header: {e}")))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| EngineError::Runtime(format!("PNG image data: {e}")))?;
    writer
        .finish()
        .map_err(|e| EngineError::Runtime(format!("PNG finish: {e}")))?;
    Ok(bytes)
}

fn add_text_chunk<W: std::io::Write>(
    encoder: &mut png::Encoder<W>,
    keyword: &str,
    text: &str,
) -> Result<(), EngineError> {
    if text.chars().all(|c| u32::from(c) <= 0xff) {
        encoder
            .add_text_chunk(keyword.to_owned(), text.to_owned())
            .map_err(|e| EngineError::Runtime(format!("PNG text chunk {keyword}: {e}")))
    } else {
        encoder
            .add_itxt_chunk(keyword.to_owned(), text.to_owned())
            .map_err(|e| EngineError::Runtime(format!("PNG iTXt chunk {keyword}: {e}")))
    }
}

/// Longest side, in pixels, of an image returned inline to an MCP client.
/// Clients refuse larger images (Claude's limit is 8000 px a side) and the
/// base64 payload grows with the area, so bigger renders are box-filtered
/// down for the inline copy; the files written to disk keep full size.
pub const INLINE_MAX_SIDE: u32 = 2048;

/// Returns `png` unchanged when both sides fit [`INLINE_MAX_SIDE`], else a
/// copy box-filtered down by the smallest integer factor that fits. An image
/// that is not 8-bit RGB or RGBA (none of ours) is returned unchanged.
pub fn inline_preview_png(png: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, EngineError> {
    use std::borrow::Cow;
    let decode_err = |e: png::DecodingError| EngineError::Runtime(format!("PNG decode: {e}"));
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .map_err(decode_err)?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    let channels = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        _ => return Ok(Cow::Borrowed(png)),
    };
    let factor = width.max(height).div_ceil(INLINE_MAX_SIDE);
    if factor <= 1 {
        return Ok(Cow::Borrowed(png));
    }
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
    reader.next_frame(&mut pixels).map_err(decode_err)?;
    let (out_w, out_h) = (width.div_ceil(factor), height.div_ceil(factor));
    let mut out = Vec::with_capacity(out_w as usize * out_h as usize * 4);
    for oy in 0..out_h {
        for ox in 0..out_w {
            let mut sum = [0u32; 4];
            let mut count = 0u32;
            for y in oy * factor..((oy + 1) * factor).min(height) {
                for x in ox * factor..((ox + 1) * factor).min(width) {
                    let i = (y as usize * width as usize + x as usize) * channels;
                    for c in 0..channels {
                        sum[c] += u32::from(pixels[i + c]);
                    }
                    if channels == 3 {
                        sum[3] += 255;
                    }
                    count += 1;
                }
            }
            out.extend(sum.map(|v| ((v + count / 2) / count) as u8));
        }
    }
    let note = format!("inline preview of a {width}x{height} image, 1/{factor} scale");
    encode_png(&out, out_w, out_h, &[("Comment", &note)]).map(Cow::Owned)
}

/// Standard RFC 4648 base64 encoder.
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, rem) = input.as_chunks::<3>();
    for chunk in chunks {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
    }
    match rem {
        [a] => {
            let n = u32::from(*a) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Owned 8-bit RGBA raster buffer with clipped drawing helpers.
struct RgbaCanvas {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl RgbaCanvas {
    fn new_filled(width: u32, height: u32, bg: [u8; 4]) -> Self {
        let mut data = vec![0u8; width as usize * height as usize * 4];
        for px in data.as_chunks_mut::<4>().0 {
            *px = bg;
        }
        Self {
            width,
            height,
            data,
        }
    }

    fn set_pixel(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x < self.width && y < self.height {
            let idx = ((y * self.width + x) * 4) as usize;
            self.data[idx..idx + 4].copy_from_slice(&color);
        }
    }

    fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: [u8; 4]) {
        for dy in 0..h {
            for dx in 0..w {
                self.set_pixel(x + dx, y + dy, color);
            }
        }
    }

    fn draw_line(&mut self, p0: (i32, i32), p1: (i32, i32), color: [u8; 4]) {
        let (mut x0, mut y0) = p0;
        let (x1, y1) = p1;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let limit = (self.width + self.height) * 4;
        for _ in 0..limit {
            if x0 >= 0 && y0 >= 0 {
                self.set_pixel(x0 as u32, y0 as u32, color);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Draws ASCII 5×7 bitmap text clipped strictly to `x < max_x`.
    fn draw_text_clipped(&mut self, mut x: u32, y: u32, max_x: u32, text: &str, color: [u8; 4]) {
        let clip_x = max_x.min(self.width);
        for ch in text.chars() {
            if x + 5 > clip_x {
                break;
            }
            let glyph = glyph_5x7(ch.to_ascii_uppercase());
            for (row, bits) in glyph.iter().enumerate() {
                let py = y + row as u32;
                if py >= self.height {
                    continue;
                }
                for col in 0..5u32 {
                    if (bits >> (4 - col)) & 1 != 0 {
                        self.set_pixel(x + col, py, color);
                    }
                }
            }
            x += 6;
        }
    }
}

/// One tile to place in a contact sheet.
pub struct SheetTile<'a> {
    pub label: &'a str,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

/// Composites multiple rendered frames into a labelled grid contact sheet
/// `(width, height, rgba)`.
pub fn compose_contact_sheet(
    tiles: &[SheetTile<'_>],
    columns: Option<u32>,
) -> Result<(u32, u32, Vec<u8>), EngineError> {
    if tiles.is_empty() {
        return Err(EngineError::Usage(
            "cannot build a contact sheet with zero tiles".to_owned(),
        ));
    }
    let cell_w = tiles.iter().map(|t| t.width).max().unwrap_or(1);
    let cell_h = tiles.iter().map(|t| t.height).max().unwrap_or(1);
    let cols = columns
        .unwrap_or_else(|| (tiles.len() as f64).sqrt().ceil() as u32)
        .max(1)
        .min(tiles.len() as u32);
    let rows = (tiles.len() as u32).div_ceil(cols);
    let pad = 6u32;
    let header_h = 18u32;
    let total_w = cols * cell_w + (cols + 1) * pad;
    let total_h = rows * (cell_h + header_h) + (rows + 1) * pad;
    let mut canvas = RgbaCanvas::new_filled(total_w, total_h, [18, 20, 26, 255]);

    for (idx, tile) in tiles.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = pad + col * (cell_w + pad);
        let oy = pad + row * (cell_h + header_h + pad);

        canvas.fill_rect(ox, oy, cell_w, header_h, [30, 34, 44, 255]);
        // Clip text strictly inside this tile's header bar (`ox + cell_w - 2`).
        let text_clip = ox + cell_w.saturating_sub(2);
        canvas.draw_text_clipped(ox + 4, oy + 5, text_clip, tile.label, [236, 240, 248, 255]);

        let img_x = ox + (cell_w - tile.width) / 2;
        let img_y = oy + header_h;
        for y in 0..tile.height {
            let src_start = (y as usize * tile.width as usize) * 4;
            let src_end = src_start + tile.width as usize * 4;
            let dst_start = ((img_y + y) as usize * total_w as usize + img_x as usize) * 4;
            if src_end <= tile.rgba.len() && dst_start + (src_end - src_start) <= canvas.data.len()
            {
                canvas.data[dst_start..dst_start + (src_end - src_start)]
                    .copy_from_slice(&tile.rgba[src_start..src_end]);
            }
        }
    }

    Ok((total_w, total_h, canvas.data))
}

/// Renders a 2D [`SliceOverlay`] scalar field to an 8-bit RGBA image, scaled up
/// cleanly to at least `min_side` pixels per side.
pub fn render_slice_rgba(slice: &SliceOverlay, min_side: u32) -> (u32, u32, Vec<u8>) {
    let scale = (min_side / slice.width.max(slice.height).max(1)).max(1);
    let out_w = slice.width * scale;
    let out_h = slice.height * scale;
    let signed = slice.min < 0.0 && slice.max > 0.0;
    let abs_max = slice
        .abs_p95
        .max(slice.min.abs().max(slice.max.abs()) * 0.25)
        .max(1e-30);
    let span = (slice.max - slice.min).max(1e-30);

    let mut rgba = vec![0u8; out_w as usize * out_h as usize * 4];
    for sy in 0..slice.height {
        let src_y = slice.height - 1 - sy;
        for sx in 0..slice.width {
            let idx = (src_y * slice.width + sx) as usize;
            let valid = slice.valid.get(idx).copied().unwrap_or(false);
            let color = if !valid {
                [220, 40, 200, 255]
            } else {
                let v = slice.values.get(idx).copied().unwrap_or(0.0);
                let rgb = if signed {
                    let t = (v.abs() / abs_max).sqrt().clamp(0.0, 1.0);
                    if v < 0.0 {
                        lerp_rgb([28, 32, 42], [45, 160, 255], t)
                    } else {
                        lerp_rgb([28, 32, 42], [255, 110, 48], t)
                    }
                } else {
                    let t = ((v - slice.min) / span).clamp(0.0, 1.0);
                    diff::heatmap::ramp(t)
                };
                [rgb[0], rgb[1], rgb[2], 255]
            };

            for dy in 0..scale {
                for dx in 0..scale {
                    let px = sx * scale + dx;
                    let py = sy * scale + dy;
                    let dst = ((py * out_w + px) * 4) as usize;
                    rgba[dst..dst + 4].copy_from_slice(&color);
                }
            }
        }
    }
    (out_w, out_h, rgba)
}

/// Colour assigned to a null geodesic ray based on its termination class
/// (`layers::particles::class_name` emits lowercase strings `"sky"`,
/// `"trapped"`, `"captured"`, etc.).
pub fn geodesic_ray_color(class: &str) -> [u8; 4] {
    match class.to_ascii_lowercase().as_str() {
        "sky" => [80, 210, 255, 255],
        // Through a wormhole, to the sky of the other side.
        "far_sky" => [150, 140, 255, 255],
        "trapped" => [255, 190, 60, 255],
        "captured" => [240, 75, 75, 255],
        _ => [230, 80, 230, 255],
    }
}

/// Renders equatorial null rays and timelike test-particle trajectories onto a
/// 2D `(x, y)` plot RGBA image of size `size x size`.
pub fn render_geodesics_rgba(
    half_extent: f64,
    null_rays: &[NullGeodesicTrace],
    particle_sets: &[ParticleSetTrace],
    size: u32,
) -> (u32, u32, Vec<u8>) {
    let s = size.max(128);
    let mut canvas = RgbaCanvas::new_filled(s, s, [14, 16, 22, 255]);
    let extent = half_extent.max(1.0) * 1.6;
    let map_pt = |x: f64, y: f64| -> (i32, i32) {
        let nx = (x / extent + 1.0) * 0.5;
        let ny = (1.0 - y / extent) * 0.5;
        (
            (nx * f64::from(s - 1)).round() as i32,
            (ny * f64::from(s - 1)).round() as i32,
        )
    };

    let (ox, oy) = map_pt(0.0, 0.0);
    canvas.draw_line((0, oy), (s as i32 - 1, oy), [38, 44, 58, 255]);
    canvas.draw_line((ox, 0), (ox, s as i32 - 1), [38, 44, 58, 255]);

    for ray in null_rays {
        let color = geodesic_ray_color(&ray.class);
        for pair in ray.samples.windows(2) {
            let p0 = map_pt(pair[0].x[1], pair[0].x[2]);
            let p1 = map_pt(pair[1].x[1], pair[1].x[2]);
            canvas.draw_line(p0, p1, color);
        }
    }

    for set in particle_sets {
        for p in &set.particles {
            for pair in p.samples.windows(2) {
                let p0 = map_pt(pair[0].x[1], pair[0].x[2]);
                let p1 = map_pt(pair[1].x[1], pair[1].x[2]);
                canvas.draw_line(p0, p1, [110, 240, 120, 255]);
            }
        }
    }

    (s, s, canvas.data)
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    std::array::from_fn(|i| {
        (f64::from(a[i]) + (f64::from(b[i]) - f64::from(a[i])) * t).round() as u8
    })
}

fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1f],
        '3' => [0x0e, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'D' => [0x1c, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1c],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0c],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f],
        '=' => [0x00, 0x00, 0x1f, 0x00, 0x1f, 0x00, 0x00],
        ':' => [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '+' => [0x00, 0x04, 0x04, 0x1f, 0x04, 0x04, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        ' ' => [0x00; 7],
        _ => [0x0e, 0x11, 0x02, 0x04, 0x04, 0x00, 0x04],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // An MCP client refuses an inline image wider than its limit, so a wide
    // contact sheet or a 4K render must come back as a smaller preview while
    // small images pass through byte for byte.
    // Value: protects=inline images over INLINE_MAX_SIDE are box-filtered to fit, smaller ones are untouched; fails_when=the cap is skipped or the average is wrong; why_new=no inline-size test; seam=none; no_claim=client-side rendering of the preview
    #[test]
    fn inline_preview_fits_the_client_limit_and_keeps_small_images() {
        let small = encode_png(&[9, 8, 7, 255], 1, 1, &[]).unwrap();
        assert!(matches!(
            inline_preview_png(&small).unwrap(),
            std::borrow::Cow::Borrowed(_)
        ));

        // 4100 x 2 px: factor 3 gives 1367 x 1; each output pixel averages
        // a 3 x 2 block, here alternating 0 and 255 in red by column.
        let (w, h) = (4100u32, 2u32);
        let mut rgba = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                rgba.extend([if x % 3 == 0 { 255 } else { 0 }, 30, 60, 255]);
            }
        }
        let big = encode_png(&rgba, w, h, &[]).unwrap();
        let preview = inline_preview_png(&big).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&preview[..]))
            .read_info()
            .unwrap();
        assert_eq!((reader.info().width, reader.info().height), (1367, 1));
        assert!(reader.info().width <= INLINE_MAX_SIDE);
        let mut px = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut px).unwrap();
        assert_eq!(&px[..4], &[85, 30, 60, 255]);
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn geodesic_colors_match_lowercase_layer_names() {
        assert_eq!(geodesic_ray_color("sky"), [80, 210, 255, 255]);
        assert_eq!(geodesic_ray_color("far_sky"), [150, 140, 255, 255]);
        assert_eq!(geodesic_ray_color("trapped"), [255, 190, 60, 255]);
        assert_eq!(geodesic_ray_color("captured"), [240, 75, 75, 255]);
        assert_eq!(geodesic_ray_color("max_steps"), [230, 80, 230, 255]);
    }

    #[test]
    fn contact_sheet_clips_long_labels_inside_cell_header() {
        let tile_rgba = vec![0u8; 24 * 12 * 4];
        let (w, h, rgba) = compose_contact_sheet(
            &[
                SheetTile {
                    label: "VERY_LONG_LABEL_THAT_MUST_NOT_BLEED_OUT",
                    width: 24,
                    height: 12,
                    rgba: &tile_rgba,
                },
                SheetTile {
                    label: "B",
                    width: 24,
                    height: 12,
                    rgba: &tile_rgba,
                },
            ],
            Some(2),
        )
        .unwrap();
        // Gutter between col 0 (x = 6..30) and col 1 (x = 36..60) is x = 30..36;
        // every pixel in the gutter header rows must remain the dark background [18,20,26,255].
        for y in 6..24 {
            for x in 30..36 {
                let idx = ((y * w + x) * 4) as usize;
                assert_eq!(
                    &rgba[idx..idx + 4],
                    &[18, 20, 26, 255],
                    "bleed at ({x},{y})"
                );
            }
        }
        let png = encode_png(&rgba, w, h, &[]).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let reader = png::Decoder::new(std::io::Cursor::new(&png))
            .read_info()
            .unwrap();
        assert!(
            reader
                .info()
                .uncompressed_latin1_text
                .iter()
                .any(|t| t.keyword == "Software" && t.text == SOFTWARE_CHUNK)
        );
    }
}
