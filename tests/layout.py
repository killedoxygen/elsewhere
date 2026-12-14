"""Check geometry and contrast landmarks without comparing antialiased glyph pixels."""
import os
from pathlib import Path
import subprocess
import sys
import time
from PIL import ImageGrab

window, factor, theme, width, state = sys.argv[1:]
scale = float(factor)
geometry = dict(line.split("=") for line in subprocess.check_output(
    ["xdotool", "getwindowgeometry", "--shell", window], text=True).splitlines())
x, y, w, h = (int(geometry[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))
assert abs(w - int(width) * scale) <= 1, (width, w, scale)
name = f"{theme}-{width}-{factor}-{state}"
dark = theme == "dark"


def inspect(frame):
    # The surface at the end of the last row identifies the actual theme.
    r, g, b = frame.getpixel((w - int(14 * scale), h - int(20 * scale)))
    assert max(r, g, b) < 70 if dark else min(r, g, b) > 200, (name, r, g, b)
    if state == "running":
        # A coral progress fill must span multiple rows of pixels inside the list.
        area = frame.crop((w // 2, int(75 * scale), w, int(285 * scale)))
        tinted = sum(n for n, (r, g, b) in area.getcolors(area.width * area.height)
                     if r > 215 and 115 < g < r - 6 and abs(g - b) < 18)
        assert tinted > 220 * scale ** 2, (name, tinted)
        return
    # Keep both has a solid contrasting fill at the right edge. Multiple bands
    # mean both the inline and pinned copy were drawn. Zero means no way to answer.
    edge = frame.crop((w - round(91 * scale), round(65 * scale), w, round(275 * scale)))
    spans = []
    for row in range(edge.height):
        colors = edge.crop((0, row, edge.width, row+1)).getcolors(edge.width)
        solid = sum(n for n, (r, g, b) in colors if (min(r, g, b) > 210 if dark else max(r, g, b) < 65))
        if solid >= 38 * scale:
            spans.append(row)
    if state == "scrolled":
        assert spans and spans[0] < 16 * scale, (name, spans)
    assert spans and 16 * scale <= spans[-1] - spans[0] <= 25 * scale, (name, spans)


for attempt in range(10):
    frame = ImageGrab.grab((x, y, x + w, y + h), xdisplay=os.environ["DISPLAY"]).convert("RGB")
    if folder := os.environ.get("ELSEWHERE_SCREENSHOTS"):
        Path(folder).mkdir(parents=True, exist_ok=True)
        frame.save(Path(folder) / f"{name}.png")
    try:
        inspect(frame)
        break
    except AssertionError:
        if attempt == 9:
            raise
        time.sleep(.12)
