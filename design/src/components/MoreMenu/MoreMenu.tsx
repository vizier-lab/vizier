import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { IconButton, type IconButtonProps } from "../IconButton/IconButton";
import { Menu } from "../Menu/Menu";

export type MoreMenuProps = {
  /** "More for orders.csv": names the button and the menu. */
  label: string;
  /** MenuItems and MenuDividers. Choosing one closes the menu. */
  children: ReactNode;
  size?: IconButtonProps["size"];
  /** "…" by default; `sliders` for a list's filter. */
  icon?: IconButtonProps["icon"];
  /** A filter is narrowing the list: the button shows as on. */
  selected?: boolean;
  className?: string;
};

/** The "…" beside a row, on a card or in a page's header: the actions that are not worth a button. */
export function MoreMenu({ label, children, size = "md", icon = "more", selected, className }: MoreMenuProps) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const close = useCallback(() => setOpen(false), []);
  useDismiss(open, close, popup, anchor);

  const toButton = () => anchor.current?.querySelector("button")?.focus();

  useEffect(() => {
    if (!open) return;
    // The popup is hidden until it has been placed, and a hidden item can't take the focus.
    const frame = requestAnimationFrame(() => popup.current?.querySelector<HTMLElement>('[role^="menuitem"]:not(:disabled)')?.focus());
    return () => cancelAnimationFrame(frame);
  }, [open]);

  return (
    <span ref={anchor} className={cx("inline-flex shrink-0", className)}>
      <IconButton variant="ghost" size={size} icon={icon} selected={selected || undefined} aria-label={label} title={label} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)} />
      {open && (
        <Floating ref={popup} anchor={anchor} align="end">
          <Menu
            aria-label={label}
            className="w-200"
            onKeyDown={(e) => {
              if (e.key === "Tab") return close();
              if (e.key !== "Escape") return;
              // Inside a dialog, Escape closes this menu and leaves the dialog open.
              e.preventDefault();
              e.stopPropagation();
              close();
              toButton();
            }}
            onClick={(e) => {
              if (!(e.target as Element).closest('[role^="menuitem"]')) return;
              close();
              toButton();
            }}
          >
            {children}
          </Menu>
        </Floating>
      )}
    </span>
  );
}
