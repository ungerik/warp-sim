#!/usr/bin/env bash
# Renders the site's favicon from the physics of the landing page's
# black-hole card: site/icons/favicon.json is site/public/demo/interstellar-physics.json
# (spin 0.6, the disk's physical colours, not the film look) with a square
# 512 x 512 frame. The GPU column's still is kept as site/icons/favicon.png
# (crates/web/tests/demo_files.rs checks it is the still of that scene), and
# ImageMagick 7 (`magick`) scales it to the files the pages link:
#
#   site/public/favicon.ico           16, 32 and 48 px
#   site/public/icon-192.png          192 px (Android, Google's search results)
#   site/public/apple-touch-icon.png  180 px (iOS home screen)
#
# Needs a GPU adapter (the CPU oracle paints its validation grid, not the
# star sky). Run from anywhere:
#
#   scripts/render_favicon.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

out=target/favicon
mkdir -p "$out"
cargo run --release --locked -p cli -- render site/icons/favicon.json -o "$out/favicon.png"
if [[ ! -f "$out/favicon.gpu.png" ]]; then
  echo "no GPU column was rendered: the favicon needs a GPU adapter" >&2
  exit 1
fi
cp "$out/favicon.gpu.png" site/icons/favicon.png

# Opaque, and no metadata in the icons: the same still gives the same bytes.
strip=(-alpha off -strip -define png:exclude-chunks=date,time)
magick site/icons/favicon.png -filter Lanczos "${strip[@]}" \
  -define icon:auto-resize=48,32,16 site/public/favicon.ico
magick site/icons/favicon.png -filter Lanczos -resize 192x192 "${strip[@]}" site/public/icon-192.png
magick site/icons/favicon.png -filter Lanczos -resize 180x180 "${strip[@]}" site/public/apple-touch-icon.png
echo "wrote site/icons/favicon.png, site/public/favicon.ico, site/public/icon-192.png, site/public/apple-touch-icon.png"
