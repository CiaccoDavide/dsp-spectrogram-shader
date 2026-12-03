#!/bin/sh
# Fill the generated parts of the manual (chapter 5 and docs/MANUAL.md, see scripts/manual_modules.py),
# number the pages, then render docs/manual/manual.html to docs/Spectromorph-Manual.pdf with headless Chrome,
# then recompress the images with Ghostscript when it is installed (9 MB -> 2 MB).
set -e
cd "$(dirname "$0")/.."
python3 scripts/manual_modules.py
python3 scripts/number_manual.py
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
OUT="$PWD/docs/Spectromorph-Manual.pdf"
RAW="$(mktemp -t manual).pdf"
"$CHROME" --headless=new --disable-gpu --no-pdf-header-footer --allow-file-access-from-files \
  --print-to-pdf="$RAW" "file://$PWD/docs/manual/manual.html" 2>/dev/null
if command -v gs >/dev/null; then
  gs -q -sDEVICE=pdfwrite -dPDFSETTINGS=/printer -sColorConversionStrategy=RGB -dProcessColorModel=/DeviceRGB \
    -dNOPAUSE -dBATCH -sOutputFile="$OUT" "$RAW"
else
  cp "$RAW" "$OUT"
fi
rm -f "$RAW"
echo "wrote docs/Spectromorph-Manual.pdf ($(du -h "$OUT" | cut -f1 | tr -d ' '))"
