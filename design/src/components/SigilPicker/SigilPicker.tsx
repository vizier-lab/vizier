import { useRef } from "react";
import type { HTMLAttributes } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Button } from "../Button/Button";
import { cx } from "../../lib/cx";
import type { AgentProfile, ProfileColor, ProfileStyle } from "../../lib/agentFace";
import { ColorSwatches } from "./ColorSwatches";
import { StyleTiles } from "./StyleTiles";

/** Where the pattern comes from: the agent id until it is rerolled, then the seed. */
export function PatternHint({ seeded, onReset, className }: { seeded: boolean; onReset?: () => void; className?: string }) {
  return (
    <span className={cx("type-small text-faint", className)}>
      {seeded ? (
        <>
          Rerolled ·{" "}
          {onReset ? (
            <button type="button" onClick={onReset} className="rounded-xs underline underline-offset-2 hover:text-fg">
              use agent ID
            </button>
          ) : (
            "not the agent ID"
          )}
        </>
      ) : (
        "From the agent ID"
      )}
    </span>
  );
}

export type SigilPickerProps = {
  agentId: string;
  profile?: AgentProfile;
  /** An uploaded picture, shown instead of the generated face. */
  imageSrc?: string;
  /** Another pattern; the caller makes the seed (`newSeed`) and saves it. */
  onReroll: () => void;
  /** Back to the pattern the agent id gives. */
  onResetSeed?: () => void;
  disabled?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/** An agent's face on Config: the face itself, a Reroll button, and where its pattern comes from. */
export function SigilPicker({ agentId, profile, imageSrc, onReroll, onResetSeed, disabled, className, ...rest }: SigilPickerProps) {
  return (
    <div className={cx("flex w-112 shrink-0 flex-col items-center gap-8", className)} {...rest}>
      <Sigil agentId={agentId} profile={profile} image={imageSrc} size="xl" label="Agent face" className="animate-fade-in motion-reduce:animate-none" key={`${profile?.style}${profile?.color}${profile?.seed}${imageSrc}`} />
      <Button variant="secondary" size="sm" icon="dice" onClick={onReroll} disabled={disabled || !!imageSrc}>
        Reroll
      </Button>
      <div className="min-h-16 text-center">{!imageSrc && <PatternHint seeded={!!profile?.seed} onReset={disabled ? undefined : onResetSeed} />}</div>
    </div>
  );
}

export type ProfileControlsProps = {
  agentId: string;
  profile?: AgentProfile;
  /** The agent has an uploaded picture: it is the chosen tile, and Color is for the agent's name and marks. */
  hasPicture?: boolean;
  onStyle: (style: ProfileStyle) => void;
  onColor: (color: ProfileColor) => void;
  /** A file chosen for the Picture tile; the caller crops and saves it. Without it there is no Picture tile. */
  onUpload?: (file: File) => void;
  disabled?: boolean;
  className?: string;
};

/** The Style and Color groups, the same in the new agent dialog and on Config. */
export function ProfileControls({ agentId, profile, hasPicture = false, onStyle, onColor, onUpload, disabled, className }: ProfileControlsProps) {
  const input = useRef<HTMLInputElement>(null);
  const color = profile?.color ?? "plain";
  return (
    <div className={cx("flex flex-col gap-16", className)}>
      <div className="flex flex-col gap-8">
        <span className="type-small-strong text-fg">Style</span>
        <StyleTiles
          agentId={agentId}
          profile={profile}
          picture={hasPicture}
          onStyle={onStyle}
          onPicture={onUpload ? () => input.current?.click() : undefined}
          disabled={disabled}
        />
      </div>
      <div className="flex flex-col gap-8">
        <span className="flex items-baseline gap-6 type-small text-muted">
          <b className="type-small-strong text-fg">Color</b>
          {color === "plain" ? "Plain" : color[0].toUpperCase() + color.slice(1)}
        </span>
        <ColorSwatches value={color} onChange={onColor} disabled={disabled} />
      </div>
      {onUpload && (
        <input
          ref={input}
          type="file"
          accept="image/*"
          tabIndex={-1}
          aria-hidden
          className="hidden"
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = "";
            if (file) onUpload(file);
          }}
        />
      )}
    </div>
  );
}
