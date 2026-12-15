import type { MouseEvent } from "react";

/**
 * A link that is also an action: a plain press runs `act` in place of following it, while a press
 * with a modifier (a new tab) is left to the browser.
 */
export const plainPress = (act: (() => void) | undefined) =>
  act &&
  ((e: MouseEvent) => {
    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    act();
  });
