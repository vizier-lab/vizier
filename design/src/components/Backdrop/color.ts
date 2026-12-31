// lint-tokens-exempt: colour maths, not styling.
/** Red, green and blue, 0 to 255. */
export type Rgb = [number, number, number];

export const parseHex = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.trim().slice(i, i + 2), 16)) as Rgb;

/** `amount` of the way from `from` to `to`. */
export const blend = (from: Rgb, to: Rgb, amount: number): Rgb => from.map((v, i) => v + (to[i] - v) * amount) as Rgb;

export const cssOf = (color: Rgb, alpha = 1) => `rgb(${color.map(Math.round).join(" ")} / ${alpha})`;

const linear = (v: number) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4);

export const luminance = ([r, g, b]: Rgb) => 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);

/** WCAG contrast between two colors, 1 to 21. */
export function contrast(a: Rgb, b: Rgb): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** 0 to 1 with no edge at either end. */
export const ease = (t: number) => {
  const x = Math.min(1, Math.max(0, t));
  return x * x * (3 - 2 * x);
};
