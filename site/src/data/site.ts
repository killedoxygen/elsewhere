import type { NavLink } from '@/lib/types';

export const site = {
  name: 'Elsewhere',
  title: 'Elsewhere, a file manager for servers and cloud storage',
  description:
    'Elsewhere puts local and remote folders side by side so you can drag files between them on macOS, Windows and Linux',
  imageAlt: 'Elsewhere above two folders joined by strands of paper on a black and red background',
  repo: 'https://github.com/killedoxygen/elsewhere',
} as const;

export const sections = {
  panes: 'panes',
  shortcuts: 'shortcuts',
  builds: 'builds',
} as const;

export const headerLinks: readonly NavLink[] = [
  { label: 'downloads', href: `#${sections.builds}` },
  { label: 'shortcuts', href: `#${sections.shortcuts}` },
];

export const footerLinks: readonly NavLink[] = [
  { label: 'downloads', href: `#${sections.builds}` },
  { label: 'releases', href: `${site.repo}/releases` },
  { label: 'issues', href: `${site.repo}/issues` },
];
