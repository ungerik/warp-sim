#!/usr/bin/env python3
"""Cuts the published Event Horizon Telescope images for the black-hole page.

The comparison section on `site/black-hole.html` shows each real image beside
warp-sim's own rendering at the same angular scale. ESO publishes the images
without a scale, so this script crops a square of FIELD_UAS microarcseconds
centred on the ring, resizes it to the size of our stills, and draws the same
50 microarcsecond scale bar in the lower-left corner. Nothing else is changed.

    python3 -m venv /tmp/eht && /tmp/eht/bin/pip install pillow
    curl -o /tmp/eso1907a.jpg https://cdn.eso.org/images/large/eso1907a.jpg
    curl -o /tmp/eso2208-eht-mwa.jpg https://cdn.eso.org/images/large/eso2208-eht-mwa.jpg
    /tmp/eht/bin/python scripts/eht_images.py /tmp

How the scale was found: the Collaboration's papers print the same images
with a 50 microarcsecond bar (M87*: Paper I 2019, Figure 3,
doi:10.3847/2041-8213/ab0ec7; Sagittarius A*: Paper I 2022, Figure 3,
doi:10.3847/2041-8213/ac6674). The ESO file was laid over the paper's figure
by varying scale and shift until the brightness ranks of the two agreed best
(Spearman's rho 0.97 and 0.99), and the bar's length was read off in ESO
pixels. As a check, twice the mean distance from the ring's centre to its
brightest point comes to 51 microarcseconds for Sagittarius A*, which the
paper puts at 51.8 +- 2.3, and to 39 for M87*, where Paper IV (2019,
doi:10.3847/2041-8213/ab0e85) finds about 40 in the images and Paper VI
(doi:10.3847/2041-8213/ab1141) 42 +- 3 from fits to the measurements.

Credit, licence and changes: site/public/eht/CREDITS.txt.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw

SIDE = 720  # pixels, as our stills
FIELD_UAS = 128.0  # what they span
BAR_UAS = 50.0

# ESO file, pixels per microarcsecond, the ring's centre in the file.
IMAGES = {
    "m87": ("eso1907a.jpg", 25.41, (3697, 1977)),
    "sgr-a": ("eso2208-eht-mwa.jpg", 29.59, (2030, 2080)),
}


def main() -> None:
    source = Path(sys.argv[1])
    out = Path(__file__).resolve().parent.parent / "site/public/eht"
    for name, (file, scale, (cx, cy)) in IMAGES.items():
        half = FIELD_UAS * scale / 2
        with Image.open(source / file) as image:
            box = (cx - half, cy - half, cx + half, cy + half)
            assert box[0] >= 0 and box[1] >= 0 and box[2] <= image.width and box[3] <= image.height
            cut = image.convert("RGB").resize((SIDE, SIDE), Image.Resampling.LANCZOS, box=box)
        # The bar where the renderer draws ours (post_telescope.wgsl).
        margin, thickness = SIDE * 0.05, SIDE // 160
        ImageDraw.Draw(cut).rectangle(
            (margin, SIDE - margin - thickness, margin + BAR_UAS * SIDE / FIELD_UAS - 1, SIDE - margin - 1),
            fill=(255, 255, 255),
        )
        cut.save(out / f"{name}.png", optimize=True)


if __name__ == "__main__":
    main()
