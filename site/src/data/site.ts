import type { NavLink } from '@/lib/types';

export const site = {
  name: 'Elsewhere',
  title: 'Elsewhere: a two-pane SFTP client for macOS, Linux and Windows',
  description:
    'Elsewhere is a native two-pane SFTP client. It puts a folder on your machine beside a folder on any host you can reach over SSH, using the keys, agent and config you already have.',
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
