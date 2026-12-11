import { useEffect, useRef, type RefObject } from "react";
import { motion } from "motion/react";
import { useDismiss } from "../../lib/dismiss";
import type { IconName } from "../../icons/map";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { Floating } from "../Floating/Floating";
import { Menu } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";

export type RailTileMenuProps = {
  /** The tile or folder it hangs from. */
  anchor: RefObject<HTMLElement | null>;
  label: string;
  items: { id: string; label: string; icon?: IconName; onSelect: () => void }[];
  onClose: () => void;
};

/** The short menu of a folder (Ungroup) or of an app tile inside one (Move out of folder). */
export function RailTileMenu({ anchor, label, items, onClose }: RailTileMenuProps) {
  const panel = useRef<HTMLDivElement>(null);
  useDismiss(true, onClose, panel);
  // Reachable from the keyboard: wait a frame, as Floating stays hidden until it is placed.
  useEffect(() => {
    const frame = requestAnimationFrame(() => panel.current?.querySelector<HTMLElement>('[role^="menuitem"]:not(:disabled)')?.focus());
    return () => cancelAnimationFrame(frame);
  }, []);

  return (
    <Floating anchor={anchor} side="right" gap={8} ref={panel}>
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
          {items.map((item) => (
            <MenuItem
              key={item.id}
              icon={item.icon}
              label={item.label}
              selected={false}
              onClick={() => {
                onClose();
                item.onSelect();
              }}
            />
          ))}
        </Menu>
      </motion.div>
    </Floating>
  );
}
