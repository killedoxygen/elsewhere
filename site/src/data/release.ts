import type { Build, Platform, Release } from '@/lib/types';

/** When the release includes a DMG, list it here. The ZIP stays on GitHub for updates. */
export const macInstaller = {
  platform: 'macos', arch: 'arm64', format: 'zip', bytes: 14_844_647,
} as const satisfies Build;

/** The release this page offers. Sizes are the published asset sizes in bytes. */
export const release: Release = {
  version: '0.0.1-dev.4',
  prerelease: true,
  builds: [
    macInstaller,
    { platform: 'windows', arch: 'x86_64', format: 'zip', bytes: 16_267_330 },
    { platform: 'windows', arch: 'arm64', format: 'zip', bytes: 15_478_010 },
    { platform: 'linux', arch: 'x86_64', format: 'AppImage', bytes: 23_149_048 },
    { platform: 'linux', arch: 'x86_64', format: 'deb', bytes: 16_013_504 },
    { platform: 'linux', arch: 'x86_64', format: 'rpm', bytes: 24_382_707 },
    { platform: 'linux', arch: 'x86_64', format: 'tar.gz', bytes: 24_519_778 },
    { platform: 'linux', arch: 'arm64', format: 'AppImage', bytes: 22_026_760 },
    { platform: 'linux', arch: 'arm64', format: 'deb', bytes: 14_128_848 },
    { platform: 'linux', arch: 'arm64', format: 'rpm', bytes: 23_193_964 },
    { platform: 'linux', arch: 'arm64', format: 'tar.gz', bytes: 23_255_693 },
  ],
};

export const platforms: readonly Platform[] = [
  {
    id: 'macos',
    name: 'macOS',
    glyph: 'apple',
    archNames: { arm64: 'Apple silicon' },
    primary: macInstaller,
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
