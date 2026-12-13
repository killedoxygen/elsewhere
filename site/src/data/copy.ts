/**
 * Every sentence on the page, in reading order.
 * `lead` is set in full tone and `rest` in the quieter one.
 */
export interface Line {
  lead: string;
  rest?: string;
}

export const copy = {
  hero: {
    lead: 'A native, two-pane SFTP client.',
    rest: 'Your computer and server, side by side.',
  },
  get: {
    title: 'Get Elsewhere here',
    others: 'All downloads',
  },
  panes: {
    here: { lead: 'Pick a folder on your computer.' },
    elsewhere: {
      lead: 'Open a folder over SSH.',
      rest: 'Drag files either way or press',
    },
  },
  transit: {
    lead: 'Keep browsing while your files are on their way.',
    rest: 'Watch an upload beside the file name in the destination folder. Open Transfers to pause it or retry a failed copy.',
  },
  compare: {
    lead: 'Which copy did you edit last?',
    rest: 'Line up both folders by name, see which files are newer and review what each side would replace. Comparing folders never deletes a file.',
  },
  hosts: {
    lead: 'You already told your terminal where elsewhere is.',
    rest: 'Use the same OpenSSH aliases, keys, agent and jump hosts. If you use Tailscale, pick a device by name.',
    caption: 'Ways to open a host or folder',
  },
  shortcuts: {
    lead: 'Your hands can stay here while your files go elsewhere.',
  },
  builds: {
    lead: 'Downloads',
    needs: 'Requires SFTP on the server. OpenSSH is optional for direct connections.',
    macNote: 'Not notarized by Apple.',
    windowsNote: 'For Intel or AMD, choose x64.',
  },
  footer: {
    lead: 'There’s no place like ~.',
  },
} as const satisfies Record<string, unknown>;

/** An address is made of literal parts and their optional annotations. */
export const destinations = [
  { label: 'Alias', size: 19, parts: [['studio', 'SSH alias']] },
  { label: 'Folder', size: 11.6, parts: [['studio', 'SSH alias'], [':'], ['~/sites/atlas', 'Remote folder']] },
  { label: 'Host & port', size: 12, parts: [['user', 'User'], ['@'], ['host', 'Host'], [':'], ['2222', 'Port']] },
  {
    label: 'SFTP URL', size: 6.55,
    parts: [['sftp://', 'Protocol'], ['user@host', 'Login'], [':'], ['2222', 'Port'], ['/srv/data', 'Folder']],
  },
] as const;
