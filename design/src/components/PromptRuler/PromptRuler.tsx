import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent, type WheelEvent } from "react";
import { motion } from "motion/react";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Presence } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { useAgentNameColor } from "../AgentName/AgentName";
import { RULER_SHADE } from "../Backdrop/shade";
import { IconButton } from "../IconButton/IconButton";
import { SearchCard, TurnCard } from "./RulerCard";
import { PITCH, clamp, slotAt, slotDepth, slotMiddle, thin, wheelSteps } from "./ruler";

export type PromptPreview = {
  /** The start of what the person said. */
  text: string;
  /** The start of what the agent answered; left out while there is no answer. */
  reply?: string;
  /** When they said it, already written for reading ("21:24", "14 Nov 21:24"). */
  time?: string;
};

export type PromptRulerProps = {
  /** How many prompts the conversation has, loaded or not. */
  total: number;
  /** 0-based index of the prompt being read. */
  current: number;
  /** What the card says for a prompt; undefined while it is not known yet. */
  preview?: (index: number) => PromptPreview | undefined;
  /** Go to a prompt: a click on its mark or its card, or Enter. */
  onJump: (index: number) => void;
  /** Whose chat: the mark of the prompt being read takes its color, and its face is on the reply. */
  agentId?: string;
  agentName?: string;
  agentImage?: string;
  className?: string;
  style?: CSSProperties;
};

/** Long enough that a pointer on its way to the scroll bar passes without opening the card. */
const OPEN_MS = 200;
/** Time to come back: the way from the marks to the card can cut the corner outside both. */
const LEAVE_MS = 260;
/** What the search card may grow to, so its field stays where it is while the list gets shorter. */
const SEARCH_HEIGHT = 376;
/** How far the shade over a background reaches past the marks, above and below. */
const SHADE_REACH = 44;

/** The card is open on one prompt. The marks are those of the whole conversation until it is rolled; then each is one prompt from the next. */
type Open = { mode: "open"; at: number; slot: number; marks: number[]; rolled: boolean; direction: number };
type Search = { mode: "search"; at: number; query: string; origin: number };
type View = Open | Search | null;

const none = () => undefined;

/**
 * The prompts of a conversation as a small drum of marks (X92), at the right of the page it is laid
 * over. At rest the marks are the whole conversation, thinned to fit, with the prompt being read in
 * the agent's color. Resting on it opens a card with that turn; the wheel or the arrow keys roll
 * prompt by prompt without moving the conversation, and a click or Enter goes there. The magnifier
 * above it, or typing while it has the focus, finds a prompt by its words.
 *
 * It fills its positioned parent and lets the pointer through everywhere but on itself.
 */
export function PromptRuler({ total, current, preview = none, onJump, agentId, agentName, agentImage, className, style }: PromptRulerProps) {
  const color = useAgentNameColor(agentId ?? "");
  const [view, setView] = useState<View>(null);
  const [travel, setTravel] = useState(0);
  // Read by the handlers: a burst of wheel events each builds on the last, before any render.
  const now = useRef<View>(view);
  const put = useCallback((next: View) => {
    now.current = next;
    setView(next);
  }, []);
  const root = useRef<HTMLDivElement>(null);
  const ruler = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const carry = useRef(0);
  const opening = useRef<ReturnType<typeof setTimeout> | null>(null);
  const leaving = useRef<ReturnType<typeof setTimeout> | null>(null);
  const stop = (timer: typeof opening) => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  };
  useEffect(
    () => () => {
      stop(opening);
      stop(leaving);
    },
    [],
  );

  const here = clamp(current, 0, Math.max(0, total - 1));
  const find = useCallback(
    (query: string) => {
      const q = query.trim().toLowerCase();
      const all = Array.from({ length: total }, (_, i) => i);
      return q ? all.filter((i) => preview(i)?.text.toLowerCase().includes(q)) : all;
    },
    [total, preview],
  );
  const query = view?.mode === "search" ? view.query : null;
  const found = useMemo(() => (query === null ? [] : find(query)), [query, find]);

  const search = view?.mode === "search" ? view : null;
  const open = view?.mode === "open" ? view : null;
  const at = search ? clamp(search.at, 0, Math.max(0, found.length - 1)) : open ? open.at : here;
  const marks = search ? thin(found.length, at) : open ? open.marks : thin(total, here);
  const slot = open ? open.slot : marks.indexOf(at);
  const slots = marks.length;
  /** The prompt a slot stands for, if there is one there. */
  const promptAt = (s: number): number | undefined => {
    if (search) return marks[s] === undefined ? undefined : found[marks[s]];
    const i = open?.rolled ? open.at + s - open.slot : marks[s];
    return i !== undefined && i >= 0 && i < total ? i : undefined;
  };

  const close = useCallback(() => {
    stop(opening);
    stop(leaving);
    carry.current = 0;
    put(null);
  }, [put]);
  useDismiss(!!view, close, root, undefined, () => {
    const v = now.current;
    if (v?.mode === "search" && v.query) return put({ ...v, query: "", at: v.origin });
    // Leaving the field by key goes back to the marks it was opened from.
    if (v?.mode === "search") ruler.current?.focus({ preventScroll: true });
    close();
  });

  const jump = (index: number) => {
    if (search) ruler.current?.focus({ preventScroll: true });
    close();
    onJump(index);
  };
  /** Open on the prompt a mark stands for, or move an open card to it. */
  const show = (s: number) => {
    stop(opening);
    const v = now.current;
    if (v?.mode === "search") return;
    const index = v?.rolled ? v.at + s - v.slot : (v?.marks ?? marks)[s];
    if (index === undefined || index < 0 || index >= total || (v && index === v.at)) return;
    put(v ? { ...v, at: index, slot: s, direction: Math.sign(index - v.at) } : { mode: "open", at: index, slot: s, marks, rolled: false, direction: 0 });
  };
  /** Roll to a prompt: the marks turn under the one that is chosen. */
  const roll = (to: number) => {
    const v = now.current;
    if (v?.mode === "search") return put({ ...v, at: clamp(to, 0, Math.max(0, found.length - 1)) });
    if (!v) return;
    const next = clamp(to, 0, total - 1);
    if (next === v.at) return;
    setTravel((t) => t + next - v.at);
    put({ ...v, at: next, rolled: true, direction: Math.sign(next - v.at) });
  };
  const startSearch = (first = "") => {
    stop(opening);
    put({ mode: "search", query: "", at: here, origin: here });
    if (first) type(first);
  };
  const type = (text: string) => {
    const v = now.current;
    if (v?.mode !== "search") return;
    // The nearest match from where the search began, so narrowing it doesn't wander.
    const list = find(text);
    const next = list.findIndex((i) => i >= v.origin);
    put({ ...v, query: text, at: next < 0 ? Math.max(0, list.length - 1) : next });
  };

  const slotOf = (e: { clientY: number }) => slotAt(e.clientY - (ruler.current?.getBoundingClientRect().top ?? 0), slots);
  const onPointerMove = (e: PointerEvent) => {
    // A finger opens the card with a tap, or by dragging along the marks.
    if (search || (e.pointerType === "touch" && !e.buttons)) return;
    const s = slotOf(e);
    if (open) return show(s);
    stop(opening);
    opening.current = setTimeout(() => show(s), OPEN_MS);
  };
  const onWheel = (e: WheelEvent) => {
    if (e.ctrlKey || !e.deltaY) return;
    if (!now.current) show(slotOf(e));
    const turned = wheelSteps(carry.current, e.deltaY, e.deltaMode);
    carry.current = turned.carry;
    if (turned.steps && now.current) roll((now.current.mode === "search" ? at : now.current.at) + turned.steps);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const step = { ArrowUp: -1, ArrowDown: 1, PageUp: -10, PageDown: 10, Home: -total, End: total }[e.key];
    if (step !== undefined) {
      if (!now.current) show(marks.indexOf(here));
      if (now.current) roll(now.current.at + step);
    } else if (e.key === "Enter" || e.key === " ") jump(at);
    else if (e.key.length === 1) startSearch(e.key);
    else return;
    e.preventDefault();
  };

  // The card is level with its mark, inside the page. While it is open it only grows: a card that
  // shrinks would slip from under the pointer rolling it.
  const held = useRef(0);
  useLayoutEffect(() => {
    if (!view) held.current = 0;
    const el = card.current;
    const page = root.current;
    if (!el || !page || !view) return;
    const room = page.clientHeight;
    if (view.mode === "search") {
      el.style.minHeight = "";
      el.style.top = `${Math.max(0, (room - SEARCH_HEIGHT) / 2)}px`;
      return;
    }
    el.style.minHeight = "";
    held.current = Math.max(held.current, el.offsetHeight);
    el.style.minHeight = `${held.current}px`;
    const mark = (room - slots * PITCH) / 2 + slotMiddle(view.slot, slots);
    el.style.top = `${clamp(mark - held.current / 2, 0, Math.max(0, room - held.current))}px`;
  }, [view, slots]);

  if (total <= 0) return null;
  const named = search ? (found[at] ?? here) : at;
  const said = preview(named);
  return (
    <div
      ref={root}
      className={cx("pointer-events-none absolute inset-0 [--ruler-rest:0.45] in-data-backdrop:[--ruler-rest:0.75]", className)}
      style={style}
      onWheel={onWheel}
      onPointerEnter={() => stop(leaving)}
      onPointerLeave={(e) => {
        stop(opening);
        if (!open || e.pointerType === "touch") return;
        stop(leaving);
        leaving.current = setTimeout(close, LEAVE_MS);
      }}
      onBlur={(e) => {
        if (view && e.relatedTarget && !e.currentTarget.contains(e.relatedTarget)) close();
      }}
    >
      {/* Over a background, the page's color behind the marks. It lies under the messages, so it never dims one. */}
      <div
        aria-hidden
        className="absolute top-1/2 right-0 -z-1 hidden w-73 -translate-y-1/2 in-data-backdrop:block"
        style={{ height: slots * PITCH + SHADE_REACH * 2, background: RULER_SHADE }}
      />
      <div className="absolute top-1/2 right-12 w-40 -translate-y-1/2" style={{ height: Math.max(1, slots) * PITCH }}>
        <div
          ref={ruler}
          role="slider"
          tabIndex={0}
          aria-label="Prompts"
          aria-orientation="vertical"
          aria-valuemin={1}
          aria-valuemax={total}
          aria-valuenow={named + 1}
          aria-valuetext={said ? `${named + 1} of ${total}: ${said.text}` : `${named + 1} of ${total}`}
          className="pointer-events-auto relative size-full cursor-pointer touch-none overflow-hidden rounded-xs outline-none select-none focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-focus"
          onPointerMove={onPointerMove}
          onPointerDown={() => stop(opening)}
          onClick={(e) => {
            const s = slotOf(e);
            if ((e.nativeEvent as globalThis.PointerEvent).pointerType === "touch" && !search) return show(s);
            const index = promptAt(s);
            if (index !== undefined) jump(index);
          }}
          onKeyDown={onKeyDown}
        >
          {/* One more mark past each end, unseen, to roll in from there. */}
          {Array.from({ length: slots + 2 }, (_, i) => {
            const s = i - 1;
            const index = promptAt(s);
            const chosen = !!view && s === slot;
            const reading = index !== undefined && index === here;
            const depth = slotDepth(s, slots);
            const seen = index !== undefined && s >= 0 && s < slots;
            const width = chosen ? 18 : (reading ? 12 : view ? 10 : 6) * (view ? depth : 1);
            const opacity = !seen ? 0 : chosen || reading ? 1 : view ? 0.15 + depth * depth * 0.6 : "var(--ruler-rest)";
            return (
              <span
                key={search ? `found-${s}` : travel + s}
                data-mark={reading ? "reading" : chosen ? "chosen" : undefined}
                className={cx(
                  "absolute top-0 right-8 h-2 rounded-pill transition-[transform,width,opacity] duration-[var(--vz-duration-base)] ease-[var(--vz-ease-standard)] motion-reduce:transition-none",
                  // The prompt being read is lit in the agent's color, emerald for a plain one; the chosen one in the text color.
                  reading ? "bg-live" : chosen ? "bg-fg" : "bg-faint",
                )}
                style={{
                  width,
                  opacity,
                  transform: `translateY(${Math.round(slotMiddle(s, slots)) - 1}px)`,
                  ...(reading && color ? { backgroundColor: color } : null),
                }}
              />
            );
          })}
        </div>
        <span className={cx("absolute right-2 bottom-full transition-opacity", open ? "pointer-events-auto opacity-100" : "opacity-0")} aria-hidden={!open}>
          <IconButton
            variant="ghost"
            size="sm"
            icon="search"
            aria-label="Find a prompt"
            title="Find a prompt"
            tabIndex={-1}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => startSearch()}
          />
        </span>
      </div>
      <Presence>
        {view && (
          <motion.div
            key="card"
            ref={card}
            data-floating
            role={search ? "dialog" : undefined}
            aria-label={search ? "Find a prompt" : undefined}
            initial={{ opacity: 0, x: 4 }}
            animate={{ opacity: 1, x: 0, transition: { duration: motionDurations.base, ease: motionEases.arrive } }}
            exit={{ opacity: 0, x: 4, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}
            className="pointer-events-auto absolute right-52 z-10 max-h-full w-340 max-w-[calc(100%-68px)] overflow-hidden rounded-xl border border-border-strong surface-float shadow-popover transition-[top] duration-[var(--vz-duration-base)] motion-reduce:transition-none"
          >
            {view.mode === "search" ? (
              <SearchCard
                query={view.query}
                found={found}
                at={at}
                preview={preview}
                onQuery={type}
                onMove={roll}
                onPick={jump}
                onClose={() => {
                  ruler.current?.focus({ preventScroll: true });
                  close();
                }}
              />
            ) : (
              <TurnCard
                index={view.at}
                total={total}
                preview={preview(view.at)}
                agentId={agentId}
                agentName={agentName}
                agentImage={agentImage}
                direction={view.direction}
                onPick={() => jump(view.at)}
              />
            )}
          </motion.div>
        )}
      </Presence>
    </div>
  );
}
