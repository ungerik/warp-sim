//! Tile checkpoints: every finished tile is written to the checkpoint
//! directory, so a killed render resumes where it stopped.
//!
//! One file per tile, `tile-x<x>-y<y>-w<w>-h<h>.bin`, written atomically
//! (temporary file, then rename). Little-endian layout:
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
use oracle::{PixelRecord, Tile, TileOutput};

use crate::files;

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
    /// Keeps the colours and the records of `probes` (pixels inside `tile`,
    /// row-major) from a rendered tile, after checking its shape.
    pub fn from_output(
        output: TileOutput,
        tile: Tile,
        revision: &[u8; 32],
        probes: &[(u32, u32)],
    ) -> Result<Self, String> {
        if output.tile != tile {
            return Err(format!("render_tile returned tile {:?}", output.tile));
        }
        if output.revision != *revision {
            return Err("render_tile returned a different revision".to_owned());
        }
        let count = pixel_count(tile);
        if output.rgba.len() != count || output.pixels.len() != count {
            return Err(format!(
                "expected {count} pixels, got {} colours and {} records",
                output.rgba.len(),
                output.pixels.len()
            ));
        }
        let mut records = Vec::with_capacity(probes.len());
        for &(px, py) in probes {
            let inside = px >= tile.x
                && px < tile.x + tile.width
                && py >= tile.y
                && py < tile.y + tile.height;
            if !inside {
                return Err(format!("probe pixel ({px}, {py}) is outside the tile"));
            }
            let index = (py - tile.y) as usize * tile.width as usize + (px - tile.x) as usize;
            records.push(((px, py), output.pixels[index].clone()));
        }
        Ok(Self {
            tile,
            rgba: output.rgba,
            probes: records,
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

/// The checkpoint directory of one render.
pub struct CheckpointStore {
    dir: PathBuf,
    revision: [u8; 32],
    settings: [u8; 32],
}

impl CheckpointStore {
    /// Opens (creating it if needed) the checkpoint directory for a render
    /// of `revision` under `settings`.
    pub fn open(dir: &Path, revision: [u8; 32], settings: [u8; 32]) -> io::Result<Self> {
        prepare_dir(dir)?;
        Ok(Self {
            dir: dir.to_owned(),
            revision,
            settings,
        })
    }

    #[cfg(test)]
    pub fn dir(&self) -> &Path {
        &self.dir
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
        let bytes = match read_tile_file(&self.path_of(tile), tile) {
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

    /// Deletes this program's files from the checkpoint directory (tiles and
    /// stray temporary files), then the directory itself if that left it
    /// empty. Unrelated files are never touched. An entry that cannot be
    /// deleted does not stop the others; the first error is returned and the
    /// directory kept.
    pub fn remove(&self) -> io::Result<()> {
        let mut first_error = None;
        for entry in fs::read_dir(&self.dir)? {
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
        if let Some(err) = first_error {
            return Err(err);
        }
        match fs::remove_dir(&self.dir) {
            Ok(()) => Ok(()),
            // Not empty: someone else's files live there.
            Err(_) if fs::read_dir(&self.dir)?.next().is_some() => Ok(()),
            Err(err) => Err(err),
        }
    }
}

/// Creates the checkpoint directory private to the current user, or checks
/// that an existing one is safe to read tiles from and write them to: owned
/// by the current user and writable by nobody else. Another user could
/// otherwise plant tiles or links in it (for example a default `out.png.tiles`
/// pre-created in a shared directory). A directory this call creates is
/// private by construction (mkdir cannot succeed on an existing entry), so
/// only one that already exists is checked: after the creation attempt and
/// on the directory entry itself, so neither a directory swapped in meanwhile
/// nor a symbolic link gets past it.
#[cfg(unix)]
fn prepare_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => return Ok(()),
        Err(err) if err.kind() != io::ErrorKind::AlreadyExists => return Err(err),
        Err(_) => {}
    }
    let meta = fs::symlink_metadata(dir)?;
    let refuse = |kind: io::ErrorKind, why: &str| {
        Err(io::Error::new(kind, format!("{} {why}", dir.display())))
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
            dir.display()
        );
        return refuse(io::ErrorKind::PermissionDenied, &fix);
    }
    Ok(())
}

#[cfg(not(unix))]
fn prepare_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)
}

/// Reads a tile checkpoint file without following a symbolic link or blocking
/// on a FIFO, and only if it is a regular file no larger than any checkpoint
/// of `tile` can be (every pixel a probe), so a planted link to `/dev/zero`
/// or a huge file cannot exhaust memory.
fn read_tile_file(path: &Path, tile: Tile) -> io::Result<Vec<u8>> {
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
    let largest = (HEADER_LEN + pixel_count(tile) * (4 + PROBE_LEN) + 4) as u64;
    if !meta.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    if meta.len() > largest {
        return Err(io::Error::other(format!(
            "{} bytes, more than a checkpoint of this tile can hold",
            meta.len()
        )));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(largest + 1).read_to_end(&mut bytes)?;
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

    fn store(dir: &TempDir) -> CheckpointStore {
        CheckpointStore::open(&dir.path().join("ckpt"), [1; 32], [2; 32]).unwrap()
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
        let writer = CheckpointStore::open(&path, [1; 32], [2; 32]).unwrap();
        writer.save(&sample(TILE, PROBES)).unwrap();

        let other_revision = CheckpointStore::open(&path, [9; 32], [2; 32]).unwrap();
        let err = other_revision.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("revision"), "{err}");

        let other_settings = CheckpointStore::open(&path, [1; 32], [9; 32]).unwrap();
        let err = other_settings.load(TILE, PROBES).unwrap_err();
        assert!(err.contains("settings"), "{err}");

        let err = writer.load(TILE, &PROBES[..1]).unwrap_err();
        assert!(err.contains("probe set"), "{err}");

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
        assert!(store.remove().is_err());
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
        store.remove().unwrap();
        assert!(!store.dir().exists());

        let store = self::store(&dir);
        store.save(&sample(TILE, PROBES)).unwrap();
        fs::write(store.dir().join("notes.txt"), b"mine").unwrap();
        store.remove().unwrap();
        let left: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["notes.txt"]);
    }

    /// A new checkpoint directory is private; an existing one that everyone
    /// can write to is refused before any tile is read from it.
    #[cfg(unix)]
    #[test]
    fn checkpoint_directory_is_private_and_shared_ones_are_refused() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new("ckpt-perms");
        let fresh = dir.path().join("fresh/tiles");
        CheckpointStore::open(&fresh, [1; 32], [2; 32]).unwrap();
        let mode = fs::metadata(&fresh).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "mode {mode:o}");
        CheckpointStore::open(&fresh, [1; 32], [2; 32]).expect("own private directory reopens");

        // Writable by the group or by everyone: refused, with the fix that
        // keeps the tiles; after it the directory opens.
        let shared = dir.path().join("shared");
        fs::create_dir(&shared).unwrap();
        for mode in [0o777, 0o775, 0o770, 0o720] {
            fs::set_permissions(&shared, fs::Permissions::from_mode(mode)).unwrap();
            match CheckpointStore::open(&shared, [1; 32], [2; 32]) {
                Err(err) => {
                    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
                    assert!(err.to_string().contains("chmod 700"), "{err}");
                }
                Ok(_) => panic!("mode {mode:o} was accepted"),
            }
        }
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
        CheckpointStore::open(&shared, [1; 32], [2; 32]).expect("0755 is not writable by others");

        let file = dir.path().join("plain-file");
        fs::write(&file, b"x").unwrap();
        assert!(CheckpointStore::open(&file, [1; 32], [2; 32]).is_err());

        // A symbolic link is refused even when it points to a private
        // directory of the current user: it could be re-pointed later.
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&fresh, &link).unwrap();
        match CheckpointStore::open(&link, [1; 32], [2; 32]) {
            Err(err) => assert!(err.to_string().contains("symbolic link"), "{err}"),
            Ok(_) => panic!("a symlinked checkpoint directory was accepted"),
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
        CheckpointStore::open(store.dir(), [9; 32], [2; 32])
            .unwrap()
            .save(&sample(Tile { x: 8, ..TILE }, PROBES))
            .unwrap();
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
        store.remove().unwrap();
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
    fn from_output_checks_shape_and_picks_probes() {
        let tile = Tile {
            x: 2,
            y: 1,
            width: 3,
            height: 2,
        };
        let output = |count: usize, revision: [u8; 32]| TileOutput {
            tile,
            revision,
            rgba: vec![[1, 2, 3, 4]; count],
            pixels: (0..count as u32)
                .map(|i| record_for(tile.x + i % 3, tile.y + i / 3))
                .collect(),
        };
        let record =
            TileRecord::from_output(output(6, [5; 32]), tile, &[5; 32], &[(4, 2)]).unwrap();
        assert_eq!(record.probes, vec![((4, 2), record_for(4, 2))]);

        assert!(TileRecord::from_output(output(5, [5; 32]), tile, &[5; 32], &[]).is_err());
        assert!(TileRecord::from_output(output(6, [6; 32]), tile, &[5; 32], &[]).is_err());
        assert!(TileRecord::from_output(output(6, [5; 32]), tile, &[5; 32], &[(9, 9)]).is_err());
        let other = Tile { x: 0, ..tile };
        assert!(TileRecord::from_output(output(6, [5; 32]), other, &[5; 32], &[]).is_err());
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
