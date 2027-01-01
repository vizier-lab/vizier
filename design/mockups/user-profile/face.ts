// A person's drawn face: DiceBear's Lorelei (CC0), drawn here and never asked of their server.
import { Avatar, Style } from "@dicebear/core";
import lorelei from "@dicebear/styles/lorelei.json";

const style = new Style(lorelei as never);
const nn = (n: number) => String(n).padStart(2, "0");
const many = (n: number) => Array.from({ length: n }, (_, i) => `variant${nn(i + 1)}`);

export const PARTS = {
  hair: many(48),
  eyes: many(24),
  eyebrows: many(13),
  mouth: [...Array.from({ length: 18 }, (_, i) => `happy${nn(i + 1)}`), ...Array.from({ length: 9 }, (_, i) => `sad${nn(i + 1)}`)],
  head: many(4),
  nose: many(6),
  glasses: many(5),
  beard: many(2),
  earrings: many(3),
  freckles: ["variant01"],
  hairAccessories: ["flowers"],
};
export type Part = keyof typeof PARTS;
/** The parts a face can go without. */
export const OPTIONAL: Part[] = ["glasses", "beard", "earrings", "freckles", "hairAccessories"];

export const GROUNDS = { Grey: "#e4e4e7", Sand: "#eadfca", Rose: "#f0cfd0", Peach: "#f3cfb3", Mint: "#c5e3d1", Sky: "#c4dbee", Lilac: "#d8cfee", Ink: "#3f3f46" };
export const HAIRS = { Black: "#000000", Brown: "#4a2c1d", Chestnut: "#8a4b2a", Ginger: "#c8602b", Blond: "#d9ab55", Silver: "#a1a1aa", Plum: "#6d3a5d", Blue: "#33558f" };
export const SKINS = { Paper: "#ffffff", Porcelain: "#f8e3d4", Sand: "#ecc8a5", Honey: "#d6a272", Almond: "#b57e50", Umber: "#8b5a38", Cocoa: "#64402b" };

export type Look = { [P in Part]: string | null } & { ground: string; hairColor: string; skin: string };

/** Left out of a face nobody chose: bald or covered, closed or winking, angry or worried. */
const HELD: Partial<Record<Part, string[]>> = {
  hair: ["25", "27", "28", "34", "40", "41", "45"],
  eyes: ["01", "03", "09", "15", "18", "19", "22"],
  eyebrows: ["01", "04", "06", "08", "11", "13"],
  mouth: ["07", "08", "09", "11", "12", "14", "15", "16", "17", "18"],
};
/** What a face is before its person changes it: always the same for the same id, and calm. `any` draws from every part, for Shuffle. */
export function lookOf(id: string, any = false): Look {
  let h = 2166136261;
  for (const c of id) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  const next = () => { h = Math.imul(h ^ (h >>> 15), 2246822519) + 1013904223; h ^= h >>> 13; return (h >>> 0) / 4294967296; };
  next();
  const of = <T,>(l: T[]) => l[Math.floor(next() * l.length)];
  const pick = (part: Part) => of(PARTS[part].filter((v) => any || (!v.startsWith("sad") && !HELD[part]?.includes(v.slice(-2)))));
  return {
    hair: pick("hair"), eyes: pick("eyes"), eyebrows: pick("eyebrows"), mouth: pick("mouth"), head: of(PARTS.head), nose: of(PARTS.nose),
    glasses: next() < 0.25 ? of(PARTS.glasses) : null, beard: any && next() < 0.2 ? of(PARTS.beard) : null, earrings: next() < 0.1 ? of(PARTS.earrings) : null, freckles: next() < 0.1 ? "variant01" : null, hairAccessories: null,
    ground: GROUNDS.Grey, hairColor: HAIRS.Black, skin: SKINS.Paper,
  };
}

const drawn = new Map<string, string>();
/** `wide` shows the shoulders, for a large picture; closer, a face still reads at 22px. */
export function draw(look: Look, wide = false): string {
  const key = JSON.stringify(look) + wide;
  let uri = drawn.get(key);
  if (uri) return uri;
  const options: Record<string, unknown> = { backgroundColor: [look.ground], hairColor: [look.hairColor], skinColor: [look.skin], scale: wide ? 1.12 : 1.35, translateY: wide ? 3 : 6 };
  for (const part of Object.keys(PARTS) as Part[]) {
    options[`${part}Probability`] = look[part] ? 100 : 0;
    if (look[part]) options[`${part}Variant`] = [look[part]];
  }
  uri = new Avatar(style, options as never).toDataUri();
  drawn.set(key, uri);
  return uri;
}
