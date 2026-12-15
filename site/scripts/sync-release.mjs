import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import semver from 'semver';

const repo = 'killedoxygen/elsewhere';
const file = new URL('../src/data/downloads.json', import.meta.url);

function versionOf(tag) {
  const version = semver.valid(tag);
  if (!version || tag !== `v${version}`) throw new Error(`Invalid release tag: ${tag}`);
  return version;
}

// Keep the site's package list and order. The Mac ZIP is required for the
// desktop updater but the site only offers the DMG for new installations.
export function manifest(current, release, checksums) {
  const version = versionOf(release.tag_name);
  if (release.draft || !release.published_at) throw new Error('Release is not published');
  if (semver.lt(version, current.version)) return current;

  const assets = new Map(release.assets.map(a => [a.name, a]));
  function verify(name, sha256) {
    const asset = assets.get(name);
    if (asset?.state !== 'uploaded' || !Number.isSafeInteger(asset.size) || asset.size <= 0) {
      throw new Error(`Missing or incomplete release asset: ${name}`);
    }
    if (!sha256 || asset.digest !== `sha256:${sha256}`) {
      throw new Error(`SHA-256 mismatch: ${name}`);
    }
    return asset.size;
  }

  verify('SHA256SUMS', createHash('sha256').update(checksums).digest('hex'));
  const hashes = new Map();
  for (const line of checksums.trimEnd().split(/\r?\n/)) {
    const match = /^([a-f0-9]{64})  (\S+)$/.exec(line);
    if (!match || hashes.has(match[2])) throw new Error('Invalid SHA256SUMS entry');
    hashes.set(match[2], match[1]);
  }

  const sizes = {};
  for (const suffix of [...Object.keys(current.sizes), 'macos-arm64.zip']) {
    const name = `elsewhere-${version}-${suffix}`;
    const bytes = verify(name, hashes.get(name));
    if (suffix in current.sizes) sizes[suffix] = bytes;
  }
  return { version, prerelease: release.prerelease, sizes };
}

async function get(url, headers = {}) {
  const response = await fetch(url, { headers, signal: AbortSignal.timeout(20000) });
  if (!response.ok) throw new Error(`${url} returned ${response.status}`);
  return response;
}

if (import.meta.main) {
  const tag = process.argv[2];
  const current = JSON.parse(await readFile(file, 'utf8'));
  if (semver.lt(versionOf(tag), current.version)) {
    console.log(`Ignoring older release ${tag}`);
  } else {
    const headers = process.env.GH_TOKEN ? { Authorization: `Bearer ${process.env.GH_TOKEN}` } : {};
    const release = await (await get(`https://api.github.com/repos/${repo}/releases/tags/${tag}`, headers)).json();
    if (release.tag_name !== tag) throw new Error('Published tag does not match the requested tag');
    const checksums = await (await get(`https://github.com/${repo}/releases/download/${tag}/SHA256SUMS`)).text();
    const next = manifest(current, release, checksums);
    await writeFile(file, JSON.stringify(next, null, 2) + '\n');
    console.log(`Verified ${tag} and prepared ${Object.keys(next.sizes).length} downloads`);
  }
}
