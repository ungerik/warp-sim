#!/usr/bin/env bash
# Makes the site's favicon from the landing page's black-hole card: the GPU
# still site/public/demo/interstellar-physics.png (spin 0.6, the disk's
# physical colours, not the film look; crates/web/tests/demo_files.rs checks
# that it is the still of its scene). The icon is a 720 x 720 square of that
# 1280 x 720 still, 135 px left of centre, so the bright, approaching side of
# the disk shows beside the ring. ImageMagick 7 (`magick`) cuts and scales it
# to the files the pages link:
#
#   site/public/favicon.ico           16, 32 and 48 px
#   site/public/icon-192.png          192 px (Android, Google's search results)
#   site/public/apple-touch-icon.png  180 px (iOS home screen)
#
# Run it after rendering the card's still again (docs/dev-setup.md), from
# anywhere:
#
#   scripts/favicon.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

still=site/public/demo/interstellar-physics.png
# The square's left edge: centred would be (1280 - 720) / 2 = 280.
square=(-crop 720x720+145+0 +repage)
# Opaque, and no metadata in the icons: the same still gives the same bytes.
strip=(-alpha off -strip -define png:exclude-chunks=date,time)
magick "$still" "${square[@]}" -filter Lanczos "${strip[@]}" \
  -define icon:auto-resize=48,32,16 site/public/favicon.ico
magick "$still" "${square[@]}" -filter Lanczos -resize 192x192 "${strip[@]}" site/public/icon-192.png
magick "$still" "${square[@]}" -filter Lanczos -resize 180x180 "${strip[@]}" site/public/apple-touch-icon.png
echo "wrote site/public/favicon.ico, site/public/icon-192.png, site/public/apple-touch-icon.png"
