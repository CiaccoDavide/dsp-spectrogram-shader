#!/usr/bin/env python3
"""Number the pages of docs/manual/manual.html in place, so pages can be added
anywhere without fixing numbers by hand:

- every <section class="page even|odd"> gets the class of its position and its
  <div class="pn"> the page number (the cover is page 1);
- <li data-toc="N"> gets the page of <section data-chapter="N"> in its <span class="p">;
- <span data-ref="X"> gets the page of <section data-anchor="X">.

    python3 scripts/number_manual.py
"""
import re
from pathlib import Path

HTML = Path(__file__).resolve().parent.parent / "docs/manual/manual.html"
SECTION = re.compile(r'<section class="page (\w+)"([^>]*)>')


def main():
    text = HTML.read_text()
    marks = list(SECTION.finditer(text))
    chapters, anchors = {}, {}
    out, last = [], 0
    for n, m in enumerate(marks, 1):
        kind, attrs = m.group(1), m.group(2)
        if kind in ("even", "odd"):
            kind = "even" if n % 2 == 0 else "odd"
        if c := re.search(r'data-chapter="([^"]+)"', attrs):
            chapters[c.group(1)] = n
        if a := re.search(r'data-anchor="([^"]+)"', attrs):
            anchors[a.group(1)] = n
        end = marks[n].start() if n < len(marks) else len(text)
        body = re.sub(r'<div class="pn">\d+</div>', f'<div class="pn">{n}</div>', text[m.end():end])
        out.append(text[last:m.start()] + f'<section class="page {kind}"{attrs}>' + body)
        last = end
    text = "".join(out) + text[last:]

    def toc(m):
        page = chapters.get(m.group(2))
        if page is None:
            raise SystemExit(f"no section with data-chapter=\"{m.group(2)}\"")
        return re.sub(r'<span class="p">\d+</span>', f'<span class="p">{page}</span>', m.group(0))

    text = re.sub(r'(<li data-toc="([^"]+)">.*?</li>)', toc, text)

    def ref(m):
        if m.group(1) not in anchors:
            raise SystemExit(f"no section with data-anchor=\"{m.group(1)}\"")
        return f'<span data-ref="{m.group(1)}">{anchors[m.group(1)]}</span>'

    text = re.sub(r'<span data-ref="([^"]+)">\d+</span>', ref, text)
    HTML.write_text(text)
    print(f"numbered {len(marks)} pages")


if __name__ == "__main__":
    main()
