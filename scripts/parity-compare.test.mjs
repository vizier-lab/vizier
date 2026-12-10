import test from 'node:test';
import assert from 'node:assert/strict';
import { deflateSync } from 'node:zlib';
import { compare, decodePng, difference } from './parity-compare.mjs';

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
const crc = (bytes) => {
  let c = 0xffffffff;
  for (const b of bytes) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
const chunk = (type, body) => {
  const out = Buffer.alloc(12 + body.length);
  out.writeUInt32BE(body.length, 0);
  out.write(type, 4, 'latin1');
  body.copy(out, 8);
  out.writeUInt32BE(crc(out.subarray(4, 8 + body.length)), 8 + body.length);
  return out;
};

/** An RGB PNG of `pixels` (rows of [r,g,b]), each row written with `filter`. */
function png(pixels, filter = 0) {
  const [height, width] = [pixels.length, pixels[0].length];
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 2;
  const raw = [];
  pixels.forEach((row, y) => {
    raw.push(filter);
    row.flat().forEach((value, x) => {
      const left = x >= 3 ? row.flat()[x - 3] : 0;
      const up = y > 0 ? pixels[y - 1].flat()[x] : 0;
      raw.push(filter === 1 ? (value - left) & 0xff : filter === 2 ? (value - up) & 0xff : value);
    });
  });
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.from(raw))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const grey = (v, w = 20, h = 10) => Array.from({ length: h }, () => Array.from({ length: w }, () => [v, v, v]));

test('a PNG decodes the same whatever filter its rows use', () => {
  const pixels = [
    [[10, 20, 30], [40, 50, 60]],
    [[70, 80, 90], [200, 210, 220]],
  ];
  for (const filter of [0, 1, 2]) {
    const { width, height, rgba } = decodePng(png(pixels, filter));
    assert.deepEqual([width, height], [2, 2]);
    assert.deepEqual([...rgba.subarray(12, 16)], [200, 210, 220, 255]);
  }
});

test('font smoothing passes; a moved block fails', () => {
  const base = decodePng(png(grey(100)));
  assert.equal(difference(base, decodePng(png(grey(110)))), 0, 'within 16/255');
  const moved = grey(100);
  moved[0][0] = [255, 255, 255];
  assert.equal(difference(base, decodePng(png(moved))), 1 / 200);
  const block = grey(100);
  for (let x = 0; x < 4; x++) block[2][x] = [0, 0, 0];
  assert.ok(difference(base, decodePng(png(block))) > 0.005);
  assert.equal(difference(base, decodePng(png(grey(100, 21)))), 1, 'another size is all different');
});

test('each failing screen is named, with the platforms that differ or lack it', () => {
  const pictures = {
    'macos/home-light.png': grey(100),
    'linux/home-light.png': grey(104),
    'windows/home-light.png': grey(0),
    'macos/chat-dark.png': grey(5),
    'linux/chat-dark.png': grey(5),
  };
  const screens = { macos: ['home-light.png', 'chat-dark.png'], linux: ['home-light.png', 'chat-dark.png'], windows: ['home-light.png'] };
  const failures = compare(screens, (p, f) => decodePng(png(pictures[`${p}/${f}`])));
  assert.deepEqual(
    failures.map((f) => `${f.file}: ${f.reason}`),
    [
      'chat-dark.png: missing on windows',
      'home-light.png: linux and windows differ in 100.00% of pixels',
      'home-light.png: macos and windows differ in 100.00% of pixels',
    ],
  );
});
