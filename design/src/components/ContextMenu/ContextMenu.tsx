import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { Menu } from "../Menu/Menu";

export type ContextMenuProps = {
  /** Where the pointer was, in the window. */
  at: { x: number; y: number };
  /** What it is for: "index.html". */
  label: string;
  onClose: () => void;
  /** MenuItems and MenuDividers. Choosing one closes the menu. */
  children: ReactNode;
  className?: string;
};

/**
 * The actions of one thing, where it was right-clicked (D96). It closes on a choice, Escape, a press
 * elsewhere or when the window is left, and gives the focus back. What it offers must also be
 * reachable another way, or from the keyboard with Shift+F10.
 */
export function ContextMenu({ at, label, onClose, children, className = "w-220" }: ContextMenuProps) {
  const anchor = useRef<HTMLSpanElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const from = useRef<Element | null>(null);
  // The popup is placed by its anchor, which has to be there first.
  const [placed, setPlaced] = useState(false);
  const closing = useRef(onClose);
  closing.current = onClose;
  const close = useCallback(() => closing.current(), []);
  useDismiss(true, close, popup);

  useEffect(() => {
    from.current = document.activeElement;
    setPlaced(true);
    const frame = requestAnimationFrame(() => popup.current?.querySelector<HTMLElement>('[role^="menuitem"]:not(:disabled)')?.focus());
    // A press inside a framed page is told to nobody here.
    window.addEventListener("blur", close);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("blur", close);
    };
  }, [close]);

  const back = () => {
    close();
    if (from.current instanceof HTMLElement) from.current.focus({ preventScroll: true });
  };
  return (
    <>
      <span ref={anchor} aria-hidden className="fixed size-0" style={{ left: at.x, top: at.y }} />
      {placed && (
        <Floating ref={popup} anchor={anchor} gap={2}>
          <Menu
            aria-label={label}
            className={className}
            onContextMenu={(e) => e.preventDefault()}
            onKeyDown={(e) => {
              if (e.key === "Tab") return close();
              if (e.key !== "Escape") return;
              e.preventDefault();
              e.stopPropagation();
              back();
            }}
            onClick={(e) => (e.target as Element).closest('[role^="menuitem"]') && back()}
          >
            {children}
          </Menu>
        </Floating>
      )}
    </>
  );
}
