import type { GlyphName } from '@/data/glyphs';

export type PlatformId = 'macos' | 'linux' | 'windows';
export type Arch = 'arm64' | 'x86_64';
export type PackageFormat = 'dmg' | 'zip' | 'AppImage' | 'deb' | 'rpm' | 'tar.gz';

/** One downloadable file of a release. */
export interface Build {
  platform: PlatformId;
  arch: Arch;
  format: PackageFormat;
  bytes: number;
}

export interface Release {
  /** Version without the leading "v". */
  version: string;
  prerelease: boolean;
  builds: readonly Build[];
}

export interface Platform {
  id: PlatformId;
  name: string;
  glyph: GlyphName;
  /** How each architecture is named on this platform. */
  archNames: Partial<Record<Arch, string>>;
  /** The build offered first to someone on this platform. */
  primary: Pick<Build, 'arch' | 'format'>;
}

/** A key as drawn on a keycap. `mod` is Ctrl, or Command on macOS. */
export type KeyCap =
  | { kind: 'mod' }
  | { kind: 'text'; label: string }
  | { kind: 'glyph'; glyph: GlyphName; name: string };

export interface Shortcut {
  keys: readonly KeyCap[];
  action: string;
}

export interface NavLink {
  label: string;
  href: string;
}
