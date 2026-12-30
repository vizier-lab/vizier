import { useRef, useState } from "react";
import { Sigil, type SigilSize } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { newSeed, type AgentProfile } from "../../lib/agentFace";
import { Button } from "../Button/Button";
import { Floating } from "../Floating/Floating";
import { IconButton } from "../IconButton/IconButton";
import { ProfileControls } from "../SigilPicker/SigilPicker";

export type FacePanelProps = {
  agentId: string;
  profile?: AgentProfile;
  /** An uploaded picture, drawn in place of the pattern. */
  imageSrc?: string;
  /** A style or color change: a style also brings the drawn face back when a picture stood in. */
  onProfile: (profile: AgentProfile, dropPicture: boolean) => void;
  /** A file chosen for the picture; the caller crops, uploads and sets `imageSrc`. */
  onPicture: (file: File) => void;
  /** Why the last file couldn't be used, said inside the panel. */
  problem?: string;
  /** The face's size on its button. */
  size?: SigilSize;
  disabled?: boolean;
  /** Names the button, such as "Change Talos's face". */
  label?: string;
  className?: string;
};

/**
 * An agent's face as a button, opening one small panel: four drawn styles, nine colors, another
 * pattern, or a picture. The same panel wherever an agent is set up; changes show on the face at
 * once and are saved by the page around it.
 */
export function FacePanel({ agentId, profile, imageSrc, onProfile, onPicture, problem, size = "xl", disabled, label = "Change its face", className }: FacePanelProps) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const close = (refocus = true) => {
    setOpen(false);
    if (refocus) anchor.current?.focus({ preventScroll: true });
  };
  // A press outside closes only this panel. On the ground around a dialog that press would close
  // the dialog too, so the click it ends in is swallowed when it lands on something that holds the
  // face (the dialog's ground): the panel goes, the dialog under it stays.
  useDismiss(
    open,
    () => {
      const face = anchor.current;
      close(false);
      if (!face?.closest("dialog")) return;
      const swallow = (e: MouseEvent) => {
        if (e.target instanceof Element && e.target !== face && e.target.contains(face)) {
          e.stopPropagation();
          e.preventDefault();
        }
      };
      document.addEventListener("click", swallow, { capture: true, once: true });
    },
    panel,
    anchor,
    () => close(),
  );
  const current = profile ?? {};
  const picture = !!imageSrc;

  return (
    <>
      <button
        ref={anchor}
        type="button"
        aria-haspopup="dialog"
        data-no-portrait
        aria-expanded={open}
        aria-label={label}
        title={label}
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        className={cx(
          "group relative inline-flex shrink-0 rounded-lg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live disabled:cursor-default",
          className,
        )}
      >
        <Sigil agentId={agentId || "new-agent"} profile={current} image={imageSrc} size={size} key={`${current.style}${current.color}${current.seed}${imageSrc}`} className="animate-fade-in motion-reduce:animate-none" />
        {!disabled && (
          <span aria-hidden className="absolute -right-4 -bottom-4 inline-flex size-22 items-center justify-center rounded-full border border-border-strong bg-ground text-muted group-hover:text-fg">
            <Icon name="pencil" size={11} />
          </span>
        )}
      </button>
      {open && (
        <Floating anchor={anchor} width={320}>
          <div
            ref={panel}
            role="dialog"
            aria-label="Its face"
            // Escape is the panel's own: kept from the dialog around it, which would close too.
            onKeyDown={(e) => {
              if (e.key !== "Escape") return;
              e.preventDefault();
              e.stopPropagation();
              close();
            }}
            className="surface-float flex flex-col gap-16 rounded-xl border border-border-strong p-16 shadow-popover"
          >
            <header className="flex items-center justify-between gap-8">
              <b className="type-ui-strong text-fg">Its face</b>
              <IconButton icon="close" size="sm" variant="ghost" aria-label="Close" onClick={() => close()} />
            </header>
            <ProfileControls
              agentId={agentId || "new-agent"}
              profile={current}
              hasPicture={picture}
              onStyle={(style) => onProfile({ ...current, style }, true)}
              onColor={(color) => onProfile({ ...current, color }, false)}
              onUpload={(file) => {
                // The cropper takes over from here; the face shows the picture once it is set.
                close(false);
                onPicture(file);
              }}
            />
            {!picture && (
              <div className="flex flex-wrap items-center gap-12">
                <Button variant="secondary" size="sm" icon="dice" onClick={() => onProfile({ ...current, seed: newSeed(current.seed) }, false)}>
                  Another pattern
                </Button>
                {current.seed && (
                  <button type="button" className="rounded-xs type-small text-muted underline underline-offset-2 hover:text-fg" onClick={() => onProfile({ ...current, seed: undefined }, false)}>
                    Back to the first
                  </button>
                )}
              </div>
            )}
            {problem && (
              <p role="alert" className="type-small text-failed-text">
                {problem}
              </p>
            )}
          </div>
        </Floating>
      )}
    </>
  );
}
