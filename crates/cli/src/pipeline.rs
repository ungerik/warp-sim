//! The tiled render: resume from checkpoints, render the rest in parallel,
//! checkpoint each finished tile, assemble the image and the probe records.
//!
//! Generic over the [`TileSource`] so the whole flow (including resume and
//! the abort hook) is tested with a fake producer.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use oracle::{PixelRecord, Tile};
use rayon::prelude::*;

use crate::checkpoint::{CheckpointStore, TileRecord};

/// A rendered tile as the pipeline keeps it: every pixel's colour, but the
/// full record only of the probe pixels asked for.
#[derive(Clone, Debug)]
pub struct TileRender {
    pub tile: Tile,
    /// The scene revision the tile was rendered for.
    pub revision: [u8; 32],
    /// Colours, row-major within the tile.
    pub rgba: Vec<[u8; 4]>,
    /// One record per requested probe pixel, in the order asked for.
    pub probes: Vec<PixelRecord>,
}

/// Produces rendered tiles. `oracle::Job` is the real one.
pub trait TileSource: Sync {
    /// Renders `tile`, keeping the records of `probes` (pixels inside the
    /// tile, row-major, possibly repeated) only.
    fn render_tile(&self, tile: Tile, probes: &[(u32, u32)]) -> TileRender;
}

impl TileSource for oracle::Job {
    /// Traces pixel by pixel instead of calling `oracle::render_tile`, which
    /// keeps a record (about 136 bytes) for every pixel: a large tile would
    /// hold hundreds of megabytes of records only to drop all but a few.
    fn render_tile(&self, tile: Tile, probes: &[(u32, u32)]) -> TileRender {
        let mut rgba = Vec::with_capacity(tile.width as usize * tile.height as usize);
        let mut kept = HashMap::new();
        for py in tile.y..tile.y + tile.height {
            for px in tile.x..tile.x + tile.width {
                let record = oracle::trace_pixel(self, px, py);
                rgba.push(oracle::pixel_color(&record));
                if probes.contains(&(px, py)) {
                    kept.insert((px, py), record);
                }
            }
        }
        TileRender {
            tile,
            revision: self.revision(),
            rgba,
            probes: probes.iter().filter_map(|p| kept.get(p).cloned()).collect(),
        }
    }
}

/// What to render.
#[derive(Clone, Debug)]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub tile_size: u32,
    pub revision: [u8; 32],
}

/// How to render it.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Reuse valid checkpointed tiles (`--no-resume` clears this).
    pub resume: bool,
    /// Stop with [`PipelineError::Aborted`] once this many tiles were
    /// checkpointed by this run (`WARP_SIM_TEST_ABORT_AFTER_TILES`).
    pub abort_after: Option<usize>,
}

/// Progress notifications, delivered from worker threads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Checkpoint scan finished: `resumed` of `total` tiles reused,
    /// `ignored` checkpoint files unusable (the first reason given).
    Resumed {
        resumed: usize,
        total: usize,
        ignored: usize,
        first_reason: Option<String>,
    },
    /// `done` of `total` tiles finished (resumed ones included).
    TileDone { done: usize, total: usize },
    /// Writing a checkpoint failed; the render goes on without it. Sent once.
    CheckpointFailed(String),
}

/// The assembled result.
#[derive(Clone, Debug, PartialEq)]
pub struct Rendered {
    /// Row-major RGBA, `width·height·4` bytes.
    pub rgba: Vec<u8>,
    /// One entry per `oracle::probe_pixels` entry, in that order.
    pub probes: Vec<(u32, u32, PixelRecord)>,
    pub resumed: usize,
    pub total: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error("aborted after {0} checkpointed tiles")]
    Aborted(usize),
    #[error("tile {tile:?}: {reason}")]
    BadTile { tile: Tile, reason: String },
}

/// Renders `plan` from `source`, resuming from and writing to `store`.
pub fn render<S: TileSource>(
    source: &S,
    plan: &Plan,
    store: &CheckpointStore,
    options: &Options,
    on_event: &(dyn Fn(Event) + Sync),
) -> Result<Rendered, PipelineError> {
    let tiles = oracle::tiles(plan.width, plan.height, plan.tile_size);
    let total = tiles.len();
    let probes_per_tile = probes_by_tile(plan, &tiles);

    let loaded: Vec<Result<Option<TileRecord>, String>> = if options.resume {
        tiles
            .par_iter()
            .zip(&probes_per_tile)
            .map(|(&tile, probes)| store.load(tile, probes))
            .collect()
    } else {
        vec![Ok(None); total]
    };
    let ignored = loaded.iter().filter(|r| r.is_err()).count();
    let first_reason = loaded.iter().enumerate().find_map(|(i, r)| {
        r.as_ref().err().map(|reason| {
            format!(
                "{}: {reason}",
                store
                    .path_of(tiles[i])
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            )
        })
    });
    let mut records: Vec<Option<TileRecord>> =
        loaded.into_iter().map(|r| r.ok().flatten()).collect();
    let resumed = records.iter().filter(|r| r.is_some()).count();
    on_event(Event::Resumed {
        resumed,
        total,
        ignored,
        first_reason,
    });

    let pending: Vec<usize> = (0..total).filter(|&i| records[i].is_none()).collect();
    if options.abort_after == Some(0) && !pending.is_empty() {
        return Err(PipelineError::Aborted(0));
    }
    let done = AtomicUsize::new(resumed);
    // The abort hook simulates a kill: exactly `limit` tiles reach the
    // checkpoint directory, then no worker starts or saves another tile.
    let reserved = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let warned = AtomicBool::new(false);
    let fresh: Vec<(usize, TileRecord)> = pending
        .par_iter()
        .map(|&i| {
            let aborted = || PipelineError::Aborted(options.abort_after.unwrap_or_default());
            if stop.load(Ordering::SeqCst) {
                return Err(aborted());
            }
            let tile = tiles[i];
            let rendered = source.render_tile(tile, &probes_per_tile[i]);
            let record =
                TileRecord::from_render(rendered, tile, &plan.revision, &probes_per_tile[i])
                    .map_err(|reason| PipelineError::BadTile { tile, reason })?;
            let mut last_before_abort = false;
            if let Some(limit) = options.abort_after {
                let slot = reserved.fetch_add(1, Ordering::SeqCst);
                if slot >= limit {
                    stop.store(true, Ordering::SeqCst);
                    return Err(aborted());
                }
                last_before_abort = slot + 1 == limit;
            }
            if let Err(err) = store.save(&record)
                && !warned.swap(true, Ordering::SeqCst)
            {
                on_event(Event::CheckpointFailed(format!(
                    "{}: {err}",
                    crate::report::shown(&store.path_of(tile))
                )));
            }
            if last_before_abort {
                stop.store(true, Ordering::SeqCst);
                return Err(aborted());
            }
            let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
            on_event(Event::TileDone {
                done: finished,
                total,
            });
            Ok((i, record))
        })
        .collect::<Result<_, _>>()?;
    for (i, record) in fresh {
        records[i] = Some(record);
    }

    let mut rgba = vec![0u8; plan.width as usize * plan.height as usize * 4];
    let mut probe_records: HashMap<(u32, u32), PixelRecord> = HashMap::new();
    for record in records.into_iter().flatten() {
        record.blit(&mut rgba, plan.width);
        probe_records.extend(record.probes);
    }
    let probes = oracle::probe_pixels(plan.width, plan.height)
        .into_iter()
        .map(|(px, py)| match probe_records.get(&(px, py)) {
            Some(record) => Ok((px, py, record.clone())),
            None => Err(PipelineError::BadTile {
                tile: tiles[tile_index(plan, px, py)],
                reason: format!("no record for probe pixel ({px}, {py})"),
            }),
        })
        .collect::<Result<_, _>>()?;
    Ok(Rendered {
        rgba,
        probes,
        resumed,
        total,
    })
}

/// The distinct probe pixels inside each tile, row-major.
fn probes_by_tile(plan: &Plan, tiles: &[Tile]) -> Vec<Vec<(u32, u32)>> {
    let mut per_tile = vec![Vec::new(); tiles.len()];
    let distinct: BTreeSet<(u32, u32)> = oracle::probe_pixels(plan.width, plan.height)
        .into_iter()
        .map(|(px, py)| (py, px))
        .collect();
    for (py, px) in distinct {
        per_tile[tile_index(plan, px, py)].push((px, py));
    }
    per_tile
}

/// Index of the tile holding pixel (`px`, `py`) in `oracle::tiles` order
/// (row-major tiles of `tile_size`, the last row and column clipped).
fn tile_index(plan: &Plan, px: u32, py: u32) -> usize {
    let per_row = plan.width.div_ceil(plan.tile_size) as usize;
    (py / plan.tile_size) as usize * per_row + (px / plan.tile_size) as usize
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::test_support::{FakeSource, TempDir, colour, record_for, tile_files};

    const REVISION: [u8; 32] = [3; 32];

    fn plan() -> Plan {
        Plan {
            width: 37,
            height: 18,
            tile_size: 8,
            revision: REVISION,
        }
    }

    fn open(dir: &TempDir) -> CheckpointStore {
        CheckpointStore::open(&dir.path().join("tiles"), REVISION, [4; 32]).unwrap()
    }

    fn resume() -> Options {
        Options {
            resume: true,
            abort_after: None,
        }
    }

    fn quiet(_: Event) {}

    /// Images smaller than 32 pixels repeat probe pixels; every entry of
    /// `oracle::probe_pixels` stays in the dump, in order, through an
    /// interrupted render and its resume.
    #[test]
    fn tiny_images_keep_duplicate_probes_across_resume() {
        let plan = Plan {
            width: 5,
            height: 3,
            tile_size: 2,
            revision: REVISION,
        };
        let expected: Vec<_> = oracle::probe_pixels(5, 3)
            .into_iter()
            .map(|(x, y)| (x, y, record_for(x, y)))
            .collect();
        assert_eq!(expected.len(), 257);

        let dir = TempDir::new("pipe-tiny");
        let aborted = Options {
            resume: true,
            abort_after: Some(2),
        };
        match render(
            &FakeSource::new(REVISION),
            &plan,
            &open(&dir),
            &aborted,
            &quiet,
        ) {
            Err(PipelineError::Aborted(2)) => {}
            other => panic!("expected abort after 2 tiles, got {other:?}"),
        }
        let out = render(
            &FakeSource::new(REVISION),
            &plan,
            &open(&dir),
            &resume(),
            &quiet,
        )
        .unwrap();
        assert_eq!(out.resumed, 2);
        assert_eq!(out.probes, expected);
    }

    #[test]
    fn assembles_the_image_and_the_probes() {
        let dir = TempDir::new("pipe-full");
        let source = FakeSource::new(REVISION);
        let plan = plan();
        let out = render(&source, &plan, &open(&dir), &resume(), &quiet).unwrap();
        assert_eq!(out.total, 15);
        assert_eq!(out.resumed, 0);
        for py in 0..plan.height {
            for px in 0..plan.width {
                let i = ((py * plan.width + px) * 4) as usize;
                assert_eq!(out.rgba[i..i + 4], colour(px, py), "({px}, {py})");
            }
        }
        let expected: Vec<_> = oracle::probe_pixels(plan.width, plan.height)
            .into_iter()
            .map(|(x, y)| (x, y, record_for(x, y)))
            .collect();
        assert_eq!(out.probes, expected);
    }

    #[test]
    fn abort_then_resume_gives_identical_output() {
        let dir = TempDir::new("pipe-resume");
        let plan = plan();
        let reference = render(
            &FakeSource::new(REVISION),
            &plan,
            &open(&TempDir::new("pipe-resume-ref")),
            &resume(),
            &quiet,
        )
        .unwrap();

        let aborted = Options {
            resume: true,
            abort_after: Some(4),
        };
        let first = FakeSource::new(REVISION);
        match render(&first, &plan, &open(&dir), &aborted, &quiet) {
            Err(PipelineError::Aborted(4)) => {}
            other => panic!("expected abort after 4 tiles, got {other:?}"),
        }
        let saved = tile_files(&dir.path().join("tiles"));
        assert_eq!(saved, 4);

        let events = Mutex::new(Vec::new());
        let second = FakeSource::new(REVISION);
        let out = render(&second, &plan, &open(&dir), &resume(), &|e| {
            events.lock().unwrap().push(e)
        })
        .unwrap();
        assert_eq!(out.rgba, reference.rgba);
        assert_eq!(out.probes, reference.probes);
        assert_eq!(out.resumed, saved);
        assert_eq!(second.rendered.load(Ordering::SeqCst), 15 - saved);
        let events = events.into_inner().unwrap();
        assert_eq!(
            events[0],
            Event::Resumed {
                resumed: saved,
                total: 15,
                ignored: 0,
                first_reason: None
            }
        );
        assert!(events.contains(&Event::TileDone {
            done: 15,
            total: 15
        }));
    }

    #[test]
    fn no_resume_renders_everything() {
        let dir = TempDir::new("pipe-noresume");
        let plan = plan();
        render(
            &FakeSource::new(REVISION),
            &plan,
            &open(&dir),
            &resume(),
            &quiet,
        )
        .unwrap();
        let source = FakeSource::new(REVISION);
        let out = render(&source, &plan, &open(&dir), &Options::default(), &quiet).unwrap();
        assert_eq!(out.resumed, 0);
        assert_eq!(source.rendered.load(Ordering::SeqCst), 15);
    }

    /// A render killed after resuming keeps the resumed tiles and adds
    /// exactly the newly finished ones; the next resume reuses both.
    #[test]
    fn abort_after_a_resume_keeps_old_and_new_tiles() {
        let dir = TempDir::new("pipe-double-abort");
        let plan = plan();
        let abort = |n| Options {
            resume: true,
            abort_after: Some(n),
        };
        for n in [4, 3] {
            match render(
                &FakeSource::new(REVISION),
                &plan,
                &open(&dir),
                &abort(n),
                &quiet,
            ) {
                Err(PipelineError::Aborted(k)) if k == n => {}
                other => panic!("expected abort after {n} tiles, got {other:?}"),
            }
        }
        assert_eq!(tile_files(&dir.path().join("tiles")), 7);
        let source = FakeSource::new(REVISION);
        let out = render(&source, &plan, &open(&dir), &resume(), &quiet).unwrap();
        assert_eq!(
            (out.resumed, source.rendered.load(Ordering::SeqCst)),
            (7, 8)
        );
    }

    /// An unusable tile file survives a kill untouched and is never reused;
    /// without resume it is not even read, just overwritten with a good tile.
    #[test]
    fn unusable_tiles_are_kept_through_an_abort_and_replaced_without_resume() {
        let dir = TempDir::new("pipe-unusable");
        let plan = plan();
        let store = open(&dir);
        let tiles = oracle::tiles(plan.width, plan.height, plan.tile_size);
        let path = store.path_of(tiles[0]);
        std::fs::write(&path, b"WARPTILE").unwrap();
        let killed = Options {
            resume: true,
            abort_after: Some(0),
        };
        assert!(matches!(
            render(&FakeSource::new(REVISION), &plan, &store, &killed, &quiet),
            Err(PipelineError::Aborted(0))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), b"WARPTILE");
        let out = render(&FakeSource::new(REVISION), &plan, &store, &resume(), &quiet).unwrap();
        assert_eq!(out.resumed, 0);

        std::fs::write(&path, b"WARPTILE").unwrap();
        render(
            &FakeSource::new(REVISION),
            &plan,
            &store,
            &Options::default(),
            &quiet,
        )
        .unwrap();
        let probes = probes_by_tile(&plan, &tiles);
        assert!(matches!(store.load(tiles[0], &probes[0]), Ok(Some(_))));
    }

    #[test]
    fn corrupt_and_foreign_tiles_are_rerendered() {
        let dir = TempDir::new("pipe-corrupt");
        let plan = plan();
        let store = open(&dir);
        let reference =
            render(&FakeSource::new(REVISION), &plan, &store, &resume(), &quiet).unwrap();

        let tiles = oracle::tiles(plan.width, plan.height, plan.tile_size);
        let path = store.path_of(tiles[3]);
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        std::fs::write(store.path_of(tiles[5]), b"WARPTILE").unwrap();

        let events = Mutex::new(Vec::new());
        let source = FakeSource::new(REVISION);
        let out = render(&source, &plan, &store, &resume(), &|e| {
            events.lock().unwrap().push(e)
        })
        .unwrap();
        assert_eq!(
            out,
            Rendered {
                resumed: 13,
                ..reference
            }
        );
        assert_eq!(source.rendered.load(Ordering::SeqCst), 2);
        match &events.lock().unwrap()[0] {
            Event::Resumed {
                ignored: 2,
                first_reason: Some(reason),
                ..
            } => assert!(reason.contains("checksum mismatch"), "{reason}"),
            other => panic!("{other:?}"),
        }

        // Another settings hash (another build): nothing is reused.
        let other = CheckpointStore::open(store.base(), REVISION, [5; 32]).unwrap();
        let source = FakeSource::new(REVISION);
        let out = render(&source, &plan, &other, &resume(), &quiet).unwrap();
        assert_eq!(out.resumed, 0);
    }

    /// A checkpoint that cannot be written (here the directory is replaced by
    /// a file) neither aborts the render nor changes its output, and the
    /// warning is reported once, not once per tile.
    #[test]
    fn checkpoint_write_failure_warns_once_and_renders_on() {
        let plan = plan();
        let reference_dir = TempDir::new("pipe-unwritable-ref");
        let reference = render(
            &FakeSource::new(REVISION),
            &plan,
            &open(&reference_dir),
            &resume(),
            &quiet,
        )
        .unwrap();

        let dir = TempDir::new("pipe-unwritable");
        let store = open(&dir);
        let tiles_dir = store.dir();
        std::fs::remove_dir(tiles_dir).unwrap();
        std::fs::write(tiles_dir, b"not a directory").unwrap();

        let events = Mutex::new(Vec::new());
        let source = FakeSource::new(REVISION);
        let out = render(&source, &plan, &store, &resume(), &|e| {
            events.lock().unwrap().push(e)
        })
        .unwrap();
        assert_eq!(out, reference);
        assert_eq!(source.rendered.load(Ordering::SeqCst), 15);
        let events = events.into_inner().unwrap();
        let warnings: Vec<&Event> = events
            .iter()
            .filter(|e| matches!(e, Event::CheckpointFailed(_)))
            .collect();
        assert_eq!(warnings.len(), 1, "{events:?}");
        assert!(events.contains(&Event::TileDone {
            done: 15,
            total: 15
        }));
    }

    /// The oracle job as a tile source gives exactly `oracle::render_tile`'s
    /// colours and, for the probe pixels asked for (repeats included), its
    /// records, without keeping the others.
    #[test]
    fn oracle_job_source_matches_render_tile() {
        let camera = oracle::Camera {
            position: [0.0, 0.0, -30.0, 0.0],
            forward: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vertical_fov_deg: 60.0,
            width: 16,
            height: 9,
        };
        let job = oracle::Job::new(
            metric::Analytic::Schwarzschild { mass: 1.0 },
            camera,
            oracle::Settings::default(),
            REVISION,
        )
        .unwrap();
        let tile = Tile {
            x: 4,
            y: 2,
            width: 8,
            height: 5,
        };
        let probes = [(4, 2), (7, 4), (7, 4), (11, 6)];
        let reference = oracle::render_tile(&job, tile);
        let render = TileSource::render_tile(&job, tile, &probes);
        assert_eq!(render.rgba, reference.rgba);
        assert_eq!(render.revision, REVISION);
        let index = |(px, py): (u32, u32)| ((py - tile.y) * tile.width + px - tile.x) as usize;
        let expected: Vec<_> = probes
            .iter()
            .map(|&p| reference.pixels[index(p)].clone())
            .collect();
        assert_eq!(render.probes, expected);
    }

    #[test]
    fn a_wrong_tile_from_the_source_is_an_error() {
        struct Broken;
        impl TileSource for Broken {
            fn render_tile(&self, tile: Tile, _probes: &[(u32, u32)]) -> TileRender {
                TileRender {
                    tile,
                    revision: REVISION,
                    rgba: vec![],
                    probes: vec![],
                }
            }
        }
        let dir = TempDir::new("pipe-broken");
        let err = render(&Broken, &plan(), &open(&dir), &resume(), &quiet).unwrap_err();
        assert!(matches!(err, PipelineError::BadTile { .. }), "{err}");
    }

    #[test]
    fn tile_index_matches_oracle_tiles() {
        let plan = plan();
        let tiles = oracle::tiles(plan.width, plan.height, plan.tile_size);
        for py in 0..plan.height {
            for px in 0..plan.width {
                let t = tiles[tile_index(&plan, px, py)];
                assert!(px >= t.x && px < t.x + t.width && py >= t.y && py < t.y + t.height);
            }
        }
    }
}
