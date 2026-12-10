#!/usr/bin/env node
// Compares the desktop app's screen pictures across platforms, pixel by pixel.
//
//   node scripts/parity-compare.mjs <workspace>/.runtime/parity
//
// The folder holds one folder per platform (macos, linux, windows), filled by the debug-only
// `desktop_parity_capture` command. Each screen is compared between every pair of platforms;
// a screen fails when more than 0.5% of its pixels differ by more than 16/255 in any channel,
// which lets font smoothing through and catches layout. Exits 1 when any screen fails.

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { inflateSync } from 'node:zlib';
import { pathToFileURL } from 'node:url';

export const CHANNEL_TOLERANCE = 16;
export const SHARE_TOLERANCE = 0.005;

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

/** An 8-bit, non-interlaced PNG (what Chromium's `Page.captureScreenshot` writes) as RGBA. */
export function decodePng(bytes) {
  if (!bytes.subarray(0, 8).equals(SIGNATURE)) throw new Error('not a PNG');
  let width = 0;
  let height = 0;
  let colorType = 0;
  const data = [];
  for (let at = 8; at < bytes.length; ) {
    const length = bytes.readUInt32BE(at);
    const type = bytes.toString('latin1', at + 4, at + 8);
    const body = bytes.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      const depth = body[8];
      colorType = body[9];
      if (depth !== 8 || body[12] !== 0 || ![2, 6].includes(colorType)) {
        throw new Error(`unsupported PNG (depth ${depth}, colour type ${colorType}, interlace ${body[12]})`);
      }
    } else if (type === 'IDAT') {
      data.push(body);
    } else if (type === 'IEND') {
      break;
    }
    at += 12 + length;
  }
  const raw = inflateSync(Buffer.concat(data));
  const step = colorType === 6 ? 4 : 3;
  const stride = width * step;
  const rows = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= step ? rows[y * stride + x - step] : 0;
      const b = y > 0 ? rows[(y - 1) * stride + x] : 0;
      const c = x >= step && y > 0 ? rows[(y - 1) * stride + x - step] : 0;
      let value = line[x];
      if (filter === 1) value += a;
      else if (filter === 2) value += b;
      else if (filter === 3) value += (a + b) >> 1;
      else if (filter === 4) {
        const p = a + b - c;
        const [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)];
        value += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
      rows[y * stride + x] = value & 0xff;
    }
  }
  const rgba = Buffer.alloc(width * height * 4, 0xff);
  for (let i = 0; i < width * height; i++) rows.copy(rgba, i * 4, i * step, i * step + step);
  return { width, height, rgba };
}

/** The share of pixels that differ by more than `CHANNEL_TOLERANCE` in a channel. A size difference is all of them. */
export function difference(a, b) {
  if (a.width !== b.width || a.height !== b.height) return 1;
  let differing = 0;
  for (let i = 0; i < a.rgba.length; i += 4) {
    for (let c = 0; c < 4; c++) {
      if (Math.abs(a.rgba[i + c] - b.rgba[i + c]) > CHANNEL_TOLERANCE) {
        differing++;
        break;
      }
    }
  }
  return differing / (a.width * a.height);
}

/**
 * Every screen compared between every pair of platforms that has it. `read(platform, file)`
 * gives a decoded picture. A screen one platform lacks is reported as missing.
 */
export function compare(screens, read) {
  const platforms = Object.keys(screens).sort();
  const files = [...new Set(platforms.flatMap((p) => screens[p]))].sort();
  const failures = [];
  for (const file of files) {
    const having = platforms.filter((p) => screens[p].includes(file));
    const missing = platforms.filter((p) => !having.includes(p));
    if (missing.length) failures.push({ file, reason: `missing on ${missing.join(', ')}` });
    for (let i = 0; i < having.length; i++) {
      for (let j = i + 1; j < having.length; j++) {
        const share = difference(read(having[i], file), read(having[j], file));
        if (share > SHARE_TOLERANCE) {
          failures.push({ file, reason: `${having[i]} and ${having[j]} differ in ${(share * 100).toFixed(2)}% of pixels` });
        }
      }
    }
  }
  return failures;
}

function main(root) {
  if (!root) {
    console.error('usage: node scripts/parity-compare.mjs <folder of platform folders>');
    process.exit(2);
  }
  const screens = {};
  for (const platform of readdirSync(root)) {
    if (statSync(join(root, platform)).isDirectory()) {
      screens[platform] = readdirSync(join(root, platform)).filter((f) => f.endsWith('.png'));
    }
  }
  if (Object.keys(screens).length < 2) {
    console.error(`need at least two platform folders in ${root}`);
    process.exit(2);
  }
  const failures = compare(screens, (platform, file) => decodePng(readFileSync(join(root, platform, file))));
  for (const { file, reason } of failures) console.log(`FAIL ${file}: ${reason}`);
  console.log(failures.length ? `${failures.length} failing` : 'all screens match');
  process.exit(failures.length ? 1 : 0);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) main(process.argv[2]);
