import type { KeyboardEvent } from "react";

const MOVES: Record<string, 1 | -1> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

/**
 * Arrow keys in a radio group: the next enabled radio is focused and chosen, wrapping round. Each
 * group has one tab stop (the checked radio), so the keys are the only way between its options.
 * A radio marked `data-opens` (one that opens a file picker) is only focused: Enter or Space opens it.
 */
export function moveRadio(event: KeyboardEvent<HTMLElement>) {
  const step = MOVES[event.key];
  if (!step) return;
  const group = event.currentTarget.closest('[role="radiogroup"]');
  if (!group) return;
  const radios = [...group.querySelectorAll<HTMLElement>('[role="radio"]:not(:disabled)')];
  const at = radios.indexOf(event.currentTarget);
  if (at < 0 || radios.length < 2) return;
  event.preventDefault();
  const next = radios[(at + step + radios.length) % radios.length];
  next.focus();
  if (!next.hasAttribute("data-opens")) next.click();
}
