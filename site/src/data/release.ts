import type { Build, Platform, Release } from '@/lib/types';

/** Offer the DMG for installation. The ZIP stays on GitHub for updates. */
export const macInstaller = {
  platform: 'macos', arch: 'arm64', format: 'dmg', bytes: 15_094_272,
} as const satisfies Build;

/** The release this page offers. Sizes are the published asset sizes in bytes. */
export const release: Release = {
  version: '0.0.1-dev.5',
  prerelease: true,
  builds: [
    macInstaller,
    { platform: 'windows', arch: 'x86_64', format: 'zip', bytes: 16_402_864 },
    { platform: 'windows', arch: 'arm64', format: 'zip', bytes: 15_606_719 },
    { platform: 'linux', arch: 'x86_64', format: 'AppImage', bytes: 23_271_928 },
    { platform: 'linux', arch: 'x86_64', format: 'deb', bytes: 16_110_388 },
    { platform: 'linux', arch: 'x86_64', format: 'rpm', bytes: 24_499_430 },
    { platform: 'linux', arch: 'x86_64', format: 'tar.gz', bytes: 24_637_176 },
    { platform: 'linux', arch: 'arm64', format: 'AppImage', bytes: 22_133_256 },
    { platform: 'linux', arch: 'arm64', format: 'deb', bytes: 14_222_788 },
    { platform: 'linux', arch: 'arm64', format: 'rpm', bytes: 23_305_987 },
    { platform: 'linux', arch: 'arm64', format: 'tar.gz', bytes: 23_368_709 },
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
