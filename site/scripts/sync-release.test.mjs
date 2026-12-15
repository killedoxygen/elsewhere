import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { manifest } from './sync-release.mjs';
import downloads from '../src/data/downloads.json' with { type: 'json' };

const current = { ...downloads, version: '1.0.0-dev.9', prerelease: true };
const hash = text => createHash('sha256').update(text).digest('hex');

function fixture(tag = 'v1.0.0-dev.10') {
  const suffixes = [...Object.keys(current.sizes), 'macos-arm64.zip'];
  const assets = suffixes.map((suffix, index) => {
    const name = `elsewhere-${tag.slice(1)}-${suffix}`;
    return { name, size: 1000 + index, state: 'uploaded', digest: 'sha256:' + hash(name) };
  });
  const sums = assets.map(a => `${hash(a.name)}  ${a.name}\n`).join('');
  assets.push({ name: 'SHA256SUMS', size: sums.length, state: 'uploaded', digest: 'sha256:' + hash(sums) });
  const release = { tag_name: tag, draft: false, published_at: '2026-01-01', prerelease: tag.includes('-'), assets };
  return { release, sums };
}

test('a newer prerelease updates every size, with the DMG as the only Mac download', () => {
  const { release, sums } = fixture();
  release.assets.reverse();
  const next = manifest(current, release, sums);
  assert.equal(next.version, '1.0.0-dev.10');
  assert.equal(next.prerelease, true);
  assert.deepEqual(Object.keys(next.sizes), Object.keys(current.sizes));
  assert.equal(next.sizes['macos-arm64.dmg'], 1000);
  assert.equal(next.sizes['macos-arm64.zip'], undefined);
  Object.values(next.sizes).forEach((size, index) => assert.equal(size, 1000 + index));
  assert.deepEqual(manifest(next, release, sums), next);
});

test('a stable release supersedes its prereleases and delayed events cannot roll it back', () => {
  const { release, sums } = fixture('v1.0.0');
  const stable = manifest(current, release, sums);
  assert.equal(stable.version, '1.0.0');
  assert.equal(stable.prerelease, false);
  const previous = fixture();
  assert.equal(manifest(stable, previous.release, previous.sums), stable);
});

test('unpublished, incomplete and inconsistent releases cannot replace the downloads', () => {
  for (const change of [
    r => { r.draft = true; },
    r => { r.published_at = null; },
    r => { r.tag_name = 'vnext'; },
    r => { r.assets[0].state = 'starter'; },
    r => { r.assets[1].size = 0; },
    r => { r.assets[2].digest = 'sha256:' + hash('different'); },
    r => { r.assets = r.assets.filter(a => !a.name.endsWith('macos-arm64.zip')); },
    r => { r.assets.pop(); },
  ]) {
    const { release, sums } = fixture();
    change(release);
    assert.throws(() => manifest(current, release, sums));
  }
  const { release, sums } = fixture();
  assert.throws(() => manifest(current, release, sums + 'changed'), /SHA-256 mismatch/);
});
