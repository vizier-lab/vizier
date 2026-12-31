import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";
import { Waveform, sampleLevels } from "../AudioPlayer/Waveform";

export type VoiceRecorderProps = {
  /** Recording: a live timer and the voice as it is heard. Recorded: play it back. */
  mode: "recording" | "recorded";
  /** Seconds recorded. */
  elapsed: number;
  levels?: number[];
  /** Drops what was recorded. */
  onDiscard?: () => void;
  /** Recording: ends it and keeps it, to listen back before sending. */
  onStop?: () => void;
  playing?: boolean;
  onPlayingChange?: (playing: boolean) => void;
  /** Recorded only: how far playback has got, 0–1. */
  progress?: number;
  /** Recorded only: under the row, what became of the recording: "Transcribing…". */
  note?: ReactNode;
  /** Recorded only: at the end of the row, what to do about it: a small `Button`. */
  action?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

/** The composer's voice row (X35): record, then send it, or stop and listen back first. */
export function VoiceRecorder({ mode, elapsed, levels = sampleLevels(24, 3), onDiscard, onStop, playing, onPlayingChange, progress = 0, note, action, className, ...rest }: VoiceRecorderProps) {
  const discard = onDiscard && <IconButton variant="ghost" icon="close" aria-label="Discard recording" title="Discard" onClick={onDiscard} />;
  if (mode === "recording") {
    return (
      <div role="status" className={cx("flex items-center gap-8", className)} {...rest}>
        {discard}
        <span aria-hidden className="size-8 shrink-0 rounded-pill bg-failed animate-shimmer motion-reduce:animate-none" />
        <span className="type-mono-sm-medium text-fg" aria-label={`Recording, ${clock(elapsed)}`}>
          {clock(elapsed)}
        </span>
        <Waveform levels={levels} live />
        {onStop && <IconButton size="sm" className="pointer-coarse:size-44" icon="square" aria-label="Stop and listen" title="Stop and listen" onClick={onStop} />}
      </div>
    );
  }
  return (
    <div className={cx("flex flex-wrap items-center gap-x-8 gap-y-2", className)} {...rest}>
      {discard}
      <IconButton
        size="sm"
        className="pointer-coarse:size-44"
        icon={playing ? "square" : "play"}
        aria-label={playing ? "Pause recording" : "Play recording"}
        onClick={() => onPlayingChange?.(!playing)}
      />
      <span aria-hidden className="relative h-2 min-w-0 flex-1 rounded-pill bg-border-strong">
        <span className="absolute inset-y-0 left-0 rounded-pill bg-fg" style={{ width: `${progress * 100}%` }} />
      </span>
      <span className="pr-8 type-mono-xs text-faint">{clock(elapsed)}</span>
      {action}
      {note && (
        <p role="status" className="basis-full px-8 pb-4 type-small text-muted">
          {note}
        </p>
      )}
    </div>
  );
}
