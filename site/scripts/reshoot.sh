#!/bin/sh
# Takes every screenshot of the site again from the current app, then cuts the site images.
# Context: the shots are listed in site/shots.json and rendered headlessly by the shot harness
# (crates/ui-egui/src/shots/site_catalog.rs); no display is needed, only a Vulkan driver (software
# Mesa is enough). make-screens.mjs then crops the captures by site/src/data/*.json.
# Run from anywhere: site/scripts/reshoot.sh            all shots and site product/design images;
#                                                     guide PNGs under site/src/assets/guide/ stay as-is
#                    site/scripts/reshoot.sh NAME,NAME  render only these, into target/site-shots
# Needs: cargo, node with the site packages installed (npm ci in site/).
# Do not: edit a site image by hand; change site/shots.json or a crop and run this again.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out=${PCBCRAFT_SHOT_OUT:-$root/target/site-shots}
cd "$root"
PCBCRAFT_SHOT_OUT=$out PCBCRAFT_SHOT_ONLY=${1:-} WGPU_BACKEND=vulkan SOURCE_DATE_EPOCH=1700000000 \
  cargo test --locked -p pcbcraft-ui-egui --features shots --lib render_the_shot_catalog -- --ignored --nocapture
if [ -z "${1:-}" ]; then
  node site/scripts/make-screens.mjs --captures "$out" --site-only
fi
