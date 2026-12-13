import type { PlatformId } from '@/lib/types';

function detect(): PlatformId | undefined {
  const hint = navigator.userAgent;
  if (/Mac|iPhone|iPad/i.test(hint)) return 'macos';
  if (/Win/i.test(hint)) return 'windows';
  if (/Linux|X11|CrOS/i.test(hint)) return 'linux';
  return undefined;
}

// Browsing packages for another machine shouldn't change the visitor's shortcuts.
const detected = detect();
if (detected) document.documentElement.dataset.os = detected;
