import type { KeyCap, Shortcut } from '@/lib/types';

const mod: KeyCap = { kind: 'mod' };
const key = (label: string): KeyCap => ({ kind: 'text', label });

export const keys = {
  mod,
  enter: { kind: 'glyph', glyph: 'enter', name: 'Enter' },
  shift: { kind: 'glyph', glyph: 'shift', name: 'Shift' },
  tab: { kind: 'glyph', glyph: 'tab', name: 'Tab' },
  space: { kind: 'glyph', glyph: 'space', name: 'Space' },
} as const satisfies Record<string, KeyCap>;

export const commands = {
  send: [mod, keys.enter],
  place: [mod, key('T')],
  compare: [mod, keys.shift, key('S')],
  edit: [mod, key('E')],
  transfers: [mod, key('J')],
} as const satisfies Record<string, readonly KeyCap[]>;

export const shortcuts: readonly Shortcut[] = [
  { keys: commands.send, action: 'Send the selection to another pane' },
  { keys: [mod, key('\\')], action: 'Split the pane to the right' },
  { keys: [keys.tab], action: 'Switch panes' },
  { keys: [mod, key('L')], action: 'Jump straight to a folder' },
  { keys: [keys.space], action: 'Preview text, images and PDFs' },
  { keys: commands.edit, action: 'Edit a file in your own editor' },
  { keys: commands.compare, action: 'Compare folders' },
  { keys: [mod, keys.shift, key('D')], action: 'Save the folder pair' },
  { keys: commands.transfers, action: 'Show transfers' },
];
