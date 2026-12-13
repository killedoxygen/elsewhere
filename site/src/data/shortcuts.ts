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

export const send: readonly KeyCap[] = [mod, keys.enter];

export const shortcuts: readonly Shortcut[] = [
  { keys: send, action: 'Send the selection to the other pane' },
  { keys: [mod, key('K')], action: 'Open a host, recent folder or saved pair' },
  { keys: [keys.tab], action: 'Switch panes' },
  { keys: [mod, key('L')], action: 'Jump straight to a folder' },
  { keys: [keys.space], action: 'Preview text or an image' },
  { keys: [mod, key('E')], action: 'Edit a remote file in your own editor' },
  { keys: [mod, keys.shift, key('S')], action: 'Compare folders' },
  { keys: [mod, key('D')], action: 'Save the folder pair' },
  { keys: [mod, key('J')], action: 'Show transfers' },
];
