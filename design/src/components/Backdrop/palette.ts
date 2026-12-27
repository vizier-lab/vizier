import { blend, contrast, luminance, parseHex, type Rgb } from "./color";

/** The theme's own colors a background is made from, as the page resolves them. */
export type BackdropColors = {
  panel: Rgb;
  text: Rgb;
  soft: Rgb;
  faint: Rgb;
  edge: Rgb;
  unlit: Rgb;
  hues: Rgb[];
  charts: Rgb[];
};

const TOKENS = {
  panel: "--vz-panel",
  text: "--vz-text",
  soft: "--vz-text-soft",
  faint: "--vz-text-faint",
  edge: "--vz-border-hover",
  unlit: "--vz-unlit",
} as const;
const HUES = [1, 2, 3, 4, 5].map((n) => `--vz-hue-${n}`);
const CHARTS = [1, 2, 3].map((n) => `--vz-chart-${n}`);

const HEX = /^#[0-9a-f]{6}$/i;

/** Null where a color can't be read (no stylesheet, as in a test): nothing is drawn then. */
export function readColors(style: Pick<CSSStyleDeclaration, "getPropertyValue">): BackdropColors | null {
  const read = (name: string) => style.getPropertyValue(name).trim();
  if (![...Object.values(TOKENS), ...HUES, ...CHARTS].every((name) => HEX.test(read(name)))) return null;
  const named = Object.fromEntries(Object.entries(TOKENS).map(([key, name]) => [key, parseHex(read(name))])) as Record<keyof typeof TOKENS, Rgb>;
  return { ...named, hues: HUES.map((n) => parseHex(read(n))), charts: CHARTS.map((n) => parseHex(read(n))) };
}

export const isLight = (colors: BackdropColors) => luminance(colors.panel) > luminance(colors.text);

/** Small words over a background aim for this against the plain panel, so there is room to draw behind them. */
const ROOM = 7.5;
/** And keep at least this against whatever is drawn. */
export const READABLE = 4.8;

/**
 * The color of small words over a background: the theme's soft text, moved toward its main text where
 * the theme's own contrast is low.
 */
export function wordsOn(colors: BackdropColors): Rgb {
  let amount = 0;
  while (amount < 1 && contrast(colors.panel, blend(colors.soft, colors.text, amount)) < ROOM) amount += 0.05;
  return blend(colors.soft, colors.text, Math.min(1, amount));
}

/** `color` laid on the panel as strongly as it can be, up to `most`, while small words still read on it. */
export function quieted(colors: BackdropColors, color: Rgb, most = 1): Rgb {
  const words = wordsOn(colors);
  const need = Math.min(READABLE, contrast(colors.panel, words) * 0.95);
  let amount = most;
  while (amount > 0.04 && contrast(blend(colors.panel, color, amount), words) < need) amount -= 0.02;
  return blend(colors.panel, color, amount);
}

export type ScenePalette = {
  ground: Rgb;
  dot: Rgb;
  /** Five, from the theme's palette, or all grey in a theme that has none. */
  hues: Rgb[];
  /** Three, always in color. */
  glows: Rgb[];
  sun: Rgb;
};

export function scenePalette(colors: BackdropColors): ScenePalette {
  const light = isLight(colors);
  // Hues that are all the faint grey are a theme without a palette of its own.
  const grey = colors.hues.every((hue) => hue.join() === colors.faint.join());
  return {
    ground: colors.panel,
    dot: quieted(colors, colors.edge, light ? 0.55 : 0.9),
    hues: colors.hues.map((hue) => quieted(colors, grey ? colors.edge : hue, light ? 0.62 : 0.5)),
    glows: colors.charts.map((chart) => quieted(colors, chart, 0.62)),
    sun: quieted(colors, grey ? colors.edge : colors.charts[1], 0.75),
  };
}
