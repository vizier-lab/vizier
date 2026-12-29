import { createContext, useContext, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "../../lib/cx";

/** The card's size: 5:7, a trading card's. */
export const PORTRAIT_SIZE = { width: 240, height: 336 };
/** How long the pointer rests on a face or a name in text before its card. */
export const PORTRAIT_REST = 400;
/** The same on something that is the agent, such as its tile on the rail, which has no other label. */
export const PORTRAIT_REST_TILE = 200;
/** How long a card outlives the pointer, so the next face shows its own at once. */
const LINGER = 120;
const GAP = 10;
const MARGIN = 8;

const Showing = createContext(false);

/** Whether faces and names show a portrait here, so a tooltip with only the name can stay away. */
export const usePortraits = () => useContext(Showing);

/** The whole of what says this agent: a face inside its tile, or a face and its name, count as one. */
function agentAt(target: EventTarget | null): HTMLElement | null {
  let found = target instanceof Element ? target.closest<HTMLElement>("[data-agent]") : null;
  if (!found?.dataset.agent || found.closest("[data-no-portrait]")) return null;
  for (let up = found.parentElement?.closest<HTMLElement>("[data-agent]"); up?.dataset.agent === found.dataset.agent; up = up?.parentElement?.closest<HTMLElement>("[data-agent]")) found = up!;
  return found;
}

/** Right of the face, or left of it where there is no room; beside the whole menu when it is in one. */
function place(face: HTMLElement) {
  const at = face.getBoundingClientRect();
  const box = (face.closest("[data-floating], [role=menu], [role=listbox]") ?? face).getBoundingClientRect();
  const { width, height } = PORTRAIT_SIZE;
  const right = box.right + GAP;
  const left = right + width + MARGIN <= window.innerWidth ? right : box.left - GAP - width;
  return {
    left: Math.max(MARGIN, Math.min(left, window.innerWidth - width - MARGIN)),
    top: Math.max(MARGIN, Math.min(at.top - MARGIN, window.innerHeight - height - MARGIN)),
  };
}

type Shown = { id: string; face: HTMLElement; left: number; top: number; swapped: boolean };

export type AgentPortraitsProps = {
  /** An agent's `AgentPortrait`; nothing for an id that is not one the person can see. */
  cardFor: (agentId: string) => ReactNode;
  children: ReactNode;
};

/**
 * Shows an agent's portrait beside any face or name of it below this: once the pointer rests there,
 * or when the keyboard reaches something that is the agent. Everything marked `data-agent` counts,
 * which `Sigil` and `AgentName` are by themselves; `data-no-portrait` on a parent leaves out a place
 * where a face is being chosen. While one shows, the next face swaps it at once. It holds nothing to
 * press, so it never takes the pointer; a press, a scroll or Escape puts it away. Touch gets none.
 */
export function AgentPortraits({ cardFor, children }: AgentPortraitsProps) {
  const tip = useId();
  const [shown, setShown] = useState<Shown | null>(null);
  const cards = useRef(cardFor);
  cards.current = cardFor;

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let current: HTMLElement | null = null;
    // The face the pointer is on, waited for or already put away: it asks again only once left.
    let over: HTMLElement | null = null;

    const hide = () => {
      clearTimeout(timer);
      if (!current) return;
      current.removeAttribute("aria-describedby");
      current = null;
      setShown(null);
    };
    const show = (face: HTMLElement) => {
      const id = face.dataset.agent!;
      // A menu open elsewhere has the person's attention, and may be where the card would go.
      const menu = document.querySelector("[role=menu]");
      if (!face.isConnected || (menu && !menu.contains(face)) || !cards.current(id)) return hide();
      const swapped = !!current;
      current?.removeAttribute("aria-describedby");
      current = face;
      face.setAttribute("aria-describedby", tip);
      setShown({ id, face, swapped, ...place(face) });
    };
    const reach = (face: HTMLElement) => {
      clearTimeout(timer);
      if (face === current) return;
      if (current) show(face);
      else timer = setTimeout(() => show(face), face.matches("a, button") ? PORTRAIT_REST_TILE : PORTRAIT_REST);
    };
    const leave = () => {
      clearTimeout(timer);
      if (current) timer = setTimeout(hide, LINGER);
    };

    const pointer = (e: PointerEvent) => {
      // Touch has no hover, and a held button is a drag or a selection.
      if (e.pointerType === "touch" || e.buttons) return;
      const face = agentAt(e.target);
      if (face === over) return;
      over = face;
      if (face) reach(face);
      else leave();
    };
    const gone = (e: PointerEvent) => {
      if (e.relatedTarget) return;
      over = null;
      leave();
    };
    const focus = (e: FocusEvent) => {
      if (e.target instanceof HTMLElement && e.target.matches("[data-agent]:focus-visible")) {
        const face = agentAt(e.target);
        if (face) reach(face);
      }
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && hide();
    // Only a scroll that moves this face: a reply streaming elsewhere scrolls the chat all the time.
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

  return (
    <Showing.Provider value>
      {children}
      {shown &&
        createPortal(
          // The card itself fades, not what holds it: glass inside something fading has nothing to blur.
          <div
            role="tooltip"
            id={tip}
            data-no-portrait
            style={{ position: "fixed", left: shown.left, top: shown.top, zIndex: 70 }}
            className={cx("pointer-events-none", !shown.swapped && "*:animate-fade-in motion-reduce:*:animate-none")}
          >
            {cardFor(shown.id)}
          </div>,
          // A modal's own layer would hide it in the body.
          shown.face.closest("dialog") ?? document.body,
        )}
    </Showing.Provider>
  );
}
