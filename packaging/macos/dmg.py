"""Finder layout, in points. dmgbuild combines the 1x and 2x backgrounds."""
from pathlib import Path

stage = Path(defines["stage"])
files = [str(stage / "Elsewhere.app")]
symlinks = {"Applications": "/Applications"}
# Finder includes its title bar in the frame. Leave 320 pt for the artwork.
window_rect = ((160, 160), (560, 320 + 32))
background = str(stage / "install.png")
icon_locations = {"Elsewhere.app": (135, 144), "Applications": (429, 144)}
icon_size = 100
text_size = 13
