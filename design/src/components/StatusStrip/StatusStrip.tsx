import { useLayoutEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { motion, useReducedMotion } from "motion/react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { useDismiss } from "../../lib/dismiss";
import { Presence, scrimMotion, slideOverBottomMotion, useNativeDialog } from "../../lib/Motion";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { Tooltip } from "../Tooltip/Tooltip";

/** What a pill counts. */
export type StatusStripItemId = "work" | "subagents" | "consultations" | "files" | "btw";

/**
 * What is happening behind a count: work running, running but with nothing done yet, a worker
 * asking its agent, or finished work not yet delivered. A count of things kept (files) has none.
 */
export type StatusStripState = "running" | "starting" | "asking" | "waiting";

export type StatusStripItem = {
  id: StatusStripItemId;
  icon?: IconName;
  /** A word in place of the glyph and count, for what is one thing: "/btw". */
  text?: string;
  /** The section's name: its tooltip, and the end of its accessible name. */
  label: string;
  count?: number;
  state?: StatusStripState;
};

const STATE_WORDS: Record<StatusStripState, string> = {
  running: "running",
  starting: "starting",
  asking: "asking",
  waiting: "not delivered yet",
};

function Dot({ state }: { state: StatusStripState }) {
  if (state === "asking" || state === "waiting") {
    return <span aria-hidden className="size-6 rounded-pill inset-ring-[1.5px] inset-ring-muted" />;
  }
  return (
    <span aria-hidden className={cx("relative size-6 rounded-pill bg-live", state === "starting" && "animate-shimmer")}>
      {state === "running" && <span className="absolute inset-0 animate-ping rounded-pill bg-live motion-reduce:hidden" />}
    </span>
  );
}

/** One section's pill: its glyph, its count and, while something is going on, a dot. */
export function StatusPill({
  item,
  open,
  tabbed,
  onPress,
}: {
  item: StatusStripItem;
  open: boolean;
  /** The strip draws the open pill's shape itself, as a tab of its card. */
  tabbed?: boolean;
  onPress: () => void;
}) {
  const button = (
    <button
      type="button"
      data-pill={item.id}
      aria-expanded={open}
      aria-label={`${item.count != null ? `${item.count} ` : ""}${item.label}${item.state ? `, ${STATE_WORDS[item.state]}` : ""}`}
      onClick={onPress}
      className={cx(
        "relative inline-flex h-26 shrink-0 items-center gap-6 rounded-pill border px-10 transition-colors max-lg:h-32",
        tabbed
          ? "border-transparent text-fg"
          : open
          ? "border-ink bg-ink text-ground"
          : cx("border-border bg-surface shadow-chip hover:bg-raised hover:text-fg", item.state ? "text-fg" : "text-muted"),
      )}
    >
      {item.icon && <Icon name={item.icon} size={14} />}
      {item.text && <span className={cx("type-mono-xs-medium", (!open || tabbed) && "text-live-text")}>{item.text}</span>}
      {item.count != null && <span className="type-mono-xs-medium">{item.count}</span>}
      {item.state && <Dot state={item.state} />}
    </button>
  );
  // The panel names the section once it is open.
  return open ? button : <Tooltip label={item.label}>{button}</Tooltip>;
}

export type StatusStripProps = {
  /** The pills to show, in order. Leave out a section with nothing to show: none at all, no row. */
  items: StatusStripItem[];
  /** The pill whose panel is showing. */
  open: StatusStripItemId | null;
  /** A pill was pressed: its own id to open it, null to close the one already open. */
  onToggle: (id: StatusStripItemId | null) => void;
  /** The panel showing (a `StatusPanel`), whoever asked for it. None: closed. */
  panel?: ReactNode;
  /** Close the panel: Escape, a press outside it, the sheet's scrim. */
  onClose: () => void;
  /** The panel shows one item of a list: Escape goes back to the list before it closes. */
  onBack?: () => void;
  /** The panel stays through a press outside it, for something that closing would lose (`/btw`). */
  persistent?: boolean;
  /** A phone: the panel is a bottom sheet over a scrim. */
  sheet?: boolean;
  className?: string;
};

/** Where the open pill sits in the row. */
type Tab = { id: StatusStripItemId; left: number; width: number };

/** The corner where the tab's side turns out into the card's edge. */
function Flare({ className }: { className: string }) {
  return (
    <svg aria-hidden width="8" height="8" viewBox="0 0 8 8" className={cx("absolute top-0", className)}>
      <path d="M0 0H8V.5A7.5 7.5 0 0 0 .5 8H0Z" className="fill-surface" />
      <path d="M8 .5A7.5 7.5 0 0 0 .5 8" fill="none" className="stroke-border-strong" />
    </svg>
  );
}

/**
 * The card a pill opens. It grows out of the pills' left end and follows its content's height, from
 * the top: its foot, where the tab joins it, never moves.
 */
function Card({ ref, contentKey, joined, children }: { ref: Ref<HTMLDivElement>; contentKey: string; joined: boolean; children: ReactNode }) {
  const reduced = useReducedMotion();
  const inner = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState<number | null>(null);
  useLayoutEffect(() => {
    const el = inner.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => setHeight(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const from = { opacity: 0, scale: reduced ? 1 : 0.96, y: 0 };
  return (
    <motion.div
      ref={ref}
      initial={from}
      animate={{ opacity: 1, scale: 1, transition: { duration: motionDurations.slow, ease: motionEases.arrive } }}
      exit={{ ...from, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}
      // With no row of its own (an item opened from the chat) it stands on the composer.
      className="absolute bottom-full left-0 z-30 mb-8 w-520 max-w-full origin-bottom-left"
    >
      <div className={cx("overflow-hidden rounded-xl border border-border-strong bg-surface shadow-popover", joined && "rounded-bl-none")}>
        <motion.div
          initial={false}
          animate={{ height: height ?? "auto" }}
          transition={reduced ? { duration: 0 } : { duration: motionDurations.base, ease: motionEases.arrive }}
        >
          <div ref={inner} className="flex max-h-[min(420px,55vh)] flex-col">
            {/* A new section fades in on the card that stays. The card is the frame, so the panel drops its own. */}
            <motion.div
              key={contentKey}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              transition={{ duration: motionDurations.base, ease: motionEases.standard }}
              className="flex min-h-0 flex-col *:rounded-none *:border-0 *:bg-transparent *:shadow-none"
            >
              {children}
            </motion.div>
          </div>
        </motion.div>
      </div>
    </motion.div>
  );
}

/**
 * The row of pills above the composer, one per section with something to show, and the card one
 * opens above them. The open pill is that card's tab. The card grows upward, so the composer never
 * moves.
 */
export function StatusStrip({ items, open, onToggle, panel, onClose, onBack, persistent, sheet, className }: StatusStripProps) {
  const shown = panel != null && panel !== false;
  const popover = useRef<HTMLDivElement>(null);
  const row = useRef<HTMLDivElement>(null);
  const escape = onBack ?? onClose;
  useDismiss(shown && !sheet, persistent ? () => {} : onClose, popover, row, escape);
  const reduced = useReducedMotion();

  // Measured after every render: a count that gains a digit moves the pills after it.
  const [tab, setTab] = useState<Tab | null>(null);
  useLayoutEffect(() => {
    const pill = shown && !sheet && open ? row.current?.querySelector<HTMLElement>(`[data-pill="${open}"]`) : null;
    const next = pill && open ? { id: open, left: pill.offsetLeft, width: pill.offsetWidth } : null;
    setTab((was) => (was?.id === next?.id && was?.left === next?.left && was?.width === next?.width ? was : next));
  });
  const tabbed = shown && !sheet && tab?.id === open ? tab : null;

  return (
    <div className={cx("relative", className)}>
      {!sheet && (
        <Presence>
          {shown && (
            <Card key="card" ref={popover} contentKey={open ?? "other"} joined={tabbed?.left === 0}>
              {panel}
            </Card>
          )}
        </Presence>
      )}
      {items.length > 0 && (
        // Above the card, so the tab covers the edge it joins.
        <div ref={row} className="relative z-40 flex flex-wrap items-center gap-6 pb-8">
          <Presence>
            {tabbed && (
              <motion.span
                key="tab"
                aria-hidden
                initial={{ opacity: 0, left: tabbed.left, width: tabbed.width }}
                animate={{ opacity: 1, left: tabbed.left, width: tabbed.width }}
                exit={{ opacity: 0, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}
                transition={reduced ? { duration: 0 } : { duration: motionDurations.slow, ease: motionEases.arrive }}
                // From the card's bottom edge, 8px and its 1px above the row, to the pills' foot.
                className="pointer-events-none absolute -top-9 bottom-8 rounded-b-xl border-x border-b border-border-strong bg-surface"
              >
                {/* The first pill's side runs straight on from the card's. */}
                {tabbed.left > 0 && <Flare className="right-full -scale-x-100" />}
                <Flare className="left-full" />
              </motion.span>
            )}
          </Presence>
          {items.map((item) => (
            <StatusPill
              key={item.id}
              item={item}
              open={open === item.id}
              tabbed={!sheet && shown && open === item.id}
              onPress={() => onToggle(open === item.id ? null : item.id)}
            />
          ))}
        </div>
      )}
      {sheet && (
        <StatusSheet open={shown} onClose={onClose} onEscape={escape}>
          {panel}
        </StatusSheet>
      )}
    </div>
  );
}

/** The phone's panel: a modal sheet at the foot of the screen. */
function StatusSheet({
  open,
  onClose,
  onEscape,
  children,
}: {
  open: boolean;
  onClose: () => void;
  onEscape: () => void;
  children: ReactNode;
}) {
  const { ref, onExitComplete } = useNativeDialog(open);
  // Kept through the way out, so the sheet does not empty as it slides.
  const kept = useRef<ReactNode>(null);
  if (open) kept.current = children;
  return (
    <dialog
      ref={ref}
      onCancel={(e) => {
        e.preventDefault();
        onEscape();
      }}
      className="fixed inset-0 m-0 h-dvh max-h-none w-full max-w-none overflow-clip bg-transparent p-0 backdrop:bg-transparent"
    >
      <Presence onExitComplete={onExitComplete}>
        {open && <motion.div key="scrim" aria-hidden {...scrimMotion} className="absolute inset-0 bg-ground/60" onClick={onClose} />}
        {open && (
          <motion.div
            key="sheet"
            {...slideOverBottomMotion}
            className="absolute inset-x-0 bottom-0 flex max-h-[75dvh] flex-col pb-safe *:rounded-b-none *:border-x-0 *:border-b-0"
          >
            {kept.current}
          </motion.div>
        )}
      </Presence>
    </dialog>
  );
}
