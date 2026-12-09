/**
 * What the person does on the card's page while they drive it, in the page's own CSS pixels.
 * The app replays it as the browser's input, so the page sees a person.
 */
export type PageInput =
  | {
      kind: "mouse";
      type: "down" | "up" | "move";
      x: number;
      y: number;
      button: "none" | "left" | "middle" | "right";
      /** Buttons held, as `MouseEvent.buttons`. */
      buttons: number;
      clickCount: number;
      modifiers: number;
    }
  | { kind: "wheel"; x: number; y: number; dx: number; dy: number; modifiers: number }
  | {
      kind: "key";
      type: "down" | "up";
      key: string;
      code: string;
      keyCode: number;
      /** The character typed, when the key types one. */
      text?: string;
      modifiers: number;
    }
  | { kind: "text"; text: string };

export type KeyInput = Extract<PageInput, { kind: "key" }>;

type Modifiers = Pick<KeyboardEvent, "altKey" | "ctrlKey" | "metaKey" | "shiftKey">;

/** Alt 1, Control 2, Meta 4, Shift 8, as the browser's input wants them. */
export function modifiers(e: Modifiers): number {
  return (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.metaKey ? 4 : 0) | (e.shiftKey ? 8 : 0);
}

/** A point on the drawn page, in the page's pixels. The picture fills the viewport. */
export function pagePoint(
  client: { x: number; y: number },
  box: { left: number; top: number; width: number; height: number },
  page: { width: number; height: number },
): { x: number; y: number } {
  const scale = (offset: number, size: number, whole: number) =>
    size > 0 ? Math.round(Math.min(whole, Math.max(0, (offset / size) * whole))) : 0;
  return { x: scale(client.x - box.left, box.width, page.width), y: scale(client.y - box.top, box.height, page.height) };
}

const BUTTONS = ["left", "middle", "right"] as const;

export function mouseButton(button: number): "none" | "left" | "middle" | "right" {
  return BUTTONS[button] ?? "none";
}

/** A key as the page should get it. Characters typed with Control or Meta are shortcuts, not text. */
export function keyInput(
  e: Modifiers & Pick<KeyboardEvent, "key" | "code" | "keyCode">,
  type: "down" | "up",
): KeyInput {
  const typesText = type === "down" && [...e.key].length === 1 && !e.ctrlKey && !e.metaKey;
  return {
    kind: "key",
    type,
    key: e.key,
    code: e.code,
    keyCode: e.keyCode,
    text: typesText ? e.key : e.key === "Enter" && type === "down" ? "\r" : undefined,
    modifiers: modifiers(e),
  };
}

/** The largest of the boxes the page is drawn in, in device pixels: what the picture should be sized to. */
export function viewSize(
  boxes: Array<{ width: number; height: number } | undefined>,
  pixelRatio: number,
): { width: number; height: number } | undefined {
  const drawn = boxes.filter((box): box is { width: number; height: number } => !!box && box.width > 0 && box.height > 0);
  if (!drawn.length) return undefined;
  const ratio = pixelRatio > 0 ? pixelRatio : 1;
  return {
    width: Math.round(Math.max(...drawn.map((box) => box.width)) * ratio),
    height: Math.round(Math.max(...drawn.map((box) => box.height)) * ratio),
  };
}
