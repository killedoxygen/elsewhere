export const copy = {
  hero: {
    lead: 'Work with remote files',
    rest: 'as if they were right here',
  },
  get: {
    title: 'Get Elsewhere',
    others: 'All downloads',
  },
  panes: {
    here: 'Folders on your computer',
    elsewhere: 'Servers and cloud storage',
  },
  transit: {
    title: 'Drag files between servers',
    body: 'Open two folders side by side or drop files straight onto another tab',
    progress: 'Uploads and downloads run in parallel, with each file’s progress shown in the destination folder',
  },
  arrange: {
    title: 'More than two panes',
    body: 'Drag a tab to the edge of a pane to split it, or merge panes back into tabs',
    press: 'Press',
    place: 'and use the arrow keys to place a new pane',
  },
  compare: {
    title: 'Compare folders',
    body: 'See which files are newer or missing, choose what to copy from each side and review any replacements',
  },
  edit: {
    title: 'Use your editor',
    body: 'When you save a remote text file, Elsewhere can upload it right away or wait for you to review the changes',
  },
  places: {
    title: 'Where to?',
    body: 'Use your existing SSH aliases, pick a device on Tailscale or import saved connections from FileZilla or Cyberduck',
  },
  shortcuts: 'Keyboard shortcuts',
  builds: {
    title: 'Downloads',
    commandLine: 'Automate transfers from the command line',
    macNote: 'Not notarized by Apple',
    windowsNote: 'For Intel or AMD, choose x64',
  },
  footer: 'There’s no place like ~',
} as const;
