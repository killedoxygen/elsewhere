# Static boards: every view a file explorer needs, drawn with the same parts as the prototype.
import os, json
S = os.path.dirname(os.path.abspath(__file__))
BLOB = '/_blob/5f8fdddda4db30651b9b9587418abe06'
BOARDS = []

def g(n, c=''): return f'<i class="g g-{n} {c}"></i>'
def f(n, c=''): return f'<i class="f f-{n} {c}"></i>'
def k(*keys): return ''.join(f'<span class="k">{x}</span>' for x in keys)
def tk(on=False): return f'<span class="tk{" on" if on else ""}">{g("check")}</span>'
def tb(t, c=''): return f'<span class="tb {c}">{t}</span>'
def btn(t, c=''): return f'<span class="btn {c}">{t}</span>'

def row(icon, name, size='', date='', cls='', note='', tail=None, style=''):
    tail = tail if tail is not None else f'<span class="sz">{size}</span><span class="dt">{date}</span>'
    n = f' <i>{note}</i>' if note else ''
    st = f' style="{style}"' if style else ''
    return f'<div class="row {cls}"{st}>{f(icon)}<span class="nm">{name}{n}</span>{tail}</div>'

ATLAS = [('folder', 'assets', '', 'Dec 3'), ('folder', 'design', '', 'Dec 1'), ('folder', 'docs', '', 'Dec 5'), ('folder', 'public', '', 'Dec 5'), ('folder', 'src', '', 'Today 11:20'), ('folder', 'tests', '', 'Dec 5'),
         ('sheet', 'analytics.csv', '190 KB', 'Dec 1'), ('code', 'app.ts', '24 KB', 'Dec 2'), ('pdf', 'brief.pdf', '457 KB', 'Dec 2'), ('image', 'cover.webp', '861 KB', 'Dec 4'), ('video', 'demo.mp4', '48 MB', 'Yesterday 18:40'),
         ('code', 'index.html', '1.7 KB', 'Dec 4'), ('audio', 'jingle.wav', '2.1 MB', 'Nov 28'), ('text', 'launch-notes.md', '2.7 KB', 'Dec 7'), ('archive', 'media.zip', '96 MB', 'Dec 8'), ('text', 'README.md', '943 B', 'Dec 7'), ('code', 'styles.css', '38 KB', 'Dec 5')]
STUDIO = [('folder', 'assets', '', 'Dec 2'), ('folder', 'config', '', 'Dec 4'), ('folder', 'public', '', 'Dec 8'), ('folder', 'releases', '', 'Dec 9'), ('folder', 'uploads', '', 'Dec 8'), ('text', 'access.log', '94 KB', 'Today 14:02'),
          ('code', 'app.js', '7.9 KB', 'Dec 1'), ('image', 'cover.webp', '612 KB', 'Nov 30'), ('image', 'favicon.svg', '30 KB', 'Dec 1'), ('code', 'index.html', '2.5 KB', 'Dec 9'), ('code', 'manifest.json', '83 KB', 'Dec 8')]
def rows(data, n=None, sel=(), marks=None):
    marks = marks or {}
    return ''.join(row(*r, cls=('sel ' if r[1] in sel else '') + marks.get(r[1], ('', ''))[0], note=marks.get(r[1], ('', ''))[1]) for r in data[:n])

def crumbs(parts):
    return ''.join(f'<span class="{"b" if i == len(parts) - 1 else "c"}{" first" if i == 0 else ""}">{p}</span>' for i, p in enumerate(parts))
def front(kind='here', host='', path=('~', 'Projects', 'Atlas'), nav=True, inner=None):
    gl = 'laptop' if kind == 'here' else 'host'
    navh = ''
    hb = f'<b>{host}</b>' if host else ''
    body = inner if inner is not None else f'{g(gl)}{hb}<span class="crumbs">{crumbs(path)}</span>'
    return f'<div class="tab front {kind}">{navh}{body}</div>'
def back(kind, name, meta='', cls='', pre=''):
    return f'<div class="tab back {kind} {cls}">{pre}<span class="lbl">{name}</span><span class="meta">{meta}</span></div>'
def strip(*tabs, tools=True, plus=True, pre='', post=''):
    t = f'<span class="ib">{g("more")}</span>' if tools else ''
    p = f'<span class="ib">{g("plus")}</span>' if plus else ''
    return f'<div class="tabs">{pre}<div class="tl">{"".join(tabs)}</div>{p}<span class="sp"></span>{t}{post}</div>'
def cols(tally='', sort='Name', live=False):
    return f'<div class="cols"><span class="n">{sort}{g("sortup")}<span class="tally {"live" if live else ""}">{tally}</span></span><span class="r">Size</span><span>Modified</span></div>'
def pane(side, strip_html, body, kind='here', act=True, cls=''):
    return f'<section class="pane {side} vis rim-{kind} {"loc" if kind == "here" else ""} {"act" if act else ""} {cls}">{strip_html}{body}</section>'
def lst(tally, body, live=False): return cols(tally, live=live) + f'<div class="rows">{body}</div>'
def win(w, h, inner, cls=''):
    return f'<div class="win el ember mux {cls}" style="width:{w}px;height:{h}px">{inner}</div>'
def fig(inner, head, text=''):
    return f'<div class="fig">{inner}<p class="cap"><b>{head}</b> {text}</p></div>'
def menu(items, w=232, style=''):
    out = []
    for it in items:
        if it is None: out.append('<div class="mgap"></div>'); continue
        if it[0] == 'cap': out.append(f'<div class="mcap">{it[1]}</div>'); continue
        if it[0] == 'head': out.append(f'<div class="mhead"><b>{it[1]}</b><span>{it[2]}</span></div>'); continue
        ic, label = it[0], it[1]; keys = it[2] if len(it) > 2 else (); cls = it[3] if len(it) > 3 else ''
        lead = tk(ic == 'on') if ic in ('on', 'off') else g(ic)
        kk = ''.join(f'<span class="k">{x}</span>' for x in keys)
        out.append(f'<div class="mi {cls}">{lead}<span class="lbl">{label}</span>{kk}</div>')
    return f'<div class="menu" style="width:{w}px;{style}">{"".join(out)}</div>'
def sheet(title, text='', body='', acts='', w=340, style=''):
    h = f'<h3>{title}</h3>' if title else ''
    p = f'<p>{text}</p>' if text else ''
    a = f'<div class="acts">{acts}</div>' if acts else ''
    return f'<div class="sheet" style="width:{w}px;{style}">{h}{p}{body}{a}</div>'
def field(inner, cls='focus'): return f'<div class="field {cls}">{inner}</div>'

def board(name, title, w, h, lead, sub, body):
    html = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Elsewhere, {title}</title>
<script src="./support.js"></script>
<link rel="stylesheet" href="./elsewhere.css">
</head>
<body>
<x-dc>
<helmet>
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@100..900&amp;display=swap" rel="stylesheet">
<style>
body{{margin:0}}
.el .g{{-webkit-mask:url({BLOB}) var(--p)/288px 120px no-repeat;mask:url({BLOB}) var(--p)/288px 120px no-repeat}}
.el .f{{background:url({BLOB}) var(--p)/288px 120px no-repeat}}
</style>
</helmet>
<div class="el sheetb ember mux" style="width: {w}px; height: {h}px">
<div class="lead">{lead} <span>{sub}</span></div>
{body}
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
renderVals() {{
return {{}};
}}
}}
</script>
</body>
</html>
'''
    assert '·' not in html, name
    open(f'{S}/project/{name}', 'w').write(html)
    open(f'{S}/real/{name}', 'w').write(html.replace(BLOB, 'elsewhere-glyphs.svg'))
    BOARDS.append((name, title, w, h))

HERE = front('here')
THERE = front('there', 'studio', ('~', 'sites', 'atlas'))

# ------------------------------------------------------------------ 1. views
def cell(icon, name, cls='', thumb=''):
    pic = f'<span class="thumb {thumb}"></span>' if thumb else f(icon, 'big')
    return f'<div class="cell {cls}"><span class="pic">{pic}</span><span class="nm">{name}</span></div>'
icons = ''.join(cell(i, n, 'sel' if n in ('brief.pdf', 'cover.webp') else '', 't1' if n == 'cover.webp' else '') for i, n, _, _ in ATLAS[:15])
def trow(depth, open_, icon, name, size='', date='', cls=''):
    tw = g('down' if open_ else 'right', 'tw') if icon == 'folder' else '<i class="tw"></i>'
    return f'<div class="row tree {cls}" style="--d:{depth}">{tw}{f(icon)}<span class="nm">{name}</span><span class="sz">{size}</span><span class="dt">{date}</span></div>'
tree = ''.join([trow(0, False, 'folder', 'assets', '', 'Dec 3'), trow(0, False, 'folder', 'design', '', 'Dec 1'), trow(0, True, 'folder', 'src', '', 'Today 11:20'),
                trow(1, True, 'folder', 'components', '', 'Today 11:20'), trow(2, False, 'code', 'Button.tsx', '2.1 KB', 'Today 11:20', 'sel'), trow(2, False, 'code', 'Table.tsx', '6.4 KB', 'Dec 8'),
                trow(1, False, 'folder', 'lib', '', 'Dec 6'), trow(1, False, 'code', 'main.ts', '3.3 KB', 'Dec 9'), trow(0, False, 'folder', 'tests', '', 'Dec 5'), trow(0, False, 'sheet', 'analytics.csv', '190 KB', 'Dec 1')])
def mrow(icon, name, cls=''):
    return f'<div class="row m {cls}">{f(icon)}<span class="nm">{name}</span>{g("right", "tw") if icon == "folder" else "<i></i>"}</div>'
miller = '<div class="miller">' + ''.join('<div class="mcol">' + c + '</div>' for c in [
    ''.join(mrow('folder', n, 'sel idle' if n == 'Atlas' else '') for n in ['Archive', 'Atlas', 'Clients', 'Playground', 'Site']),
    ''.join(mrow(i, n, 'sel idle' if n == 'src' else '') for i, n in [('folder', 'assets'), ('folder', 'design'), ('folder', 'docs'), ('folder', 'public'), ('folder', 'src'), ('folder', 'tests'), ('code', 'app.ts'), ('pdf', 'brief.pdf')]),
    ''.join(mrow(i, n, 'sel' if n == 'main.ts' else '') for i, n in [('folder', 'ui'), ('folder', 'lib'), ('code', 'main.ts'), ('code', 'routes.ts')]),
    f'<div class="peek">{f("code", "big")}<b>main.ts</b><span>TypeScript, 3.3 KB</span><span>Modified Dec 9 at 16:42</span></div>']) + '</div>'
W, H = 572, 326
board('Views.dc.html', 'four ways to see a folder', 1240, 880, 'Views', 'A folder can be a list, icons, a tree or columns. Each folder remembers its own, and the three dots change it.',
      '<div class="figs c2">' + ''.join([
          fig(win(W, H, pane('l', strip(HERE), lst('2 selected, 1.3 MB', rows(ATLAS, 10, ('brief.pdf', 'cover.webp'))))), 'List.', 'The default. Click a heading to sort by it and again to turn it round; drag a heading’s edge to resize the column. Folders stay first.'),
          fig(win(W, H, pane('l', strip(HERE), cols('2 selected, 1.3 MB') + f'<div class="grid">{icons}</div>')), 'Icons.', 'The same file objects, larger, with pictures shown as themselves. The heading row stays, because sorting still applies.'),
          fig(win(W, H, pane('l', strip(HERE), lst('1 selected, 2.1 KB', tree))), 'Tree.', 'A folder opens in place with <span class="k">→</span> and closes with <span class="k">←</span>. Selection can span depths, and sending keeps the structure.'),
          fig(win(W, H, pane('l', strip(front('here', '', ('~', 'Projects', 'Atlas', 'src'))), miller)), 'Columns.', 'Each folder you step into opens a column to the right and the last column says what the file is. The tab still shows the whole path.'),
      ]) + '</div>')

# ------------------------------------------------------------------ 2. rows
def sline(r, head, text, act=True, extra=''):
    return f'<div class="fig"><div class="win el ember mux" style="width:572px"><section class="pane vis loc {"act" if act else ""} {extra}"><div class="rows one">{r}</div></section></div><p class="cap"><b>{head}</b> {text}</p></div>'
ren = '<span class="field focus inl"><mark>launch-notes</mark><span class="caret"></span>.md</span>'
states = [
    sline(row('text', 'launch-notes.md', '2.7 KB', 'Dec 7', 'hov'), 'Under the pointer or the keyboard.', 'One fill for both; <span class="k">Ctrl</span><span class="k">↑</span><span class="k">↓</span> moves it without selecting.'),
    sline(row('text', 'launch-notes.md', '2.7 KB', 'Dec 7', 'sel'), 'Selected, in the folder you are in.', 'The only red in a resting window.'),
    sline(row('text', 'launch-notes.md', '2.7 KB', 'Dec 7', 'sel'), 'Selected, in the other folder.', 'It goes neutral so it is clear which side the arrow will send from.', act=False),
    sline(row('text', 'launch-notes.md', '', '', '', tail=f'<span class="dt span2">{ren}</span>').replace('<span class="nm">launch-notes.md</span>', '').replace('span2">', 'span2 nmf">'), 'Renaming.', 'In the row, with the name selected and the extension left alone. <span class="k">↵</span> keeps it, <span class="k">Esc</span> does not.'),
    sline(row('folder', '', '', '', '', tail=f'<span class="dt span2 nmf"><span class="field focus inl"><mark>untitled folder</mark><span class="caret"></span></span></span>').replace('<span class="nm"></span>', ''), 'A new folder.', 'It appears where it will sort, already being named.'),
    sline(row('text', 'launch-notes.md', '2.7 KB', 'Dec 7', 'cut'), 'Cut.', 'Dimmed until it is pasted somewhere or <span class="k">Esc</span> lets it go.'),
    sline(row('link', 'current', '', 'Dec 9', '', 'to releases/2026-12-09'), 'A link.', 'It says where it leads, in the quieter tone.'),
    sline(row('link', 'latest', '', 'Oct 2', 'failed', 'leads nowhere'), 'A link whose target is gone.', 'Still listed, so it can be removed.'),
    sline(row('file', '.env.production', '412 B', 'Dec 2', 'dim'), 'A hidden file.', 'Shown only when the folder menu says so, and a tone quieter.'),
    sline(row('folder', 'secrets', '', 'Nov 3', '', 'you can’t open this'), 'No permission.', 'The row says so before you try.'),
    sline(row('folder', 'uploads', '', 'Dec 8', 'drop', 'drop to copy 3 here'), 'A folder about to receive a drop.', 'It lights and says what would happen.'),
    sline(row('video', 'demo.mp4', '62%', 'Uploading', 'ghost run', style='--at:62%'), 'Arriving.', 'The row fills in; there is no bar and no track.'),
    sline(row('image', 'cover.webp', '', 'Waiting', 'ghost'), 'Waiting its turn.', 'Listed where it will land.'),
    sline(row('image', 'cover.webp', '', '', 'held', 'here Nov 30, arriving Dec 4', tail=f'<span class="ans">{tb("Skip", "plain")}{tb("Replace")}{tb("Keep both", "go")}</span>'), 'Already here.', 'It asks on its own row and nothing else waits for the answer.'),
    sline(row('archive', 'media.zip', '', '', 'held failed', 'stopped at 41%, studio is out of room', tail=f'<span class="ans">{tb("Remove", "plain")}{tb("Try again")}</span>'), 'Did not arrive.', 'A sentence that says why, and one way to try again.'),
    sline(row('pdf', 'brief.pdf', '457 KB', 'Just now', 'fresh'), 'Just arrived.', 'The date says so until you leave the folder.'),
    sline(row('code', 'index.html', '2.5 KB', 'Dec 9', '', 'open in your editor'), 'Being edited elsewhere.', '<span class="k">Ctrl</span><span class="k">E</span> opens a copy in your own editor and watches it.'),
    sline(row('code', 'index.html', '', '', 'held', 'saved in your editor at 14:06', tail=f'<span class="ans">{tb("Discard", "plain")}{tb("Upload changes", "go")}</span>'), 'Saved in your editor.', 'The row offers to send the change back.'),
    sline(row('code', 'index.html', '', '', 'held', 'changed on studio too', tail=f'<span class="ans">{tb("View both", "plain")}{tb("Keep theirs")}{tb("Keep mine", "go")}</span>'), 'Changed on both sides.', 'Nothing is overwritten until you choose.'),
    sline(row('image', 'cover.webp', '612 KB', 'Nov 30', 'twin', 'older here'), 'Has a twin across the seam.', 'Shown as soon as the file is selected over there.', act=False),
]
board('Rows.dc.html', 'every state of a row', 1240, 110 + -(-len(states) // 2) * 104 + 20, 'Rows', 'Twenty states, one row height. A row says what is true of the file in words, beside its name.',
      '<div class="figs c2">' + ''.join(states) + '</div>')

# ------------------------------------------------------------------ 3. menus
def col(lab, m): return f'<div class="mfig"><span class="lab">{lab}</span>{m}</div>'
menus = [
    col('On a file', menu([('send', 'Upload to studio', ('Ctrl', '↵'), 'send-it'), ('open', 'Open', ('↵',)), ('eye', 'Preview', ('Space',)), ('rename', 'Edit in Zed', ('Ctrl', 'E')), None,
                           ('rename', 'Rename…', ('F2',)), ('copy', 'Duplicate', ('Ctrl', 'D')), ('clipboard', 'Copy', ('Ctrl', 'C')), ('clipboard', 'Cut', ('Ctrl', 'X')), ('copy', 'Copy path', ('Ctrl', '⇧', 'C')), None,
                           ('sliders', 'Info and permissions', ('Ctrl', 'I')), ('trash', 'Move to Trash', ('Del',))], 252)),
    col('On a folder', menu([('send', 'Upload to studio', ('Ctrl', '↵'), 'send-it'), ('open', 'Open', ('↵',)), ('plus', 'Open behind', ('Ctrl', '↵',)), ('goto', 'Open across the seam', ()), None,
                             ('rename', 'Rename…', ('F2',)), ('bookmark', 'Keep on the shelf', ()), ('copy', 'Copy path', ('Ctrl', '⇧', 'C')), None,
                             ('sliders', 'Info and permissions', ('Ctrl', 'I')), ('trash', 'Delete…', ('Del',), 'bad')], 252)),
    col('On several', menu([('cap', '3 files, 1.4 MB'), ('send', 'Upload 3 to studio', ('Ctrl', '↵'), 'send-it'), ('rename', 'Rename 3…', ('F2',)), ('newfolder', 'New folder with 3', ()), ('clipboard', 'Copy', ('Ctrl', 'C')), ('clipboard', 'Cut', ('Ctrl', 'X')), None, ('trash', 'Move 3 to Trash', ('Del',))], 240)),
    col('The three dots, or empty space: this folder', menu([('newfolder', 'New folder…', ('Ctrl', '⇧', 'N')), ('plus', 'New file…', ('Ctrl', 'N')), ('clipboard', 'Paste 2 here', ('Ctrl', 'V')), ('refresh', 'Refresh', ('Ctrl', 'R')), None, ('left', 'Back', ('Alt', '←')), ('right', 'Forward', ('Alt', '→')), ('up', 'The folder above', ('Alt', '↑')), ('goto', 'Go to folder…', ('Ctrl', 'L')), None,
                                              ('cap', 'View'), ('on', 'List', ('Ctrl', '1')), ('off', 'Icons', ('Ctrl', '2')), ('off', 'Tree', ('Ctrl', '3')), ('off', 'Columns', ('Ctrl', '4')), None,
                                              ('cap', 'Show'), ('off', 'Hidden files', ('Ctrl', 'H')), ('on', 'Folders first', ()), ('off', 'Kind column', ()), ('off', 'Permissions column', ())], 248)),
    col('A heading: sort', menu([('on', 'Name', ()), ('off', 'Size', ()), ('off', 'Modified', ()), ('off', 'Kind', ()), None, ('on', 'A to Z', ()), ('off', 'Z to A', ())], 168)),
    col('A tab: this folder’s place', menu([('head', 'studio', 'deploy@studio.example.com'), ('goto', 'Move across the seam', ()), ('copy', 'Open again behind', ()), ('refresh', 'Reconnect', ()), ('eject', 'Disconnect', ()), None, ('close', 'Close', ('Ctrl', 'W')), ('close', 'Close the others', ())], 232)),
    col('The seam: both folders', menu([('cap', 'Atlas and atlas on studio'), ('swap', 'Compare', ('Ctrl', '⇧', 'S')), ('bookmark', 'Save as a pair…', ('Ctrl', 'D')), ('updown', 'Swap sides', ()), None, ('on', 'Browse together', ())], 232)),
]
board('Menus.dc.html', 'every menu and what it is allowed to change', 1920, 700, 'Menus', 'Seven menus, each with one scope. Anything that is on or off carries a tick box, and the action that sends is always first.',
      '<div class="mrow">' + ''.join(menus) + '</div>')

# ------------------------------------------------------------------ 4. path and finding
sib = menu([('cap', 'In ~/Projects'), ('off', 'Archive', ()), ('on', 'Atlas', ()), ('off', 'Clients', ()), ('off', 'Playground', ()), ('off', 'Site', ())], 180, 'position:absolute;left:96px;top:42px').replace('<span class="tk on">', '<span class="tk on">')
goto = front('here', inner=f'<span class="field focus tabf">{g("goto")}~/Projects/Atlas/s<span class="caret"></span></span>', nav=False)
gomenu = menu([('cap', 'Folders that start with s'), ('', 'src', ('↵',), 'hot'), ('', 'static', ()), ('', 'styles', ())], 220, 'position:absolute;left:8px;top:46px').replace('<i class="g g- "></i>', '<i class="f f-folder" style="filter:saturate(0) brightness(1.4) sepia(.32)"></i>')
filt = front('here', inner=f'<span class="field focus tabf">{g("search")}<span class="tok">Atlas</span>in<span class="caret"></span></span>', nav=False)
found = [('code', 'index.html', '1.7 KB', 'Dec 4', ''), ('code', 'index.ts', '412 B', 'Dec 9', 'in src'), ('code', 'index.test.ts', '2.0 KB', 'Dec 5', 'in tests'), ('text', 'index.md', '6.1 KB', 'Dec 5', 'in docs/guide'), ('image', 'index-card.png', '88 KB', 'Dec 1', 'in public/img')]
finder = front('here', inner=f'<span class="field focus tabf">{g("search")}<span class="tok">Atlas and below</span>index<span class="caret"></span></span>', nav=False)
hist = menu([('cap', 'Where this folder has been'), ('clock', '~/Projects', ()), ('clock', '~/Downloads', ()), ('clock', '~/Projects/Site/public', ()), ('clock', '~', ())], 232, 'position:absolute;left:4px;top:42px')
W, H = 572, 248
board('Finding.dc.html', 'the path, going somewhere, and finding', 1240, 1076, 'Path and finding', 'The tab is the address bar. It turns into a field when you want to type, and back when you are done.',
      '<div class="figs c2">' + ''.join([
          fig(win(W, H, pane('l', strip(HERE), lst('17 items', rows(ATLAS, 6))) + sib), 'Every part of the path is a door.', 'Click a part to go there. Hold it, or press <span class="k">Alt</span><span class="k">↓</span>, for the folders beside it.'),
          fig(win(W, H, pane('l', strip(HERE), lst('17 items', rows(ATLAS, 6))) + hist), 'Each folder remembers.', '<span class="k">Alt</span><span class="k">←</span> goes back and <span class="k">Alt</span><span class="k">→</span> forward. Hold the glyph on the tab for where this folder has been. A tab that comes forward is where you left it.'),
          fig(win(W, H, pane('l', strip(goto, tools=False), lst('17 items', rows(ATLAS, 6))) + gomenu), 'Go to a folder.', '<span class="k">Ctrl</span><span class="k">L</span> turns the tab into a field with the path in it. It completes as you type and takes a pasted path, <span class="k">~</span> and an address on another host.'),
          fig(win(W, H, pane('l', strip(filt, tools=False, post=f'<span class="ib">{g("close")}</span>'), lst('2 of 17', row('code', 'index.html', '1.7 KB', 'Dec 4') + row('audio', 'jingle.wav', '2.1 MB', 'Nov 28')))), 'Filter this folder.', 'Just start typing. The folder stays as a token in the field and the count reads against the whole folder.'),
          fig(win(W, H, pane('l', strip(finder, tools=False, post=f'<span class="ib">{g("close")}</span>'), lst('5 found in 4 folders, still looking', ''.join(row(i, n, s, d, note=nt) for i, n, s, d, nt in found), live=True))), 'Look below this folder.', '<span class="k">Tab</span> in the field widens the token to everything below. Results arrive as they are found and say which folder they are in.'),
          fig(win(W, H, pane('l', strip(HERE), lst('17 items', rows(ATLAS, 3) + row('sheet', 'analytics.csv', '190 KB', 'Dec 1', 'hov') + rows(ATLAS[7:], 2)) + '<span class="typed">an</span>')), 'Type to jump.', 'With nothing open, letters move to the first name that starts with them. A pause starts over.'),
      ]) + '</div>')

# ------------------------------------------------------------------ 5. preview and info
def kv(kk, v): return f'<div class="kv2"><span>{kk}</span><span>{v}</span></div>'
perm = '<div class="perm"><span></span><span>Read</span><span>Write</span><span>Run</span>' + ''.join(f'<span>{who}</span>{tk(a)}{tk(b)}{tk(c)}' for who, a, b, c in [('deploy', True, True, False), ('Group www', True, False, False), ('Everyone', True, False, False)]) + '</div>'
info = sheet('', '', f'<div class="ihead">{f("code", "big")}<span><b>index.html</b><i>HTML, 2.5 KB</i></span></div>' + kv('Where', 'studio, ~/sites/atlas') + kv('Modified', 'Dec 9 at 16:42') + kv('Created', 'Sep 3 at 10:05') + kv('Owner', 'deploy, group www') + '<div class="mcap">Who can do what <i>644</i></div>' + perm + kv('SHA-256', '9f2c41d0 … 7be1a3'), btn('Done'), 320)
pv_img = sheet('', '', f'<div class="pvh"><b>cover.webp</b><i>1600 by 900, 861 KB</i><span class="sp"></span>{tb("Upload", "go")}</div><div class="pv img"></div>', '', 420)
txt = ''.join(f'<span><i>{n}</i>{t}</span>' for n, t in enumerate(['# Launch notes', '', 'The site goes out on the 12th.', 'Two things are still open:', '', '- the cover image is too heavy', '- staging has last week’s build'], 1))
pv_txt = sheet('', '', f'<div class="pvh"><b>launch-notes.md</b><i>Markdown, 2.7 KB</i><span class="sp"></span>{tb("Edit in Zed")}</div><div class="pv txt">{txt}</div>', '', 380)
both = sheet('', '', f'<div class="pvh"><b>cover.webp</b><i>here and on studio</i></div><div class="two"><div><div class="pv img"></div><p><b>Here, newer</b> Dec 4, 861 KB</p></div><div><div class="pv img old"></div><p><b>On studio</b> Nov 30, 612 KB</p></div></div>', tb('Keep both', 'plain') + tb('Replace the one on studio', 'go'), 560)
board('Preview.dc.html', 'looking at a file without opening it', 1860, 540, 'Preview and info', 'Space shows a file, Ctrl I says everything about it, and a file with a twin across the seam can be seen beside it.',
      '<div class="figs free">' + ''.join([
          fig(pv_img, 'A picture.', '<span class="k">Space</span> opens it and closes it; arrows move to the next file without closing.'),
          fig(pv_txt, 'Text.', 'The first screen of it, read from elsewhere only when asked.'),
          fig(info, 'Info and permissions.', 'Permissions are tick boxes with the number beside them. Changing a folder asks whether to change what is inside.'),
          fig(both, 'Both versions.', '<span class="k">⇧</span><span class="k">Space</span> on a file that has a twin. Which is newer is said in words.'),
      ]) + '</div>')

# ------------------------------------------------------------------ 6. prompts
prompts = [
    fig(sheet('Delete 3 files from studio? <span>They are removed from the server at once. This can’t be undone.</span>', '', '', btn('Cancel', 'quiet') + btn('Delete 3', 'bad')), 'Deleting elsewhere asks.', 'It names how many and from where. The button repeats the count.'),
    fig(f'<div class="toast">{g("trash", "plainc")}3 files moved to Trash{tb("Undo")}<span class="ib">{g("close")}</span></div>', 'Deleting here does not.', 'It goes to the Trash and offers to undo for a few seconds.'),
    fig(sheet('New folder <span>in ~/sites/atlas on studio</span>', '', field('<mark>untitled folder</mark><span class="caret"></span>', 'focus plain'), btn('Cancel', 'quiet') + btn('Create')), 'Naming.', 'Used only when the row itself is not in view. Otherwise naming happens in the row.'),
    fig(sheet('Rename 3 files <span>Change part of each name.</span>', '', '<div class="kv"><span>Find</span>' + field('launch-<span class="caret"></span>', 'focus plain') + '</div><div class="kv"><span>Replace</span>' + field('2026-12-', 'plain') + '</div><div class="prev"><span>launch-notes.md</span><span>2026-12-notes.md</span><span>launch-plan.md</span><span>2026-12-plan.md</span><span>launch-copy.md</span><span>2026-12-copy.md</span></div>', btn('Cancel', 'quiet') + btn('Rename 3')), 'Renaming several.', 'What each name becomes is shown before anything changes.'),
    fig(sheet('Change everything inside uploads too? <span>214 files and 9 folders would also become readable by everyone.</span>', '', '', btn('Cancel', 'quiet') + btn('Only this folder', 'quiet') + btn('Change all')), 'Permissions on a folder.', 'It counts what would be touched.'),
    fig(sheet('Close studio while 2 files are crossing? <span>demo.mp4 is at 62%. It will carry on from there next time.</span>', '', '', btn('Keep it open', 'quiet') + btn('Close')), 'Closing a folder that is busy.', 'The same sentence serves quitting the app.'),
    fig(f'<div class="toast">{g("warning")}studio stopped answering{tb("Reconnect")}<span class="ib">{g("close")}</span></div>', 'Something went wrong.', 'A sentence, and one way to try again.'),
    fig(sheet('Paste 2 files here? <span>cover.webp is already in this folder.</span>', '', '', btn('Cancel', 'quiet') + btn('Keep both', 'quiet') + btn('Replace')), 'Pasting onto a twin.', 'Sending asks on the row; pasting in the same place asks once.'),
]
board('Prompts.dc.html', 'the few times the app stops to ask', 1240, 790, 'Prompts', 'A prompt says the thing, then qualifies it in a quieter tone, and its button repeats the verb.',
      '<div class="figs c3 top">' + ''.join(prompts) + '</div>')

# ------------------------------------------------------------------ 7. folder states
def say(head, text, act=''):
    a = f'<span class="acts">{act}</span>' if act else ''
    return f'<div class="say"><p><b>{head}</b> {text}</p>{a}</div>'
W, H = 372, 220
fs = [
    fig(win(W, H, pane('l', strip(THERE, plus=False), cols('reading') + say('Reading atlas on studio.', 'The first names show as soon as they arrive.'), 'there')), 'Arriving.', 'A folder never shows a spinner alone. Names appear as they are read.'),
    fig(win(W, H, pane('l', strip(front('there', 'studio', ('~', 'sites', 'atlas', 'uploads')), plus=False), cols('0 items') + say('Nothing is in uploads yet.', 'Drop files here, or select some across the seam and press the arrow.'), 'there')), 'Empty.', 'It says how to change that.'),
    fig(win(W, H, pane('l', strip(filt, tools=False, plus=False, post=f'<span class="ib">{g("close")}</span>').replace('>in<', '>zz<'), cols('0 of 17') + say('Nothing in Atlas has “zz” in its name.', '', tb('Look below Atlas')))), 'No match.', 'It offers the wider search.'),
    fig(win(W, H, pane('l', strip(front('there', 'studio', ('var', 'log', 'private')), plus=False), cols('') + say('studio won’t let deploy read this folder.', 'It belongs to root and is closed to everyone else.', tb('Go back')), 'there')), 'Not allowed.', 'Who, what, and the one way out.'),
    fig(win(W, H, pane('l', strip(THERE, plus=False), cols('13 items, as of 14:02') + f'<div class="rows stale">{rows(STUDIO, 3)}</div>' + say('studio stopped answering.', 'What was crossing will carry on when it is back.', tb('Reconnect')), 'there')), 'Connection lost.', 'The last listing stays, dimmed, with when it was read.'),
    fig(win(W, H, pane('l', strip(front('there', 'archive', ('~', 'logs')), plus=False), lst('25,000 items, 3.1 GB', rows([('text', f'access-12-{d:02d}.log', '118 MB', f'Dec {d}') for d in range(9, 4, -1)]), ), 'there')), 'Very large.', 'Listed at once and scrolled without waiting. The count is exact.'),
]
board('States.dc.html', 'what a folder says when it has no files to show', 1240, 720, 'Folder states', 'When there is nothing to list, the folder says why in a sentence and offers one thing to do.',
      '<div class="figs c3">' + ''.join(fs) + '</div>')

# ------------------------------------------------------------------ 8. drag and drop
badge = '<span class="drag"><i class="f f-pdf"></i><i class="f f-image"></i><b>3 files</b></span>'
W, H = 892, 248
two = lambda left, right, extra='': win(W, H, left + right + f'<span class="send armed">{g("send")}</span>' + extra)
PL = lambda body, tally='3 selected, 1.4 MB': pane('l', strip(front('here', '', ('Atlas',), nav=False), tools=False), lst(tally, body))
PR = lambda body, tally, cls='', tabs=None: pane('r', tabs or strip(front('there', 'studio', ('atlas',), nav=False), tools=False), lst(tally, body, live=True), 'there', act=False, cls=cls)
lrows = rows(ATLAS[6:], 6, ('brief.pdf', 'cover.webp', 'app.ts'))
dd = [
    fig(two(PL(lrows), PR(rows(STUDIO[4:], 6, marks={'cover.webp': ('twin', 'older here')}), 'drop to upload 3, 1 is already here', 'dropping'), badge.replace('class="drag"', 'class="drag" style="left:500px;top:128px"')), 'Across the seam.', 'The whole far folder is the target. Its header says what dropping would do, exactly as it does for the arrow.'),
    fig(two(PL(lrows), PR(rows(STUDIO[:4]) + row('folder', 'uploads', '', 'Dec 8', 'drop', 'drop to upload 3 here') + rows(STUDIO[5:], 2), '13 items'), badge.replace('class="drag"', 'class="drag" style="left:560px;top:176px"')), 'Onto a folder.', 'Only that row lights. Hold there and the folder opens so you can go deeper.'),
    fig(two(PL(lrows), PR(rows(STUDIO[4:], 6), '13 items', tabs=strip(front('there', 'studio', ('atlas',), nav=False), back('there', 'staging', 'drop 3 here', 'lit'), back('there', 'archive'), tools=False)), badge.replace('class="drag"', 'class="drag" style="left:650px;top:30px"')), 'Onto a tab.', 'A folder behind takes the drop without coming forward. Hold there and it does.'),
    fig(win(W, H, pane('l', strip(HERE, tools=False), lst('17 items', rows(ATLAS[6:], 6)), cls='dropping') + '<span class="drag os" style="left:330px;top:120px"><i class="f f-image"></i><b>2 files from the desktop</b></span>'), 'From outside the app.', 'Any folder takes files dragged in from the system, and files can be dragged out the same way.'),
]
board('Dragging.dc.html', 'dragging files', 1880, 760, 'Dragging', 'A drag says where it would land before you let go. Within one place it moves; between places it copies; a held key swaps the two.',
      '<div class="figs c2w">' + ''.join(dd) + '</div>')

# ------------------------------------------------------------------ 9. transfers
def q(icon, name, st, cls='', at=0, extra=''):
    return f'<div class="q {cls}" style="--at:{at}%">{f(icon)}<span class="lbl">{name}</span>{extra}<span class="st {"live" if "run" in cls else ""}">{st}</span></div>'
qfull = '<div class="menu qstat" style="width:340px">' + ''.join([
    '<div class="sec">To staging <span class="act">11 MB/s, about 20 seconds</span></div>', q('video', 'demo.mp4', '62%', 'run', 62), q('code', 'styles.css', 'Waiting', 'wait'),
    '<div class="sec">To studio</div>', q('image', 'cover.webp', '', 'wait', 0, tb('Answer')), q('archive', 'media.zip', '', 'wait', 0, tb('Try again')), '<p class="qwhy">media.zip stopped at 41%. studio is out of room.</p>',
    '<div class="sec">Arrived today <span class="act">Clear</span></div>', q('pdf', 'brief.pdf', 'studio, 457 KB'), q('sheet', 'analytics.csv', 'staging, 190 KB'), q('folder', 'docs', 'archive, 212 files'),
    f'<div class="mgap"></div><div class="mi">{g("clock")}<span class="lbl">Pause everything</span>{k("Ctrl", ".")}</div>']) + '</div>'
qpaused = '<div class="menu qstat" style="width:340px">' + ''.join(['<div class="sec">To staging <span class="act">Paused</span></div>', q('video', 'demo.mp4', '62%', 'wait'), q('code', 'styles.css', 'Waiting', 'wait'), f'<div class="mgap"></div><div class="mi">{g("send")}<span class="lbl">Carry on</span>{k("Ctrl", ".")}</div>']) + '</div>'
qnone = '<div class="menu qstat" style="width:340px"><p class="qnote">Nothing is crossing. A file on its way shows on its own row, in the folder it is headed for.</p></div>'
board('Transfers.dc.html', 'everything that is crossing, in one list', 1720, 560, 'Transfers', 'You rarely need this list, because a file in flight shows where it lands. It is one key away, grouped by where things are going.',
      '<div class="figs free">' + ''.join([
          fig(qfull, 'Busy.', 'Grouped by destination. A file that is asking or failed says so here too, and <b>Answer</b> takes you to its row.'),
          fig(qpaused, 'Paused.', 'One key pauses everything and the same key carries on.'),
          fig(qnone, 'Quiet.', 'It says where to look instead.'),
          fig(win(480, 46, pane('r', strip(front('there', 'studio', ('atlas',), nav=False), back('there', 'staging', '62%', 'run'), back('there', 'archive', 'Asking'), tools=False, post=f'<span class="ib qb">{g("transfers")}<span class="n">4</span></span>'), '', 'there'), 'bare'), 'Where it shows without being opened.', 'A receiving folder shows how far along it is on its tab, a folder that is asking says so, and the count sits by the button.'),
      ]) + '</div>')

# ------------------------------------------------------------------ 10. settings and keys
settings = sheet('Settings', '', ''.join([
    '<div class="mcap">Looks</div><div class="pills"><span class="on">System</span><span>Light</span><span>Dark</span></div>',
    '<div class="mcap">Folders</div>', f'<div class="mi">{tk(True)}<span class="lbl">Folders first</span></div>', f'<div class="mi">{tk(False)}<span class="lbl">Show hidden files in new folders</span></div>', f'<div class="mi">{tk(True)}<span class="lbl">Open where I left off</span></div>',
    '<div class="mcap">Sending</div>', f'<div class="mi">{tk(True)}<span class="lbl">Check each file after it arrives</span></div>', f'<div class="mi">{tk(False)}<span class="lbl">Keep the dates files had</span></div>', f'<div class="mi">{g("updown")}<span class="lbl">At most 4 at once</span></div>',
    '<div class="mcap">Elsewhere</div>', f'<div class="mi">{g("rename")}<span class="lbl">Text editor</span><span class="hint">Zed</span></div>', f'<div class="mi">{g("refresh")}<span class="lbl">Read SSH config again</span></div>', f'<div class="mi">{g("open")}<span class="lbl">Bring sites from FileZilla or Cyberduck…</span></div>', f'<div class="mi">{g("trash")}<span class="lbl">Forget recent places</span></div>']), '', 340)
def keyl(title, items): return f'<div class="keys"><div class="mcap">{title}</div>' + ''.join(f'<div class="kl"><span class="kk">{k(*ks)}</span><span>{t}</span></div>' for ks, t in items) + '</div>'
keys = '<div class="sheet keysheet" style="width:900px"><h3>Keys <span>Everything can be done without the pointer.</span></h3><div class="kcols">' + ''.join([
    keyl('Moving around', [(('↑', '↓'), 'Select next or previous'), (('⇧', '↑'), 'Extend the selection'), (('Ctrl', 'A'), 'Select everything'), (('↵',), 'Open'), (('Alt', '↑'), 'The folder above'), (('Alt', '←'), 'Back'), (('Tab',), 'Cross the seam'), (('Ctrl', 'L'), 'Go to a folder'), (('a–z',), 'Jump to a name')]),
    keyl('Folders', [(('1',), 'to 9 bring a folder forward'), (('Ctrl', 'T'), 'New folder behind'), (('Ctrl', 'K'), 'New folder across the seam'), (('Ctrl', 'W'), 'Close this folder'), (('Ctrl', 'B'), 'The shelf'), (('Ctrl', '1'), 'to 4 change the view'), (('Ctrl', 'H'), 'Hidden files'), (('Ctrl', 'R'), 'Refresh')]),
    keyl('Files', [(('Ctrl', '↵'), 'Send across the seam'), (('Space',), 'Preview'), (('⇧', 'Space'), 'Both versions'), (('Ctrl', 'E'), 'Edit in your editor'), (('F2',), 'Rename'), (('Ctrl', 'C'), 'Copy, X cut, V paste'), (('Del',), 'Delete'), (('Ctrl', 'I'), 'Info and permissions'), (('Ctrl', '⇧', 'S'), 'Compare'), (('Ctrl', 'J'), 'Transfers')])]) + '</div></div>'
board('Settings.dc.html', 'settings and keys', 1400, 720, 'Settings and keys', 'One sheet for settings, reached from the shelf or Ctrl comma, and one for the keys, reached with a question mark.',
      '<div class="figs free">' + fig(settings, 'Settings.', 'Plain words, tick boxes for anything on or off, and nothing that is also somewhere else.') + fig(keys, 'Keys.', 'Grouped by what you are doing.') + '</div>')

# ------------------------------------------------------------------ 11. anatomy
def pin(n, x, y): return f'<span class="pin" style="left:{x}px;top:{y}px">{n}</span>'
an = win(700, 330, pane('l', strip(HERE, back('here', 'Downloads'), tools=True), lst('2 selected, 1.3 MB', rows(ATLAS[4:], 8, ('brief.pdf', 'cover.webp')))) + ''.join([pin(1, 430, 4), pin(2, 118, 1), pin(3, 226, 2), pin(4, 606, 2), pin(5, 380, 38), pin(6, 190, 50), pin(7, 250, 104), pin(8, 596, 104), pin(9, 670, 104), pin(10, 250, 190)]))
spec = [('Rail', '44 high, in the darkest tone. Toolbar and title bar in one. Everything on it is centred 23 from its top.'), ('Front tab', '37 high, corner 9, shoulder 27 wide, 10 before its glyph and 6 after its text. Bone here, red elsewhere.'),
        ('Back tab', '31 high, corner 8, 12 each side of its name, 2 apart. The first one tucks 17 under the shoulder and takes 4 more on its left to stay centred.'), ('Buttons', '28 square around a 20 glyph, corner 7. Never closer than 24 to the seam.'), ('Rim', '2 high, the colour of the front tab, the full width of the folder.'),
        ('Headings', '26 high, 11.5 type, one hairline under it. The count sits at the right of Name.'), ('Row', '28 high, 6 from each edge, corner 7. Icon column 24, gap 8.'), ('Size', '64 wide, right aligned, tabular figures, 12 type.'),
        ('Modified', '96 wide. Hidden first when the folder is narrow, then Size.'), ('Selection', 'Adjacent selected rows join into one shape. Red tint in the folder you are in, neutral in the other.')]
tokens = '<div class="swatches">' + ''.join(f'<span><i style="background:{c}"></i>{n}<em>{c}</em></span>' for n, c in [('Behind', '#0B0A0B'), ('Folder', '#181617'), ('Raised', '#221F20'), ('Line', '#242122'), ('Here', '#EFEDE8'), ('Elsewhere', '#F0364A'), ('Chosen', '#352527'), ('Ink', '#EDEDEF')]) + '</div>'
board('Anatomy.dc.html', 'sizes and tones, for building it', 1240, 560, 'Anatomy', 'Every size in a folder, numbered, for whoever builds the package.',
      '<div class="anat"><div>' + an + tokens + '</div><div class="nlist one">' + ''.join(f'<div class="nrow"><span>{i}</span><span><b>{h}.</b> {t}</span></div>' for i, (h, t) in enumerate(spec, 1)) + '</div></div>')

# ------------------------------------------------------------------ 12. the window
LIGHTS = '<span class="lights"><i></i><i></i><i></i></span>'
TOGGLE = f'<span class="ib">{g("sidebar")}</span>'
def wctl(hot=''): return f'<span class="wctl"><span class="wb min {"hot" if hot == "min" else ""}"><i></i></span><span class="wb max {"hot" if hot == "max" else ""}"><i></i></span><span class="wb x {"hot" if hot == "x" else ""}">{g("close")}</span></span>'
QB = f'<span class="ib qb">{g("transfers")}<span class="n">2</span></span>'
shelfmini = f'<div class="shelf"><div class="stop">{LIGHTS}{TOGGLE}</div><div class="sec">Here</div><span class="it">{g("home")}<span class="lbl">Home</span></span><span class="it open cur">{g("laptop")}<span class="lbl">Atlas</span></span></div>'
W, H = 572, 150
wb = [
    fig(win(W, H, pane('l', strip(HERE, back('here', 'Downloads'), pre=LIGHTS + TOGGLE), lst('17 items', rows(ATLAS, 2)))), 'macOS.', 'The three lights sit at the left end of the strip, at their usual size and spacing, then the shelf button, then the tabs.'),
    fig(win(W, H, shelfmini + pane('l', strip(HERE, back('here', 'Downloads')), lst('17 items', rows(ATLAS, 2)))), 'macOS, shelf open.', 'The lights move onto the shelf with its button, and the folder’s tab goes back to the corner.'),
    fig(win(W, H, pane('r', strip(THERE, back('there', 'staging'), post=QB + wctl()), lst('13 items', rows(STUDIO, 2)), 'there')), 'Linux and Windows.', 'Three buttons drawn in the app’s own line, at the right end of the strip: minimise, maximise, close.'),
    fig(win(W, H, pane('r', strip(THERE, back('there', 'staging'), post=QB + wctl('x')), lst('13 items', rows(STUDIO, 2)), 'there')), 'Under the pointer.', 'Minimise and maximise take the quiet fill every button takes. Close takes the red, the one place it means stop.'),
]
board('Window.dc.html', 'the strip is the title bar', 1240, 570, 'The window', 'There is no title bar above the strip. The strip is the title bar: any empty part of it drags the window and a double click zooms it.',
      '<div class="figs c2">' + ''.join(wb) + '</div>')

json.dump(BOARDS, open(f'{S}/static-boards.json', 'w'))
print('static', [b[0] for b in BOARDS])
