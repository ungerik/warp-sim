#!/usr/bin/env python3
"""Fetch the Papoose Lake elevation grids for Showcase Demo 6, the S4 hover test.

Three nested square grids centred on the scene's origin, the ground under the
hovering disc in front of the S4 hangar doors as Bob Lazar describes the site
(docs/designs/s4-demo.md, Terrain data; decisions R8 and R15 there):

    near   10 m cells,  600 x 600 samples,  6 km square
    mid    30 m cells,  800 x 800 samples, 24 km square
    far    90 m cells,  890 x 890 samples, about 80 km square

USGS 3DEP elevation (public domain; the service's credit line is kept in the
provenance file) is cut to each square by the 3DEP image service, resampled
bilinearly onto a UTM zone 11N grid (EPSG:32611), and written as a 16-bit
greyscale PNG in steps of HEIGHT_STEP metres. Sample (i, j), column i and row
j from the top, is the height at

    east  = west  + (i + 0.5) * cell
    north = north_edge - (j + 0.5) * cell

and the scene's local coordinates are x = east - origin east, y = north -
origin north (UTM grid north, 0.7 degrees from true north here), z up.

Usage (downloads go to their own empty directory, the outputs to another):

    python3 -I scripts/fetch_papoose_terrain.py \\
        --download-dir .context/downloads/usgs-3dep-YYYYMMDD \\
        --out-dir .context/terrain

The outputs are papoose-{near,mid,far}.png and papoose-terrain.provenance.json.
Needs Python 3.10+ with numpy; nothing else beyond the standard library.

The site serves the assets by their content (crates/web/tests/demo_files.rs
checks both steps), so after a fetch, by hand:

1. Name each PNG by its BLAKE3 hash, `b3sum papoose-near.png` (the standard
   library has no BLAKE3), and copy it to site/public/demo/s4/assets/<hash>.png.
2. In the provenance file, give each grid an "asset": "<hash>.png" key and
   rename its "file" key to "file_fetched_as"; add the "naming" and "script"
   notes the committed file carries, and copy it to
   site/public/demo/s4/assets/papoose-terrain.provenance.json.
3. Put the hashes in site/public/demo/s4/papoose.json's terrain[].asset, then
   render the poster again (crates/web/tests/demo_files.rs says how).
"""

import argparse
import datetime
import hashlib
import json
import math
import struct
import sys
import urllib.parse
import urllib.request
import zlib
from pathlib import Path

import numpy as np

SERVICE = (
    "https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer"
)
# Latitude and longitude (WGS84) of the scene's origin: the apron about 70 m
# west of the foot of the hill that Google Earth labels "Area S-4"
# (docs/research/s4-site-and-scene.md, section 1).
ORIGIN = (37.11570, -115.83950)
UTM_ZONE = 11
EPSG = 32611
# (name, cell size in metres, samples a side).
GRIDS = (("near", 10.0, 600), ("mid", 30.0, 800), ("far", 90.0, 890))
# Metres per 16-bit unit: 0 to 3276.75 m in 5 cm steps.
HEIGHT_STEP = 0.05
TIMEOUT_S = 120


def utm(lat_deg: float, lon_deg: float, zone: int) -> tuple[float, float]:
    """WGS84 latitude and longitude to UTM (east, north) in metres, northern
    hemisphere (Krueger series to the third order, millimetre accuracy)."""
    a = 6378137.0
    f = 1 / 298.257223563
    k0 = 0.9996
    n = f / (2 - f)
    big_a = a / (1 + n) * (1 + n**2 / 4 + n**4 / 64)
    alpha = (
        n / 2 - 2 * n**2 / 3 + 5 * n**3 / 16,
        13 * n**2 / 48 - 3 * n**3 / 5,
        61 * n**3 / 240,
    )
    lat = math.radians(lat_deg)
    dlon = math.radians(lon_deg - (zone * 6 - 183))
    e = math.sqrt(f * (2 - f))
    t = math.sinh(math.atanh(math.sin(lat)) - e * math.atanh(e * math.sin(lat)))
    xi = math.atan2(t, math.cos(dlon))
    eta = math.atanh(math.sin(dlon) / math.sqrt(1 + t * t))
    east = eta + sum(
        alpha[j] * math.cos(2 * (j + 1) * xi) * math.sinh(2 * (j + 1) * eta)
        for j in range(3)
    )
    north = xi + sum(
        alpha[j] * math.sin(2 * (j + 1) * xi) * math.cosh(2 * (j + 1) * eta)
        for j in range(3)
    )
    return 500000.0 + k0 * big_a * east, k0 * big_a * north


def fetch(url: str, path: Path) -> bytes:
    with urllib.request.urlopen(url, timeout=TIMEOUT_S) as response:
        kind = response.headers.get("Content-Type", "")
        data = response.read()
    if not data.startswith(b"II*\x00"):
        raise SystemExit(f"{url}: not a little-endian TIFF ({kind}, {len(data)} bytes)")
    path.write_bytes(data)
    return data


def read_tiff_f32(data: bytes) -> np.ndarray:
    """The first image of an uncompressed little-endian float32 TIFF, in strips."""
    (ifd,) = struct.unpack_from("<I", data, 4)
    (count,) = struct.unpack_from("<H", data, ifd)
    sizes = {3: 2, 4: 4}
    tags = {}
    for k in range(count):
        tag, kind, n, value = struct.unpack_from("<HHII", data, ifd + 2 + 12 * k)
        if kind not in sizes:
            continue
        width = sizes[kind]
        at = ifd + 2 + 12 * k + 8 if n * width <= 4 else value
        fmt = "<" + ("H" if kind == 3 else "I") * n
        tags[tag] = struct.unpack_from(fmt, data, at)
    width, height = tags[256][0], tags[257][0]
    if tags.get(258, (32,))[0] != 32 or tags.get(339, (3,))[0] != 3:
        raise SystemExit("expected 32-bit float samples")
    if tags.get(259, (1,))[0] != 1:
        raise SystemExit("expected an uncompressed TIFF")
    if 273 in tags:
        raw = b"".join(data[o : o + c] for o, c in zip(tags[273], tags[279]))
        return np.frombuffer(raw, dtype="<f4", count=width * height).reshape(height, width)
    # Tiles, row-major, padded to whole tiles at the right and bottom edges.
    tw, th = tags[322][0], tags[323][0]
    across = -(-width // tw)
    out = np.empty((-(-height // th) * th, across * tw), dtype="<f4")
    for k, (o, c) in enumerate(zip(tags[324], tags[325])):
        tile = np.frombuffer(data[o : o + c], dtype="<f4", count=tw * th).reshape(th, tw)
        r, q = divmod(k, across)
        out[r * th : (r + 1) * th, q * tw : (q + 1) * tw] = tile
    return out[:height, :width]


def write_png16(path: Path, samples: np.ndarray) -> bytes:
    """A 16-bit greyscale PNG (samples big-endian, filter 0 on every row)."""
    height, width = samples.shape

    def chunk(kind: bytes, body: bytes) -> bytes:
        return (
            struct.pack(">I", len(body))
            + kind
            + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)
        )

    rows = samples.astype(">u2").tobytes()
    stride = 2 * width
    raw = b"".join(b"\x00" + rows[r * stride : (r + 1) * stride] for r in range(height))
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 16, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(png)
    return png


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--download-dir", type=Path, required=True)
    parser.add_argument("--out-dir", type=Path, required=True)
    args = parser.parse_args()
    args.download_dir.mkdir(parents=True, exist_ok=True)
    args.out_dir.mkdir(parents=True, exist_ok=True)

    with urllib.request.urlopen(f"{SERVICE}?f=json", timeout=TIMEOUT_S) as response:
        credit = json.load(response).get("copyrightText", "")
    east0, north0 = utm(*ORIGIN, UTM_ZONE)
    grids = []
    for name, cell, n in GRIDS:
        half = cell * n / 2
        bbox = (east0 - half, north0 - half, east0 + half, north0 + half)
        query = {
            "bbox": ",".join(f"{v:.3f}" for v in bbox),
            "bboxSR": EPSG,
            "imageSR": EPSG,
            "size": f"{n},{n}",
            "format": "tiff",
            "pixelType": "F32",
            "compression": "None",
            "interpolation": "RSP_BilinearInterpolation",
            "f": "image",
        }
        url = f"{SERVICE}/exportImage?{urllib.parse.urlencode(query)}"
        print(f"{name}: {n} x {n} at {cell:g} m", file=sys.stderr)
        tiff = fetch(url, args.download_dir / f"papoose-{name}.tif")
        heights = read_tiff_f32(tiff)
        if heights.shape != (n, n):
            raise SystemExit(f"{name}: got {heights.shape}, asked for {n} x {n}")
        if not np.isfinite(heights).all() or heights.min() < 0 or heights.max() > 3270:
            raise SystemExit(f"{name}: heights out of range or no data")
        samples = np.round(heights / HEIGHT_STEP).astype(np.uint16)
        png = write_png16(args.out_dir / f"papoose-{name}.png", samples)
        grids.append(
            {
                "name": name,
                "file": f"papoose-{name}.png",
                "sha256": hashlib.sha256(png).hexdigest(),
                "cell_m": cell,
                "samples": n,
                "west_m": bbox[0] - east0,
                "south_m": bbox[1] - north0,
                "east_m": bbox[2] - east0,
                "north_m": bbox[3] - north0,
                "min_height_m": float(heights.min()),
                "max_height_m": float(heights.max()),
                "source_tiff_sha256": hashlib.sha256(tiff).hexdigest(),
                "request": url,
            }
        )
    provenance = {
        "description": "Papoose Lake east shore, Showcase Demo 6 (docs/designs/s4-demo.md)",
        "source": "USGS 3D Elevation Program (3DEP), 3DEPElevation image service",
        "credit": credit,
        "licence": "U.S. public domain (USGS-authored data); credit requested",
        "retrieved": datetime.date.today().isoformat(),
        "origin_lat_lon": list(ORIGIN),
        "origin_utm": {"epsg": EPSG, "east": east0, "north": north0},
        "vertical_datum": "NAVD88 (3DEP orthometric heights), metres",
        "encoding": f"16-bit greyscale PNG, height = value * {HEIGHT_STEP} m",
        "sample_convention": "sample (i, j) at x = west + (i + 0.5) * cell, "
        "y = north - (j + 0.5) * cell, relative to the origin",
        "grids": grids,
    }
    (args.out_dir / "papoose-terrain.provenance.json").write_text(
        json.dumps(provenance, indent=2) + "\n"
    )
    for g in grids:
        print(
            f"{g['name']}: {g['min_height_m']:.1f}-{g['max_height_m']:.1f} m, {g['file']}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
