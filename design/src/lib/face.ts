// lint-tokens-exempt: a face is a picture, drawn with colors of its own whatever the theme.
import { Avatar, Style } from "@dicebear/core/lite";
import lorelei from "@dicebear/styles/lorelei.json";

// A person's drawn face: Lorelei by Lisa Wischofsky (CC0), drawn here by DiceBear's library and
// never asked of its server, so a face works offline and tells nobody who is looked at.
const style = new Style(lorelei as never);

const numbered = (name: string, count: number) => Array.from({ length: count }, (_, i) => `${name}${String(i + 1).padStart(2, "0")}`);

/** Every part and its drawings, by the names a saved face carries. */
export const FACE_PARTS = {
  hair: numbered("variant", 48),
  eyes: numbered("variant", 24),
  eyebrows: numbered("variant", 13),
  mouth: [...numbered("happy", 18), ...numbered("sad", 9)],
  head: numbered("variant", 4),
  nose: numbered("variant", 6),
  glasses: numbered("variant", 5),
  beard: numbered("variant", 2),
  earrings: numbered("variant", 3),
  freckles: numbered("variant", 1),
  hair_accessories: ["flowers"],
} as const satisfies Record<string, readonly string[]>;
export type FacePart = keyof typeof FACE_PARTS;

/** The parts a face can go without. */
export const OPTIONAL_PARTS = ["glasses", "beard", "earrings", "freckles", "hair_accessories"] as const satisfies readonly FacePart[];
export type OptionalPart = (typeof OPTIONAL_PARTS)[number];
export const isOptional = (part: FacePart): part is OptionalPart => (OPTIONAL_PARTS as readonly FacePart[]).includes(part);

export const FACE_GROUNDS = { Grey: "#e4e4e7", Sand: "#eadfca", Rose: "#f0cfd0", Peach: "#f3cfb3", Mint: "#c5e3d1", Sky: "#c4dbee", Lilac: "#d8cfee", Ink: "#3f3f46" };
export const FACE_HAIRS = { Black: "#000000", Brown: "#4a2c1d", Chestnut: "#8a4b2a", Ginger: "#c8602b", Blond: "#d9ab55", Silver: "#a1a1aa", Plum: "#6d3a5d", Blue: "#33558f" };
export const FACE_SKINS = { Paper: "#ffffff", Porcelain: "#f8e3d4", Sand: "#ecc8a5", Honey: "#d6a272", Almond: "#b57e50", Umber: "#8b5a38", Cocoa: "#64402b" };

/** A drawn face, as the server keeps it: a name for every part, a hex for every color. */
export type Look = Record<Exclude<FacePart, OptionalPart>, string> & { [P in OptionalPart]?: string | null } & { ground: string; hair_color: string; skin: string };

/** Left out of a face nobody chose: bald or covered, closed or winking, angry or worried. */
const HELD: Partial<Record<FacePart, string[]>> = {
  hair: ["25", "27", "28", "34", "40", "41", "45"],
  eyes: ["01", "03", "09", "15", "18", "19", "22"],
  eyebrows: ["01", "04", "06", "08", "11", "13"],
  mouth: ["07", "08", "09", "11", "12", "14", "15", "16", "17", "18"],
};

// Changing anything in here changes the face of everyone who never chose one.
function pickLook(seed: string, any: boolean): Look {
  let h = 2166136261;
  for (const c of seed) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  const next = () => {
    h = Math.imul(h ^ (h >>> 15), 2246822519) + 1013904223;
    h ^= h >>> 13;
    return (h >>> 0) / 4294967296;
  };
  next();
  const of = (list: readonly string[]) => list[Math.floor(next() * list.length)]!;
  const pick = (part: FacePart) => of(FACE_PARTS[part].filter((v) => any || (!v.startsWith("sad") && !HELD[part]?.includes(v.slice(-2)))));
  return {
    hair: pick("hair"),
    eyes: pick("eyes"),
    eyebrows: pick("eyebrows"),
    mouth: pick("mouth"),
    head: of(FACE_PARTS.head),
    nose: of(FACE_PARTS.nose),
    glasses: next() < 0.25 ? of(FACE_PARTS.glasses) : null,
    beard: any && next() < 0.2 ? of(FACE_PARTS.beard) : null,
    earrings: next() < 0.1 ? of(FACE_PARTS.earrings) : null,
    freckles: next() < 0.1 ? "variant01" : null,
    hair_accessories: null,
    ground: FACE_GROUNDS.Grey,
    hair_color: FACE_HAIRS.Black,
    skin: FACE_SKINS.Paper,
  };
}

/** The face of someone who never chose one: always the same for the same account id, and calm. */
export const defaultLook = (userId: string): Look => pickLook(userId, false);

/** Another face, from every part there is. The colors chosen stay. */
export const shuffledLook = (look: Look): Look => ({ ...pickLook(String(Math.random()), true), ground: look.ground, hair_color: look.hair_color, skin: look.skin });

const knows = (part: FacePart, value: string) => (FACE_PARTS[part] as readonly string[]).includes(value);

/** The face to draw for an account: the saved one, with its default for a part this version doesn't know. */
export function lookOf(userId: string, saved?: Look | null): Look {
  const own = defaultLook(userId);
  if (!saved) return own;
  const look = { ...saved };
  for (const part of Object.keys(FACE_PARTS) as FacePart[]) {
    const value = look[part];
    if (value && !knows(part, value)) Object.assign(look, { [part]: isOptional(part) ? null : own[part] });
  }
  return look;
}

// DiceBear's own name where it differs from the one a face is saved with.
const DRAWN_AS: Partial<Record<FacePart, string>> = { hair_accessories: "hairAccessories" };
const KEPT = 500;
const drawn = new Map<string, string>();

/** The face as a picture's address. `wide` shows the shoulders, for a large one; closer, it still reads at 22px. */
export function drawFace(look: Look, { wide = false }: { wide?: boolean } = {}): string {
  const parts = Object.keys(FACE_PARTS) as FacePart[];
  const key = [wide, ...parts.map((part) => look[part] ?? ""), look.ground, look.hair_color, look.skin].join();
  const known = drawn.get(key);
  if (known) return known;
  const options: Record<string, unknown> = {
    backgroundColor: [look.ground],
    hairColor: [look.hair_color],
    skinColor: [look.skin],
    scale: wide ? 1.12 : 1.35,
    translateY: wide ? 3 : 6,
  };
  for (const part of parts) {
    const name = DRAWN_AS[part] ?? part;
    options[`${name}Probability`] = look[part] ? 100 : 0;
    if (look[part]) options[`${name}Variant`] = [look[part]];
  }
  const uri = new Avatar(style, options as never).toDataUri();
  // The editor draws hundreds of faces that are never seen again.
  if (drawn.size >= KEPT) drawn.delete(drawn.keys().next().value!);
  drawn.set(key, uri);
  return uri;
}
