import { useId, useRef, useState, type HTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { ContextRing } from "../ContextRing/ContextRing";
import { CometRing } from "./CometRing";
import { DotLoader } from "../DotLoader/DotLoader";
import { useDismiss } from "../../lib/dismiss";
import { SkillMenu, type SkillMenuItem } from "../SkillMenu/SkillMenu";
import { MentionMenu, type MentionMenuItem } from "../MentionMenu/MentionMenu";
import { Presence } from "../../lib/Motion";
import { Tooltip } from "../Tooltip/Tooltip";

/** A trigger menu the host drives while the person types a mention or a "[[" link. */
export type ComposerSuggest = {
  /** The list's heading: "Links". */
  label: string;
  /** What was typed after the trigger, for highlighting and the empty state. */
  query: string;
  items: MentionMenuItem[];
  onPick: (item: MentionMenuItem) => void;
  /** Escape: the host puts the menu away until the text changes. */
  onDismiss: () => void;
  /** Said when nothing matches, before "Enter sends it as text". */
  emptyText?: string;
  /** The menu's footer line; defaults to the mention wording. */
  footer?: string;
};

export type ComposerProps = {
  agentName: string;
  value: string;
  onValueChange: (value: string) => void;
  /**
   * Sends the text (or "/skill input"). While the agent is busy, Ctrl+Enter (Cmd+Enter on macOS)
   * sends with `queue: true`: run it as a new turn after the current one, instead of adding it to
   * the turn in progress.
   */
  onSend: (options?: { queue: boolean }) => void;
  /** The agent is working: Send turns into Stop, which sends /abort. With text typed, Send adds the message to the turn in progress. */
  busy?: boolean;
  /** An attachment is on its way: Send waits for it and shows the upload in place of its icon. */
  uploading?: boolean;
  /** One muted line under the box, e.g. the keys: "Enter to send · Shift+Enter for a new line". */
  hint?: ReactNode;
  /** At the right end of the hint's line, shown with or without a hint: a host's quiet control, e.g. the model picker. */
  footTrailing?: ReactNode;
  onStop?: () => void;
  /** Can't send: the reason replaces the placeholder ("Archivist can't answer until it restarts"). */
  disabledReason?: string;
  /** Attachment chips above the text. */
  attachments?: ReactNode;
  onAttach?: () => void;
  onMic?: () => void;
  /** Offer the mic button. Off for an agent that can't transcribe speech. */
  mic?: boolean;
  /** The mic is recording (it turns live). */
  recording?: boolean;
  /** Voice mode: a VoiceRecorder row in place of the text. */
  voice?: ReactNode;
  /** A live voice call's `CallRow`, above the text: typing stays possible during a call. */
  call?: ReactNode;
  /** In the tool row after Attach, "/" and the mic: a host's own toggle, e.g. a spoken reply. */
  afterTools?: ReactNode;
  /** In the right group, just left of Send: a host's own switch, e.g. a chat's Plan/Build mode. */
  beforeSend?: ReactNode;
  /**
   * Starts a live voice call. Given, Send shows the voice icon while there is nothing to
   * send, and turns back into Send as soon as there is. Leave it out for an agent with no voice.
   */
  onTalk?: () => void;
  /** Laid over the input box exactly (a DropZone overlay while files are dragged in). */
  overlay?: ReactNode;
  /** The agent's skills, for the slash menu. */
  skills?: SkillMenuItem[];
  /** The "@" menu, when the host has a token to complete. The composer owns its keys, like the slash menu's. */
  suggest?: ComposerSuggest | null;
  /** The context meter, at the end of the tool row's left group. */
  context?: { used: number; window: number; detail?: string };
  /** Mobile shows the count as text instead of the ring: "21k / 200k". */
  tokenText?: string;
  /** Replaces "Message {agentName} — type / for skills", e.g. in a Workspace topic. */
  placeholder?: string;
  /** At the start of the tool row, before Attach: a host's own tool, e.g. sharing a window. */
  beforeTools?: ReactNode;
  /**
   * No box of its own: the host is the box (the companion island). Its menus open under it and take
   * up room there, since a window as large as its content has no room above.
   */
  bare?: boolean;
  /** Invites a first message: while idle, a comet circles the border (a new, empty conversation). */
  inviting?: boolean;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

/**
 * Where a person writes. Attach, "/", voice and the context ring on the
 * left; a host's switch and Send on the right; a host's toggle can end the
 * left group. "/" opens the skill menu. When `inviting`, a comet
 * circles its border at rest. Text entry focuses solid emerald. Enter
 * sends, Shift+Enter breaks the line; while busy, Ctrl/Cmd+Enter queues.
 */
export function Composer({
  agentName,
  value,
  onValueChange,
  onSend,
  busy,
  uploading,
  onStop,
  disabledReason,
  attachments,
  onAttach,
  onMic,
  mic = true,
  recording,
  voice,
  call,
  afterTools,
  beforeSend,
  beforeTools,
  bare,
  onTalk,
  overlay,
  skills = [],
  suggest = null,
  placeholder,
  context,
  tokenText,
  hint,
  footTrailing,
  inviting,
  className,
  ...rest
}: ComposerProps) {
  const id = useId();
  const [active, setActive] = useState(0);
  const disabled = !!disabledReason;
  const slash = /^\/(\S*)$/.exec(value);
  const matches = slash ? skills.filter((s) => s.name.toLowerCase().includes(slash[1].toLowerCase())) : [];
  // Escape or a press elsewhere puts the menu away until the text changes.
  const [put, setPut] = useState<string | null>(null);
  const menuOpen = !!slash && skills.length > 0 && put !== value;
  const menuRoot = useRef<HTMLDivElement>(null);
  useDismiss(menuOpen, () => setPut(value), menuRoot);
  const suggestOpen = !!suggest && !disabled;
  const [suggestActive, setSuggestActive] = useState(0);
  const suggestCount = suggest?.items.length ?? 0;
  const suggestIndex = Math.min(suggestActive, Math.max(0, suggestCount - 1));
  const listId = suggestOpen ? `${id}-mentions` : `${id}-skills`;
  const hasContent = value.trim().length > 0 || !!attachments || !!voice;
  // While the agent works, typing something turns Stop back into Send: the message queues.
  // An upload in flight holds Send back too: the message waits for its files.
  const canSend = !disabled && !uploading && hasContent;
  const showStop = busy && !hasContent;
  const showTalk = !!onTalk && !busy && !disabled && !hasContent && !uploading;

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (suggest && suggestOpen) {
      if (e.key === "Escape") {
        e.preventDefault();
        suggest.onDismiss();
        return;
      }
      if (suggestCount) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          setSuggestActive((a) => (Math.min(a, suggestCount - 1) + (e.key === "ArrowDown" ? 1 : suggestCount - 1)) % suggestCount);
          return;
        }
        // Tab and Enter both complete the mention; Enter never sends while the list is open.
        if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
          e.preventDefault();
          suggest.onPick(suggest.items[suggestIndex]);
          return;
        }
      }
    }
    if (menuOpen && matches.length) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setActive((a) => (a + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length);
        return;
      }
      if (e.key === "Tab") {
        e.preventDefault();
        onValueChange(`/${matches[active].name} `);
        return;
      }
    }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (menuOpen && matches.length) {
        onValueChange(`/${matches[active].name}`);
        onSend();
        return;
      }
      // Ctrl+Enter (Cmd+Enter on macOS) queues while the agent works; idle, it simply sends.
      const queue = !!busy && (e.ctrlKey || e.metaKey);
      if (canSend) onSend(queue ? { queue } : undefined);
    }
  };

  const toolButton = "flex size-28 items-center justify-center rounded-sm text-muted hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40";

  // Inset, on the composer's top edge; or under a composer without a box.
  const menuPlace = bare ? "mt-8" : "absolute inset-x-24 bottom-full z-20 max-lg:inset-x-12";

  return (
    <div className={cx("flex flex-col gap-10", className)} {...rest}>
      <div ref={menuRoot} className={cx("relative", bare && "flex flex-col-reverse")}>
        {/* Presence, so a menu is seen folding back into the composer as it closes. */}
        <Presence>
        {suggestOpen && suggest && (
          <MentionMenu
            key="mentions"
            id={`${id}-mentions`}
            label={suggest.label}
            items={suggest.items}
            query={suggest.query}
            emptyText={suggest.emptyText}
            footer={suggest.footer}
            active={suggestIndex}
            onPick={suggest.onPick}
            className={menuPlace}
          />
        )}
        {menuOpen && !suggestOpen && (
          <SkillMenu
            key="skills"
            id={`${id}-skills`}
            items={matches}
            query={slash?.[1] ?? ""}
            active={Math.min(active, Math.max(0, matches.length - 1))}
            onPick={(s) => onValueChange(`/${s.name} `)}
            className={menuPlace}
          />
        )}
        </Presence>
        <div
          className={cx(
            "group/composer relative flex flex-col gap-10",
            !bare && "rounded-xl border border-transparent surface-lifted px-14 pt-14 pb-12 shadow-lift",
            !bare && !disabled && "focus-within:border-live",
          )}
        >
          {/* Hidden on focus, and paused too: its dashes animate on the main thread, which typing shares. */}
          {inviting && !disabled && (
            <CometRing className="transition-opacity duration-(--vz-duration-slow) group-focus-within/composer:opacity-0 group-focus-within/composer:[&_rect]:[animation-play-state:paused]" />
          )}
          {call}
          {attachments && <div className="flex flex-wrap gap-6">{attachments}</div>}
          {voice ?? (
            <textarea
              rows={1}
              value={value}
              disabled={disabled}
              onChange={(e) => {
                onValueChange(e.target.value);
                setActive(0);
                setSuggestActive(0);
              }}
              onKeyDown={onKeyDown}
              placeholder={disabledReason ?? (recording ? "" : (placeholder ?? `Message ${agentName} — type / for skills`))}
              aria-label={`Message ${agentName}`}
              role={menuOpen || suggestOpen ? "combobox" : undefined}
              aria-expanded={menuOpen || suggestOpen || undefined}
              aria-controls={menuOpen || suggestOpen ? listId : undefined}
              aria-activedescendant={
                suggestOpen ? (suggestCount ? `${listId}-${suggestIndex}` : undefined) : menuOpen && matches.length ? `${listId}-${active}` : undefined
              }
              className="field-sizing-content max-h-240 min-h-24 w-full resize-none bg-transparent type-body text-fg caret-live outline-none placeholder:text-faint disabled:cursor-not-allowed"
            />
          )}
          {recording && !voice && <p className="type-body text-fg">Recording · press the mic again to stop</p>}
          {/* Every tool is a 28px box, 4px apart, so the icons sit on an even 32px rhythm. */}
          <div className="flex items-center gap-4">
            {beforeTools}
            {/* A host that takes no files passes no handler, so there is no button. */}
            {onAttach && (
              <button type="button" aria-label="Attach files" onClick={onAttach} disabled={disabled} className={toolButton}>
                <Icon name="attach" />
              </button>
            )}
            {skills.length > 0 && (
              <button type="button" aria-label="Skills" onClick={() => onValueChange("/")} disabled={disabled} className={toolButton}>
                <Icon name="slash" />
              </button>
            )}
            {mic && (
              <button
                type="button"
                aria-label={recording ? "Stop recording" : "Record a voice message"}
                aria-pressed={recording ?? false}
                onClick={onMic}
                disabled={disabled}
                className={cx(toolButton, recording && "text-live hover:text-live")}
              >
                <Icon name="mic" />
              </button>
            )}
            {afterTools}
            {tokenText ? (
              <span className="type-mono-xs text-faint">{tokenText}</span>
            ) : (
              context && (
                // A 28px box like the tool buttons, so the ring keeps their 36px rhythm.
                <span className="flex size-28 shrink-0 items-center justify-center">
                  <ContextRing used={context.used} window={context.window} detail={context.detail} />
                </span>
              )
            )}
            <span className="flex-1" />
            {beforeSend}
            {showStop ? (
              <button
                type="button"
                aria-label="Stop"
                onClick={onStop}
                className="flex size-34 items-center justify-center rounded-pill bg-ink text-ground hover:bg-ink-hover active:bg-ink-pressed"
              >
                <span aria-hidden className="size-10 rounded-xs bg-ground" />
              </button>
            ) : showTalk ? (
              <Tooltip label="Live voice">
                <button
                  type="button"
                  aria-label="Start live voice"
                  onClick={onTalk}
                  className="flex size-34 items-center justify-center rounded-pill bg-ink text-ground hover:bg-ink-hover active:bg-ink-pressed"
                >
                  <Icon name="audio-lines" size={16} />
                </button>
              </Tooltip>
            ) : (
              <button
                type="button"
                aria-label={uploading ? "Uploading" : busy ? "Add to the current turn" : "Send"}
                onClick={() => onSend()}
                disabled={!canSend}
                className={cx(
                  "flex size-34 items-center justify-center rounded-pill bg-ink text-ground enabled:hover:bg-ink-hover enabled:active:bg-ink-pressed",
                  // While an upload runs the button is the upload, so it stays legible.
                  uploading ? "cursor-wait" : "disabled:opacity-40",
                )}
              >
                {uploading ? <DotLoader className="px-0" /> : <Icon name="send" size={16} />}
              </button>
            )}
          </div>
        </div>
        {overlay}
      </div>
      {(hint || footTrailing) && (
        // The trailing control keeps its width at the right; the hint takes what is left and wraps.
        <div className="flex items-center gap-8 px-4">
          {hint && <p className="min-w-0 flex-1 type-small text-faint">{hint}</p>}
          {footTrailing && <div className="ml-auto flex min-w-0 shrink items-center justify-end">{footTrailing}</div>}
        </div>
      )}
    </div>
  );
}
