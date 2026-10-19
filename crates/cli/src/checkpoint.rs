//! Tile checkpoints: every finished tile is written to the checkpoint
//! directory, so a killed render resumes where it stopped.
//!
//! Each render keeps its tiles in its own subdirectory of the checkpoint
//! directory, `r<revision>-s<settings>-o<output>` (the first 16 hex digits of
//! the scene revision id, of the settings hash and of the [`output_id`] of
//! the PNG), so renders sharing a checkpoint directory never overwrite or
//! delete each other's tiles: two renders with one subdirectory write one
//! PNG, and its output lock keeps them from running at once. One file per
//! tile, `tile-x<x>-y<y>-w<w>-h<h>.bin`, written atomically (temporary file,
//! then rename). Little-endian layout:
//!
//! ```text
//! offset  size  field
//!      0     8  magic "WARPTILE"
//!      8     4  format version (u32) = 1
//!     12    32  scene revision id
//!     44    32  settings hash (oracle inputs + build, see job::settings_hash)
//!     76    16  tile x, y, width, height (u32 each)
//!     92     8  payload length (u64)
//!    100    32  BLAKE3 of the payload
//!    132     …  payload:
//!                 width·height RGBA pixels, row-major (4 bytes each)
//!                 probe count (u32)
//!                 per probe pixel inside the tile, row-major:
//!                   px, py, class code, steps, rhs_evaluations (u32 each)
//!                   exit_direction[3], travel_time, frequency_ratio,
//!                   max_null_drift, min_radius, final_position[4],
//!                   final_momentum[4] (f64 bit patterns)
//! ```
//!
//! The payload holds what the outputs need and nothing more: the PNG needs
//! every pixel's colour, the probe dump needs the full record of the probe
//! pixels only. A file is reused only if every header field matches the
//! current render and the checksum holds; anything else is re-rendered.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use geodesic::TerminationClass;
use oracle::{PixelRecord, Tile};

use crate::files;
use crate::pipeline::TileRender;

pub const MAGIC: [u8; 8] = *b"WARPTILE";
pub const FORMAT_VERSION: u32 = 1;
const HEADER_LEN: usize = 8 + 4 + 32 + 32 + 16 + 8 + 32;
/// Five u32 and fifteen f64 per probe record.
const PROBE_LEN: usize = 5 * 4 + 15 * 8;

/// A finished tile as checkpointed: enough to rebuild its part of the PNG
/// and of the probe dump bit for bit.
#[derive(Clone, Debug, PartialEq)]
pub struct TileRecord {
    pub tile: Tile,
    /// Colours, row-major within the tile.
    pub rgba: Vec<[u8; 4]>,
    /// The probe pixels inside the tile, row-major, with their records.
    pub probes: Vec<((u32, u32), PixelRecord)>,
}

impl TileRecord {
    /// Pairs a rendered tile's colours and the records of `probes` (pixels
    /// inside `tile`, row-major), after checking its shape.
    pub fn from_render(
        render: TileRender,
        tile: Tile,
        revision: &[u8; 32],
        probes: &[(u32, u32)],
    ) -> Result<Self, String> {
        if render.tile != tile {
            return Err(format!("render_tile returned tile {:?}", render.tile));
        }
        if render.revision != *revision {
            return Err("render_tile returned a different revision".to_owned());
        }
        let count = pixel_count(tile);
        if render.rgba.len() != count || render.probes.len() != probes.len() {
            return Err(format!(
                "expected {count} colours and {} probe records, got {} and {}",
                probes.len(),
                render.rgba.len(),
                render.probes.len()
            ));
        }
        for &(px, py) in probes {
            let inside = px >= tile.x
                && px < tile.x + tile.width
                && py >= tile.y
                && py < tile.y + tile.height;
            if !inside {
                return Err(format!("probe pixel ({px}, {py}) is outside the tile"));
            }
        }
        Ok(Self {
            tile,
            rgba: render.rgba,
            probes: probes.iter().copied().zip(render.probes).collect(),
        })
    }

    /// Copies the tile's colours into a full `image_width`-wide RGBA image.
    pub fn blit(&self, image: &mut [u8], image_width: u32) {
        let width = self.tile.width as usize;
        for (row, colours) in self.rgba.chunks_exact(width).enumerate() {
            let start =
                ((self.tile.y as usize + row) * image_width as usize + self.tile.x as usize) * 4;
            image[start..start + width * 4].copy_from_slice(colours.as_flattened());
        }
    }

    fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.rgba.len() * 4 + 4 + self.probes.len() * PROBE_LEN);
        out.extend_from_slice(self.rgba.as_flattened());
        out.extend_from_slice(&(self.probes.len() as u32).to_le_bytes());
        for ((px, py), record) in &self.probes {
            for value in [
                *px,
                *py,
                record.class.code(),
                record.steps,
                record.rhs_evaluations,
            ] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            for value in record_floats(record) {
                out.extend_from_slice(&value.to_bits().to_le_bytes());
            }
        }
        out
    }

    fn decode_payload(tile: Tile, payload: &[u8]) -> Result<Self, String> {
        let mut reader = Reader::new(payload);
        let rgba = reader
            .take(pixel_count(tile) * 4)?
            .as_chunks::<4>()
            .0
            .to_vec();
        let count = reader.u32()? as usize;
        if reader.remaining() != count * PROBE_LEN {
            return Err(format!("{count} probe records do not fit the payload"));
        }
        let mut probes = Vec::with_capacity(count);
        for _ in 0..count {
            let px = reader.u32()?;
            let py = reader.u32()?;
            let code = reader.u32()?;
            let class = TerminationClass::from_code(code)
                .ok_or_else(|| format!("unknown termination class code {code}"))?;
            let steps = reader.u32()?;
            let rhs_evaluations = reader.u32()?;
            let mut f = [0.0; 15];
            for value in &mut f {
                *value = reader.f64()?;
            }
            let record = PixelRecord {
                class,
                steps,
                rhs_evaluations,
                exit_direction: [f[0], f[1], f[2]],
                travel_time: f[3],
                frequency_ratio: f[4],
                max_null_drift: f[5],
                min_radius: f[6],
                final_position: [f[7], f[8], f[9], f[10]],
                final_momentum: [f[11], f[12], f[13], f[14]],
            };
            probes.push(((px, py), record));
        }
        Ok(Self { tile, rgba, probes })
    }
}

/// The fifteen floats of a record, in checkpoint order.
fn record_floats(r: &PixelRecord) -> [f64; 15] {
    [
        r.exit_direction[0],
        r.exit_direction[1],
        r.exit_direction[2],
        r.travel_time,
        r.frequency_ratio,
        r.max_null_drift,
        r.min_radius,
        r.final_position[0],
        r.final_position[1],
        r.final_position[2],
        r.final_position[3],
        r.final_momentum[0],
        r.final_momentum[1],
        r.final_momentum[2],
        r.final_momentum[3],
    ]
}

fn pixel_count(tile: Tile) -> usize {
    tile.width as usize * tile.height as usize
}

/// Identifies the PNG a render writes: its directory resolved (symbolic
/// links, `.` and `..`) and its file name as given, hashed. A PNG named in
/// two spellings the file system treats as one (case, Unicode normalisation)
/// gets two ids, so its renders do not resume across spellings, but never
/// share a subdirectory with another PNG's.
pub fn output_id(png: &Path) -> [u8; 32] {
    let dir = match png.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let dir = fs::canonicalize(dir)
        .or_else(|_| std::path::absolute(dir))
        .unwrap_or_else(|_| dir.to_owned());
    let mut hasher = blake3::Hasher::new();
    for part in [dir.as_os_str(), png.file_name().unwrap_or_default()] {
        let bytes = part.as_encoded_bytes();
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    *hasher.finalize().as_bytes()
}

/// The checkpoint directory of one render.
pub struct CheckpointStore {
    /// The checkpoint directory as checked by [`prepare_dir`].
    base: PathBuf,
    /// Whether this render created `base`.
    created_base: bool,
    /// This render's subdirectory of `base`, holding its tiles.
    dir: PathBuf,
    revision: [u8; 32],
    settings: [u8; 32],
}

impl CheckpointStore {
    /// Opens (creating it if needed) the checkpoint directory for a render
    /// of `revision` under `settings` into the PNG `output` ([`output_id`]).
    pub fn open(
        dir: &Path,
        revision: [u8; 32],
        settings: [u8; 32],
        output: [u8; 32],
    ) -> io::Result<Self> {
        // Without a trailing separator or `.`: `link/` would otherwise name
        // the directory a symbolic link points to, past the symlink check.
        let base: PathBuf = dir.components().collect();
        let created_base = prepare_dir(&base)?;
        let dir = base.join(namespace(&revision, &settings, &output));
        // Inside a private directory: only this user can have made it.
        create_private_dir(&dir)?;
        if !fs::symlink_metadata(&dir)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} exists and is not a directory",
                    crate::report::shown(&dir)
                ),
            ));
        }
        Ok(Self {
            base,
            created_base,
            dir,
            revision,
            settings,
        })
    }

    /// The checkpoint directory (the parent of this render's subdirectory).
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// This render's subdirectory, holding its tiles.
    #[cfg(test)]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The subdirectories of other renders (another scene revision, other
    /// settings, another build or another PNG) in the checkpoint directory.
    /// Their tiles are never read.
    pub fn other_renders(&self) -> io::Result<Vec<PathBuf>> {
        self.others(false)
    }

    /// [`Self::other_renders`]; with `same_output` only those into this
    /// render's PNG.
    fn others(&self, same_output: bool) -> io::Result<Vec<PathBuf>> {
        let own = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let own_output = namespace_output(&own);
        let mut others = Vec::new();
        for entry in fs::read_dir(&self.base)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if let Some(output) = namespace_output(&name)
                && name != own
                && (!same_output || Some(output) == own_output)
                && entry.file_type()?.is_dir()
            {
                others.push(entry.path());
            }
        }
        others.sort();
        Ok(others)
    }

    fn file_name(tile: Tile) -> String {
        format!(
            "tile-x{}-y{}-w{}-h{}.bin",
            tile.x, tile.y, tile.width, tile.height
        )
    }

    /// The checkpoint file of `tile`.
    pub fn path_of(&self, tile: Tile) -> PathBuf {
        self.dir.join(Self::file_name(tile))
    }

    /// Writes `record` atomically.
    pub fn save(&self, record: &TileRecord) -> io::Result<()> {
        let payload = record.encode_payload();
        let tile = record.tile;
        let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&self.revision);
        bytes.extend_from_slice(&self.settings);
        for value in [tile.x, tile.y, tile.width, tile.height] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
        bytes.extend_from_slice(&payload);
        files::write_atomic(&self.path_of(tile), &bytes)
    }

    /// Loads the checkpoint of `tile`: `Ok(None)` if there is none,
    /// `Err(reason)` if there is one that cannot be reused (corrupt,
    /// truncated, another revision or settings, another probe set).
    pub fn load(&self, tile: Tile, probes: &[(u32, u32)]) -> Result<Option<TileRecord>, String> {
        let size = HEADER_LEN + pixel_count(tile) * 4 + 4 + probes.len() * PROBE_LEN;
        let bytes = match read_tile_file(&self.path_of(tile), size as u64) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.to_string()),
        };
        let mut reader = Reader::new(&bytes);
        if reader.take(8)? != MAGIC {
            return Err("not a warp-sim tile checkpoint".to_owned());
        }
        let version = reader.u32()?;
        if version != FORMAT_VERSION {
            return Err(format!(
                "format version {version}, expected {FORMAT_VERSION}"
            ));
        }
        if reader.take(32)? != self.revision {
            return Err("written for another scene revision".to_owned());
        }
        if reader.take(32)? != self.settings {
            return Err("written with other render settings or another build".to_owned());
        }
        let rect = Tile {
            x: reader.u32()?,
            y: reader.u32()?,
            width: reader.u32()?,
            height: reader.u32()?,
        };
        if rect != tile {
            return Err(format!("holds tile {rect:?}"));
        }
        let length = reader.u64()?;
        let checksum = reader.take(32)?;
        if length != reader.remaining() as u64 {
            return Err(format!(
                "payload is {} bytes, header says {length}",
                reader.remaining()
            ));
        }
        let payload = reader.take(reader.remaining())?;
        if blake3::hash(payload).as_bytes() != checksum {
            return Err("checksum mismatch".to_owned());
        }
        let record = TileRecord::decode_payload(tile, payload)?;
        if !record
            .probes
            .iter()
            .map(|(p, _)| *p)
            .eq(probes.iter().copied())
        {
            return Err("holds another probe set".to_owned());
        }
        Ok(Some(record))
    }

    /// Deletes this render's tile files (and stray temporary files) and its
    /// subdirectory. With `owned` (the output's default checkpoint
    /// directory) also those of older renders of the same PNG; renders into
    /// another PNG keep theirs. Then the checkpoint directory itself if
    /// that left it empty and it is `owned` or this render created it; a
    /// directory the user made (`--checkpoint-dir "$PWD"`) stays. Unrelated
    /// files are never touched, and a directory holding one is kept. An entry
    /// that cannot be deleted does not stop the others; the first error is
    /// returned.
    pub fn remove(&self, owned: bool) -> io::Result<()> {
        let mut renders = vec![self.dir.clone()];
        if owned {
            renders.extend(self.others(true)?);
        }
        let mut first_error = None;
        for dir in &renders {
            if let Err(err) = clear_render_dir(dir) {
                first_error.get_or_insert(err);
            }
        }
        match first_error {
            Some(err) => Err(err),
            None if owned || self.created_base => remove_dir_if_empty(&self.base),
            None => Ok(()),
        }
    }
}

/// `r<16 hex>-s<16 hex>-o<16 hex>`: the subdirectory of the render of
/// `revision` under `settings` into the PNG `output`.
fn namespace(revision: &[u8; 32], settings: &[u8; 32], output: &[u8; 32]) -> String {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "r{}-s{}-o{}",
        hex(&revision[..8]),
        hex(&settings[..8]),
        hex(&output[..8])
    )
}

/// The output part of a render subdirectory name as [`namespace`] writes it;
/// `None` for any other name.
fn namespace_output(name: &str) -> Option<&str> {
    let hex16 =
        |s: &str| s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let (revision, rest) = name.strip_prefix('r')?.split_once("-s")?;
    let (settings, output) = rest.split_once("-o")?;
    (hex16(revision) && hex16(settings) && hex16(output)).then_some(output)
}

/// Deletes the tile and temporary files of one render subdirectory, then the
/// subdirectory if that left it empty.
fn clear_render_dir(dir: &Path) -> io::Result<()> {
    let mut first_error = None;
    for entry in fs::read_dir(dir)? {
        let removed = entry.and_then(|entry| {
            if is_checkpoint_file(&entry.file_name().to_string_lossy()) {
                fs::remove_file(entry.path())
            } else {
                Ok(())
            }
        });
        if let Err(err) = removed {
            first_error.get_or_insert(err);
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => remove_dir_if_empty(dir),
    }
}

fn remove_dir_if_empty(dir: &Path) -> io::Result<()> {
    match fs::remove_dir(dir) {
        Ok(()) => Ok(()),
        // Not empty: someone else's files live there.
        Err(_) if fs::read_dir(dir)?.next().is_some() => Ok(()),
        Err(err) => Err(err),
    }
}

/// Creates `dir` readable and writable by the current user only; an existing
/// entry is left as it is.
fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(dir) {
        Err(err) if err.kind() != io::ErrorKind::AlreadyExists => Err(err),
        _ => Ok(()),
    }
}

/// Creates the checkpoint directory private to the current user, or checks
/// that an existing one is safe to read tiles from and write them to: owned
/// by the current user and writable by nobody else. Another user could
/// otherwise plant tiles or links in it (for example a default `out.png.tiles`
/// pre-created in a shared directory). A directory this call creates is
/// private by construction (mkdir cannot succeed on an existing entry), so
/// only one that already exists is checked: after the creation attempt and
/// on the directory entry itself, so neither a directory swapped in before
/// the check nor a symbolic link gets past it.
///
/// Known limits, accepted (a forged tile changes pixels of a render, nothing
/// else): the check covers the directory, not its parents, so another user
/// who can rename entries in a parent (one they own, or a group- or
/// world-writable parent without the sticky bit) can swap the directory
/// after the check, since later tile I/O goes by path. And it reads mode
/// bits only: on macOS an inheritable ACL on a parent can grant others write
/// access that the mode does not show (`ls -le`; `chmod -N` removes it).
///
/// Returns whether this call created the directory.
#[cfg(unix)]
fn prepare_dir(dir: &Path) -> io::Result<bool> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => return Ok(true),
        Err(err) if err.kind() != io::ErrorKind::AlreadyExists => return Err(err),
        Err(_) => {}
    }
    let meta = fs::symlink_metadata(dir)?;
    let refuse = |kind: io::ErrorKind, why: &str| {
        Err(io::Error::new(
            kind,
            format!("{} {why}", crate::report::shown(dir)),
        ))
    };
    if meta.file_type().is_symlink() {
        return refuse(
            io::ErrorKind::AlreadyExists,
            "is a symbolic link; pass the directory it points to",
        );
    }
    if !meta.is_dir() {
        return refuse(
            io::ErrorKind::AlreadyExists,
            "exists and is not a directory",
        );
    }
    // SAFETY: geteuid has no preconditions and cannot fail.
    let euid = unsafe { libc::geteuid() };
    if meta.uid() != euid {
        return refuse(
            io::ErrorKind::PermissionDenied,
            "is owned by another user; choose a --checkpoint-dir of your own",
        );
    }
    if meta.mode() & 0o022 != 0 {
        let fix = format!(
            "is writable by other users, who could plant tiles in it; its tiles are kept: \
             run `chmod 700 {}` and render again to resume from them",
            crate::report::shown(dir)
        );
        return refuse(io::ErrorKind::PermissionDenied, &fix);
    }
    Ok(false)
}

#[cfg(not(unix))]
fn prepare_dir(dir: &Path) -> io::Result<bool> {
    let existed = dir.is_dir();
    fs::create_dir_all(dir)?;
    Ok(!existed)
}

/// Reads a tile checkpoint file without following a symbolic link or blocking
/// on a FIFO, and only if it is a regular file no larger than `size`, the
/// length of a checkpoint of this tile and probe set, so a planted link to
/// `/dev/zero` or a huge file cannot exhaust memory. A shorter file is read
/// so that the header checks can say what is wrong with it.
fn read_tile_file(path: &Path, size: u64) -> io::Result<Vec<u8>> {
    use std::io::Read;

    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    if meta.len() > size {
        return Err(io::Error::other(format!(
            "{} bytes, more than a checkpoint of this tile and probe set ({size})",
            meta.len()
        )));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(size + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// A tile file name exactly as [`CheckpointStore::file_name`] writes it,
/// `tile-x<u32>-y<u32>-w<u32>-h<u32>.bin` for any tile grid, or a temporary
/// file of one. A user file that merely looks similar (`tile-notes.bin`) is
/// not ours and is never deleted.
fn is_checkpoint_file(name: &str) -> bool {
    /// Parses the four numbers and writes the name back: equal only for a
    /// name `file_name` produces (no sign, no leading zeros, right letters).
    fn tile(name: &str) -> bool {
        let numbers: Vec<u32> = name
            .strip_prefix("tile-")
            .and_then(|n| n.strip_suffix(".bin"))
            .into_iter()
            .flat_map(|fields| fields.split('-'))
            .filter_map(|part| part.get(1..)?.parse().ok())
            .collect();
        let [x, y, width, height] = numbers[..] else {
            return false;
        };
        CheckpointStore::file_name(Tile {
            x,
            y,
            width,
            height,
        }) == name
    }
    if tile(name) {
        return true;
    }
    name.strip_prefix('.')
        .and_then(|rest| rest.split_once(".tmp-"))
        .is_some_and(|(target, _)| tile(target) && files::is_temp_file_of(name, target))
}

/// Bounds-checked little-endian reads.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.remaining() {
            return Err("truncated".to_owned());
        }
        let out = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let (bytes, _) = self.take(4)?.as_chunks::<4>();
        Ok(u32::from_le_bytes(bytes[0]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let (bytes, _) = self.take(8)?.as_chunks::<8>();
        Ok(u64::from_le_bytes(bytes[0]))
    }

    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_bits(self.u64()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, record_for};

    fn sample(tile: Tile, probes: &[(u32, u32)]) -> TileRecord {
        let rgba = (0..pixel_count(tile))
            .map(|i| [i as u8, (i >> 8) as u8, tile.x as u8, 255])
            .collect();
        TileRecord {
            tile,
            rgba,
            probes: probes
                .iter()
                .map(|&(x, y)| ((x, y), record_for(x, y)))
                .collect(),
        }
    }

    const TILE: Tile = Tile {
        x: 32,
        y: 16,
        width: 8,
        height: 4,
    };
    const PROBES: &[(u32, u32)] = &[(33, 16), (39, 18)];
    const OUTPUT: [u8; 32] = [3; 32];

    fn store(dir: &TempDir) -> CheckpointStore {
        CheckpointStore::open(&dir.path().join("ckpt"), [1; 32], [2; 32], OUTPUT).unwrap()
    }

    #[test]
    fn round_trip_is_bit_exact() {
        let dir = TempDir::new("ckpt-roundtrip");
        let store = store(&dir);
        let record = sample(TILE, PROBES);
        store.save(&record).unwrap();
        let loaded = store.load(TILE, PROBES).unwrap().unwrap();
        assert_eq!(loaded, record);
        // −0.0 survives as −0.0 (bit patterns, not values, are stored).
        assert!(loaded.probes[0].1.final_momentum[3].is_sign_negative());
    }

    #[test]
    fn missing_tile_is_none() {
        let dir = TempDir::new("ckpt-missing");
        assert_eq!(store(&dir).load(TILE, PROBES), Ok(None));
    }

    #[test]
    fn mismatching_header_is_rejected() {
        let dir = TempDir::new("ckpt-mismatch");
        let path = dir.path().join("ckpt");
        let writer = CheckpointStore::open(&path, [1; 32], [2; 32], OUTPUT).unwrap();
        writer.save(&sample(TILE, PROBES)).unwrap();

        // A file copied into the directory of another render.
        let other_revision = CheckpointStore::open(&path, [9; 32], [2; 32], OUTPUT).unwrap();
        fs::copy(writer.path_of(TILE), other_revision.path_of(TILE)).unwrap();
        let err = other_revision.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("revision"), "{err}");

        let other_settings = CheckpointStore::open(&path, [1; 32], [9; 32], OUTPUT).unwrap();
        fs::copy(writer.path_of(TILE), other_settings.path_of(TILE)).unwrap();
        let err = other_settings.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("settings"), "{err}");

        // The same number of probes at other pixels.
        let err = writer.load(TILE, &[(33, 16), (38, 18)]).unwrap_err();
        assert!(err.contains("probe set"), "{err}");
        // Fewer probes: the file is longer than such a checkpoint and is not read.
        let err = writer.load(TILE, &PROBES[..1]).unwrap_err();
        assert!(err.contains("more than a checkpoint"), "{err}");

        // A file renamed onto another tile's name.
        let other = Tile { x: 40, ..TILE };
        fs::copy(writer.path_of(TILE), writer.path_of(other)).unwrap();
        let err = writer.load(other, PROBES).unwrap_err();
        assert!(err.contains("holds tile"), "{err}");
    }

    #[test]
    fn corrupt_and_truncated_files_are_rejected() {
        let dir = TempDir::new("ckpt-corrupt");
        let store = store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        let path = store.path_of(TILE);
        let good = fs::read(&path).unwrap();

        let mut flipped = good.clone();
        flipped[HEADER_LEN + 5] ^= 0x40;
        fs::write(&path, &flipped).unwrap();
        assert_eq!(store.load(TILE, PROBES).unwrap_err(), "checksum mismatch");

        for len in [0, 7, HEADER_LEN - 1, HEADER_LEN, good.len() - 1] {
            fs::write(&path, &good[..len]).unwrap();
            assert!(store.load(TILE, PROBES).is_err(), "truncated to {len}");
        }

        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        fs::write(&path, &bad_magic).unwrap();
        assert!(
            store
                .load(TILE, PROBES)
                .unwrap_err()
                .contains("not a warp-sim")
        );

        let mut bad_version = good;
        bad_version[8] = 2;
        fs::write(&path, &bad_version).unwrap();
        assert!(
            store
                .load(TILE, PROBES)
                .unwrap_err()
                .contains("format version 2")
        );
    }

    /// A payload that passes the checksum but does not decode (an unknown
    /// termination class, a probe count that does not fit) is rejected with
    /// its reason, never a panic.
    #[test]
    fn malformed_payload_behind_a_valid_checksum_is_rejected() {
        let dir = TempDir::new("ckpt-malformed");
        let store = store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        let path = store.path_of(TILE);
        let good = fs::read(&path).unwrap();
        let count_at = HEADER_LEN + pixel_count(TILE) * 4;
        let with_checksum = |mut bytes: Vec<u8>| {
            let sum = *blake3::hash(&bytes[HEADER_LEN..]).as_bytes();
            bytes[HEADER_LEN - 32..HEADER_LEN].copy_from_slice(&sum);
            bytes
        };

        let mut bad_class = good.clone();
        bad_class[count_at + 4 + 8] = 99;
        fs::write(&path, with_checksum(bad_class)).unwrap();
        let err = store.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("unknown termination class code 99"), "{err}");

        let mut bad_count = good;
        bad_count[count_at] = 3;
        fs::write(&path, with_checksum(bad_count)).unwrap();
        let err = store.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("3 probe records do not fit"), "{err}");
    }

    /// A tile file that is a symbolic link, a FIFO or larger than any
    /// checkpoint of its tile is refused without reading it.
    #[cfg(unix)]
    #[test]
    fn tile_files_are_read_only_when_regular_and_small() {
        let dir = TempDir::new("ckpt-special");
        let store = store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        let path = store.path_of(TILE);
        let target = dir.path().join("elsewhere.bin");
        fs::rename(&path, &target).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        assert!(store.load(TILE, PROBES).is_err(), "followed a symlink");

        fs::remove_file(&path).unwrap();
        let fifo = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path; mkfifo has no other preconditions.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        let err = store.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");

        // One probe record more than this tile's probe set: refused unread.
        fs::remove_file(&path).unwrap();
        let mut longer = fs::read(&target).unwrap();
        longer.resize(longer.len() + PROBE_LEN, 0);
        fs::write(&path, &longer).unwrap();
        let err = store.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("more than a checkpoint"), "{err}");

        fs::remove_file(&path).unwrap();
        let mut huge = fs::read(&target).unwrap();
        huge.resize(HEADER_LEN + pixel_count(TILE) * (4 + PROBE_LEN) + 5, 0);
        fs::write(&path, &huge).unwrap();
        let err = store.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("more than a checkpoint"), "{err}");
    }

    /// Cleanup does not stop at an entry it cannot delete: every other own
    /// tile goes, the error is reported and the directory stays.
    #[test]
    fn remove_continues_past_an_undeletable_entry() {
        let dir = TempDir::new("ckpt-undeletable");
        let store = store(&dir);
        // remove_file fails on a directory.
        fs::create_dir(store.path_of(Tile { x: 0, ..TILE })).unwrap();
        for x in [8, 16, 24, 32, 40] {
            store.save(&sample(Tile { x, ..TILE }, &[])).unwrap();
        }
        assert!(store.remove(false).is_err());
        let left: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, [std::ffi::OsString::from("tile-x0-y16-w8-h4.bin")]);
    }

    #[test]
    fn remove_deletes_own_files_only() {
        let dir = TempDir::new("ckpt-remove");
        let store = store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        fs::write(
            store.dir().join(".tile-x0-y0-w8-h4.bin.tmp-999"),
            b"partial",
        )
        .unwrap();
        store.remove(false).unwrap();
        assert!(!store.base().exists(), "the emptied directory is removed");

        let store = self::store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        fs::write(store.dir().join("notes.txt"), b"mine").unwrap();
        fs::write(store.base().join("README"), b"mine").unwrap();
        store.remove(false).unwrap();
        let left: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["notes.txt"]);
        assert!(store.base().join("README").exists());
    }

    /// A checkpoint directory that existed before the render (the user's,
    /// such as `--checkpoint-dir "$PWD"`) is emptied of tiles but kept; an
    /// owned one (the output's default) is removed once empty.
    #[cfg(unix)]
    #[test]
    fn remove_keeps_a_directory_it_did_not_create() {
        use std::os::unix::fs::DirBuilderExt;

        let dir = TempDir::new("ckpt-keep");
        let mine = dir.path().join("mine");
        fs::DirBuilder::new().mode(0o700).create(&mine).unwrap();
        let store = CheckpointStore::open(&mine, [1; 32], [2; 32], OUTPUT).unwrap();
        store.save(&sample(TILE, PROBES)).unwrap();
        store.remove(false).unwrap();
        assert_eq!(fs::read_dir(&mine).unwrap().count(), 0, "tiles left");

        let store = CheckpointStore::open(&mine, [1; 32], [2; 32], OUTPUT).unwrap();
        store.remove(true).unwrap();
        assert!(!mine.exists(), "an owned directory is removed once empty");
    }

    /// Renders sharing a checkpoint directory keep their tiles apart: the
    /// same tile of another revision neither overwrites nor is read as this
    /// one, and one render's cleanup leaves the other's tiles alone unless
    /// asked to prune them.
    #[test]
    fn renders_sharing_a_directory_keep_each_others_tiles() {
        let dir = TempDir::new("ckpt-shared");
        let a = store(&dir);
        a.save(&sample(TILE, PROBES)).unwrap();
        let b = CheckpointStore::open(a.base(), [9; 32], [2; 32], OUTPUT).unwrap();
        assert_eq!(b.load(TILE, PROBES), Ok(None));
        b.save(&sample(TILE, PROBES)).unwrap();
        assert!(matches!(a.load(TILE, PROBES), Ok(Some(_))));
        assert_eq!(a.other_renders().unwrap(), [b.dir().to_owned()]);

        b.remove(false).unwrap();
        assert!(!b.dir().exists());
        assert!(matches!(a.load(TILE, PROBES), Ok(Some(_))));
        assert_eq!(a.other_renders().unwrap(), Vec::<PathBuf>::new());

        // Pruning takes older renders of the same PNG only: a render of the
        // same scene into another PNG keeps its tiles.
        let c = CheckpointStore::open(a.base(), [8; 32], [2; 32], OUTPUT).unwrap();
        c.save(&sample(TILE, PROBES)).unwrap();
        let d = CheckpointStore::open(a.base(), [1; 32], [2; 32], [4; 32]).unwrap();
        d.save(&sample(TILE, PROBES)).unwrap();
        assert_ne!(d.dir(), a.dir());
        assert_eq!(a.other_renders().unwrap().len(), 2);
        a.remove(true).unwrap();
        assert!(!c.dir().exists(), "the older render was pruned");
        assert!(matches!(d.load(TILE, PROBES), Ok(Some(_))));
        d.remove(true).unwrap();
        assert!(!a.base().exists(), "the last render removed the directory");
    }

    /// The output id follows the PNG's file, not the spelling of its
    /// directory.
    #[test]
    fn output_ids_name_the_png() {
        let dir = TempDir::new("ckpt-output-id");
        let png = dir.path().join("out.png");
        assert_eq!(output_id(&png), output_id(&dir.path().join("./out.png")));
        fs::create_dir(dir.path().join("sub")).unwrap();
        assert_eq!(
            output_id(&png),
            output_id(&dir.path().join("sub/../out.png"))
        );
        assert_ne!(output_id(&png), output_id(&dir.path().join("other.png")));
        assert_ne!(output_id(&png), output_id(&dir.path().join("sub/out.png")));
    }

    #[test]
    fn namespaces_name_revision_settings_and_output() {
        let name = namespace(&[0xab; 32], &[1; 32], &[0xff; 32]);
        assert_eq!(
            name,
            "rabababababababab-s0101010101010101-offffffffffffffff"
        );
        assert_eq!(namespace_output(&name), Some("ffffffffffffffff"));
        for other in [
            "rabababababababab-s0101010101010101",
            "rabababababababab-s0101010101010101-offff",
            "xabababababababab-s0101010101010101-offffffffffffffff",
            "rABABABABABABABAB-s0101010101010101-offffffffffffffff",
        ] {
            assert_eq!(namespace_output(other), None, "{other}");
        }
    }

    /// A new checkpoint directory is private; an existing one that others can
    /// write to, a symbolic link (however spelled) or another user's
    /// directory is refused before any tile is read from it.
    #[cfg(unix)]
    #[test]
    fn checkpoint_directory_is_private_and_shared_ones_are_refused() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new("ckpt-perms");
        let fresh = dir.path().join("fresh/tiles");
        CheckpointStore::open(&fresh, [1; 32], [2; 32], OUTPUT).unwrap();
        let mode = fs::metadata(&fresh).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "mode {mode:o}");
        CheckpointStore::open(&fresh, [1; 32], [2; 32], OUTPUT)
            .expect("own private directory reopens");

        // Writable by the group or by everyone: refused, with the fix that
        // keeps the tiles; after it the directory opens.
        let shared = dir.path().join("shared");
        fs::create_dir(&shared).unwrap();
        for mode in [0o777, 0o775, 0o770, 0o720, 0o757, 0o703] {
            fs::set_permissions(&shared, fs::Permissions::from_mode(mode)).unwrap();
            match CheckpointStore::open(&shared, [1; 32], [2; 32], OUTPUT) {
                Err(err) => {
                    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
                    assert!(err.to_string().contains("chmod 700"), "{err}");
                }
                Ok(_) => panic!("mode {mode:o} was accepted"),
            }
        }
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
        CheckpointStore::open(&shared, [1; 32], [2; 32], OUTPUT)
            .expect("0755 is not writable by others");

        let file = dir.path().join("plain-file");
        fs::write(&file, b"x").unwrap();
        assert!(CheckpointStore::open(&file, [1; 32], [2; 32], OUTPUT).is_err());

        // A symbolic link is refused even when it points to a private
        // directory of the current user: it could be re-pointed later.
        // `link/` and `link/.` name the directory the link points to unless
        // the path is normalised first.
        std::os::unix::fs::symlink(&fresh, dir.path().join("link")).unwrap();
        for spelling in ["link", "link/", "link/."] {
            let path = PathBuf::from(format!("{}/{spelling}", dir.path().display()));
            match CheckpointStore::open(&path, [1; 32], [2; 32], OUTPUT) {
                Err(err) => assert!(
                    err.to_string().contains("symbolic link"),
                    "{spelling}: {err}"
                ),
                Ok(_) => panic!("{spelling}: a symlinked checkpoint directory was accepted"),
            }
        }
        assert!(fresh.is_dir(), "the link's target was touched");

        // Another user's directory, even one nobody else may write to
        // (root's /usr, mode 0755), is refused and left untouched.
        // SAFETY: geteuid has no preconditions and cannot fail.
        if unsafe { libc::geteuid() } != 0 {
            let foreign = Path::new("/usr");
            let before = fs::read_dir(foreign).unwrap().count();
            match CheckpointStore::open(foreign, [1; 32], [2; 32], OUTPUT) {
                Err(err) => {
                    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
                    assert!(err.to_string().contains("owned by another user"), "{err}");
                }
                Ok(_) => panic!("a directory owned by another user was accepted"),
            }
            assert_eq!(fs::read_dir(foreign).unwrap().count(), before);
        }
    }

    /// Cleanup deletes every tile file this program writes, whether current,
    /// of another revision, truncated or of another tile grid, and keeps user
    /// files that only look like tiles.
    #[test]
    fn remove_deletes_every_kind_of_own_tile_and_keeps_lookalikes() {
        let dir = TempDir::new("ckpt-remove-kinds");
        let store = store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        // A tile of another revision copied into this render's directory.
        let other = CheckpointStore::open(store.base(), [9; 32], [2; 32], OUTPUT).unwrap();
        let other_tile = Tile { x: 8, ..TILE };
        other.save(&sample(other_tile, PROBES)).unwrap();
        fs::copy(other.path_of(other_tile), store.path_of(other_tile)).unwrap();
        store
            .save(&sample(
                Tile {
                    width: 16,
                    height: 16,
                    ..TILE
                },
                &[],
            ))
            .unwrap();
        fs::write(store.path_of(Tile { y: 4, ..TILE }), b"WARPTILE").unwrap();
        let lookalikes = [
            "tile-notes.bin",
            "tile-x1-y2-w3.bin",
            "tile-x01-y0-w8-h4.bin",
            "tile-x0-y0-w8-h4.bin.bak",
        ];
        for name in lookalikes {
            fs::write(store.dir().join(name), b"user data").unwrap();
        }
        store.remove(true).unwrap();
        assert!(!other.dir().exists(), "the other render was pruned");
        let mut left: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut expected = lookalikes.map(String::from).to_vec();
        expected.sort();
        assert_eq!(left, expected);
    }

    #[test]
    fn from_render_checks_shape_and_pairs_probes() {
        let tile = Tile {
            x: 2,
            y: 1,
            width: 3,
            height: 2,
        };
        let render = |colours: usize, probes: &[(u32, u32)], revision: [u8; 32]| TileRender {
            tile,
            revision,
            rgba: vec![[1, 2, 3, 4]; colours],
            probes: probes.iter().map(|&(x, y)| record_for(x, y)).collect(),
        };
        let probes = [(4, 2), (4, 2)];
        let record =
            TileRecord::from_render(render(6, &probes, [5; 32]), tile, &[5; 32], &probes).unwrap();
        assert_eq!(
            record.probes,
            vec![((4, 2), record_for(4, 2)), ((4, 2), record_for(4, 2))]
        );

        let from = |r, t, p: &[(u32, u32)]| TileRecord::from_render(r, t, &[5; 32], p);
        assert!(from(render(5, &[], [5; 32]), tile, &[]).is_err());
        assert!(from(render(6, &[], [6; 32]), tile, &[]).is_err());
        assert!(from(render(6, &[], [5; 32]), tile, &[(4, 2)]).is_err());
        assert!(from(render(6, &[(9, 9)], [5; 32]), tile, &[(9, 9)]).is_err());
        assert!(from(render(6, &[], [5; 32]), Tile { x: 0, ..tile }, &[]).is_err());
    }

    #[test]
    fn blit_places_rows() {
        let tile = Tile {
            x: 1,
            y: 1,
            width: 2,
            height: 2,
        };
        let record = TileRecord {
            tile,
            rgba: vec![[1; 4], [2; 4], [3; 4], [4; 4]],
            probes: vec![],
        };
        let mut image = vec![0u8; 4 * 3 * 3];
        record.blit(&mut image, 3);
        let px = |x: usize, y: usize| image[(y * 3 + x) * 4];
        assert_eq!(
            [px(0, 0), px(1, 1), px(2, 1), px(1, 2), px(2, 2), px(0, 2)],
            [0, 1, 2, 3, 4, 0]
        );
    }
}
