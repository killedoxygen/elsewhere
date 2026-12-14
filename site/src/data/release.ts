import type { Platform, Release } from '@/lib/types';

/** The release this page offers. Sizes are the published asset sizes in bytes. */
export const release: Release = {
  version: '0.0.1-dev.2',
  prerelease: true,
  builds: [
    { platform: 'macos', arch: 'arm64', format: 'zip', bytes: 14_793_358 },
    { platform: 'windows', arch: 'x86_64', format: 'zip', bytes: 16_077_692 },
    { platform: 'windows', arch: 'arm64', format: 'zip', bytes: 15_303_945 },
    { platform: 'linux', arch: 'x86_64', format: 'AppImage', bytes: 23_112_184 },
    { platform: 'linux', arch: 'x86_64', format: 'deb', bytes: 15_946_120 },
    { platform: 'linux', arch: 'x86_64', format: 'rpm', bytes: 24_322_122 },
    { platform: 'linux', arch: 'x86_64', format: 'tar.gz', bytes: 24_457_421 },
    { platform: 'linux', arch: 'arm64', format: 'AppImage', bytes: 21_993_992 },
    { platform: 'linux', arch: 'arm64', format: 'deb', bytes: 14_087_000 },
    { platform: 'linux', arch: 'arm64', format: 'rpm', bytes: 23_145_185 },
    { platform: 'linux', arch: 'arm64', format: 'tar.gz', bytes: 23_206_867 },
  ],
};

export const platforms: readonly Platform[] = [
  {
    id: 'macos',
    name: 'macOS',
    glyph: 'apple',
    archNames: { arm64: 'Apple silicon' },
    primary: { arch: 'arm64', format: 'zip' },
  },
  {
    id: 'linux',
    name: 'Linux',
    glyph: 'linux',
    archNames: { x86_64: 'x64', arm64: 'ARM64' },
    primary: { arch: 'x86_64', format: 'AppImage' },
  },
  {
    id: 'windows',
    name: 'Windows',
    glyph: 'windows',
    archNames: { x86_64: 'x64', arm64: 'ARM64' },
    primary: { arch: 'x86_64', format: 'zip' },
  },
];

/** Shown before the visitor's platform is known, and when scripts are off. */
export const fallbackPlatform = 'linux' satisfies Platform['id'];
