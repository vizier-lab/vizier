import { DEFAULT_RECENT } from "./emoji";

const KEY = "vizier.emoji.recent";
const MAX = 16;

/** The emoji picked on this device, most recent first. Storage can be refused, so it never throws. */
export function readRecent(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (Array.isArray(stored)) return stored.filter((e): e is string => typeof e === "string");
  } catch {
    // Unreadable: start from the defaults.
  }
  return DEFAULT_RECENT;
}

export function rememberEmoji(emoji: string) {
  try {
    localStorage.setItem(KEY, JSON.stringify([emoji, ...readRecent().filter((e) => e !== emoji)].slice(0, MAX)));
  } catch {
    // Not remembered, which costs nothing but the shortcut.
  }
}
