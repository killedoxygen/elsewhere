import type { Platform, Release } from '@/lib/types';

/** The release this page offers. Sizes are the published asset sizes in bytes. */
export const release: Release = {
  version: '0.0.1-dev',
  prerelease: true,
  builds: [
    { platform: 'macos', arch: 'arm64', format: 'zip', bytes: 4_302_232 },
    { platform: 'windows', arch: 'x86_64', format: 'zip', bytes: 4_249_962 },
    { platform: 'windows', arch: 'arm64', format: 'zip', bytes: 3_854_639 },
    { platform: 'linux', arch: 'x86_64', format: 'AppImage', bytes: 6_302_200 },
    { platform: 'linux', arch: 'x86_64', format: 'deb', bytes: 3_943_468 },
    { platform: 'linux', arch: 'x86_64', format: 'rpm', bytes: 5_700_470 },
    { platform: 'linux', arch: 'x86_64', format: 'tar.gz', bytes: 5_722_388 },
    { platform: 'linux', arch: 'arm64', format: 'AppImage', bytes: 5_913_096 },
    { platform: 'linux', arch: 'arm64', format: 'deb', bytes: 3_461_776 },
    { platform: 'linux', arch: 'arm64', format: 'rpm', bytes: 5_311_924 },
    { platform: 'linux', arch: 'arm64', format: 'tar.gz', bytes: 5_326_861 },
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
