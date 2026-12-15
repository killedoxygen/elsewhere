import type { Arch, PackageFormat, Platform, PlatformId, Release } from '@/lib/types';
import downloads from './downloads.json' with { type: 'json' };

function build<F extends PackageFormat>(platform: PlatformId, arch: Arch, format: F) {
  const sizes: Record<string, number> = downloads.sizes;
  const name = `${platform}-${arch}.${format}`;
  const bytes = sizes[name];
  if (!bytes) throw new Error(`Missing release asset: ${name}`);
  return { platform, arch, format, bytes };
}

/** Offer the DMG for installation. The ZIP stays on GitHub for updates. */
export const macInstaller = build('macos', 'arm64', 'dmg');

/** The release this page offers. Sizes are the published asset sizes in bytes. */
export const release: Release = {
  version: downloads.version,
  prerelease: downloads.prerelease,
  builds: [
    macInstaller,
    build('windows', 'x86_64', 'zip'),
    build('windows', 'arm64', 'zip'),
    build('linux', 'x86_64', 'AppImage'),
    build('linux', 'x86_64', 'deb'),
    build('linux', 'x86_64', 'rpm'),
    build('linux', 'x86_64', 'tar.gz'),
    build('linux', 'arm64', 'AppImage'),
    build('linux', 'arm64', 'deb'),
    build('linux', 'arm64', 'rpm'),
    build('linux', 'arm64', 'tar.gz'),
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
