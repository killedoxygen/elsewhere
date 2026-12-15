import { platforms, release } from '@/data/release';
import { sections, site } from '@/data/site';
import type { Arch, Build, PackageFormat, Platform, PlatformId } from './types';

const downloads = `${site.repo}/releases/download/v${release.version}`;

export const releasePage = `${site.repo}/releases/tag/v${release.version}`;
export const checksumsUrl = `${downloads}/SHA256SUMS`;
export const packageLabel: Record<PackageFormat, string> = {
  dmg: 'DMG', zip: 'ZIP', AppImage: 'AppImage', deb: '.deb', rpm: '.rpm', 'tar.gz': '.tar.gz',
};

export function fileName(build: Build): string {
  return `elsewhere-${release.version}-${build.platform}-${build.arch}.${build.format}`;
}

export function downloadUrl(build: Build): string {
  return `${downloads}/${fileName(build)}`;
}

/** Sizes as the release page states them: decimal megabytes, two places. */
export function formatSize(bytes: number): string {
  return `${(bytes / 1_000_000).toFixed(2)} MB`;
}

export function archName(platform: Platform, arch: Arch): string {
  return platform.archNames[arch] ?? arch;
}

export function platformById(id: PlatformId): Platform {
  const found = platforms.find((p) => p.id === id);
  if (!found) throw new Error(`Unknown platform: ${id}`);
  return found;
}

export function primaryBuild(platform: Platform): Build {
  const { arch, format } = platform.primary;
  const found = release.builds.find(
    (b) => b.platform === platform.id && b.arch === arch && b.format === format,
  );
  if (!found) throw new Error(`No ${arch} ${format} build for ${platform.name}`);
  return found;
}

export function linuxPackageId(format: PackageFormat): string {
  return `${sections.builds}-linux-${format.toLowerCase().replace('.', '-')}`;
}
