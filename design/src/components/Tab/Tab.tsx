import { createContext, useContext, useId, type ButtonHTMLAttributes } from "react";
import { motion } from "motion/react";
import { cx } from "../../lib/cx";
import { motionSprings } from "../../tokens/tokens";

export type TabProps = {
  selected?: boolean;
  /** The red "Danger Zone" tab. */
  danger?: boolean;
} & ButtonHTMLAttributes<HTMLButtonElement>;

/** The tab strip's id, so the raised key slides from tab to tab. */
const TabGroupId = createContext<string | null>(null);

/** One tab. Put tabs in a `TabList`; the panel is the caller's. */
export function Tab({ selected, danger, type = "button", className, children, ...rest }: TabProps) {
  const groupId = useContext(TabGroupId);
  const face = "key rounded-sm shadow-key ring-1 ring-border-strong";
  return (
    <button
      type={type}
      role="tab"
      aria-selected={selected ?? false}
      className={cx(
        "relative isolate flex h-28 shrink-0 items-center rounded-sm px-12 type-ui-medium whitespace-nowrap transition-colors disabled:opacity-40",
        danger ? "text-failed" : selected ? "text-fg" : "text-muted enabled:hover:text-fg",
        selected && !groupId && face,
        className,
      )}
      {...rest}
    >
      {selected && groupId && <motion.span aria-hidden layoutId={groupId} className={cx("absolute inset-0 -z-10", face)} transition={motionSprings.glide} />}
      {children}
    </button>
  );
}

export type TabListProps = { "aria-label": string } & React.HTMLAttributes<HTMLDivElement>;

/** Tabs as one row of keys in a well, the look FilterTabs has. */
export function TabList({ className, ...rest }: TabListProps) {
  const id = useId();
  return (
    <TabGroupId.Provider value={id}>
      <div role="tablist" className={cx("flex max-w-full gap-2 self-start overflow-x-auto rounded-md border border-border well p-2 shadow-well scrollbar-none", className)} {...rest} />
    </TabGroupId.Provider>
  );
}
