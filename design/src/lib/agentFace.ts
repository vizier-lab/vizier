// What an agent's face is made of: its profile, the colors a theme gives the eight slots, and the
// two rules that turn them into pixels (dots in the theme's lightest or darkest, five tones for the
// other styles). Pure, so the rules are tested without a browser.

import { PLAIN_SIGIL } from "../tokens/plainSigil";

export const PROFILE_STYLES = ["sigil", "bauhaus", "ring", "pixel"] as const;
export type ProfileStyle = (typeof PROFILE_STYLES)[number];

export const STYLE_LABEL: Record<ProfileStyle, string> = {
  sigil: "Sigil",
  bauhaus: "Bauhaus",
  ring: "Ring",
  pixel: "Pixel",
};

/** The base16 accent slots, in the order a palette lists them. */
export const AGENT_SLOTS = ["red", "orange", "yellow", "green", "cyan", "blue", "purple", "magenta"] as const;
export type AgentSlot = (typeof AGENT_SLOTS)[number];
export type ProfileColor = "plain" | AgentSlot;

export const COLOR_LABEL: Record<ProfileColor, string> = {
  plain: "Plain",
  red: "Red",
  orange: "Orange",
  yellow: "Yellow",
  green: "Green",
  cyan: "Cyan",
  blue: "Blue",
  purple: "Purple",
  magenta: "Magenta",
};

/** How an agent's generated face looks. Anything left out takes its default. */
export type AgentProfile = {
  /** Defaults to the sigil. */
  style?: ProfileStyle;
  /** Defaults to plain: a sigil is then black on white, or white on black in a dark theme. */
  color?: ProfileColor;
  /** The text the pattern is drawn from; defaults to the agent's id. */
  seed?: string;
};

/** The longest seed the server stores. */
export const SEED_MAX = 64;

/** What a theme gives the slots, and the two colors the dots and plain faces are made from. */
export type AgentTokens = {
  slots: Record<AgentSlot, string>;
  /** The page's ground. */
  ground: string;
  /** The page's text. */
  text: string;
};

/** A seed that is not the one shown, so Reroll always changes the face. */
export function newSeed(avoid?: string): string {
  for (;;) {
    const seed = Math.random().toString(36).slice(2, 8);
    if (seed.length >= 4 && seed !== avoid) return seed;
  }
}

/** A color for a new agent: one of the eight slots, never plain. */
export function randomSlot(): AgentSlot {
  return AGENT_SLOTS[Math.floor(Math.random() * AGENT_SLOTS.length)];
}

// ---- color math, on #rrggbb --------------------------------------------------------------------

function parseHex(hex: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const full = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
  const n = parseInt(full, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Whether a computed custom property is a color this module can read. */
export const isHex = (value: string) => parseHex(value) !== null;

function luminance(hex: string): number {
  const c = parseHex(hex) ?? [0, 0, 0];
  const [r, g, b] = c.map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio of two colors. */
export function contrastRatio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** `a` moved `t` of the way to `b`. */
export function mixHex(a: string, b: string, t: number): string {
  const x = parseHex(a) ?? [0, 0, 0];
  const y = parseHex(b) ?? [0, 0, 0];
  return "#" + x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, "0")).join("");
}

// ---- the rules ---------------------------------------------------------------------------------

/** The two ends of the theme: its lighter and its darker of ground and text. */
export function themeEnds({ ground, text }: Pick<AgentTokens, "ground" | "text">): { light: string; dark: string } {
  return luminance(ground) >= luminance(text) ? { light: ground, dark: text } : { light: text, dark: ground };
}

/**
 * A plain sigil's ground and dots: black on white in a light theme, white on black in a dark one.
 * Vizier's own neutrals rather than the theme's, whose text and ground are often tinted.
 */
export function plainSigil({ ground, text }: Pick<AgentTokens, "ground" | "text">): { ground: string; dots: string } {
  return luminance(ground) >= luminance(text) ? PLAIN_SIGIL.light : PLAIN_SIGIL.dark;
}

/** The least contrast a dot needs against the color behind it to be seen. */
export const DOT_CONTRAST = 3;

/**
 * The color of the dots on a shade: the theme's lightest, unless it falls under 3:1 there, then its
 * darkest. A shade that neither reaches is a theme problem, which the scheme tests catch.
 */
export function dotColor(shade: string, light: string, dark: string): string {
  if (contrastRatio(light, shade) >= DOT_CONTRAST) return light;
  return contrastRatio(dark, shade) > contrastRatio(light, shade) ? dark : light;
}

/** The best contrast either end of the theme gives a shade; a theme's colors must keep this at 3:1. */
export function dotContrast(shade: string, ground: string, text: string): number {
  const { light, dark } = themeEnds({ ground, text });
  return contrastRatio(dotColor(shade, light, dark), shade);
}

/** The five tones a non-sigil style is drawn in: the shade, its tints and shades, and the lightest. */
export function toneRamp(shade: string | null, tokens: Pick<AgentTokens, "ground" | "text">): string[] {
  const { light, dark } = themeEnds(tokens);
  if (!shade) {
    const { text, ground } = tokens;
    return [text, mixHex(text, ground, 0.35), mixHex(text, ground, 0.6), mixHex(text, ground, 0.82), mixHex(text, ground, 0.92)];
  }
  return [shade, mixHex(shade, light, 0.45), mixHex(shade, dark, 0.4), mixHex(shade, light, 0.75), light];
}

/** The profile with its defaults filled in. */
export function resolveProfile(profile: AgentProfile | undefined, agentId: string): Required<AgentProfile> {
  return {
    style: profile?.style ?? "sigil",
    color: profile?.color ?? "plain",
    seed: profile?.seed ?? agentId,
  };
}
