import { createContext, useContext, type ReactNode } from "react";
import { useHoverCard } from "../../lib/useHoverCard";

/** The card's size: 5:7, a trading card's. */
export const PORTRAIT_SIZE = { width: 240, height: 336 };
/** How long the pointer rests on a face or a name in text before its card. */
export const PORTRAIT_REST = 400;
/** The same on something that is the agent, such as its tile on the rail, which has no other label. */
export const PORTRAIT_REST_TILE = 200;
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
  const card = useHoverCard({
    find: agentAt,
    focusable: "[data-agent]",
    rest: (face) => (face.matches("a, button") ? PORTRAIT_REST_TILE : PORTRAIT_REST),
    place: (face) => (cardFor(face.dataset.agent!) ? place(face) : null),
    card: (face) => cardFor(face.dataset.agent!),
  });
  return (
    <Showing.Provider value>
      {children}
      {card}
    </Showing.Provider>
  );
}
