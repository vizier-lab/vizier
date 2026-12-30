import { useEffect, useId, useRef, useState, type CSSProperties, type HTMLAttributes, type ReactNode } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { dotColor, mixHex, themeEnds } from "../../lib/agentFace";
import { cx } from "../../lib/cx";
import { useAgentColors } from "../../lib/useSchemeColors";
import { useAgentNameColor } from "../AgentName/AgentName";
import { ContextRing } from "../ContextRing/ContextRing";
import { CometRing } from "./CometRing";
import { DotLoader } from "../DotLoader/DotLoader";
import { useDismiss } from "../../lib/dismiss";
import { MenuItem } from "../MenuItem/MenuItem";
import { MoreMenu } from "../MoreMenu/MoreMenu";
import { Spinner } from "../TrailHead/TrailHead";
import { ComposerPanel, ComposerSheet } from "./ComposerPanel";
import { MessageField } from "./MessageField";
import { SkillMenu, type SkillMenuItem } from "../SkillMenu/SkillMenu";
import { MentionMenu, type MentionMenuItem } from "../MentionMenu/MentionMenu";
import { Presence, popoverMotion } from "../../lib/Motion";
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
};

/** The work going on behind the conversation, as a small button in the row. */
export type ComposerWork = {
  count: number;
  /** After the count: "running", "finished". */
  word: string;
  /** Something is moving, so a spinner leads it; otherwise a still ring (it waits for an answer, or to be delivered). */
  live: boolean;
  /** What the ring means, for assistive tech: "1 waiting for an answer". */
  note?: string;
  open: boolean;
  onToggle: () => void;
};

/** Companion mode for this conversation: `on` while it is in the island. */
export type ComposerCompanion = { on: boolean; onToggle: () => void };

/** Remote mode for this conversation: `on` while other devices can use this computer's tools in it. */
export type ComposerRemote = {
  on: boolean;
  open: boolean;
  onToggle: () => void;
  /** Escape, and a press outside. */
  onClose: () => void;
  /** A `RemotePanel`, which floats over the box while `open`. */
  panel: ReactNode;
};

/** Files on their way with the message. */
export type ComposerSending = {
  /** How many have yet to arrive. */
  files: number;
  /** All of them together: "12.4 of 38 MB". */
  amount?: string;
  /** Calls every upload off and leaves the message as it was. */
  onCancel: () => void;
};

/** What is open inside the box: a `WorkPanel`. */
export type ComposerOpened = {
  content: ReactNode;
  /** Its ×, Escape, and a press outside the composer. */
  onClose: () => void;
  /** One item of a list is showing: Escape goes back to the list before it closes. */
  onBack?: () => void;
  /** Stays through a press outside, for something that closing would lose (`/btw`). */
  persistent?: boolean;
};

export type ComposerProps = {
  /** Whose color Send, the light, the focused edge and an active companion button take. A plain agent, or none, keeps ink and emerald. */
  agentId?: string;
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
  onStop?: () => void;
  /** Can't send: the reason replaces the placeholder ("Archivist can't answer until it restarts"). */
  disabledReason?: string;
  /** Work stopped by a role limit or a missing collection: the owner may choose another model, someone shared with only sees the message. */
  stopped?: { message: string; action?: ReactNode };
  /** What the message is about: `ReferenceChip`s. They say nothing alone, so Send waits for words or a file. */
  references?: ReactNode;
  /** Backspace in an empty box: takes the last reference out. */
  onDropReference?: () => void;
  /** The message's files above the text: an `UploadRow`. */
  attachments?: ReactNode;
  /** Off when none of the files can go: they alone don't make a message to send. */
  sendable?: boolean;
  /** Shown beside the plus while the message's files are on their way. */
  sending?: ComposerSending;
  /** Why the message was not sent, in the same place: "Message not sent. Press Send to try again, or remove the file." */
  held?: string;
  onAttach?: () => void;
  onMic?: () => void;
  /** Offer the mic button. Off for an agent that can't transcribe speech. */
  mic?: boolean;
  /**
   * Voice messages, spoken replies and calls work in the desktop app only, and this is a browser.
   * They stay in sight, faint; pressing the voice button is the host's to answer.
   */
  appOnly?: { mic?: boolean; spoken?: boolean; talk?: boolean };
  /** The mic is recording (it turns live). */
  recording?: boolean;
  /** Voice mode: a VoiceRecorder row in place of the text. */
  voice?: ReactNode;
  /** A live voice call's `CallRow`, above the text: typing stays possible during a call. */
  call?: ReactNode;
  /** The next message asks for a spoken reply. Left out for an agent that can't speak. */
  spoken?: { on: boolean; onChange: (on: boolean) => void };
  /**
   * Just left of Send: a host's own control, e.g. a `ContextButton` that opens the model picker.
   * It takes the context ring's place when it draws the context itself.
   */
  beforeSend?: ReactNode;
  /** Before the context ring. Left out where there is no companion mode. */
  companion?: ComposerCompanion;
  /** Beside the companion button. Left out where this computer has nothing to lend. */
  remote?: ComposerRemote;
  /** Work running behind the conversation. Left out, no button. */
  work?: ComposerWork;
  /** What is open above the text; on a `phone`, in a sheet; under the tools of a `bare` one. */
  opened?: ComposerOpened | null;
  /** A phone: short words, and what opens is a bottom sheet. */
  phone?: boolean;
  /**
   * Starts a live voice call. Given, Send shows the voice icon while there is nothing to
   * send, and turns back into Send as soon as there is. Leave it out for an agent with no voice.
   */
  onTalk?: () => void;
  /** Laid over the input box exactly (a DropZone overlay while files are dragged onto the island). */
  overlay?: ReactNode;
  /** The agent's skills, for the slash menu. */
  skills?: SkillMenuItem[];
  /** The "@" menu, when the host has a token to complete. The composer owns its keys, like the slash menu's. */
  suggest?: ComposerSuggest | null;
  /** The context meter, just left of Send. */
  context?: { used: number; window: number; detail?: string };
  /** Replaces "Message {agentName}, or / for skills", e.g. in an app's chat. */
  placeholder?: string;
  /** At the start of a `bare` composer's tool row: a host's own tool, e.g. sharing a window. */
  beforeTools?: ReactNode;
  /**
   * No box of its own: the host is the box (the companion island). Its text is always over its
   * tools, which stay in sight, and its menus open under it and take up room there, since a window
   * as large as its content has no room above.
   */
  bare?: boolean;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

/**
 * Where a person writes: the text on top, its Markdown styled as it is typed, and the tools in a row under it. The plus holds what can be added, running work is a count that opens inside the box,
 * and Send is square. "/" opens the skill menu. Text entry focuses a solid edge in the agent's color;
 * while the agent works, a comet circles the border instead. Enter sends, Shift+Enter breaks the line; while busy,
 * Ctrl/Cmd+Enter queues.
 */
export function Composer({
  agentId = "",
  agentName,
  value,
  onValueChange,
  onSend,
  busy,
  uploading,
  onStop,
  disabledReason,
  stopped,
  references,
  onDropReference,
  attachments,
  sendable = true,
  sending,
  held,
  onAttach,
  onMic,
  mic = true,
  appOnly,
  recording,
  voice,
  call,
  spoken,
  beforeSend,
  companion,
  remote,
  work,
  opened,
  phone,
  beforeTools,
  bare,
  onTalk,
  overlay,
  skills = [],
  suggest = null,
  placeholder,
  context,
  className,
  style,
  ...rest
}: ComposerProps) {
  const id = useId();
  const accent = useAccent(agentId);
  const [active, setActive] = useState(0);
  const disabled = !!disabledReason || !!stopped;
  const slash = /^\/(\S*)$/.exec(value);
  const matches = slash ? skills.filter((s) => s.name.toLowerCase().includes(slash[1].toLowerCase())) : [];
  // Escape or a press elsewhere puts the menu away until the text changes.
  const [put, setPut] = useState<string | null>(null);
  const menuOpen = !!slash && skills.length > 0 && put !== value;
  const menuRoot = useRef<HTMLDivElement>(null);
  useDismiss(menuOpen, () => setPut(value), menuRoot);
  const suggestOpen = !!suggest && !disabled;
  useDismiss(suggestOpen, () => suggest?.onDismiss(), menuRoot);
  const [suggestActive, setSuggestActive] = useState(0);
  const suggestCount = suggest?.items.length ?? 0;
  const suggestIndex = Math.min(suggestActive, Math.max(0, suggestCount - 1));
  const listId = suggestOpen ? `${id}-mentions` : `${id}-skills`;
  const hasContent = value.trim().length > 0 || (!!attachments && sendable) || !!voice;
  // While the agent works, typing something turns Stop back into Send: the message queues.
  // An upload in flight holds Send back too: the message waits for its files.
  const canSend = !disabled && !uploading && hasContent;
  const showStop = busy && !hasContent;
  const queueing = !!busy && !disabled && value.trim().length > 0;
  const showTalk = !!onTalk && !busy && !disabled && !hasContent && !uploading;

  // The whole composer, so typing beside what is open doesn't close it.
  const escape = opened?.onBack ?? opened?.onClose;
  useDismiss(
    !!opened && !phone && !menuOpen && !suggestOpen,
    () => !opened?.persistent && opened?.onClose(),
    menuRoot,
    undefined,
    escape,
  );

  const remotePanel = useRef<HTMLDivElement>(null);
  const remoteButton = useRef<HTMLButtonElement>(null);
  const remoteOpen = !!remote?.open && !bare && !voice;
  useDismiss(remoteOpen, () => remote?.onClose(), remotePanel, remoteButton, () => {
    remote?.onClose();
    remoteButton.current?.focus();
  });
  useEffect(() => {
    if (remoteOpen) remotePanel.current?.focus({ preventScroll: true });
  }, [remoteOpen]);

  /** Whether the key was the composer's own; the field does nothing more with one that was. */
  const onKeyDown = (e: KeyboardEvent): boolean => {
    if (e.key === "Backspace" && !value && references && onDropReference) {
      e.preventDefault();
      onDropReference();
      return true;
    }
    if (suggest && suggestOpen) {
      if (e.key === "Escape") {
        // `useDismiss` puts the menu away: doing it here too would let the same press reach what is open under it.
        e.preventDefault();
        return true;
      }
      if (suggestCount) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          setSuggestActive((a) => (Math.min(a, suggestCount - 1) + (e.key === "ArrowDown" ? 1 : suggestCount - 1)) % suggestCount);
          return true;
        }
        // Tab and Enter both complete the mention; Enter never sends while the list is open.
        if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
          e.preventDefault();
          suggest.onPick(suggest.items[suggestIndex]);
          return true;
        }
      }
    }
    if (menuOpen && matches.length) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setActive((a) => (a + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length);
        return true;
      }
      if (e.key === "Tab") {
        e.preventDefault();
        onValueChange(`/${matches[active].name} `);
        return true;
      }
    }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (menuOpen && matches.length) {
        onValueChange(`/${matches[active].name}`);
        onSend();
        return true;
      }
      // Ctrl+Enter (Cmd+Enter on macOS) queues while the agent works; idle, it simply sends.
      const queue = !!busy && (e.ctrlKey || e.metaKey);
      if (canSend) onSend(queue ? { queue } : undefined);
      return true;
    }
    return false;
  };

  const toolButton = "flex size-28 shrink-0 items-center justify-center rounded-sm text-muted hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40";
  // A thumb's size on a phone; the island's window is narrow, but it is not a phone.
  const touch = !bare && "max-lg:size-44";
  // Stands a little apart from the tools, so a press meant for them does not send.
  const sendButton = cx("flex size-34 shrink-0 items-center justify-center rounded-md bg-(--composer-fill) text-(--composer-on-fill) shadow-key-ink", !bare && "ml-6", touch);
  const sendHover = "enabled:hover:bg-(--composer-fill-hover) enabled:active:bg-(--composer-fill-pressed) enabled:active:translate-y-1 enabled:active:shadow-none";
  const working = !!busy && !disabled;
  const said = placeholder ?? (busy && !bare ? "Add to this reply" : `Message ${agentName}${skills.length > 0 && !phone ? ", or / for skills" : ""}`);

  const menu =
    suggestOpen && suggest ? (
      <MentionMenu
        id={`${id}-mentions`}
        label={suggest.label}
        items={suggest.items}
        query={suggest.query}
        emptyText={suggest.emptyText}
        active={suggestIndex}
        onActiveChange={setSuggestActive}
        onPick={suggest.onPick}
        touch={phone && !bare}
      />
    ) : menuOpen ? (
      <SkillMenu
        id={`${id}-skills`}
        items={matches}
        query={slash?.[1] ?? ""}
        active={Math.min(active, Math.max(0, matches.length - 1))}
        onActiveChange={setActive}
        onPick={(s) => onValueChange(`/${s.name} `)}
        touch={phone && !bare}
      />
    ) : null;
  const beside = phone ? null : opened?.content;

  return (
    <div className={className} style={{ ...accent, ...style }} {...rest}>
      <div ref={menuRoot} className={cx("relative", bare && "flex flex-col-reverse")}>
        {bare && (
          <Presence>
            {menu ? (
              <ComposerPanel key="menu" under>{menu}</ComposerPanel>
            ) : (
              beside && <ComposerPanel key="opened" flush>{beside}</ComposerPanel>
            )}
          </Presence>
        )}
        <Presence>
          {remoteOpen && remote && (
            <motion.div
              key="remote"
              ref={remotePanel}
              tabIndex={-1}
              className="absolute bottom-full left-0 z-20 mb-10 max-w-full outline-none"
              {...popoverMotion}
            >
              {remote.panel}
            </motion.div>
          )}
        </Presence>
        <div
          data-composer-box
          className={cx(
            "group/composer relative flex flex-col",
            bare ? "gap-10" : "@container rounded-xl border surface-lifted shadow-lift",
            // The comet runs over a plain edge: on one of its own color it would not be seen.
            !bare && (working ? "border-border-strong" : "border-transparent"),
            !bare && !working && !disabled && "has-[[data-message-field]:focus]:border-(--composer-edge)",
          )}
        >
          {!bare && <Presence>{working && <CometRing key="comet" />}</Presence>}
          {!bare && (
            <Presence>
              {(menu || beside) && (
                <ComposerPanel key="panel">
                  {menu}
                  {/* Only hidden while a menu has its place, so it comes back as it was. */}
                  {beside && <div className={menu ? "hidden" : "contents"}>{beside}</div>}
                </ComposerPanel>
              )}
            </Presence>
          )}
          {call && <div className={cx(!bare && "px-14 pt-12")}>{call}</div>}
          {stopped && (
            <div className={cx("flex flex-wrap items-center gap-x-12 gap-y-8 type-small text-retrying", !bare && "px-14 pt-12")}>
              <span className="min-w-200 flex-1">{stopped.message}</span>
              {stopped.action}
            </div>
          )}
          {references && <div className={cx("flex flex-wrap gap-6", !bare && "px-10 pt-10")}>{references}</div>}
          {attachments && <div className={cx("min-w-0", !bare && "px-10 pt-10")}>{attachments}</div>}
          {/* The text on a line of its own, the tools under it. A recording takes the text's place in the tools' line. */}
          <div className={cx("flex items-center", bare ? "gap-x-4 gap-y-10" : "gap-x-2 gap-y-6 p-6 max-lg:p-4", (bare || !voice) && "flex-wrap")}>
          {!bare && !voice && (
            <PlusMenu disabled={disabled} onAttach={onAttach} onMic={mic ? onMic : undefined} spoken={spoken} appOnly={appOnly} />
          )}
          {voice ? (
            <div className={cx("min-w-0", bare ? "basis-full" : "flex-1 max-lg:[&_button]:size-44")}>{voice}</div>
          ) : (
            <MessageField
              value={value}
              disabled={disabled}
              onValueChange={(next) => {
                onValueChange(next);
                setActive(0);
                setSuggestActive(0);
              }}
              onKeyDown={onKeyDown}
              placeholder={disabledReason ?? (recording ? "" : said)}
              label={`Message ${agentName}`}
              listId={menuOpen || suggestOpen ? listId : undefined}
              activeId={
                suggestOpen ? (suggestCount ? `${listId}-${suggestIndex}` : undefined) : menuOpen && matches.length ? `${listId}-${active}` : undefined
              }
              className="order-first basis-full"
              fieldClassName={bare ? undefined : "px-8 pt-8 max-lg:type-touch-field"}
            />
          )}
          {recording && !voice && <p className="basis-full type-body text-fg">Recording · press the mic again to stop</p>}
          {/* In the island the tools never wrap: the names among them shorten, and Send keeps its place. A tooltip's wrapper shrinks, so one in this line stands in a box that doesn't. */}
          <div className={bare ? "flex min-w-0 basis-full items-center gap-x-4" : "contents"}>
              {bare && (
                <>
                  {/* Every tool is a 28px box, 4px apart, so the icons sit on an even 32px rhythm. */}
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
                  {spoken && (
                    <span className="flex shrink-0">
                      <Tooltip label="Ask for a spoken reply">
                        <button
                          type="button"
                          aria-label="Ask for a spoken reply"
                          aria-pressed={spoken.on}
                          onClick={() => spoken.onChange(!spoken.on)}
                          className={cx(toolButton, spoken.on && "text-live hover:text-live")}
                        >
                          <Icon name="volume-2" />
                        </button>
                      </Tooltip>
                    </span>
                  )}
                  {context && !beforeSend && (
                    // A 28px box like the tool buttons, so the ring keeps their rhythm.
                    <span className="flex size-28 shrink-0 items-center justify-center">
                      <ContextRing used={context.used} window={context.window} detail={context.detail} />
                    </span>
                  )}
                </>
              )}
              {!bare && !voice && (
                <>
                  {/* Chosen behind the plus, so it has to show here while it is on. */}
                  {spoken?.on && (
                    <Tooltip label="The reply will be spoken. Press to turn off">
                      <button
                        type="button"
                        aria-label="Spoken reply is on. Turn off"
                        onClick={() => spoken.onChange(false)}
                        className={cx("flex size-34 shrink-0 items-center justify-center rounded-md text-live hover:bg-raised", touch)}
                      >
                        <Icon name="volume-2" />
                      </button>
                    </Tooltip>
                  )}
                  {work && <WorkButton work={work} />}
                </>
              )}
              {!voice && (sending || held) && <SendingLine sending={sending} held={held} />}
              {bare && !sending && !held && <span className="flex-1" />}
              {!bare && !voice && companion && (
                <Tooltip label={companion.on ? "End companion mode" : "Companion mode"}>
                  <button
                    type="button"
                    aria-label={companion.on ? "End companion mode" : "Companion mode"}
                    onClick={companion.onToggle}
                    className={cx(
                      "flex size-34 shrink-0 items-center justify-center rounded-md transition-colors hover:bg-raised",
                      companion.on ? "text-(--composer-edge)" : "text-muted hover:text-fg",
                      touch,
                    )}
                  >
                    <Icon name="companion" />
                  </button>
                </Tooltip>
              )}
              {!bare && !voice && remote && (
                <Tooltip label={remote.on ? "Remote mode is on" : "Remote mode"}>
                  <button
                    ref={remoteButton}
                    type="button"
                    aria-label={remote.on ? "Remote mode is on" : "Remote mode"}
                    aria-haspopup="dialog"
                    aria-expanded={remote.open}
                    onClick={remote.onToggle}
                    className={cx(
                      "flex size-34 shrink-0 items-center justify-center rounded-md transition-colors hover:bg-raised",
                      remote.on ? "text-(--composer-edge)" : remote.open ? "text-fg" : "text-muted hover:text-fg",
                      touch,
                    )}
                  >
                    <Icon name="remote" />
                  </button>
                </Tooltip>
              )}
              {/* On a wide box the key that queues takes the place of the model while there is something to queue. */}
              {!bare && !voice && queueing && !sending && !held && <QueueHint />}
              <div className={cx("flex min-w-0 items-center", !bare && "justify-end", !bare && (sending || held ? "@max-[480px]:hidden" : "flex-1 basis-0"), voice && !bare && "hidden", queueing && !bare && "@min-[480px]:hidden")}>
                {beforeSend ||
                  (!bare && context && (
                    <span className={cx("flex size-34 items-center justify-center", touch)}>
                      <ContextRing used={context.used} window={context.window} detail={context.detail} />
                    </span>
                  ))}
              </div>
              {showStop ? (
                <button
                  type="button"
                  aria-label="Stop"
                  onClick={onStop}
                  className={cx(sendButton, sendHover)}
                >
                  <span aria-hidden className="size-10 rounded-xs bg-current" />
                </button>
              ) : showTalk ? (
                <span className="flex shrink-0">
                  <Tooltip label={appOnly?.talk ? "Live voice needs the desktop app" : "Live voice"}>
                    <button
                      type="button"
                      aria-label={appOnly?.talk ? "Live voice needs the desktop app" : "Start live voice"}
                      onClick={onTalk}
                      className={appOnly?.talk ? cx(sendButton, "bg-raised text-faint hover:bg-pressed") : cx(sendButton, sendHover)}
                    >
                      <Icon name="audio-lines" size={16} />
                    </button>
                  </Tooltip>
                </span>
              ) : (
                <button
                  type="button"
                  aria-label={uploading ? "Uploading" : busy ? "Add to the current turn" : "Send"}
                  onClick={() => onSend()}
                  disabled={!canSend}
                  className={cx(
                    sendButton,
                    sendHover,
                    // While an upload runs the button is the upload, so it stays legible.
                    uploading ? "cursor-wait" : "disabled:opacity-40",
                  )}
                >
                  {uploading ? <DotLoader className="px-0" /> : <Icon name="send" size={16} />}
                </button>
              )}
          </div>
          </div>
        </div>
        {overlay}
      </div>
      {!bare && phone && opened !== undefined && (
        <ComposerSheet open={!!opened} onClose={() => opened?.onClose()} onEscape={() => escape?.()}>
          {opened?.content}
        </ComposerSheet>
      )}
    </div>
  );
}

/** What a plain agent's composer is drawn in. */
const PLAIN = {
  "--composer-fill": "var(--vz-ink)",
  "--composer-fill-hover": "var(--vz-ink-hover)",
  "--composer-fill-pressed": "var(--vz-ink-pressed)",
  "--composer-on-fill": "var(--vz-ground)",
  "--composer-edge": "var(--vz-live)",
  "--composer-light": "var(--vz-text)",
} as CSSProperties;

/** The colors of the parts that take the agent's: Send, the focused edge and an active companion button, and the light. */
function useAccent(agentId: string): CSSProperties {
  const shade = useAgentNameColor(agentId);
  const tokens = useAgentColors();
  if (!shade || !tokens) return PLAIN;
  const { light, dark } = themeEnds(tokens);
  return {
    "--composer-fill": shade,
    "--composer-fill-hover": mixHex(shade, tokens.text, 0.12),
    "--composer-fill-pressed": mixHex(shade, tokens.text, 0.24),
    "--composer-on-fill": dotColor(shade, light, dark),
    "--composer-edge": shade,
    "--composer-light": shade,
  } as CSSProperties;
}

/** How the message's files are doing, in the tools' line. */
function SendingLine({ sending, held }: Pick<ComposerProps, "sending" | "held">) {
  const line = "flex min-w-0 flex-1 items-center gap-4 pl-4 type-small";
  if (!sending)
    return (
      <p role="alert" className={cx(line, "text-failed-text")}>
        {held}
      </p>
    );
  const files = `Sending ${sending.files} ${sending.files === 1 ? "file" : "files"}`;
  return (
    <div className={cx(line, "text-muted")}>
      {/* Said when the number of files changes, not with every byte. */}
      <span role="status" className="sr-only">
        {files}
      </span>
      <span aria-hidden className="min-w-0 truncate">
        <span className="@max-[480px]:hidden">{files}{sending.amount && " · "}</span>
        {sending.amount && <span className="type-mono-sm tabular-nums">{sending.amount}</span>}
      </span>
      <button type="button" onClick={sending.onCancel} className="flex h-28 shrink-0 items-center rounded-sm px-8 type-small-medium text-soft hover:bg-raised hover:text-fg max-lg:h-44">
        Cancel
      </button>
    </div>
  );
}

/** What can be added to a message. */
function PlusMenu({ disabled, onAttach, onMic, spoken, appOnly }: Pick<ComposerProps, "onAttach" | "onMic" | "spoken" | "appOnly"> & { disabled: boolean }) {
  if (!onAttach && !onMic && !spoken && !appOnly?.mic && !appOnly?.spoken) return null;
  const item = "max-lg:h-44";
  return (
    <MoreMenu label="Add to the message" icon="plus" align="start" disabled={disabled} buttonClassName="max-lg:size-44" menuClassName="w-240">
      {onAttach && <MenuItem icon="attach" label="Attach files" className={item} onClick={onAttach} />}
      {appOnly?.mic ? (
        <AppOnly icon="mic" label="Record a voice message" />
      ) : (
        onMic && <MenuItem icon="mic" label="Record a voice message" className={item} onClick={onMic} />
      )}
      {appOnly?.spoken ? (
        <AppOnly icon="volume-2" label="Ask for a spoken reply" />
      ) : (
        spoken && (
          <MenuItem
            icon="volume-2"
            role="menuitemcheckbox"
            label="Ask for a spoken reply"
            selected={spoken.on}
            className={item}
            onClick={() => spoken.onChange(!spoken.on)}
          />
        )
      )}
    </MoreMenu>
  );
}

/** A choice that is there, but not in a browser. */
function AppOnly({ icon, label }: { icon: IconName; label: string }) {
  return (
    <div role="menuitem" aria-disabled="true" className="flex gap-10 px-8 py-8 text-faint">
      <Icon name={icon} size={15} className="shrink-0" />
      <span className="flex min-w-0 flex-col gap-2">
        <span className="type-ui">{label}</span>
        <span className="type-small">Desktop app only</span>
      </span>
    </div>
  );
}

function WorkButton({ work }: { work: ComposerWork }) {
  return (
    <button
      type="button"
      aria-expanded={work.open}
      aria-label={[`${work.count} ${work.word}`, work.note].filter(Boolean).join(", ")}
      onClick={work.onToggle}
      className={cx(
        "flex h-34 shrink-0 items-center gap-6 rounded-md px-8 type-small whitespace-nowrap hover:bg-raised hover:text-fg max-lg:h-44 max-lg:min-w-44 max-lg:justify-center",
        work.open ? "bg-raised text-fg" : "text-soft",
      )}
    >
      <span aria-hidden className="flex w-10 justify-center">
        {work.live ? <Spinner /> : <span className="size-6 rounded-pill inset-ring-[1.5px] inset-ring-muted" />}
      </span>
      <span>
        {work.count}
        <span className="hidden @min-[480px]:inline"> {work.word}</span>
      </span>
    </button>
  );
}

/** While the agent works, Enter adds to its reply; this names the key that waits for it instead. */
function QueueHint() {
  const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
  return <span className="ml-auto hidden shrink-0 px-8 type-small text-faint @min-[480px]:inline">{mac ? "⌘ Enter" : "Ctrl+Enter"} to send after</span>;
}
