"""Check geometry and contrast landmarks without comparing antialiased glyph pixels."""
import os
from pathlib import Path
import subprocess
import sys
import time
from PIL import Image

window, factor, theme, width, state = sys.argv[1:]
scale = float(factor)
geometry = dict(line.split("=") for line in subprocess.check_output(
    ["xdotool", "getwindowgeometry", "--shell", window], text=True).splitlines())
w, h = int(geometry["WIDTH"]), int(geometry["HEIGHT"])
assert abs(w - int(width) * scale) <= 1, (width, w, scale)
name = f"{theme}-{width}-{factor}-{state}"
dark = theme == "dark"


def inspect(frame):
    # The surface at the end of the last row identifies the actual theme.
    r, g, b = frame.getpixel((w - int(14 * scale), h - int(20 * scale)))
    if state.startswith("preview"):
        def ink(x1, y1, x2, y2):
            area = frame.crop(tuple(round(v * scale) for v in (x1, y1, x2, y2)))
            return sum(n for n, rgb in area.getcolors(area.width * area.height)
                       if min(rgb) > 160)

        # The line numbers stay visible. Long lines only enter the viewport
        # after scrolling. No preview text can bleed below the sheet.
        assert ink(265, 120, 330, 405) > 50 * scale ** 2, name
        wide = ink(390, 185, 555, 395)
        assert wide == 0 if state == "preview" else wide > 200 * scale ** 2, (name, wide)
        assert ink(265, 473, 550, 500) == 0, name
        return
    if state == "review":
        # The area behind the sheet is dim, the actual decision stays legible.
        assert 140 < min(r, g, b) < 210, (name, r, g, b)
        center = frame.crop((w // 4, h // 4, 3 * w // 4, 3 * h // 4))
        assert min(high for _, high in center.getextrema()) > 240, name
        return
    assert max(r, g, b) < 70 if dark else min(r, g, b) > 200, (name, r, g, b)
    if state == "dragging":
        # A grab far from the source icon still puts the file name next to
        # the pointer at (130, 86), inside the blank part of the second row.
        chip = frame.crop(tuple(round(v * scale) for v in (148, 103, 241, 124)))
        ink = sum(n for n, color in chip.getcolors(chip.width * chip.height) if max(color) < 138)
        assert ink > 30 * scale ** 2, (name, ink)
        return
    if state == "running":
        # A coral progress fill must span multiple rows of pixels inside the list.
        area = frame.crop((w // 2, int(75 * scale), w, int(285 * scale)))
        tinted = sum(n for n, (r, g, b) in area.getcolors(area.width * area.height)
                     if r > 215 and 115 < g < r - 6 and abs(g - b) < 18)
        assert tinted > 220 * scale ** 2, (name, tinted)
        return
    if state in ("idle", "selection", "long"):
        # The tab face runs from y=6 to the rim at y=42. The first glyph and
        # the name share its centre, regardless of scale or path depth.
        line = frame.crop((0, round(24 * scale), w // 2, round(24 * scale) + 1))
        paper = [x for x in range(line.width) if min(line.getpixel((x, 0))) > 210]
        assert paper, (name, frame.size, line.getextrema())
        start = min(paper)
        end = max(paper)
        assert 85 * scale <= end - start <= 220 * scale, (name, start, end)
        ink = frame.crop((start + round(11 * scale), round(8 * scale),
                          start + round(37 * scale), round(40 * scale)))
        rows = [y for y in range(ink.height) if any(
            max(ink.getpixel((x, y))) < 100 for x in range(ink.width))]
        assert rows and abs(rows[0] + rows[-1] + 1 - ink.height) <= 3 * scale, (name, rows)
        # Both rails keep the same edge with or without a selection. The
        # remote tab begins just across the split, leaving no action slot.
        seam = w // 2
        y = round(24 * scale)
        red = [x for x in range(seam, w) if frame.getpixel((x, y))[0] > 210
               and frame.getpixel((x, y))[1] < 120]
        assert red and abs(min(red) - seam - 8 * scale) <= 1, (name, red[:4])
        assert all(max(frame.getpixel((x, y))) < 40
                   for x in range(seam - round(8 * scale), seam + round(7 * scale))), name
        return

    # A decision must never insert a row in the folder. The single Review
    # button stays in the bottom notice through filtering and scrolling.
    def button_bands(area):
        rows = []
        for y in range(area.height):
            run = 0
            for x in range(area.width):
                pixel = area.getpixel((x, y))
                solid = min(pixel) > 210 if dark else max(pixel) < 65
                run = run + 1 if solid else 0
                if run >= 38 * scale:
                    rows.append(y)
                    break
        return rows

    edge = frame.crop((w - round(91 * scale), round(75 * scale), w, round(275 * scale)))
    assert not button_bands(edge), name
    notice = frame.crop((w // 2, h - round(59 * scale), w // 2 + round(164 * scale), h - round(18 * scale)))
    bands = button_bands(notice)
    if state == "dismissed":
        assert not bands, (name, bands)
        return
    assert bands and 20 * scale <= bands[-1] - bands[0] <= 28 * scale, (name, bands)


# Read this drawable directly. Root-window captures can include the surrounding
# Xvfb desktop, especially during the first configure event on a slow runner.
deadline = time.monotonic() + 6
while True:
    pixels = subprocess.check_output(
        ["import", "-silent", "-window", window, "-depth", "8", "rgb:-"], timeout=8)
    frame = Image.frombytes("RGB", (w, h), pixels)
    if folder := os.environ.get("ELSEWHERE_SCREENSHOTS"):
        Path(folder).mkdir(parents=True, exist_ok=True)
        frame.save(Path(folder) / f"{name}.png")
    try:
        inspect(frame)
        break
    except AssertionError:
        if time.monotonic() >= deadline:
            if folder := os.environ.get("ELSEWHERE_FAILED_FRAMES"):
                Path(folder).mkdir(parents=True, exist_ok=True)
                frame.save(Path(folder) / f"{name}.png")
            raise
        time.sleep(.12)
