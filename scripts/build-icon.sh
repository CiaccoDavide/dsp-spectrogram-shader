#!/bin/sh
# Render assets/icon/spectromorph.svg to PNGs and a macOS .icns (headless Chrome, sips, iconutil).
set -e
cd "$(dirname "$0")/.."
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
dir=assets/icon
tmp=$(mktemp -d)
printf '<html><body style="margin:0;background:transparent"><img src="file://%s/%s/spectromorph.svg" width="1024" height="1024"></body></html>' "$PWD" "$dir" > "$tmp/icon.html"
"$CHROME" --headless=new --disable-gpu --hide-scrollbars --default-background-color=00000000 \
  --window-size=1024,1024 --allow-file-access-from-files --screenshot="$PWD/$dir/icon-1024.png" "file://$tmp/icon.html" 2>/dev/null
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
