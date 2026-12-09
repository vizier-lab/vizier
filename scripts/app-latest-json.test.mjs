import test from 'node:test';
import assert from 'node:assert/strict';
import { buildManifest } from './app-latest-json.mjs';

const sigs = {
  'Vizier_aarch64.app.tar.gz.sig': 'MAC-ARM',
  'Vizier_x64.app.tar.gz.sig': 'MAC-INTEL',
  'Vizier_1.2.3_amd64.AppImage.sig': 'AMD',
  'Vizier_1.2.3_aarch64.AppImage.sig': 'ARM',
  'Vizier_1.2.3_x64-setup.exe.sig': 'WIN',
};

test('manifest gives each macOS architecture its own payload', () => {
  const m = buildManifest({
    version: '1.2.3',
    notes: 'n',
    pubDate: '2026-01-01T00:00:00Z',
    repo: 'vizier-lab/vizier',
    readSig: (name) => sigs[name],
  });
  const base = 'https://github.com/vizier-lab/vizier/releases/download/v1.2.3';
  assert.equal(m.version, '1.2.3');
  assert.equal(m.pub_date, '2026-01-01T00:00:00Z');
  assert.deepEqual(m.platforms['darwin-aarch64'], { url: `${base}/Vizier_aarch64.app.tar.gz`, signature: 'MAC-ARM' });
  assert.deepEqual(m.platforms['darwin-x86_64'], { url: `${base}/Vizier_x64.app.tar.gz`, signature: 'MAC-INTEL' });
  assert.deepEqual(m.platforms['linux-x86_64'], { url: `${base}/Vizier_1.2.3_amd64.AppImage`, signature: 'AMD' });
  assert.deepEqual(m.platforms['linux-aarch64'], { url: `${base}/Vizier_1.2.3_aarch64.AppImage`, signature: 'ARM' });
  assert.deepEqual(m.platforms['windows-x86_64'], { url: `${base}/Vizier_1.2.3_x64-setup.exe`, signature: 'WIN' });
  assert.deepEqual(Object.keys(m.platforms).sort(), ['darwin-aarch64', 'darwin-x86_64', 'linux-aarch64', 'linux-x86_64', 'windows-x86_64']);
});
