import { useLayoutEffect, useState, type RefObject } from "react";
import { readColors, type BackdropColors } from "./palette";

/**
 * The theme's colors around an element, read again whenever a scheme, light or dark changes. Read
 * from its parent, because the element itself may change its words' colors.
 */
export function useBackdropColors(ref: RefObject<HTMLElement | null>, wanted = true): BackdropColors | null {
  const [colors, setColors] = useState<BackdropColors | null>(null);
  useLayoutEffect(() => {
    const around = ref.current?.parentElement;
    if (!wanted || !around) return;
    const read = () => {
      const next = readColors(getComputedStyle(around));
      setColors((now) => (JSON.stringify(now) === JSON.stringify(next) ? now : next));
    };
    read();
    const observer = new MutationObserver(read);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["style", "data-theme"] });
    const device = window.matchMedia?.("(prefers-color-scheme: dark)");
    device?.addEventListener("change", read);
    return () => {
      observer.disconnect();
      device?.removeEventListener("change", read);
    };
  }, [ref, wanted]);
  return colors;
}
