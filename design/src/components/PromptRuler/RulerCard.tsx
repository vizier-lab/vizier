import { useEffect, useId, useRef, type KeyboardEvent, type ReactNode } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { AgentName } from "../AgentName/AgentName";
import { IconButton } from "../IconButton/IconButton";
import { HighlightMatch } from "../Picker/Picker";
import { Sigil } from "../../brand/Sigil/Sigil";
import type { PromptPreview } from "./PromptRuler";
import { count, rowsAround } from "./ruler";

/** How many other rows a search shows beside the chosen one. */
export const SEARCH_ROOM = 8;

const words = (preview: PromptPreview | undefined) => preview?.text || "No text";

export type TurnCardProps = {
  index: number;
  total: number;
  preview?: PromptPreview;
  agentId?: string;
  agentName?: string;
  agentImage?: string;
  /** Which way it was reached: -1 from below, 1 from above, 0 when it just opened. */
  direction: number;
  onPick: () => void;
};

/** One turn of the conversation as the chat draws it, only smaller. */
export function TurnCard({ index, total, preview, agentId = "", agentName, agentImage, direction, onPick }: TurnCardProps) {
  return (
    <>
      <div className="mx-16 flex h-40 items-center justify-between dotted-rule type-mono-xs text-faint">
        <span>
          {count(index + 1)} / {count(total)}
        </span>
        {preview?.time && <span>{preview.time}</span>}
      </div>
      <button type="button" tabIndex={-1} onClick={onPick} className="group/turn block w-full cursor-pointer px-16 pt-14 pb-16 text-left">
        <motion.span
          key={index}
          initial={direction ? { opacity: 0.5, y: direction * 10 } : false}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: motionDurations.fast, ease: motionEases.standard }}
          className="flex flex-col gap-12"
        >
          <span className="max-w-[88%] self-end rounded-lg rounded-tr-none border border-border-strong bg-surface px-10 py-6 transition-colors group-hover/turn:border-border-hover">
            <span className={cx("line-clamp-2 type-ui-para [overflow-wrap:anywhere]", preview?.text ? "text-fg" : "text-faint")}>{words(preview)}</span>
          </span>
          {preview?.reply && (
            <span className="flex flex-col gap-4">
              <span className="flex items-center gap-6 type-ui-strong text-fg">
                <Sigil agentId={agentId} size="xs" image={agentImage} />
                <AgentName agentId={agentId}>{agentName}</AgentName>
              </span>
              <span className="line-clamp-3 type-ui-para text-soft [overflow-wrap:anywhere]">{preview.reply}</span>
            </span>
          )}
        </motion.span>
      </button>
    </>
  );
}

export type SearchCardProps = {
  query: string;
  /** The prompts found, by index: all of them while the field is empty. */
  found: number[];
  /** Where in `found` the chosen one is. */
  at: number;
  preview: (index: number) => PromptPreview | undefined;
  onQuery: (query: string) => void;
  onMove: (at: number) => void;
  onPick: (index: number) => void;
  onClose: () => void;
};

/** Finding a prompt by its words: the field, and the prompts round the chosen one. */
export function SearchCard({ query, found, at, preview, onQuery, onMove, onPick, onClose }: SearchCardProps) {
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => field.current?.focus({ preventScroll: true }), []);
  const { from, to } = rowsAround(found.length, at, SEARCH_ROOM);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "ArrowDown") onMove(at + 1);
    else if (e.key === "ArrowUp") onMove(at - 1);
    else if (e.key === "PageDown") onMove(at + SEARCH_ROOM);
    else if (e.key === "PageUp") onMove(at - SEARCH_ROOM);
    else if (e.key === "Enter" && found[at] !== undefined) onPick(found[at]);
    else return;
    e.preventDefault();
  };
  // The buttons are for the pointer: the field keeps the keyboard.
  const step = (label: string, to: number, turned: boolean): ReactNode => (
    <IconButton
      variant="ghost"
      size="sm"
      icon="chevron-down"
      aria-label={label}
      tabIndex={-1}
      disabled={to < 0 || to >= found.length}
      className={cx("disabled:opacity-40", turned && "rotate-180")}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => onMove(to)}
    />
  );

  return (
    <>
      <div className="flex h-40 items-center gap-2 border-b border-border pr-6 pl-14">
        <Icon name="search" size={13} tone="faint" />
        <input
          ref={field}
          value={query}
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={onKeyDown}
          placeholder="Find a prompt"
          aria-label="Find a prompt"
          autoComplete="off"
          role="combobox"
          aria-expanded
          aria-controls={`${id}-list`}
          aria-activedescendant={found.length ? `${id}-${found[at]}` : undefined}
          className="min-w-0 flex-1 bg-transparent px-8 type-ui text-fg caret-live outline-none placeholder:text-faint"
        />
        <span role="status" className="pr-4 type-mono-xs text-faint">
          {query.trim() && count(found.length)}
        </span>
        {step("Previous match", at - 1, true)}
        {step("Next match", at + 1, false)}
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={onClose} />
      </div>
      {found.length === 0 ? (
        <p className="px-14 py-20 text-center type-small text-muted">No prompts match</p>
      ) : (
        <div id={`${id}-list`} role="listbox" aria-label="Prompts" className="p-6">
          {found.slice(from, to + 1).map((index, i) => {
            const chosen = from + i === at;
            const it = preview(index);
            return (
              <div
                key={index}
                id={`${id}-${index}`}
                role="option"
                aria-selected={chosen}
                aria-setsize={found.length}
                aria-posinset={from + i + 1}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => onPick(index)}
                className={cx("flex cursor-pointer flex-col justify-center gap-2 rounded-md px-10", chosen ? "bg-raised py-10" : "h-30 hover:bg-surface")}
              >
                <span className={cx("type-ui-para", chosen ? "line-clamp-2 font-medium text-fg [overflow-wrap:anywhere]" : "truncate text-soft")}>
                  <HighlightMatch text={words(it)} query={query} />
                </span>
                {chosen && (it?.reply || it?.time) && (
                  <span className="flex items-end gap-12">
                    <span className="line-clamp-2 min-w-0 flex-1 type-small-para text-muted [overflow-wrap:anywhere]">{it.reply}</span>
                    <span className="shrink-0 type-mono-xs text-faint">{it.time}</span>
                  </span>
                )}
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
