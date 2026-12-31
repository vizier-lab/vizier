import test from 'node:test';
import assert from 'node:assert/strict';
import { buildManifest } from './app-latest-json.mjs';

const sigs = {
  'Vizier_aarch64.app.tar.gz.sig': 'MAC-ARM',
  'Vizier_1.2.3_amd64.AppImage.sig': 'AMD',
  'Vizier_1.2.3_aarch64.AppImage.sig': 'ARM',
  'Vizier_1.2.3_x64-setup.exe.sig': 'WIN',
};

test('manifest offers macOS on Apple silicon only', () => {
  const m = buildManifest({
    version: '1.2.3',
    notes: 'n',
    pubDate: '2026-01-01T00:00:00Z',
    repo: 'vizier-lab/vizier',
    readSig: (name) => sigs[name],
    hasFile: () => true,
  });
  const base = 'https://github.com/vizier-lab/vizier/releases/download/v1.2.3';
  assert.equal(m.version, '1.2.3');
  assert.equal(m.pub_date, '2026-01-01T00:00:00Z');
  assert.deepEqual(m.platforms['darwin-aarch64'], { url: `${base}/Vizier_aarch64.app.tar.gz`, signature: 'MAC-ARM' });
  assert.deepEqual(m.platforms['linux-x86_64'], { url: `${base}/Vizier_1.2.3_amd64.AppImage`, signature: 'AMD' });
  assert.deepEqual(m.platforms['linux-aarch64'], { url: `${base}/Vizier_1.2.3_aarch64.AppImage`, signature: 'ARM' });
  assert.deepEqual(m.platforms['windows-x86_64'], { url: `${base}/Vizier_1.2.3_x64-setup.exe`, signature: 'WIN' });
  assert.deepEqual(Object.keys(m.platforms).sort(), ['darwin-aarch64', 'linux-aarch64', 'linux-x86_64', 'windows-x86_64']);
});

test('macOS joins a manifest published without it', () => {
  const isMac = (name) => name === 'Vizier_aarch64.app.tar.gz';
  const args = { version: '1.2.3', repo: 'vizier-lab/vizier', readSig: (name) => sigs[name] };
  const first = buildManifest({ ...args, notes: 'n', pubDate: '2026-01-01T00:00:00Z', hasFile: (name) => !isMac(name) });
  assert.deepEqual(Object.keys(first.platforms).sort(), ['linux-aarch64', 'linux-x86_64', 'windows-x86_64']);

  const full = buildManifest({ ...args, notes: '', pubDate: '2026-02-02T00:00:00Z', hasFile: isMac, base: first });
  assert.equal(full.notes, 'n');
  assert.equal(full.pub_date, '2026-01-01T00:00:00Z');
  assert.equal(full.platforms['darwin-aarch64'].signature, 'MAC-ARM');
  assert.deepEqual(full.platforms['linux-x86_64'], first.platforms['linux-x86_64']);
  assert.equal(Object.keys(full.platforms).length, 4);
  assert.throws(() => buildManifest({ ...args, version: '1.2.4', hasFile: isMac, base: first }), /1\.2\.3/);
});
