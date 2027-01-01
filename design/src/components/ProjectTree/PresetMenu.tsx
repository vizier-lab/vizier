import { useEffect, useRef, useState } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { Menu, MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";

export type PresetOption = { id: string; label: string; /** What the agent may do by itself, and what it asks about. */ about?: string };

export type PresetMenuProps = {
  /** The preset in force. */
  value: string;
  options: PresetOption[];
  onChoose: (id: string) => void;
  onOpenSettings: () => void;
  /** The settings file waits for the person. */
  warn?: boolean;
  /** "What Linus may do here". */
  label?: string;
};

/** What the agent may do in a project without asking: the preset in force, and a menu of the others, each in words. */
export function PresetMenu({ value, options, onChoose, onOpenSettings, warn, label = "What the agent may do here" }: PresetMenuProps) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const close = () => setOpen(false);
  const back = () => {
    close();
    anchor.current?.querySelector("button")?.focus();
  };
  useDismiss(open, close, popup, anchor);

  useEffect(() => {
    if (!open) return;
    // The popup is hidden until it has been placed, and a hidden item can't take the focus.
    const frame = requestAnimationFrame(() => {
      const item = (which: string) => popup.current?.querySelector<HTMLElement>(which);
      (item('[aria-checked="true"]') ?? item('[role^="menuitem"]'))?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [open]);

  const name = options.find((o) => o.id === value)?.label ?? value;
  const choose = (act: () => void) => () => {
    back();
    act();
  };
  return (
    <span ref={anchor} className="inline-flex max-w-full">
      <button
        type="button"
        title={label}
        aria-label={`${label}: ${name}`}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={cx(
          "flex h-20 max-w-full items-center gap-4 rounded-xs border px-6 type-mono-xs transition-colors hover:bg-surface hover:text-fg",
          open && "bg-surface",
          warn ? "border-retrying-line text-retrying" : "border-border text-muted",
        )}
      >
        <Icon name="shield" size={12} className="shrink-0" />
        <span className="truncate">{name}</span>
        <Icon name="chevron-down" size={12} className="shrink-0" />
      </button>
      {open && (
        <Floating ref={popup} anchor={anchor}>
          <Menu
            aria-label={label}
            className="w-320"
            onKeyDown={(e) => {
              if (e.key === "Tab") return close();
              if (e.key !== "Escape") return;
              e.preventDefault();
              e.stopPropagation();
              back();
            }}
          >
            {options.map((o) => (
              <button
                key={o.id}
                type="button"
                role="menuitemradio"
                aria-checked={o.id === value}
                onClick={choose(() => o.id !== value && onChoose(o.id))}
                className="flex w-full items-start gap-8 rounded-sm px-8 py-6 text-left transition-colors hover:bg-raised active:bg-pressed"
              >
                <Icon name="check" size={14} className={cx("mt-2 shrink-0", o.id !== value && "invisible")} />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="type-ui-medium text-fg">{o.label}</span>
                  {o.about && <span className="type-small-para text-muted">{o.about}</span>}
                </span>
              </button>
            ))}
            {options.some((o) => o.id === "auto") && (
              <p className="px-8 pt-8 pb-2 type-small-para text-muted">Auto can be wrong, and it is not a sandbox: a program it lets through can do anything you can.</p>
            )}
            <MenuDivider />
            <MenuItem icon="sliders" label="Open settings.json" onClick={choose(onOpenSettings)} />
          </Menu>
        </Floating>
      )}
    </span>
  );
}
