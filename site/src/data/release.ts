import type { Platform, Release } from '@/lib/types';

/** The release this page offers. Sizes are the published asset sizes in bytes. */
export const release: Release = {
  version: '0.0.1-dev.3',
  prerelease: true,
  builds: [
    { platform: 'macos', arch: 'arm64', format: 'zip', bytes: 14_834_447 },
    { platform: 'windows', arch: 'x86_64', format: 'zip', bytes: 16_266_776 },
    { platform: 'windows', arch: 'arm64', format: 'zip', bytes: 15_473_404 },
    { platform: 'linux', arch: 'x86_64', format: 'AppImage', bytes: 23_149_048 },
    { platform: 'linux', arch: 'x86_64', format: 'deb', bytes: 16_006_116 },
    { platform: 'linux', arch: 'x86_64', format: 'rpm', bytes: 24_384_338 },
    { platform: 'linux', arch: 'x86_64', format: 'tar.gz', bytes: 24_519_862 },
    { platform: 'linux', arch: 'arm64', format: 'AppImage', bytes: 22_002_184 },
    { platform: 'linux', arch: 'arm64', format: 'deb', bytes: 14_123_476 },
    { platform: 'linux', arch: 'arm64', format: 'rpm', bytes: 23_189_154 },
    { platform: 'linux', arch: 'arm64', format: 'tar.gz', bytes: 23_247_276 },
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
