#!/bin/sh
# Build the app icon from assets/icon/icon-source.png (a rounded tile on black):
# cut the tile out with a rounded mask, centre it on a transparent 1024 canvas
# (macOS icon proportions), then make icon-1024.png, icon-256.png and the .icns.
# Needs ImageMagick; sips and iconutil come with macOS.
set -e
cd "$(dirname "$0")/.."
dir=assets/icon
src=$dir/icon-source.png
tmp=$(mktemp -d)
# the tile's bounds and corner radius in the source image (1254 x 1254)
magick "$src" -crop 1138x1126+57+58 +repage "$tmp/tile.png"
magick -size 1138x1126 xc:none -tile "$tmp/tile.png" -draw "roundrectangle 0,0 1137,1125 250,250" \
  -resize 860x860 -background none -gravity center -extent 1024x1024 "$dir/icon-1024.png"
sips -z 256 256 "$dir/icon-1024.png" --out "$dir/icon-256.png" >/dev/null
set=$tmp/Spectromorph.iconset
mkdir -p "$set"
for s in 16 32 128 256 512; do
  sips -z $s $s "$dir/icon-1024.png" --out "$set/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2)); sips -z $d $d "$dir/icon-1024.png" --out "$set/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o "$dir/Spectromorph.icns"
rm -rf "$tmp"
echo "wrote $dir/icon-1024.png, icon-256.png, Spectromorph.icns"
