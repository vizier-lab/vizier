import { useEffect, useId, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "./cx";

/** How long a card outlives the pointer, so the next one shows its own at once. */
const LINGER = 120;

export type HoverCardOptions = {
  /** What under the pointer has a card, if anything. */
  find: (target: EventTarget | null) => HTMLElement | null;
  /** What the keyboard reaches that has a card, as a selector. */
  focusable: string;
  /** How long the pointer rests there first, in ms. */
  rest: (on: HTMLElement) => number;
  /** Where its card goes in the window; nothing when it has none after all. */
  place: (on: HTMLElement) => CSSProperties | null;
  /** The card itself. */
  card: (on: HTMLElement) => ReactNode;
};

type Shown = { on: HTMLElement; at: CSSProperties; swapped: boolean };

/**
 * One card for the whole page, beside whatever the pointer rests on or the keyboard reaches. While one
 * shows, the next swaps it at once. It holds nothing to press, so it never takes the pointer; a press,
 * a scroll or Escape puts it away. Touch gets none. Render what it returns once, after the content.
 */
export function useHoverCard(options: HoverCardOptions): ReactNode {
  const tip = useId();
  const [shown, setShown] = useState<Shown | null>(null);
  const latest = useRef(options);
  latest.current = options;

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let current: HTMLElement | null = null;
    // What the pointer is on, waited for or already put away: it asks again only once left.
    let over: HTMLElement | null = null;

    const hide = () => {
      clearTimeout(timer);
      if (!current) return;
      current.removeAttribute("aria-describedby");
      current = null;
      setShown(null);
    };
    const show = (on: HTMLElement) => {
      // A menu open elsewhere has the person's attention, and may be where the card would go.
      const menu = document.querySelector("[role=menu]");
      const at = on.isConnected && !(menu && !menu.contains(on)) ? latest.current.place(on) : null;
      if (!at) return hide();
      const swapped = !!current;
      current?.removeAttribute("aria-describedby");
      current = on;
      on.setAttribute("aria-describedby", tip);
      setShown({ on, at, swapped });
    };
    const reach = (on: HTMLElement) => {
      clearTimeout(timer);
      if (on === current) return;
      if (current) show(on);
      else timer = setTimeout(() => show(on), latest.current.rest(on));
    };
    const leave = () => {
      clearTimeout(timer);
      if (current) timer = setTimeout(hide, LINGER);
    };

    const pointer = (e: PointerEvent) => {
      // Touch has no hover, and a held button is a drag or a selection.
      if (e.pointerType === "touch" || e.buttons) return;
      const on = latest.current.find(e.target);
      if (on === over) return;
      over = on;
      if (on) reach(on);
      else leave();
    };
    const gone = (e: PointerEvent) => {
      if (e.relatedTarget) return;
      over = null;
      leave();
    };
    const focus = (e: FocusEvent) => {
      if (e.target instanceof HTMLElement && e.target.matches(latest.current.focusable) && e.target.matches(":focus-visible")) {
        const on = latest.current.find(e.target);
        if (on) reach(on);
      }
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && hide();
    // Only a scroll that moves this one: a reply streaming elsewhere scrolls the chat all the time.
    const scroll = (e: Event) => current && e.target instanceof Node && e.target.contains(current) && hide();

    document.addEventListener("pointerover", pointer);
    document.addEventListener("pointerout", gone);
    document.addEventListener("pointerdown", hide, true);
    document.addEventListener("focusin", focus);
    document.addEventListener("focusout", hide);
    window.addEventListener("keydown", key);
    window.addEventListener("scroll", scroll, true);
    window.addEventListener("blur", hide);
    return () => {
      hide();
      document.removeEventListener("pointerover", pointer);
      document.removeEventListener("pointerout", gone);
      document.removeEventListener("pointerdown", hide, true);
      document.removeEventListener("focusin", focus);
      document.removeEventListener("focusout", hide);
      window.removeEventListener("keydown", key);
      window.removeEventListener("scroll", scroll, true);
      window.removeEventListener("blur", hide);
    };
  }, [tip]);

  if (!shown) return null;
  return createPortal(
    // The card itself fades, not what holds it: glass inside something fading has nothing to blur.
    <div
      role="tooltip"
      id={tip}
      data-no-portrait
      style={{ position: "fixed", zIndex: 70, ...shown.at }}
      className={cx("pointer-events-none", !shown.swapped && "*:animate-fade-in motion-reduce:*:animate-none")}
    >
      {options.card(shown.on)}
    </div>,
    // A modal's own layer would hide it in the body.
    shown.on.closest("dialog") ?? document.body,
  );
}
