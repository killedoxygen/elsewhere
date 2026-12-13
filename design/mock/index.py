import json, os
S = os.path.dirname(os.path.abspath(__file__))
st = {b[0]: b for b in json.load(open(S + '/static-boards.json'))}
live = [('Main.dc.html', 'First launch on macOS: your folder, and a new one asking where to', 1240, 768), ('Three.dc.html', 'Five folders open on Linux: two in front, three behind, one receiving', 1240, 768), ('Shelf.dc.html', 'The shelf open on macOS: the places you keep, here and elsewhere', 1240, 768),
        ('Trust.dc.html', 'Meeting a host for the first time, on Windows', 1240, 768), ('Compare.dc.html', 'Comparing two folders, in the folders', 1240, 768), ('Light.dc.html', 'Five folders open, light', 1240, 768), ('Narrow.dc.html', 'A narrow window on Linux or Windows: one folder at a time, every tab in one row', 440, 720), ('NarrowMac.dc.html', 'A narrow window on macOS', 440, 720)]
titles = {'Views.dc.html': 'Views: list, icons, tree, columns', 'Rows.dc.html': 'Rows: every state', 'Menus.dc.html': 'Menus: seven scopes', 'Finding.dc.html': 'Path and finding', 'Preview.dc.html': 'Preview, info, both versions',
          'Prompts.dc.html': 'Prompts', 'States.dc.html': 'Folder states', 'Dragging.dc.html': 'Dragging', 'Transfers.dc.html': 'Transfers', 'Settings.dc.html': 'Settings and keys', 'Anatomy.dc.html': 'Anatomy: sizes and tones', 'Window.dc.html': 'The window: controls in the strip', 'Notes.dc.html': 'How it works, for review'}
rows = [live[:3], live[3:], ['Views.dc.html', 'Rows.dc.html', 'Menus.dc.html'], ['Finding.dc.html', 'Preview.dc.html', 'Prompts.dc.html'], ['States.dc.html', 'Dragging.dc.html', 'Transfers.dc.html'], ['Window.dc.html', 'Settings.dc.html', 'Anatomy.dc.html'], ['Notes.dc.html']]
boards, order, y = {}, [], 0
for r in rows:
    x, hmax = 0, 0
    for b in r:
        if isinstance(b, tuple): name, title, w, h = b; inter = True
        else:
            name = b; inter = False
            if name == 'Notes.dc.html': w, h = 1240, 680
            else: _, _, w, h = st[name]
            title = titles[name]
        boards[name] = {'x': x, 'y': y, 'w': w, 'h': h, 'title': title}
        if inter: boards[name]['is_interactive'] = True
        order.append(name); x += w + 80; hmax = max(hmax, h)
    y += hmax + 120
json.dump({'v': 3, 'createdOnFiles': {'v': 1, 'at': '2026-12-13T13:00:00Z'}, 'title': 'Elsewhere, the multiplexer', 'launch': {'view': 'canvas'}, 'pages': [], 'boards': boards, 'order': order, 'notes': {}, 'designSystems': []}, open(S + '/project/canvas.json', 'w'), indent=1)
print(len(order), 'boards')
