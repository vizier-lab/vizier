import { contrast, type Rgb } from "./color";
import { isLight, READABLE, wordsOn, type BackdropColors } from "./palette";

/** An SVG filter that puts a picture in the theme's light: a gamma, then a color matrix. */
export type Tone = { gamma: number; matrix: number[] };

const WEIGHTS = [0.2126, 0.7152, 0.0722];
const GAMMAS = [0.3, 0.36, 0.43, 0.5, 0.58, 0.66, 0.75, 0.85, 1, 1.15, 1.3, 1.5, 1.75, 2];
/** Every corner of the color cube, for a picture whose later frames nobody has looked at. */
const CORNERS: Rgb[] = [0, 1, 2, 3, 4, 5, 6, 7].map((n) => [n & 1 ? 255 : 0, n & 2 ? 255 : 0, n & 4 ? 255 : 0]);

const clamp = (v: number) => Math.min(1, Math.max(0, v));
const brightness = (c: number[]) => c[0] * WEIGHTS[0] + c[1] * WEIGHTS[1] + c[2] * WEIGHTS[2];

/** What the filter makes of one color. */
export function toned({ gamma, matrix }: Tone, color: Rgb): Rgb {
  const c = color.map((v) => (v / 255) ** gamma);
  return [0, 5, 10].map((row) => 255 * clamp(matrix[row] * c[0] + matrix[row + 1] * c[1] + matrix[row + 2] * c[2] + matrix[row + 4])) as Rgb;
}

/**
 * Fits a picture's brightness into the range where small words read on the theme, and keeps its
 * colors. `samples` are colors from the picture; `moving` when it has frames they don't cover.
 */
export function toneFor(samples: Rgb[], colors: BackdropColors, moving = false): Tone {
  const light = isLight(colors);
  const words = wordsOn(colors);
  const need = Math.min(READABLE, contrast(colors.panel, words) * 0.95);
  const pixels = samples.length ? samples : CORNERS;
  // The gamma that leaves a picture mostly light on a light page and mostly dark on a dark one.
  let gamma = 1;
  let [low, high] = [0, 1];
  for (gamma of GAMMAS) {
    const levels = pixels.map((c) => brightness(c.map((v) => (v / 255) ** gamma))).sort((a, b) => a - b);
    low = levels[Math.floor(levels.length * 0.02)];
    high = Math.max(levels[Math.min(levels.length - 1, Math.floor(levels.length * 0.98))], low + 0.15);
    const mean = levels.reduce((sum, y) => sum + clamp((y - low) / (high - low)), 0) / levels.length;
    if (mean <= (light ? 0.52 : 0.4)) break;
  }
  if (moving) [low, high] = [0, 1];
  const checked = moving ? [...pixels, ...CORNERS] : pixels;
  let tone: Tone = { gamma, matrix: [] };
  for (let k = 0; k < 40; k++) {
    const [from, to] = light ? [0.66 + k * 0.008, 0.985] : [0.015, 0.46 - k * 0.009];
    const range = (to - from) / (high - low);
    const color = light ? range * 1.25 + 0.12 : range * 1.05 + 0.05;
    const offset = from - range * low;
    tone = { gamma, matrix: [0, 1, 2].flatMap((row) => [...WEIGHTS.map((w, col) => (row === col ? color : 0) + (range - color) * w), 0, offset]) };
    if (checked.every((c) => contrast(toned(tone, c), words) >= need)) return tone;
  }
  // No range was narrow enough: the panel's own color is.
  return { gamma, matrix: colors.panel.flatMap((v) => [0, 0, 0, 0, v / 255]) };
}

/** The filter's matrix with its alpha row, as `feColorMatrix` takes it. */
export const matrixValues = (tone: Tone) => [...tone.matrix, 0, 0, 0, 1, 0].map((v) => +v.toFixed(4)).join(" ");
