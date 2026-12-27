import type { SceneId } from "./catalogue";
import { blend, cssOf, ease, type Rgb } from "./color";
import { LivingBoard, scatter } from "./life";
import type { ScenePalette } from "./palette";

export type SceneFrame = {
  width: number;
  height: number;
  /** Seconds. */
  time: number;
  palette: ScenePalette;
  /** 1 on a page; smaller in a tile and on a phone. */
  scale: number;
  /** The words sit in the middle of the page with nothing laid behind them: dots get finer there. */
  hush?: boolean;
  /** What a scene keeps between two frames of one canvas. */
  memory: SceneMemory;
};
export type SceneMemory = { board?: LivingBoard };

/** Below this scale it is a picture of the background, not the background. */
const TILE = 0.6;
const TAU = Math.PI * 2;

type Pen = CanvasRenderingContext2D;
/** x, y, radius */
type Dot = [number, number, number];

/** How much of its size a dot keeps at a place: less in the middle of the page. */
function hushAt({ hush, width, height }: SceneFrame): (x: number, y: number) => number {
  if (!hush) return () => 1;
  const [rx, ry] = [Math.min(width * 0.5, 370), height * 0.36];
  return (x, y) => 0.42 + 0.58 * ease((Math.hypot((x - width / 2) / rx, (y - height / 2) / ry) - 0.55) / 0.6);
}

function dots(pen: Pen, frame: SceneFrame, list: Dot[], color: Rgb) {
  const keep = hushAt(frame);
  pen.fillStyle = cssOf(color);
  pen.beginPath();
  for (const [x, y, size] of list) {
    const r = size * keep(x, y);
    if (r < 0.3) continue;
    pen.moveTo(x + r, y);
    pen.arc(x, y, r, 0, TAU);
  }
  pen.fill();
}

function tide(pen: Pen, frame: SceneFrame) {
  const { width, height, time: t, palette, scale } = frame;
  const pitch = 15 * scale;
  const low: Dot[] = [];
  const high: Dot[] = [];
  for (let y = 0; y < height + pitch; y += pitch)
    for (let x = 0; x < width + pitch; x += pitch) {
      const [u, v] = [x / scale, y / scale];
      const across = Math.sin(u * 0.0085 + t * 0.42 + Math.sin(v * 0.011 + t * 0.21) * 1.7);
      const down = Math.sin(v * 0.014 - t * 0.3 + Math.sin(u * 0.006 - t * 0.17) * 1.5);
      const swell = (across + down + 2) / 4;
      (swell > 0.74 ? high : low).push([x, y, pitch * (0.05 + 0.34 * swell * swell)]);
    }
  dots(pen, frame, low, palette.dot);
  dots(pen, frame, high, palette.hues[0]);
}

function circle(pen: Pen, frame: SceneFrame) {
  const { width, height, time: t, palette, scale } = frame;
  const [cx, cy] = [width / 2, height * 0.48];
  const reach = Math.hypot(width, height) / 2;
  for (let r = 70 * scale, k = 0; r < reach; r += 34 * scale, k++) {
    const count = Math.round((TAU * r) / (15 * scale));
    const way = k % 2 ? 1 : -1;
    const turn = t * way * (0.05 + 0.05 * scatter(k));
    const ring: Dot[] = [];
    for (let i = 0; i < count; i++) {
      const angle = (i / count) * TAU + turn;
      const light = 0.5 + 0.5 * Math.sin(angle * 2 - t * 0.35 * way + k * 0.7);
      ring.push([cx + Math.cos(angle) * r, cy + Math.sin(angle) * r, scale * (0.8 + 2.1 * light * light)]);
    }
    dots(pen, frame, ring, palette.dot);
    const lead = t * way * (0.11 + 0.09 * scatter(k + 40)) + scatter(k + 9) * TAU;
    dots(pen, frame, [[cx + Math.cos(lead) * r, cy + Math.sin(lead) * r, 5.4 * scale]], palette.hues[k % 5]);
  }
}

function drizzle(pen: Pen, frame: SceneFrame) {
  const { width, height, time: t, palette, scale } = frame;
  const pitch = 15 * scale;
  const rows = Math.ceil(height / pitch) + 1;
  const rest: Dot[] = [];
  const heads: Dot[][] = palette.hues.map(() => []);
  for (let i = 0; i * pitch < width + pitch; i++) {
    const falls = scatter(i * 3.3) < 0.62;
    const speed = 3 + scatter(i) * 4.5;
    const length = 5 + scatter(i + 70) * 9;
    const cycle = rows + length + 6 + scatter(i + 20) * 16;
    const head = (t * speed + scatter(i + 5) * cycle) % cycle;
    for (let j = 0; j < rows; j++) {
      const behind = head - j;
      const lit = falls && behind >= 0 && behind < length;
      const to = lit && behind < 1.6 ? heads[i % 5] : rest;
      to.push([i * pitch + pitch / 2, j * pitch + pitch / 2, pitch * (lit ? 0.1 + 0.24 * (1 - behind / length) : 0.055)]);
    }
  }
  dots(pen, frame, rest, palette.dot);
  heads.forEach((list, i) => dots(pen, frame, list, palette.hues[i]));
}

function contours(pen: Pen, { width, height, time: t, palette, scale }: SceneFrame) {
  const cell = 16 * scale;
  const [cols, rows] = [Math.ceil(width / cell) + 1, Math.ceil(height / cell) + 1];
  const land = new Float32Array(cols * rows);
  for (let j = 0; j < rows; j++)
    for (let i = 0; i < cols; i++) {
      const [u, v] = [i * 16, j * 16];
      land[j * cols + i] =
        Math.sin(u * 0.0062 + t * 0.09) +
        Math.sin(v * 0.0083 - t * 0.07 + u * 0.002) +
        0.8 * Math.sin((u + v) * 0.0049 + t * 0.06) +
        0.55 * Math.sin(u * 0.0121 - v * 0.0094 + t * 0.05);
    }
  // Where each level crosses the sides of each cell, joined two by two.
  for (let line = 0; line <= 16; line++) {
    const level = -2.8 + line * 0.35;
    pen.beginPath();
    for (let j = 0; j < rows - 1; j++)
      for (let i = 0; i < cols - 1; i++) {
        const a = land[j * cols + i] - level;
        const b = land[j * cols + i + 1] - level;
        const c = land[(j + 1) * cols + i + 1] - level;
        const d = land[(j + 1) * cols + i] - level;
        const cuts: [number, number][] = [];
        if (a * b < 0) cuts.push([i + a / (a - b), j]);
        if (b * c < 0) cuts.push([i + 1, j + b / (b - c)]);
        if (d * c < 0) cuts.push([i + d / (d - c), j + 1]);
        if (a * d < 0) cuts.push([i, j + a / (a - d)]);
        for (let k = 0; k + 1 < cuts.length; k += 2) {
          pen.moveTo(cuts[k][0] * cell, cuts[k][1] * cell);
          pen.lineTo(cuts[k + 1][0] * cell, cuts[k + 1][1] * cell);
        }
      }
    const main = line % 4 === 0;
    pen.lineWidth = (main ? 1.9 : 1) * Math.max(scale, TILE);
    pen.strokeStyle = cssOf(main ? palette.hues[(line / 4) % 5] : palette.dot);
    pen.stroke();
  }
}

function hills(pen: Pen, { width, height, time: t, palette, scale }: SceneFrame) {
  pen.fillStyle = cssOf(palette.sun);
  pen.beginPath();
  pen.arc(width * 0.85, height * (0.2 + 0.02 * Math.sin(t * 0.12)), 46 * scale, 0, TAU);
  pen.fill();
  const layers = 5;
  for (let k = 0; k < layers; k++) {
    const base = height * (0.46 + 0.115 * k);
    const rise = height * (0.075 + 0.012 * k);
    const drift = t * (0.012 + 0.02 * k);
    const bend = (TAU * (1.1 + k * 0.45)) / (1200 * scale);
    pen.fillStyle = cssOf(blend(palette.ground, palette.hues[(k * 2) % 5], 0.2 + (0.8 * (k + 1)) / layers));
    pen.beginPath();
    pen.moveTo(0, height);
    for (let x = 0; x <= width + 6; x += 6) {
      const z = x * bend + drift + k * 1.9;
      pen.lineTo(x, base - rise * (0.62 * Math.sin(z) + 0.3 * Math.sin(z * 2.3 + k) + 0.1 * Math.sin(z * 5.1)));
    }
    pen.lineTo(width, height);
    pen.fill();
  }
}

/** x, y and size, as shares of the page, and which of the three colors. */
const LIGHTS: [number, number, number, number][] = [
  [0.22, 0.26, 0.62, 0],
  [0.74, 0.2, 0.58, 1],
  [0.5, 0.74, 0.66, 2],
  [0.9, 0.78, 0.5, 0],
  [0.08, 0.82, 0.5, 1],
];

function aurora(pen: Pen, { width, height, time: t, palette }: SceneFrame) {
  LIGHTS.forEach(([a, b, size, color], i) => {
    const x = width * (a + 0.13 * Math.sin(t * 0.1 + i * 2.1));
    const y = height * (b + 0.14 * Math.cos(t * 0.083 + i * 1.7));
    const glow = pen.createRadialGradient(x, y, 0, x, y, Math.max(width, height) * size * (0.86 + 0.14 * Math.sin(t * 0.07 + i)));
    for (let step = 0; step <= 10; step++) glow.addColorStop(step / 10, cssOf(palette.glows[color], +(0.85 * (1 - ease(step / 10))).toFixed(3)));
    pen.fillStyle = glow;
    pen.fillRect(0, 0, width, height);
  });
}

/** Boards come in steps of this many cells, so a page resized a little keeps the one it has. */
const BOARD_STEP = 16;

function colony(pen: Pen, frame: SceneFrame) {
  const { width, height, time, palette, scale, memory } = frame;
  const tile = scale < TILE;
  const pitch = tile ? 2.8 : 12 * scale;
  const [cols, rows] = [Math.ceil(width / pitch), Math.ceil(height / pitch)];
  // A phone's board stays its own width: one rounded up would have the gun half out of sight.
  const [w, h] = tile || cols < 38 ? [cols, rows] : [cols, rows].map((n) => Math.ceil(n / BOARD_STEP) * BOARD_STEP);
  if (memory.board?.life.cols !== w || memory.board.life.rows !== h) memory.board = new LivingBoard(w, h, time);
  const life = memory.board.at(time);
  const cells: Record<"dead" | "old" | "born", Dot[]> = { dead: [], old: [], born: [] };
  for (let row = 0; row < rows; row++)
    for (let col = 0; col < cols; col++) {
      const state = life.cell(col, row);
      if (state === "dead" && tile) continue;
      cells[state].push([col * pitch + pitch / 2, row * pitch + pitch / 2, pitch * (state === "dead" ? 0.07 : 0.42)]);
    }
  dots(pen, frame, cells.dead, palette.dot);
  dots(pen, frame, cells.old, palette.hues[0]);
  dots(pen, frame, cells.born, palette.hues[1]);
}

const DRAW: Record<SceneId, (pen: Pen, frame: SceneFrame) => void> = { tide, circle, drizzle, contours, hills, aurora, colony };

/** One frame of a scene on a canvas the size of `frame`, in its own pixels. */
export function drawScene(canvas: HTMLCanvasElement, id: SceneId, frame: SceneFrame) {
  const { width, height, palette, scale } = frame;
  const pen = canvas.getContext("2d");
  if (!pen || width < 1 || height < 1) return;
  // Soft color needs few pixels; dots and lines need the screen's, but no more than show.
  const density = id === "aurora" ? 0.25 : Math.min(globalThis.devicePixelRatio || 1, scale < TILE ? 2 : 1.5);
  const [w, h] = [Math.max(1, Math.round(width * density)), Math.max(1, Math.round(height * density))];
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  pen.setTransform(density, 0, 0, density, 0, 0);
  pen.fillStyle = cssOf(palette.ground);
  pen.fillRect(0, 0, width, height);
  DRAW[id](pen, frame);
}
