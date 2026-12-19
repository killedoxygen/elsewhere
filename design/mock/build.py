# Builds the canvas artboards from one source: the same component, started in different scenes.
import os, re, shutil, sys

S = os.path.dirname(os.path.abspath(__file__))
MOCK_CSS = sys.argv[1]
BLOB = '/_blob/5f8fdddda4db30651b9b9587418abe06'

src = open(S + '/src/App.src.html').read()
pane = open(S + '/src/pane.tpl.html').read()
css = open(MOCK_CSS).read().rstrip() + '\n' + open(S + '/src/mux.css').read()

def expand(text):
    return re.sub(r'<!--PANE:([lr])-->', lambda m: pane.replace('X.', m.group(1) + '.').strip(), text)

BOARDS = [
    # file, title, scene, theme, w, h
    ('Main.dc.html', 'Elsewhere, first launch', 'start', 'dark', 1240, 768, 'mac'),
    ('Shelf.dc.html', 'Elsewhere, the shelf open', 'shelf', 'dark', 1240, 768, 'mac'),
    ('Three.dc.html', 'Elsewhere, five folders open and one receiving', 'three', 'dark', 1240, 768, 'linux'),
    ('Compare.dc.html', 'Elsewhere, comparing two folders', 'compare', 'dark', 1240, 768, 'windows'),
    ('Trust.dc.html', 'Elsewhere, meeting a host for the first time', 'trust', 'dark', 1240, 768, 'windows'),
    ('Light.dc.html', 'Elsewhere, light', 'three', 'light', 1240, 768, 'mac'),
    ('NarrowMac.dc.html', 'Elsewhere, a narrow window on macOS', 'narrow', 'dark', 440, 720, 'mac'),
    ('Narrow.dc.html', 'Elsewhere, a narrow window', 'narrow', 'dark', 440, 720, 'linux'),
]
os.makedirs(S + '/project', exist_ok=True)
os.makedirs(S + '/real', exist_ok=True)
shutil.copyfile(S + '/../../crates/kit/assets/icons.svg', S + '/real/elsewhere-glyphs.svg')
open(S + '/project/elsewhere.css', 'w').write(css)
open(S + '/real/elsewhere.css', 'w').write(css)
for name, title, scene, theme, w, h, osname in BOARDS:
    out = expand(src).replace('__TITLE__', title).replace('__SCENE__', scene).replace('__THEME__', theme).replace('__OS__', osname).replace('__W__', str(w)).replace('__H__', str(h))
    assert '<!--' not in out and '__' not in out.replace('__proto__', ''), name
    open(S + '/project/' + name, 'w').write(out)
    open(S + '/real/' + name, 'w').write(out.replace(BLOB, 'elsewhere-glyphs.svg'))
for extra in ['Notes.dc.html']:
    p = S + '/src/' + extra
    if os.path.exists(p):
        t = open(p).read()
        open(S + '/project/' + extra, 'w').write(t)
        open(S + '/real/' + extra, 'w').write(t.replace(BLOB, 'elsewhere-glyphs.svg'))
print('built', [b[0] for b in BOARDS])
