import type { IconName } from "../../icons/map";

export type EmojiEntry = { emoji: string; name: string; keywords: string };
export type EmojiCategory = { name: string; icon: IconName; emoji: EmojiEntry[] };

export const DEFAULT_RECENT = ["👍", "❤️", "🎉", "😂", "🤔", "👀"];

/** Each category and the Unicode groups it holds. Regional indicators have no group, so they are left out. */
const CATEGORIES: { name: string; icon: IconName; groups: number[] }[] = [
  { name: "Smileys & people", icon: "smile", groups: [0, 1] },
  { name: "Animals & nature", icon: "paw", groups: [3] },
  { name: "Food & drink", icon: "utensils", groups: [4] },
  { name: "Activities", icon: "trophy", groups: [6] },
  { name: "Travel & places", icon: "plane", groups: [5] },
  { name: "Objects", icon: "lightbulb", groups: [7] },
  { name: "Symbols", icon: "heart", groups: [8] },
  { name: "Flags", icon: "flag", groups: [9] },
];

/**
 * The data marks some emoji that already show as pictures with a variation
 * selector. Without dropping it, a pick would not count with the same reaction
 * sent without one.
 */
const plain = (emoji: string) => emoji.replace(/^(\p{Emoji_Presentation})\uFE0F$/u, "$1");

let loading: Promise<EmojiCategory[]> | undefined;

/** The whole set, fetched as its own chunk the first time a picker opens. */
export function loadEmoji(): Promise<EmojiCategory[]> {
  loading ??= import("emojibase-data/en/compact.json").then(
    ({ default: data }) =>
      CATEGORIES.map(({ name, icon, groups }) => ({
        name,
        icon,
        emoji: data
          .filter((e) => e.group !== undefined && groups.includes(e.group))
          .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
          .map((e) => ({ emoji: plain(e.unicode), name: e.label, keywords: (e.tags ?? []).join(" ") })),
      })),
    (err) => {
      loading = undefined;
      throw err;
    },
  );
  return loading;
}

/** Every word of the query has to appear in the name or the keywords. */
export function searchEmoji(all: EmojiEntry[], query: string): EmojiEntry[] {
  const q = query.trim().toLowerCase();
  const words = q.split(/\s+/);
  return all.filter((e) => {
    const text = `${e.name} ${e.keywords}`.toLowerCase();
    return e.emoji === q || words.every((w) => text.includes(w));
  });
}
