// Which of the five palette hues a thing takes: picked from a stable key (an agent id, a tool
// category), so the same agent or category keeps its colour wherever it shows and across reloads.

/** Tailwind text colours for the hues, written out so the class names exist at build time. */
export const HUE_TEXT = ["text-hue-1", "text-hue-2", "text-hue-3", "text-hue-4", "text-hue-5"] as const;

/** 0 to 4, the same for the same key. */
export function hueIndex(key: string): number {
  let hash = 0;
  for (let i = 0; i < key.length; i++) hash = (hash * 31 + key.charCodeAt(i)) | 0;
  return Math.abs(hash) % HUE_TEXT.length;
}
