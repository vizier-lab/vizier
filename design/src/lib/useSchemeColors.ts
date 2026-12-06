import { useSyncExternalStore } from "react";

// In AVATAR_COLORS' order, because a face picks its colours by position: the same order keeps each
// person's shape whatever the colours are. The middle three are palette hues, so faces take a
// scheme's own colours; a grey scheme's hues are its faint text, which keeps faces grey.
const FACE_ROLES = ["--vz-live", "--vz-ink", "--vz-hue-2", "--vz-hue-3", "--vz-hue-5", "--vz-border"];
const HUE_ROLES = ["--vz-hue-1", "--vz-hue-2", "--vz-hue-3", "--vz-hue-4", "--vz-hue-5"];

type Snapshot = { faces: string[] | null; hues: string[] | null };

let current: Snapshot = { faces: null, hues: null };
let observer: MutationObserver | null = null;
const listeners = new Set<() => void>();

/** What a scheme painted over the stylesheet; nulls where it painted nothing of that kind. */
function read(): Snapshot {
  const html = document.documentElement;
  const painted = (roles: string[]) => roles.some((role) => html.style.getPropertyValue(role));
  if (!painted(FACE_ROLES) && !painted(HUE_ROLES)) return { faces: null, hues: null };
  const style = getComputedStyle(html);
  const value = (role: string) => style.getPropertyValue(role).trim();
  const faces = painted(FACE_ROLES) ? FACE_ROLES.map(value) : null;
  // Hues that are all the faint grey are a scheme without a palette of its own: nothing to show.
  const faint = value("--vz-text-faint");
  const hues = painted(HUE_ROLES) && HUE_ROLES.some((role) => value(role) !== faint) ? HUE_ROLES.map(value) : null;
  return { faces, hues };
}

/** Keeps the same arrays while nothing changed, as useSyncExternalStore requires. */
function refresh(): boolean {
  const next = read();
  const same = (a: string[] | null, b: string[] | null) => a?.join() === b?.join();
  if (same(next.faces, current.faces) && same(next.hues, current.hues)) return false;
  current = {
    faces: same(next.faces, current.faces) ? current.faces : next.faces,
    hues: same(next.hues, current.hues) ? current.hues : next.hues,
  };
  return true;
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  // Avatars and sigils come in long lists, so they share one observer rather than having one each.
  if (!observer) {
    observer = new MutationObserver(() => {
      if (refresh()) listeners.forEach((notify) => notify());
    });
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["style", "data-theme"] });
    if (refresh()) listeners.forEach((notify) => notify());
  }
  return () => {
    listeners.delete(listener);
    if (!listeners.size) {
      observer?.disconnect();
      observer = null;
    }
  };
}

function snapshot() {
  // Without an observer nothing is keeping `current` up to date.
  if (!observer) refresh();
  return current;
}

/**
 * The colours for generated faces, which need real hex values, not CSS variables. Null when no scheme
 * has painted them, so the default look keeps its fixed face colours exactly.
 */
export function useSchemeColors(): string[] | null {
  return useSyncExternalStore(subscribe, () => snapshot().faces, () => null);
}

/**
 * The scheme's five palette hues, or null when it has none (Vizier, or a scheme with a grey accent).
 * Sigils read them here rather than from CSS so the default keeps its ink dots exactly.
 */
export function useSchemeHues(): string[] | null {
  return useSyncExternalStore(subscribe, () => snapshot().hues, () => null);
}
