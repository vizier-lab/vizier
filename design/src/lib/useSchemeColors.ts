import { useSyncExternalStore } from "react";
import { AGENT_SLOTS, isHex, type AgentSlot, type AgentTokens } from "./agentFace";

// In AVATAR_COLORS' order, because a face picks its colours by position: the same order keeps each
// person's shape whatever the colours are. The middle three are palette hues, so faces take a
// scheme's own colours; a grey scheme's hues are its faint text, which keeps faces grey.
const FACE_ROLES = ["--vz-live", "--vz-ink", "--vz-hue-2", "--vz-hue-3", "--vz-hue-5", "--vz-border"];
const HUE_ROLES = ["--vz-hue-1", "--vz-hue-2", "--vz-hue-3", "--vz-hue-4", "--vz-hue-5"];

type Snapshot = { faces: string[] | null; hues: string[] | null; agent: AgentTokens | null };

let current: Snapshot = { faces: null, hues: null, agent: null };
let observer: MutationObserver | null = null;
let scheme: MediaQueryList | null = null;
const onSystemScheme = () => {
  if (refresh()) listeners.forEach((notify) => notify());
};
const listeners = new Set<() => void>();

/**
 * The agent colors and the ground and text they sit on, as the page resolves them now: from the
 * stylesheet or from a scheme, whichever is in force. Null where a value is not a hex color (no
 * stylesheet, as in a test), so a face then draws plain instead of guessing.
 */
function readAgent(style: CSSStyleDeclaration): AgentTokens | null {
  const value = (role: string) => style.getPropertyValue(role).trim();
  const slots = {} as Record<AgentSlot, string>;
  for (const slot of AGENT_SLOTS) {
    const hex = value(`--vz-agent-${slot}`);
    if (!isHex(hex)) return null;
    slots[slot] = hex;
  }
  const ground = value("--vz-ground");
  const text = value("--vz-text");
  return isHex(ground) && isHex(text) ? { slots, ground, text } : null;
}

/** What a scheme painted over the stylesheet; nulls where it painted nothing of that kind. */
function read(): Snapshot {
  const html = document.documentElement;
  const style = getComputedStyle(html);
  const agent = readAgent(style);
  const painted = (roles: string[]) => roles.some((role) => html.style.getPropertyValue(role));
  if (!painted(FACE_ROLES) && !painted(HUE_ROLES)) return { faces: null, hues: null, agent };
  const value = (role: string) => style.getPropertyValue(role).trim();
  const faces = painted(FACE_ROLES) ? FACE_ROLES.map(value) : null;
  // Hues that are all the faint grey are a scheme without a palette of its own: nothing to show.
  const faint = value("--vz-text-faint");
  const hues = painted(HUE_ROLES) && HUE_ROLES.some((role) => value(role) !== faint) ? HUE_ROLES.map(value) : null;
  return { faces, hues, agent };
}

/** Keeps the same arrays while nothing changed, as useSyncExternalStore requires. */
function refresh(): boolean {
  const next = read();
  const same = (a: string[] | null, b: string[] | null) => a?.join() === b?.join();
  const agentKey = (a: AgentTokens | null) => (a ? [...AGENT_SLOTS.map((slot) => a.slots[slot]), a.ground, a.text].join() : null);
  const sameAgent = agentKey(next.agent) === agentKey(current.agent);
  if (same(next.faces, current.faces) && same(next.hues, current.hues) && sameAgent) return false;
  current = {
    faces: same(next.faces, current.faces) ? current.faces : next.faces,
    hues: same(next.hues, current.hues) ? current.hues : next.hues,
    agent: sameAgent ? current.agent : next.agent,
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
    // With no explicit theme the stylesheet follows the system's, which changes no attribute.
    scheme = window.matchMedia?.("(prefers-color-scheme: dark)") ?? null;
    scheme?.addEventListener("change", onSystemScheme);
    if (refresh()) listeners.forEach((notify) => notify());
  }
  return () => {
    listeners.delete(listener);
    if (!listeners.size) {
      observer?.disconnect();
      observer = null;
      scheme?.removeEventListener("change", onSystemScheme);
      scheme = null;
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
 * Sigils read them here rather than from CSS so the default keeps its plain dots exactly.
 */
export function useSchemeHues(): string[] | null {
  return useSyncExternalStore(subscribe, () => snapshot().hues, () => null);
}

/**
 * The eight agent colors and the ground and text under them, as hex, for drawing a face. Null when
 * the page has none to read (server render, a test without the stylesheet): draw plain then.
 */
export function useAgentColors(): AgentTokens | null {
  return useSyncExternalStore(subscribe, () => snapshot().agent, () => null);
}
