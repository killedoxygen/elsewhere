"""Finder layout, in points. dmgbuild combines the 1x and 2x backgrounds."""
from pathlib import Path

stage = Path(defines["stage"])
files = [str(stage / "Elsewhere.app")]
symlinks = {"Applications": "/Applications"}
window_rect = ((160, 160), (560, 320))
background = str(stage / "install.png")
icon_locations = {"Elsewhere.app": (133, 146), "Applications": (427, 146)}
icon_size = 100
text_size = 13
