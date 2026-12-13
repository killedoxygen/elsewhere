/**
 * Line glyphs on a 20 by 20 grid, drawn to match the app's own sheet
 * (stroke 1.5, round caps and joins, a soft second tone).
 * Each value is the inner markup of an <svg viewBox="0 0 20 20">.
 */
export const glyphs = {
  apple:
    '<path d="M16.25 7c-.75-1-1.75-1.5-3.25-1.5-1.2 0-2.1.75-3 .75s-1.8-.75-3-.75c-2.25 0-4 2-4 4.5 0 3.75 2.65 7.5 4.5 7.5 1 0 1.5-.5 2.5-.5s1.5.5 2.5.5c1.75 0 3.5-2.5 4.25-4.75a3.15 3.15 0 0 1-.5-5.75zM10 3.75c1.25 0 2-.75 2.25-1.75-1 0-1.75.5-2.25 1.75z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M16.25 7c-.75-1-1.75-1.5-3.25-1.5-1.2 0-2.1.75-3 .75s-1.8-.75-3-.75c-2.25 0-4 2-4 4.5 0 3.75 2.65 7.5 4.5 7.5 1 0 1.5-.5 2.5-.5s1.5.5 2.5.5c1.75 0 3.5-2.5 4.25-4.75a3.15 3.15 0 0 1-.5-5.75z" fill="currentColor" fill-opacity=".2" stroke="none"/>',
  checksum:
    '<path d="M10 2.5c1.25 1 3.5 1.75 5.25 2a1.25 1.25 0 0 1 1 1.25v3.5c0 3.75-2.5 6.5-6.25 8.25-3.75-1.75-6.25-4.5-6.25-8.25v-3.5a1.25 1.25 0 0 1 1-1.25c1.75-.25 4-1 5.25-2zM7.25 9.75l1.75 1.75 3.75-3.75" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M10 2.5c1.25 1 3.5 1.75 5.25 2a1.25 1.25 0 0 1 1 1.25v3.5c0 3.75-2.5 6.5-6.25 8.25-3.75-1.75-6.25-4.5-6.25-8.25v-3.5a1.25 1.25 0 0 1 1-1.25c1.75-.25 4-1 5.25-2z" fill="currentColor" fill-opacity=".2" stroke="none"/>',
  cmd:
    '<path d="M7.75 5.875A1.875 1.875 0 1 0 5.875 7.75h8.25A1.875 1.875 0 1 0 12.25 5.875v8.25a1.875 1.875 0 1 0 1.875-1.875h-8.25a1.875 1.875 0 1 0 1.875 1.875z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  enter:
    '<path d="M15.75 5.25v4a2.25 2.25 0 0 1-2.25 2.25H4.25M8 7.75l-3.75 3.75L8 15.25" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  github:
    '<path d="M8.25 17.25V15c0-.9.25-1.5.75-2c-3.25-.4-5.5-1.75-5.5-4.75 0-1.25.5-2.25 1.25-3a5 5 0 0 1 0-3c1.5 0 2.75 1 3.5 1.75a11 11 0 0 1 5 0c.75-.75 2-1.75 3.5-1.75a5 5 0 0 1 0 3c.75.75 1.25 1.75 1.25 3 0 3-2.25 4.35-5.5 4.75c.5.5.75 1.1.75 2v2.25M8.25 15.75C4.25 17.25 4.5 13 2.25 13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M9 13c-3.25-.4-5.5-1.75-5.5-4.75 0-1.25.5-2.25 1.25-3a5 5 0 0 1 0-3c1.5 0 2.75 1 3.5 1.75a11 11 0 0 1 5 0c.75-.75 2-1.75 3.5-1.75a5 5 0 0 1 0 3c.75.75 1.25 1.75 1.25 3 0 3-2.25 4.35-5.5 4.75z" fill="currentColor" fill-opacity=".2" stroke="none"/>',
  host:
    '<rect x="2.75" y="3.75" width="14.5" height="12.5" rx="3"/><path d="M6.25 8 8.75 10l-2.5 2M10.75 12.25h3"/><path d="M5.75 3.75h8.5a3 3 0 0 1 3 3v6.5a3 3 0 0 1-3 3h-8.5a3 3 0 0 1-3-3v-6.5a3 3 0 0 1 3-3z" fill="currentColor" fill-opacity=".14" stroke="none"/>',
  laptop:
    '<rect x="4.25" y="4.25" width="11.5" height="8.5" rx="2"/><path d="M2.5 15.75h15"/><path d="M4.25 6.25a2 2 0 0 1 2-2h7.5a2 2 0 0 1 2 2v4.5a2 2 0 0 1-2 2h-7.5a2 2 0 0 1-2-2z" fill="currentColor" fill-opacity=".2" stroke="none"/>',
  linux:
    '<path d="M2.75 12C3 10.25 5.75 9 5.75 6.5a4.25 4.25 0 0 1 8.5 0c0 2.5 2.75 3.75 3 5.5M8.5 6v.375M11.5 6v.375M8.75 8.5l1.25.75 1.25-.75M4.6 13.25c1-1 4.75 3 3.5 4-.75.6-5.85-.15-5.6-1.45.15-.8 1.5-1.95 2.1-2.55zM15.4 13.25c-1-1-4.75 3-3.5 4 .75.6 5.85-.15 5.6-1.45-.15-.8-1.5-1.95-2.1-2.55zM8.25 16.25q1.75.5 3.5 0" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M10 8c-2.5 0-4.5 3.75-4.5 5.25l2.75 3q1.75.5 3.5 0l2.75-3C14.5 11.75 12.5 8 10 8z" fill="currentColor" fill-opacity=".2" stroke="none"/>',
  shift:
    '<path d="M10 4.25 16 10.5h-3.25v5.25h-5.5V10.5H4z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  space:
    '<path d="M4 8v4h12V8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  swap:
    '<path d="M4 6.75h12M13.25 4 16 6.75 13.25 9.5M16 13.25H4M6.75 10.5 4 13.25 6.75 16"/>',
  tab:
    '<path d="M4 10h8.5M9 6.5l3.5 3.5L9 13.5M16 4.75v10.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  transfers:
    '<path d="M6.5 5v11M3.25 12.75 6.5 16l3.25-3.25M13.5 15V4M10.25 7.25 13.5 4l3.25 3.25"/>',
  windows:
    '<path d="M3 4.75 17 2.5v15L3 15.25zM8.75 3.9v12.2M3 10h14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M3 4.75 17 2.5v15L3 15.25z" fill="currentColor" fill-opacity=".2" stroke="none"/>',
} as const satisfies Record<string, string>;

export type GlyphName = keyof typeof glyphs;
