"""Check geometry and contrast landmarks without comparing antialiased glyph pixels."""
import os
from pathlib import Path
import subprocess
import sys
import time
from PIL import Image, ImageChops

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
    if state == "sidebar-search":
        def red(x, y):
            return frame.getpixel((round(x * scale), round(y * scale)))[0]

        # A six-point gutter on both sides of the active file pane.
        for edge, inside in ((210, 216), (721, 716)):
            assert red(inside, 80) - red(edge, 80) > 18, (name, edge)
        # The first character of "home" starts at the same x as place names.
        text = frame.crop(tuple(round(v * scale) for v in (39, 48, 82, 64)))
        first = next((x for x in range(text.width)
                      if any(text.getpixel((x, y))[0] > 120 for y in range(text.height))), None)
        assert first is not None and 4 <= first / scale <= 8, (name, first)
        return
    if state == "toolbar-hint":
        # A 28-point hint sits six points below More, centred at x=598.
        for x in (560, 636):
            for y in (42, 62):
                sample = frame.getpixel((round(x * scale), round(y * scale)))
                assert sample == (39, 36, 37), (name, x, y, sample)
        return
    if state in ("columns", "delayed", "canceled", "batch-ready"):
        def ink(offset, x1, y1, x2, y2):
            box = (offset + x1, y1, offset + x2, y2)
            area = frame.crop(tuple(round(v * scale) for v in box))
            return sum(n for n, rgb in area.getcolors(area.width * area.height)
                       if min(rgb) > 102) / scale ** 2

        if state == "batch-ready":
            # Wait for both filenames in each pane before selecting the batch.
            for offset in (0, int(width) // 2):
                for y in (80, 108):
                    assert ink(offset, 40, y - 8, 100, y + 8) > 40, (name, offset, y)
            return
        # Two narrow panes on the right. The first can fit a background
        # folder and its own close button before the New tab label.
        assert ink(600, 108, 9, 124, 26) > 10, name
        for offset, title, close in ((600, 138, 208), (920, 76, 186)):
            assert ink(offset, title, 8, title + 55, 28) > 95, (name, offset)
            assert ink(offset, close - 8, 9, close + 8, 26) > 10, (name, offset)
            # New tab sits immediately after the final close button.
            assert ink(offset, close + 18, 6, close + 38, 29) > 12, (name, offset)
            assert ink(offset, 14, 53, 35, 75) > 15, (name, offset)
        # A slow server takes only the field. Escape restores the original
        # partial query, without expanding it to the matched destination.
        if state == "delayed":
            assert ink(920, 75, 54, 130, 75) > 45, name
            assert ink(920, 246, 54, 296, 75) > 95, name
        elif state == "canceled":
            assert ink(920, 42, 54, 61, 75) > 12 and ink(920, 75, 54, 130, 75) == 0, name
        return
    if state in ("picker", "split", "embedded"):
        top = 0 if state == "picker" else h // 2
        pane = frame.crop((w // 2, top, w, h))

        def part(x1, y1, x2, y2):
            return pane.crop(tuple(round(v * scale) for v in (x1, y1, x2, y2)))

        # In a draft, folder commands dim in their usual positions.
        # New tab and More remain available throughout.
        add = 400 if state == "picker" else 238
        for center in (22, 48, add, 570, 598):
            slot = part(center - 11, 6, center + 11, 30)
            high = slot.getextrema()[0][1]
            if center in (add, 598):
                assert high > 120, (name, center, high)
            elif state != "embedded":
                assert 55 < high < 120, (name, center, high)
        # Both the draft and the opened folder have one coral tab mark.
        rail = part(0, 0, 400, 36)
        colors = rail.getcolors(rail.width * rail.height)
        red = sum(n for n, (r, g, b) in colors if r > 210 and g < 130)
        assert 130 * scale ** 2 < red < 500 * scale ** 2, (name, red)
        text = part(12, 7, 260, 30)
        ink = sum(n for n, rgb in text.getcolors(text.width * text.height) if min(rgb) > 102)
        assert ink > 55 * scale ** 2, (name, ink)
        if state != "embedded":
            # Focus brightens the neutral search glyph. Only the tab is coral.
            y, height = (48, 32) if state == "picker" else (38, 28)
            mark = part(14, y, 35, y + height)
            colors = mark.getcolors(mark.width * mark.height)
            assert any(min(rgb) > 185 for _, rgb in colors), name
            assert all(max(rgb) - min(rgb) < 16 for _, rgb in colors), name
            # Sample the fill beyond the folder/server hint, the rounded end
            # and the space past the width cap.
            clear = part(270, y, 350, y + height)
            assert max(high for _, high in clear.getextrema()) < 95, name
            low, high = part(270, y + 13, 280, y + 15).getextrema()[0]
            assert 32 <= low <= high <= 41, (name, low, high)
            assert part(526, y + 10, 540, y + 17).getextrema()[0][1] < 30, name
            assert part(10, y + 2, 11, y + 3).getextrema()[0][1] < 30, name
            assert part(10, y + 13, 11, y + 15).getextrema()[0][0] > 35, name
        return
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
    if state in ("last-row", "corner-hover"):
        # Hovering Settings leaves the selected row visible beside it.
        for bottom in (4, 12):
            selected = frame.getpixel((round(120 * scale), h - round(bottom * scale)))
            assert selected[0] - selected[1] > 9, (name, bottom, selected)
    if state in ("idle", "last-row", "corner-hover", "settings-no-sidebar", "settings-error"):
        # A muted surround and a raised center share a normal toolbar
        # button's footprint. Check either side away from the glyph.
        def tone(x):
            return frame.getpixel((round(x * scale), round(477 * scale)))[0]

        for edge, inside in ((11, 15), (36, 32)):
            contrast = (tone(edge) - tone(inside)) * (1 if dark else -1)
            assert 14 < contrast < 80, (name, edge, contrast)
        face = frame.crop(tuple(round(v * scale) for v in (16, 470, 32, 484)))
        colors = face.getcolors(face.width * face.height)
        glyph = sum(n for n, rgb in colors if (min(rgb) > 120 if dark else max(rgb) < 150))
        assert 10 * scale ** 2 < glyph < 85 * scale ** 2, (name, glyph)
        if state in ("last-row", "corner-hover"):
            return
    if state in ("settings", "settings-no-sidebar", "settings-error"):
        def pixel(x, y):
            return frame.getpixel((round(x * scale), round(y * scale)))

        # Opening the page from the corner keeps the shelf closed at every width.
        surface = (24, 22, 23) if dark else (255, 255, 255)
        shelf = (11, 10, 11) if dark else (229, 225, 222)
        assert pixel(int(width) - 8, 52) == surface, name
        docked = state == "settings"
        assert pixel(5, 151) == (shelf if docked else surface), name
        if state != "settings-error":
            # The three two-pane theme previews have their own remote mark.
            region = frame.crop((0, round(110 * scale), w, round(211 * scale)))
            colors = region.getcolors(region.width * region.height)
            coral = sum(n for n, (r, g, b) in colors if r > 210 and g < 95 and b < 105)
            assert coral >= 36 * scale ** 2, (name, coral)
            if int(width) >= 1240:
                # Exclude sidebar and window buttons from the page bounds.
                def edges(top, bottom):
                    region = (208, top, int(width) - 120, bottom)
                    area = frame.crop(tuple(round(v * scale) for v in region))
                    box = ImageChops.difference(area, Image.new("RGB", area.size, surface)).getbbox()
                    assert box, name
                    return 208 + box[0] / scale, 208 + box[2] / scale

                left, right = edges(114, 267)
                back, shortcuts = edges(7, 31)
                title, search = edges(52, 94)
                assert abs(shortcuts - right) <= 2, name
                if docked:
                    assert abs(back - left) <= 2, name
                else:
                    # The floating arrow is the only Back control.
                    assert back > (left + right) / 2, name
                assert abs(title - left) <= 2 and abs(search - right) <= 2, name
                assert abs(edges(144, 196)[0] - left) <= 2, name
                if int(width) == 1920:
                    # The column stays put when the sidebar fits inside its margin.
                    assert abs(left + right - int(width)) <= 2, (name, left, right)
                    assert 790 <= right - left <= 802, (name, left, right)
                elif docked:
                    assert abs((left - 208) - (int(width) - right)) <= 2, name
        else:
            region = frame.crop((round(15 * scale), round(204 * scale), w, h))
            colors = region.getcolors(region.width * region.height)
            warning = sum(n for n, (r, g, b) in colors if r > 175 and r - g > 80)
            assert warning > 380 * scale ** 2, (name, warning)
        return
    if state == "dragging":
        # A grab far from the source icon still puts the drop action next to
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
        # Both location marks stay the same size and sit on a common
        # baseline, even when the name is long or the focus changes.
        for x, local in [(104, True), (w / (2 * scale) + 70, False)]:
            region = frame.crop(tuple(round(v * scale) for v in (x - 3, 0, x + 26, 36)))
            def mark(rgb):
                return min(rgb) > 210 if local else rgb[0] > 210 and rgb[1] < 130
            points = [(a, b) for a in range(region.width) for b in range(region.height)
                      if mark(region.getpixel((a, b)))]
            assert points, (name, local)
            xs, ys = zip(*points)
            assert 20 <= (max(xs) - min(xs) + 1) / scale <= 25, (name, local, min(xs), max(xs))
            assert abs((max(ys) + min(ys) + 1) / (2 * scale) - 18) <= 1.5, (name, local)
        # New tab follows the tab strip. Folder commands stay at the right.
        def rail_ink(start, end):
            crop = frame.crop(tuple(round(v * scale) for v in (start, 4, end, 32)))
            return sum(n for n, rgb in crop.getcolors(crop.width * crop.height)
                       if max(rgb) > 102)

        for add, right in ((272, 620), (858, 1240)):
            assert rail_ink(add - 12, add + 12) > 12 * scale ** 2, name
            assert rail_ink(right - 148, right - 64) == 0, name
            assert rail_ink(right - 64, right - 36) > 12 * scale ** 2, name
            assert rail_ink(right - 36, right - 8) > 4 * scale ** 2, name
        # There must be no solid band of local or remote colour underneath.
        y = round(35 * scale)
        assert all(max(frame.getpixel((x, y))) < 70 for x in range(0, w, 4)), name
        return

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
    if state == "bulk-review":
        # The primary Keep both button appears only once both conflicts
        # are ready. Wait for its fill above and below the click at y=88.
        bands = button_bands(edge)
        assert bands and bands[0] < 9 * scale and bands[-1] > 17 * scale, (name, bands)
        return
    # A decision must never insert a row in the folder. The single Review
    # button stays in the bottom notice through filtering and scrolling.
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
