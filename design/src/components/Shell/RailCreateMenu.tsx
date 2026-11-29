import { useEffect, useRef, type RefObject } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import { useDismiss } from "../../lib/dismiss";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { Floating } from "../Floating/Floating";
import { Menu } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";
import type { RailCreateChoice } from "./Rail";

export type RailCreateMenuProps = {
  /** The "+" tile. */
  anchor: RefObject<HTMLButtonElement | null>;
  label: string;
  choices: RailCreateChoice[];
  onClose: () => void;
};

/** What the rail's "+" offers when there is more than one thing to make (spec 072, frame H). */
export function RailCreateMenu({ anchor, label, choices, onClose }: RailCreateMenuProps) {
  const panel = useRef<HTMLDivElement>(null);
  // A press on the "+" itself toggles the menu, so it does not count as outside.
  useDismiss(true, onClose, panel, anchor);
  useEffect(() => {
    const frame = requestAnimationFrame(() => panel.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus());
    return () => cancelAnimationFrame(frame);
  }, []);

  return (
    <Floating anchor={anchor} side="right" gap={8} ref={panel} className="overflow-y-auto">
      <motion.div
        style={{ transformOrigin: "top left" }}
        initial={{ opacity: 0, scale: 0.97, x: -4 }}
        animate={{ opacity: 1, scale: 1, x: 0, transition: { duration: motionDurations.base, ease: motionEases.arrive } }}
        exit={{ opacity: 0, scale: 0.98, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}
      >
        <Menu
          aria-label={label}
          onKeyDown={(e) => {
            if (e.key === "Escape") anchor.current?.focus();
          }}
        >
          {choices.map((choice) => (
            <MenuItem
              key={choice.id}
              className="h-auto! items-start! py-8"
              label={
                <span className="flex items-start gap-10">
                  <Icon name={choice.icon} size={15} className="mt-2 text-muted" />
                  <span className="flex min-w-0 flex-col gap-2">
                    <span className="type-ui-medium text-fg">{choice.label}</span>
                    <span className="type-small whitespace-normal text-faint">{choice.hint}</span>
                  </span>
                </span>
              }
              onClick={() => {
                onClose();
                choice.onSelect();
              }}
            />
          ))}
        </Menu>
      </motion.div>
    </Floating>
  );
}
