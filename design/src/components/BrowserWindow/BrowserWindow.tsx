import { useEffect, useRef, useState, type CSSProperties, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { DrivenPage, Marker, useBox, type PageFrame, type PageTarget } from "../BrowserCard/LivePage";
import type { PageInput } from "../BrowserCard/pageInput";
import { Button } from "../Button/Button";
import { DotField } from "../DotField/DotField";
import { IconButton } from "../IconButton/IconButton";
import { ReviewTabs } from "../ReviewTabs/ReviewTabs";
import { TextField } from "../TextField/TextField";

export type BrowserWindowTab = { id: string; label: string; /** The page's address, on hover. */ title?: string };

export type BrowserWindowProps = {
  /** The agent's name: "Oz". */
  agent: string;
  tabs: BrowserWindowTab[];
  /** The tab on screen. */
  value: string | null;
  onTab: (id: string) => void;
  onCloseTab: (id: string) => void;
  /** Left out, no more tabs fit. */
  onNewTab?: () => void;
  /** The address as typed; it follows the page until then. */
  address: string;
  onAddress: (address: string) => void;
  onGo: (address: string) => void;
  /** Left out while there is no page. */
  onNavigate?: (to: "back" | "forward" | "reload") => void;
  muted?: boolean;
  onToggleSound?: () => void;
  /** The latest picture of the page. Left out, the page waits for one. */
  frame?: PageFrame;
  /** The tab the agent is at work in. The page is the person's except there. */
  agentTab?: string | null;
  /** What the agent is doing in its tab. */
  doing?: ReactNode;
  target?: PageTarget;
  /** Also what a click on the page does while the agent has it. */
  onStop?: () => void;
  /** What the agent needs done on the page, such as a sign-in. */
  ask?: { title: ReactNode; detail?: ReactNode; onDone: () => void; onSkip: () => void };
  onPageInput: (input: PageInput) => void;
  /** How large the page is shown, in CSS pixels, each time it changes: the page is laid out to it. */
  onPageSize?: (size: { width: number; height: number }) => void;
  /** What floats over the foot of the page, such as the message box: its height, as a CSS length. */
  under?: string;
  /** The page is scrolled as far down as it goes. Scrolling on lifts its foot out from under what floats there. */
  atEnd?: boolean;
  /** In place of a page: an empty tab, or one that did not load. */
  children?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

const NOTE = "absolute inset-x-12 bottom-(--under) z-10 mb-12 flex flex-wrap items-center gap-x-12 gap-y-8 rounded-lg border border-border-strong surface-float py-8 pr-8 pl-12 shadow-dialog";

/**
 * The page reaches under what floats over its foot, which would hide its last lines for good: a page
 * knows nothing of it. So past its end, scrolling moves the page itself up by that much.
 */
function Liftable({ atEnd, page, children }: { atEnd?: boolean; /** A new one starts unlifted. */ page?: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const foot = useRef<HTMLDivElement>(null);
  const [lift, setLift] = useState(0);
  useEffect(() => setLift(0), [page]);
  useEffect(() => {
    const area = ref.current;
    if (!area) return;
    // Before the page gets it, and not passive, so that one turn of the wheel does one thing.
    const wheel = (e: WheelEvent) => {
      const most = foot.current?.offsetHeight ?? 0;
      const next = Math.min(most, Math.max(0, lift + e.deltaY));
      if (next === lift || (e.deltaY > 0 && !atEnd)) return;
      e.preventDefault();
      e.stopPropagation();
      setLift(next);
    };
    area.addEventListener("wheel", wheel, { capture: true, passive: false });
    return () => area.removeEventListener("wheel", wheel, { capture: true });
  }, [atEnd, lift]);
  return (
    <div ref={ref} className="size-full" style={lift ? { transform: `translateY(${-lift}px)` } : undefined}>
      {children}
      <div ref={foot} aria-hidden className="invisible absolute bottom-0 h-(--under) w-0" />
    </div>
  );
}

/**
 * A browser the person and the agent share (D94). The page is the person's from the start; the agent
 * has only the tab it is at work in, and only meanwhile. Nobody takes over or hands back.
 */
export function BrowserWindow({
  agent,
  tabs,
  value,
  onTab,
  onCloseTab,
  onNewTab,
  address,
  onAddress,
  onGo,
  onNavigate,
  muted,
  onToggleSound,
  frame,
  agentTab,
  doing,
  target,
  onStop,
  ask,
  onPageInput,
  onPageSize,
  under = "0px",
  atEnd,
  children,
  className,
  style,
  ...rest
}: BrowserWindowProps) {
  const view = useRef<HTMLDivElement>(null);
  const box = useBox(view, !!onPageSize);
  useEffect(() => {
    if (box && box.width > 0 && box.height > 0) onPageSize?.(box);
  }, [box, onPageSize]);
  const current = tabs.find((t) => t.id === value);
  const theirs = !!agentTab && agentTab === value;
  return (
    <div className={cx("flex min-h-0 min-w-0 flex-col", className)} style={{ ...style, "--under": under } as CSSProperties} {...rest}>
      {tabs.length > 0 && (
        <ReviewTabs
          words
          className="shrink-0 px-16 pb-4"
          aria-label="Open pages"
          tabs={tabs.map((t) => (t.id === agentTab ? { ...t, busy: `${agent} is using this page` } : t))}
          value={value}
          onChange={onTab}
          onClose={onCloseTab}
          after={onNewTab && <IconButton variant="ghost" size="sm" icon="plus" aria-label="New tab" onClick={onNewTab} />}
        />
      )}
      <form
        className="flex shrink-0 items-center gap-2 border-b border-border px-16 pb-8"
        onSubmit={(e) => {
          e.preventDefault();
          if (address.trim()) onGo(address.trim());
        }}
      >
        <IconButton variant="ghost" size="sm" icon="chevron-left" aria-label="Back" disabled={!onNavigate || theirs} onClick={() => onNavigate?.("back")} />
        <IconButton variant="ghost" size="sm" icon="chevron-right" aria-label="Forward" disabled={!onNavigate || theirs} onClick={() => onNavigate?.("forward")} />
        <IconButton variant="ghost" size="sm" icon="refresh" aria-label="Reload" disabled={!onNavigate || theirs} onClick={() => onNavigate?.("reload")} />
        <div className="mx-6 min-w-0 flex-1">
          <TextField
            mono
            aria-label="Address"
            placeholder="localhost:3000"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            value={address}
            onChange={(e) => onAddress(e.target.value)}
            onFocus={(e) => e.currentTarget.select()}
          />
        </div>
        {muted != null && onToggleSound && (
          <IconButton variant="ghost" size="sm" icon={muted ? "volume-x" : "volume-2"} aria-label={muted ? "Turn sound on" : "Mute"} onClick={onToggleSound} />
        )}
      </form>
      <div ref={view} className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        {children ? (
          <div className="flex min-h-0 flex-1 flex-col overflow-y-auto pb-(--under)">{children}</div>
        ) : !frame ? (
            <DotField label="Loading the page" />
          ) : theirs ? (
            <>
              <img src={frame.src} alt={`The page ${agent} is using`} className="size-full object-fill" />
              {target && <Marker frame={frame} target={target} />}
              {onStop && (
                // For the pointer: the note has the same button for the keyboard.
                <button type="button" tabIndex={-1} aria-hidden onClick={onStop} className="group absolute inset-0 flex cursor-pointer items-center justify-center">
                  <span className="inline-flex h-28 items-center gap-6 rounded-sm bg-ink px-10 type-small-strong text-ground opacity-0 shadow-dialog transition-opacity group-hover:opacity-100 motion-reduce:transition-none">
                    <Icon name="hand" size={13} />
                    Stop {agent} and use the page
                  </span>
                </button>
              )}
            </>
          ) : (
            <Liftable atEnd={atEnd} page={`${value} ${current?.title}`}>
              <DrivenPage fill frame={frame} host={current?.label ?? ""} onPageInput={onPageInput} />
            </Liftable>
          )}
        {ask ? (
          <div className={NOTE} role="group" aria-label={`${agent} needs you`}>
            <span className="min-w-160 flex-1 type-small text-soft">
              <span className="type-small-strong text-fg">{ask.title}</span> {ask.detail}
            </span>
            <span className="flex gap-8">
              <Button size="sm" onClick={ask.onSkip}>Skip</Button>
              <Button size="sm" variant="primary" onClick={ask.onDone}>Done</Button>
            </span>
          </div>
        ) : (
          theirs && (
            <div className={NOTE}>
              <span className="min-w-0 flex-1 truncate type-small text-fg">{doing ?? `${agent} is using this page`}</span>
              {onStop && <Button size="sm" onClick={onStop}>Stop</Button>}
            </div>
          )
        )}
      </div>
    </div>
  );
}
