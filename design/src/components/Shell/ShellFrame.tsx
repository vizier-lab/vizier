import type { ReactNode } from "react";
import { motion } from "motion/react";
import { Presence } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { SplitInsets } from "../SplitInsets/SplitInsets";

export type ShellFrameProps = {
  rail: ReactNode;
  /** The context column beside the rail; none on Home and New agent. */
  sidebar?: ReactNode;
  /** Changes when the column's kind changes (agent pages → settings), so its content crossfades. */
  sidebarKey?: string;
  /**
   * Shuts the column to leave only the rail. The column stays mounted, so its search, its list and
   * anything it listens for keep working; `inert` takes its hidden controls out of the tab order.
   */
  collapsed?: boolean;
  /** What the page shows beside itself, in an inset of its own (usually an `InsetPanel`). */
  side?: { label: string; content: ReactNode; width: number; onWidthChange: (width: number) => void };
  /** The page draws its own insets (an app and its chat, spec 072), so it gets no panel. */
  bare?: boolean;
  children: ReactNode;
};

const SIDEBAR = 256;
/** The least width the page keeps beside a side inset. */
const LEAST_PAGE = 400;
/** The column's element, for a toggle's `aria-controls`. */
export const SHELL_SIDEBAR_ID = "shell-sidebar";

/**
 * The app frame: the rail and the context sidebar sit on the shell, and the page is a panel inset
 * from the shell's edge. A `side` is a second inset on the right, and the page narrows for it. The column slides open and shut when you move between a page that has one
 * and a page that does not, and crossfades when it changes what it shows.
 */
export function ShellFrame({ rail, sidebar, sidebarKey = "sidebar", collapsed = false, side, bare = false, children }: ShellFrameProps) {
  return (
    <div className="flex h-dvh bg-shell text-fg">
      {rail}
      <Presence>
        {sidebar && (
          <motion.div
            key="sidebar-slot"
            id={SHELL_SIDEBAR_ID}
            inert={collapsed}
            className="shrink-0 overflow-hidden"
            initial={{ width: 0, opacity: 0 }}
            animate={
              collapsed
                ? { width: 0, opacity: 0, transition: { duration: motionDurations.base, ease: motionEases.standard } }
                : { width: SIDEBAR, opacity: 1, transition: { duration: motionDurations.slow, ease: motionEases.arrive } }
            }
            exit={{ width: 0, opacity: 0, transition: { duration: motionDurations.base, ease: motionEases.standard } }}
          >
            <motion.div
              key={sidebarKey}
              className="h-full w-256"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1, transition: { duration: motionDurations.base } }}
            >
              {sidebar}
            </motion.div>
          </motion.div>
        )}
      </Presence>
      <main className="my-12 mr-12 flex min-w-0 flex-1 flex-col">
        {bare ? (
          children
        ) : (
          <SplitInsets
            side={side?.content}
            sideLabel={side?.label}
            sideWidth={side?.width}
            onSideWidthChange={side?.onWidthChange}
            minMain={LEAST_PAGE}
            takesOver
          >
            {children}
          </SplitInsets>
        )}
      </main>
    </div>
  );
}
