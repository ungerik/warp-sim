//! A picture as the sky ([`crate::Sky::Image`]): a photo or a 360° panorama
//! wrapped around the sky sphere, so gravity bends something the viewer
//! knows.
//!
//! ```text
//!  scene: sky.pattern.image { asset: <BLAKE3 of the file>, projection }
//!     │  the file's bytes, from `assets/` beside the scene (CLI) or from
//!     │  the reader's own device (the page; they never leave it)
//!     ▼
//!  SkyPixels: 8-bit sRGB RGBA ──► GpuPicture: a texture with its mip chain
//!                                 (box filter in linear light, on the CPU)
//!
//!  integrator: a ray that ends SKY writes its exit direction, coded, into
//!     │        the session's pending texture (sky_image_code.wgsl)
//!     ▼
//!  picture pass, after each batch: every pixel's footprint on the sky from
//!              its neighbours' directions ──► the picture, filtered over
//!              it, into the session's image (sky_image.wgsl)
//! ```
//!
//! The pass exists because a photo must be sampled at a level of detail the
//! code chooses: the kernel is a compute shader without screen-space
//! derivatives, and near the edge of a black hole's shadow one pixel covers
//! the whole sky, so a picture sampled at full detail there would be noise
//! that flickers with every camera move.
//!
//! A picture sky is one [`SkyImage`]: nothing here assumes a scene has only
//! one. A second sky (the far side of a wormhole) can carry its own
//! [`SkyImage`]; the pass would then bind two pictures and choose by a mark
//! in the pending texel.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};

use crate::binding::{sampler, storage_texture, texture, uniform};
use crate::device::{IMAGE_FORMAT, Renderer};
use crate::environment::{AssetBytes, AssetError};
use crate::shader;

/// The widest and the highest picture [`SkyPixels::new`] takes, in pixels.
/// A larger one is refused. One that fits here but not the device's largest
/// texture is shown from its first halved size that does
/// ([`SkyPixels::levels`]).
pub const MAX_PICTURE_SIDE: u32 = 16384;

/// How a sky picture lies on the sky sphere (`scene::SkyProjection`). Both
/// put the picture's centre at the direction +y on the equator z = 0,
/// upright with +z up, unmirrored as seen from inside the sphere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyProjection {
    /// An equirectangular 360° × 180° panorama.
    Panorama,
    /// An ordinary photo: 180° of longitude wide at its own aspect ratio,
    /// repeated mirrored in both directions.
    Mirrored,
}

/// A decoded sky picture: row-major 8-bit sRGB RGBA from the top-left corner.
#[derive(Clone, PartialEq, Eq)]
pub struct SkyPixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl std::fmt::Debug for SkyPixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SkyPixels({}x{})", self.width, self.height)
    }
}

impl SkyPixels {
    /// A picture from its pixels, `width · height · 4` bytes of sRGB RGBA
    /// (alpha is ignored: a sky is opaque).
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 || width > MAX_PICTURE_SIDE || height > MAX_PICTURE_SIDE {
            return Err(format!(
                "a sky picture is 1 to {MAX_PICTURE_SIDE} pixels a side, got {width}x{height}"
            ));
        }
        if rgba.len() as u64 != 4 * u64::from(width) * u64::from(height) {
            return Err(format!(
                "a {width}x{height} picture has {} bytes of RGBA, got {}",
                4 * u64::from(width) * u64::from(height),
                rgba.len()
            ));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// The picture in an image file's bytes: a PNG, or (not in a browser,
    /// where the page decodes) a JPEG, turned the way its EXIF orientation
    /// says, as browsers turn it. Its numbers are taken as sRGB: unlike a
    /// browser, this reads no colour profile.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            decode_png(bytes)
        } else if bytes.starts_with(&[0xff, 0xd8]) {
            decode_jpeg(bytes)
        } else {
            Err("not a PNG or JPEG file".to_owned())
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// The picture turned upright from EXIF orientation `orientation`.
    #[cfg(not(target_arch = "wasm32"))]
    fn oriented(self, orientation: u16) -> Self {
        if orientation <= 1 {
            return self;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let (width, height) = if orientation >= 5 { (h, w) } else { (w, h) };
        let mut rgba = Vec::with_capacity(self.rgba.len());
        for y in 0..height {
            for x in 0..width {
                // Where the upright picture's pixel (x, y) was stored.
                let (sx, sy) = match orientation {
                    2 => (w - 1 - x, y),
                    3 => (w - 1 - x, h - 1 - y),
                    4 => (x, h - 1 - y),
                    5 => (y, x),
                    6 => (y, h - 1 - x),
                    7 => (w - 1 - y, h - 1 - x),
                    _ => (w - 1 - y, x),
                };
                let at = 4 * (sy * w + sx);
                rgba.extend_from_slice(&self.rgba[at..at + 4]);
            }
        }
        Self {
            width: width as u32,
            height: height as u32,
            rgba,
        }
    }

    /// The next coarser level: each texel the mean, in linear light, of the
    /// part of the picture it covers ([`covered`]): 2 × 2 texels, or along
    /// an odd side three, the outer ones in part, so no column or row is
    /// left out. `None` for a 1 × 1 picture.
    fn halved(&self, codec: &SrgbCodec) -> Option<Self> {
        if self.width == 1 && self.height == 1 {
            return None;
        }
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut rgba = vec![255u8; 4 * width as usize * height as usize];
        let stride = 4 * self.width as usize;
        let (columns, rows) = (covered(self.width), covered(self.height));
        for (y, row) in rows.iter().enumerate() {
            for (x, column) in columns.iter().enumerate() {
                let mut sum = [0u64; 3];
                let mut whole = 0u64;
                for &(sy, wy) in row.iter().filter(|(_, weight)| *weight > 0) {
                    for &(sx, wx) in column.iter().filter(|(_, weight)| *weight > 0) {
                        let weight = wy * wx;
                        whole += weight;
                        let at = sy * stride + 4 * sx;
                        for (sum, &byte) in sum.iter_mut().zip(&self.rgba[at..at + 3]) {
                            *sum += weight * u64::from(codec.linear[usize::from(byte)]);
                        }
                    }
                }
                let to = 4 * (y * width as usize + x);
                for (channel, sum) in sum.iter().enumerate() {
                    rgba[to + channel] = codec.srgb[((sum + whole / 2) / whole) as usize];
                }
            }
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }

    /// The picture's levels of detail, the picture itself first, down to
    /// 1 × 1, leaving out the levels wider or higher than `max_side` (a
    /// device's largest texture).
    pub fn levels(&self, max_side: u32) -> Vec<Self> {
        let codec = SrgbCodec::new();
        let mut levels = vec![self.clone()];
        while let Some(next) = levels.last().and_then(|level| level.halved(&codec)) {
            levels.push(next);
        }
        let fits = |level: &Self| level.width <= max_side && level.height <= max_side;
        let first = levels.iter().position(fits).unwrap_or(levels.len() - 1);
        levels.split_off(first)
    }
}

/// For each of the `side / 2` texels (at least one) of the next coarser
/// level along a side of `side` texels: the texels it covers, and how much of
/// each, in units that are the same for the whole side.
fn covered(side: u32) -> Vec<[(usize, u64); 3]> {
    let half = side as usize / 2;
    if half == 0 {
        return vec![[(0, 1), (0, 0), (0, 0)]];
    }
    (0..half)
        .map(|i| {
            if side.is_multiple_of(2) {
                [(2 * i, 1), (2 * i + 1, 1), (0, 0)]
            } else {
                // Each covers 2 + 1/half texels: in units of 1/half, the rest
                // of its first one, its second one and the start of its third.
                [
                    (2 * i, (half - i) as u64),
                    (2 * i + 1, half as u64),
                    (2 * i + 2, (i + 1) as u64),
                ]
            }
        })
        .collect()
}

/// sRGB bytes to 16-bit linear light and back, as tables.
struct SrgbCodec {
    linear: [u16; 256],
    srgb: Vec<u8>,
}

impl SrgbCodec {
    fn new() -> Self {
        let decode = |v: f64| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let encode = |v: f64| {
            if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            }
        };
        let linear = std::array::from_fn(|i| (decode(i as f64 / 255.0) * 65535.0).round() as u16);
        let srgb = (0..=65535u32)
            .map(|i| (encode(f64::from(i) / 65535.0) * 255.0).round() as u8)
            .collect();
        Self { linear, srgb }
    }
}

fn decode_png(bytes: &[u8]) -> Result<SkyPixels, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    // Palettes and low bit depths to 8-bit channels, 16-bit ones cut to 8.
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width > MAX_PICTURE_SIDE || height > MAX_PICTURE_SIDE {
        return Err(format!(
            "a sky picture is at most {MAX_PICTURE_SIDE} pixels a side, got {width}x{height}"
        ));
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "the PNG is too large".to_owned())?;
    let mut data = vec![0u8; size];
    let frame = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    data.truncate(frame.buffer_size());
    // A transparent picture lies over black, as on the page (sky-photo.ts):
    // what a file hides under its transparent parts is not shown.
    let over_black = |c: u8, alpha: u8| ((u32::from(c) * u32::from(alpha) + 127) / 255) as u8;
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => {
            for p in data.as_chunks_mut::<4>().0 {
                *p = [
                    over_black(p[0], p[3]),
                    over_black(p[1], p[3]),
                    over_black(p[2], p[3]),
                    255,
                ];
            }
            data
        }
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| {
                let c = over_black(p[0], p[1]);
                [c, c, c, 255]
            })
            .collect(),
        png::ColorType::Indexed => return Err("the PNG's palette did not expand".to_owned()),
    };
    SkyPixels::new(width, height, rgba)
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_jpeg(bytes: &[u8]) -> Result<SkyPixels, String> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().map_err(|e| e.to_string())?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| "the JPEG names no size".to_owned())?;
    if width > MAX_PICTURE_SIDE as usize || height > MAX_PICTURE_SIDE as usize {
        return Err(format!(
            "a sky picture is at most {MAX_PICTURE_SIDE} pixels a side, got {width}x{height}"
        ));
    }
    let rgba = decoder.decode().map_err(|e| e.to_string())?;
    let orientation = decoder.exif().map_or(1, |exif| exif_orientation(exif));
    Ok(SkyPixels::new(width as u32, height as u32, rgba)?.oriented(orientation))
}

/// The orientation tag (0x0112) of an EXIF block's first directory, 1 to 8;
/// 1, upright, when the block has none or is damaged.
#[cfg(not(target_arch = "wasm32"))]
fn exif_orientation(exif: &[u8]) -> u16 {
    let tiff = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let big = tiff.starts_with(b"MM");
    let short = |at: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let long = |at: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let find = || -> Option<u16> {
        let directory = long(4)? as usize;
        let entries = short(directory)?;
        (0..usize::from(entries))
            .map(|i| directory + 2 + 12 * i)
            .find(|&entry| short(entry) == Some(0x0112))
            .and_then(|entry| short(entry + 8))
    };
    find().filter(|o| (1..=8).contains(o)).unwrap_or(1)
}

#[cfg(target_arch = "wasm32")]
fn decode_jpeg(_bytes: &[u8]) -> Result<SkyPixels, String> {
    Err("a JPEG is decoded by the page in a browser, not by the renderer".to_owned())
}

/// A sky picture as a job carries it: the asset a scene names, how it lies
/// on the sphere, and its pixels once loaded ([`SkyImage::load`], or the
/// page's own decoding).
#[derive(Clone, Debug)]
pub struct SkyImage {
    /// BLAKE3 hash of the image file, 64 lowercase hexadecimal digits.
    pub asset: String,
    pub projection: SkyProjection,
    /// The picture, shared by every job that shows it; `None` until loaded,
    /// and a job without it does not validate.
    pub pixels: Option<Arc<SkyPixels>>,
}

/// Two sky images are equal when they name the same asset in the same
/// projection and share their pixels (or both have none): the pixels are
/// compared by identity, not texel by texel.
impl PartialEq for SkyImage {
    fn eq(&self, other: &Self) -> bool {
        self.asset == other.asset
            && self.projection == other.projection
            && match (&self.pixels, &other.pixels) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Eq for SkyImage {}

impl SkyImage {
    /// The image a scene names, not loaded yet.
    pub fn named(asset: impl Into<String>, projection: SkyProjection) -> Self {
        Self {
            asset: asset.into(),
            projection,
            pixels: None,
        }
    }

    /// Loads the picture from `assets`, checking that the file hashes to its
    /// name: a stale or swapped file is an error, so a revision id always
    /// stands for one picture.
    pub fn load(&mut self, assets: &AssetBytes) -> Result<(), AssetError> {
        let name = &self.asset;
        let bytes = assets
            .get(name)
            .ok_or_else(|| AssetError::Missing(name.clone()))?;
        let actual = blake3::hash(bytes).to_hex().to_string();
        if actual != *name {
            return Err(AssetError::Hash {
                name: name.clone(),
                actual,
            });
        }
        let pixels = SkyPixels::decode(bytes).map_err(|message| AssetError::Decode {
            name: name.clone(),
            message,
        })?;
        self.pixels = Some(Arc::new(pixels));
        Ok(())
    }

    /// The picture pass's texture-coordinate transform for this picture
    /// (`SkyImageParams.uv_scale` and `uv_offset`).
    fn uv_transform(&self, pixels: &SkyPixels) -> ([f32; 2], [f32; 2]) {
        match self.projection {
            SkyProjection::Panorama => ([1.0, 1.0], [0.0, 0.0]),
            // Half the longitudes across the photo, centred on u = ½, and as
            // many latitudes as its aspect ratio gives them.
            SkyProjection::Mirrored => (
                [2.0, pixels.width as f32 / pixels.height as f32],
                [-0.5, 0.0],
            ),
        }
    }
}

/// The picture pass's parameters, WGSL `SkyImageParams` (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct SkyImageParams {
    pub row: u32,
    pub rows: u32,
    pub width: u32,
    pub height: u32,
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
}

/// The picture pass: its pipeline, its layout and the two samplers.
pub(crate) struct SkyImagePipelines {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    /// Longitudes wrap, latitudes end at the poles.
    panorama_sampler: wgpu::Sampler,
    /// A photo repeats mirrored both ways.
    mirrored_sampler: wgpu::Sampler,
}

impl SkyImagePipelines {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("warp-sim sky image"),
            entries: &[
                texture(0, false, wgpu::TextureViewDimension::D2),
                storage_texture(1, IMAGE_FORMAT, wgpu::TextureViewDimension::D2),
                texture(2, true, wgpu::TextureViewDimension::D2),
                sampler(3),
                uniform(4, size_of::<SkyImageParams>()),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("warp-sim sky image"),
            source: wgpu::ShaderSource::Wgsl(shader::sky_image_source().into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("warp-sim sky image"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("warp-sim sky image"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some(shader::RESOLVE_SKY_IMAGE),
            compilation_options: Default::default(),
            cache: None,
        });
        let sampler = |label, u, v| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: u,
                address_mode_v: v,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 16,
                ..Default::default()
            })
        };
        use wgpu::AddressMode as A;
        Self {
            layout,
            pipeline,
            panorama_sampler: sampler("warp-sim sky panorama", A::Repeat, A::ClampToEdge),
            mirrored_sampler: sampler("warp-sim sky photo", A::MirrorRepeat, A::MirrorRepeat),
        }
    }
}

/// A picture on the GPU with its mip chain, kept while its pixels live.
#[derive(Clone)]
pub(crate) struct GpuPicture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl GpuPicture {
    fn upload(device: &wgpu::Device, queue: &wgpu::Queue, pixels: &SkyPixels) -> Self {
        let levels = pixels.levels(device.limits().max_texture_dimension_2d);
        let size = |level: &SkyPixels| wgpu::Extent3d {
            width: level.width,
            height: level.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("warp-sim sky picture"),
            size: size(&levels[0]),
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Sampled as linear light, so the filter averages light.
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (mip, level) in levels.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: mip as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &level.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * level.width),
                    rows_per_image: Some(level.height),
                },
                size(level),
            );
        }
        let view = texture.create_view(&Default::default());
        Self { texture, view }
    }

    pub(crate) fn destroy(&self) {
        self.texture.destroy();
    }
}

/// A picture's GPU texture, kept while its pixels live.
pub(crate) type KeptPicture = (std::sync::Weak<SkyPixels>, GpuPicture);

impl Renderer {
    /// The picture pass, built the first time a picture sky renders.
    pub(crate) fn sky_image_pipelines(&self) -> &SkyImagePipelines {
        self.pipelines
            .sky_image
            .get_or_init(|| SkyImagePipelines::new(&self.device))
    }

    /// `pixels` on the GPU, uploaded (with its mip chain) the first time it
    /// renders. A picture no job holds any more is freed here, so a page
    /// that shows one photo after another keeps only the ones in use.
    pub(crate) fn sky_picture(&self, pixels: &Arc<SkyPixels>) -> GpuPicture {
        let mut kept = self.sky_pictures.lock().unwrap_or_else(|e| e.into_inner());
        kept.retain(|(weak, gpu)| {
            let alive = weak.strong_count() > 0;
            if !alive {
                gpu.destroy();
            }
            alive
        });
        if let Some((_, gpu)) = kept
            .iter()
            .find(|(weak, _)| std::ptr::eq(weak.as_ptr(), Arc::as_ptr(pixels)))
        {
            return gpu.clone();
        }
        let gpu = GpuPicture::upload(&self.device, &self.queue, pixels);
        kept.push((Arc::downgrade(pixels), gpu.clone()));
        gpu
    }
}

/// What a session with a picture sky adds to its image: the texture its
/// rays write to (colours, and SKY rays' coded exit directions), from which
/// the picture pass paints the image.
pub(crate) struct SkyImageTarget {
    pending: wgpu::Texture,
    pending_view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl SkyImageTarget {
    pub(crate) fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let pending = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("warp-sim sky image pending"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: IMAGE_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                // Cleared by a render pass (`Session::begin_batch`).
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let pending_view = pending.create_view(&Default::default());
        Self {
            pending,
            pending_view,
            width,
            height,
        }
    }

    /// What the integrator binds as its image while the sky is a picture.
    pub(crate) fn pending_view(&self) -> &wgpu::TextureView {
        &self.pending_view
    }

    pub(crate) fn pending(&self) -> &wgpu::Texture {
        &self.pending
    }

    pub(crate) fn destroy(&self) {
        self.pending.destroy();
    }

    /// Encodes the picture pass over the rows of the pixels
    /// `first..first + count` (row-major) and the row before and after
    /// them: a batch's own rows, and its neighbours' edge rows again, whose
    /// footprints its rays complete. Paints `image` into `out`. Returns the
    /// pass's parameter buffer, for the caller to destroy once the encoder
    /// is submitted (a browser frees nothing on drop).
    pub(crate) fn encode(
        &self,
        renderer: &Renderer,
        encoder: &mut wgpu::CommandEncoder,
        image: &SkyImage,
        out: &wgpu::TextureView,
        first: u32,
        count: u32,
    ) -> Option<wgpu::Buffer> {
        use wgpu::util::DeviceExt;

        let pixels = image.pixels.as_ref()?;
        if count == 0 {
            return None;
        }
        let pipelines = renderer.sky_image_pipelines();
        let picture = renderer.sky_picture(pixels);
        let row = (first / self.width).saturating_sub(1);
        let last = ((first + count - 1) / self.width + 1).min(self.height - 1);
        let (uv_scale, uv_offset) = image.uv_transform(pixels);
        let params = SkyImageParams {
            row,
            rows: last - row + 1,
            width: self.width,
            height: self.height,
            uv_scale,
            uv_offset,
        };
        // Written at creation, like a batch's parameters: no queue write
        // the GPU could still race.
        let params_buffer = renderer
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("warp-sim sky image params"),
                contents: bytemuck::bytes_of(&params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let group = renderer
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("warp-sim sky image"),
                layout: &pipelines.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.pending_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(out),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&picture.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(match image.projection {
                            SkyProjection::Panorama => &pipelines.panorama_sampler,
                            SkyProjection::Mirrored => &pipelines.mirrored_sampler,
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: params_buffer.as_entire_binding(),
                    },
                ],
            });
        {
            let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("warp-sim sky image"),
                timestamp_writes: None,
            });
            compute.set_pipeline(&pipelines.pipeline);
            compute.set_bind_group(0, &group, &[]);
            compute.dispatch_workgroups(self.width.div_ceil(8), params.rows.div_ceil(8), 1);
        }
        Some(params_buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(width: u32, height: u32) -> SkyPixels {
        let rgba = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x + y) % 2))
            .flat_map(|on| {
                if on == 1 {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 255]
                }
            })
            .collect();
        SkyPixels::new(width, height, rgba).unwrap()
    }

    /// The mip chain averages light, not sRGB values: a black and white
    /// checkerboard, seen from far away, is the grey that emits half the
    /// light (sRGB 188), not the middle byte 128, and every level down to
    /// 1 × 1 is that grey.
    #[test]
    fn the_levels_average_linear_light_down_to_one_texel() {
        let levels = checker(8, 4).levels(u32::MAX);
        let sizes: Vec<_> = levels.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(sizes, [(8, 4), (4, 2), (2, 1), (1, 1)]);
        for level in &levels[1..] {
            for texel in level.rgba.as_chunks::<4>().0 {
                assert_eq!(texel, &[188, 188, 188, 255], "{level:?}");
            }
        }
    }

    /// An odd side leaves no texel out: the last one of three counts like the
    /// other two, and a wide photo's right-hand edge reaches the coarsest
    /// level.
    #[test]
    fn odd_sides_average_every_texel() {
        let row = |values: &[u8]| {
            let rgba = values.iter().flat_map(|&v| [v, v, v, 255]).collect();
            SkyPixels::new(values.len() as u32, 1, rgba).unwrap()
        };
        // A third of the light: sRGB 156.
        for lit in [[255, 0, 0], [0, 255, 0], [0, 0, 255]] {
            let levels = row(&lit).levels(u32::MAX);
            assert_eq!(levels[1].rgba, [156, 156, 156, 255], "{lit:?}");
        }
        // 1920 halves to 15, then 7, 3 and 1: the right half is half the light.
        let half: Vec<u8> = (0..1920).map(|x| if x < 960 { 0 } else { 255 }).collect();
        let last = row(&half).levels(u32::MAX).pop().unwrap();
        assert!(last.rgba[0].abs_diff(188) <= 1, "{:?}", last.rgba);
    }

    /// What a PNG hides under its transparent parts stays hidden: it lies
    /// over black, as the page draws it.
    #[test]
    fn a_transparent_png_lies_over_black() {
        let rgba = vec![255, 255, 255, 0, 200, 100, 50, 128, 9, 8, 7, 255];
        let picture = SkyPixels::new(3, 1, rgba).unwrap();
        assert_eq!(
            SkyPixels::decode(&png_of(&picture)).unwrap().rgba,
            [0, 0, 0, 255, 100, 50, 25, 255, 9, 8, 7, 255]
        );
    }

    /// A picture wider than the device's largest texture starts at the
    /// first level that fits.
    #[test]
    fn levels_too_large_for_the_device_are_left_out() {
        let levels = checker(64, 32).levels(16);
        assert_eq!((levels[0].width, levels[0].height), (16, 8));
        assert_eq!(levels.len(), 5);
    }

    fn png_of(pixels: &SkyPixels) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, pixels.width, pixels.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels.rgba).unwrap();
        writer.finish().unwrap();
        bytes
    }

    /// A sky image loads the file its scene names, and only that file: a
    /// missing one, one whose bytes hash to another name and one that is no
    /// picture are each their own error.
    #[test]
    fn a_sky_image_loads_only_the_file_it_names() {
        let pixels = checker(4, 2);
        let bytes = png_of(&pixels);
        let name = blake3::hash(&bytes).to_hex().to_string();
        let mut image = SkyImage::named(name.clone(), SkyProjection::Panorama);

        assert_eq!(
            image.load(&AssetBytes::new()),
            Err(AssetError::Missing(name.clone()))
        );
        let mut stale = bytes.clone();
        *stale.last_mut().unwrap() ^= 1;
        let swapped = AssetBytes::from([(name.clone(), stale)]);
        assert!(matches!(image.load(&swapped), Err(AssetError::Hash { .. })));
        assert!(image.pixels.is_none());

        image.load(&AssetBytes::from([(name, bytes)])).unwrap();
        assert_eq!(image.pixels.as_deref(), Some(&pixels));

        let text = b"not a picture".to_vec();
        let mut other = SkyImage::named(
            blake3::hash(&text).to_hex().to_string(),
            SkyProjection::Mirrored,
        );
        let assets = AssetBytes::from([(other.asset.clone(), text)]);
        assert!(matches!(
            other.load(&assets),
            Err(AssetError::Decode { .. })
        ));
    }

    /// A phone's photo taken upright is stored lying down with orientation 6
    /// ("turn a quarter clockwise") or 8 (counter-clockwise); 3 is upside
    /// down. The picture 1 2 / 3 4 / 5 6 (rows) comes out of each.
    #[test]
    fn a_stored_orientation_is_turned_upright() {
        let picture = |width: u32, reds: [u8; 6]| {
            let rgba = reds.iter().flat_map(|&r| [r, 0, 0, 255]).collect();
            SkyPixels::new(width, 6 / width, rgba).unwrap()
        };
        let upright = picture(2, [1, 2, 3, 4, 5, 6]);
        for (orientation, width, stored) in [
            (1, 2, [1, 2, 3, 4, 5, 6]),
            (2, 2, [2, 1, 4, 3, 6, 5]),
            (3, 2, [6, 5, 4, 3, 2, 1]),
            (4, 2, [5, 6, 3, 4, 1, 2]),
            (5, 3, [1, 3, 5, 2, 4, 6]),
            (6, 3, [2, 4, 6, 1, 3, 5]),
            (7, 3, [6, 4, 2, 5, 3, 1]),
            (8, 3, [5, 3, 1, 6, 4, 2]),
        ] {
            let turned = picture(width, stored).oriented(orientation);
            assert!(
                turned == upright,
                "orientation {orientation}: {:?}",
                turned.rgba
            );
        }
    }

    /// The orientation is read in both byte orders, and a block without
    /// one, or cut short anywhere, is upright.
    #[test]
    fn the_exif_orientation_is_read_or_upright() {
        let little = [
            0x49, 0x49, 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0,
        ];
        let big = [
            0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, 8, 0, 0,
        ];
        assert_eq!(exif_orientation(&little), 6);
        assert_eq!(exif_orientation(&big), 8);
        for cut in 0..19 {
            assert_eq!(exif_orientation(&little[..cut]), 1, "cut at {cut}");
        }
        let mut other_tag = little;
        other_tag[10] = 0x13;
        assert_eq!(exif_orientation(&other_tag), 1);
    }

    /// `SkyPixels::new` refuses sizes and byte counts that are no picture.
    #[test]
    fn pixels_must_match_their_size() {
        assert!(SkyPixels::new(2, 2, vec![0; 16]).is_ok());
        assert!(SkyPixels::new(2, 2, vec![0; 15]).is_err());
        assert!(SkyPixels::new(0, 2, vec![]).is_err());
        assert!(SkyPixels::new(MAX_PICTURE_SIDE + 1, 1, vec![]).is_err());
    }
}
