import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { DotLoader } from "../DotLoader/DotLoader";
import { useAgentNameColor } from "../AgentName/AgentName";
import { Waveform } from "../AudioPlayer/Waveform";
import { cx } from "../../lib/cx";

/** Where a live voice call is. */
export type CallState =
  | "connecting"
  | "listening"
  | "speaking"
  | "interrupted"
  | "reconnecting"
  | "ended"
  | "failed";

export type CallRowProps = {
  state: CallState;
  /** Whose call: its voice is drawn in its color. */
  agentId?: string;
  /** Seconds since the call started, shown as m:ss. */
  elapsedSeconds?: number;
  /**
   * The sound as it is heard, 0 to 1, newest last: the microphone while listening, the reply while
   * speaking. Drawn like the recorder's waveform, scrolling left as levels arrive.
   */
  levels?: number[];
  /** Why the call ended or failed, in a few words: "microphone blocked". */
  reason?: string;
  /** The person can't be heard. */
  muted?: boolean;
  /** Mutes and unmutes. Without it there is no mic button. */
  onMutedChange?: (muted: boolean) => void;
  /** Replies are read aloud; otherwise they arrive as text only. */
  spokenReplies?: boolean;
  /** Turns spoken replies on and off. Without it, as for an agent with no voice, there is no speaker button. */
  onSpokenRepliesChange?: (on: boolean) => void;
  /** Ends the call. Offered while it runs. */
  onEnd?: () => void;
  /** Starts a new call after an ending. */
  onRestart?: () => void;
  /** Puts the ended row away. */
  onDismiss?: () => void;
  /** Under the row while the call runs: what is different about it, such as replies that come as text. */
  note?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

const WORD: Record<CallState, string> = {
  connecting: "Connecting",
  listening: "Listening",
  speaking: "Speaking",
  interrupted: "Interrupted",
  reconnecting: "Reconnecting",
  ended: "Call ended",
  failed: "Call failed",
};

/**
 * The word a call's state is read as, here and wherever a host names it. Muted takes the place of
 * "Listening" only: while the agent speaks, that is still what is happening.
 */
export function callWord(state: CallState, muted = false): string {
  return muted && state === "listening" ? "Muted" : WORD[state];
}

function clock(total: number): string {
  const s = Math.max(0, Math.floor(total));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

const endKey = "key h-26 shrink-0 rounded-sm border border-failed-line px-10 type-ui-medium text-failed shadow-key transition-colors hover:bg-failed-bg active:translate-y-1 active:shadow-none pointer-coarse:h-44 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus";
const textButton = "shrink-0 rounded-xs type-ui-medium hover:underline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus";

/** One of the call's switches. Pressed is off: filled and struck through, so it never rests on color. */
function Switch({ label, title, icon, off, onClick }: { label: string; title: string; icon: IconName; off: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={off}
      title={title}
      onClick={onClick}
      // A thumb's size by pointer, not by width: the companion island is narrow and used with a mouse.
      className={cx(
        "flex size-26 shrink-0 items-center justify-center rounded-sm border border-border-strong transition-colors pointer-coarse:size-44 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus",
        off ? "translate-y-1 well text-fg shadow-well" : "key text-muted shadow-key hover:bg-raised hover:text-fg",
      )}
    >
      <Icon name={icon} size={15} />
    </button>
  );
}

/**
 * A live voice call, as a row in the composer above the text: drawn like the voice
 * recorder's row, so a call and a recording read as one family and the composer keeps
 * only the strip. While the call runs: the recorder's dot, red while the microphone is open (also
 * under the agent's voice, which can be talked over) and grey while it is not, then the sound as a waveform filling the row, live-colored while
 * the agent speaks, then the time, the switches for the microphone and the spoken replies, and End.
 * A word takes the waveform's place only when there is no sound to show: connecting,
 * reconnecting. Muted, the waveform is a still row. After it ends: the reason, Start again and a close. What the agent does
 * meanwhile shows in its activity trail, never here.
 */
export function CallRow({
  state,
  agentId,
  elapsedSeconds = 0,
  levels = [],
  reason,
  muted = false,
  onMutedChange,
  spokenReplies = true,
  onSpokenRepliesChange,
  onEnd,
  onRestart,
  onDismiss,
  note,
  className,
  ...rest
}: CallRowProps) {
  const color = useAgentNameColor(agentId ?? "");
  const over = state === "ended" || state === "failed";
  if (over) {
    return (
      <div className={cx("flex min-h-24 items-center gap-10", className)} {...rest}>
        <span role="status" data-state={state} className="flex min-w-0 flex-1 items-center gap-6 type-ui whitespace-nowrap">
          <span className="font-medium text-fg">{WORD[state]}</span>
          {reason && (
            <>
              <span aria-hidden className="text-faint">·</span>
              <span title={reason} className={cx("min-w-0 truncate", state === "failed" ? "text-failed-text" : "text-muted")}>
                {reason}
              </span>
            </>
          )}
        </span>
        {onRestart && (
          <button type="button" onClick={onRestart} className={cx(textButton, "text-fg")}>
            Start again
          </button>
        )}
        {onDismiss && (
          <button
            type="button"
            aria-label="Dismiss"
            onClick={onDismiss}
            className="flex size-24 shrink-0 items-center justify-center rounded-pill text-muted hover:bg-raised hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus"
          >
            <Icon name="close" size={12} />
          </button>
        )}
      </div>
    );
  }

  const word = callWord(state, muted);
  // While sound can move, the waveform says it; a word is left for what the waveform can't show.
  const said = state === "connecting" || state === "reconnecting";
  const heard = !muted && state !== "connecting" && state !== "reconnecting";
  const row = (
    <div className={cx("flex min-h-24 items-center gap-10", !note && className)} {...(note ? {} : rest)}>
      <span aria-hidden className={cx("size-8 shrink-0 rounded-pill", heard ? "bg-failed animate-shimmer motion-reduce:animate-none" : "bg-unlit")} />
      <span
        role="status"
        data-state={state}
        className={cx(said ? "shrink-0 type-ui-medium whitespace-nowrap" : "sr-only", state === "reconnecting" ? "text-retrying" : "text-fg")}
      >
        {word}
      </span>
      {said ? (
        <span className="flex min-w-0 flex-1 items-center"><DotLoader className="text-faint" /></span>
      ) : (
        // Muted, the row stays and lies still: what the microphone picks up is not heard.
        <Waveform levels={muted && state !== "speaking" ? [] : levels} live voice={state === "speaking" ? "agent" : "person"} color={color} />
      )}
      <span className="shrink-0 type-mono-sm-medium tabular-nums text-muted" aria-label={`${clock(elapsedSeconds)} elapsed`}>
        {clock(elapsedSeconds)}
      </span>
      {(onMutedChange || onSpokenRepliesChange) && (
        <span className="flex shrink-0 items-center gap-6">
          {onMutedChange && (
            <Switch
              label="Mute microphone"
              title={muted ? "Unmute microphone" : "Mute microphone"}
              icon={muted ? "mic-off" : "mic"}
              off={muted}
              onClick={() => onMutedChange(!muted)}
            />
          )}
          {onSpokenRepliesChange && (
            <Switch
              label="Turn off spoken replies"
              title={spokenReplies ? "Turn off spoken replies" : "Turn on spoken replies"}
              icon={spokenReplies ? "volume-2" : "volume-x"}
              off={!spokenReplies}
              onClick={() => onSpokenRepliesChange(!spokenReplies)}
            />
          )}
        </span>
      )}
      {onEnd && (
        <button type="button" aria-label="End live voice" onClick={onEnd} className={endKey}>
          End
        </button>
      )}
    </div>
  );
  if (!note) return row;
  return (
    <div className={cx("flex flex-col gap-2", className)} {...rest}>
      {row}
      <p className="type-small text-muted">{note}</p>
    </div>
  );
}
