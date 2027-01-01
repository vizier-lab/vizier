import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { lookOf, shuffledLook, type Look } from "../../lib/face";
import { Avatar } from "../Avatar/Avatar";
import { Button } from "../Button/Button";
import { IconButton } from "../IconButton/IconButton";

export type ShuffleFaceProps = {
  userId: string;
  name: string;
  /** The face as it is now; without one, the account's own. */
  look?: Look | null;
  photoSrc?: string;
  /** Another drawn face. Keep the one before it for `onUndo`. */
  onShuffle: (look: Look) => void;
  /** Left out while there is nothing to go back to. */
  onUndo?: () => void;
  onCustomize: () => void;
} & HTMLAttributes<HTMLDivElement>;

/**
 * A person's face, large, with another one a press away. In a short window the face sits beside its
 * buttons, so what follows stays in view.
 */
export function ShuffleFace({ userId, name, look, photoSrc, onShuffle, onUndo, onCustomize, className, ...rest }: ShuffleFaceProps) {
  const face = { userId, name, look, src: photoSrc, square: true };
  return (
    <div data-no-portrait className={cx("flex flex-col items-center gap-14 [@media(max-height:860px)]:flex-row", className)} {...rest}>
      <Avatar {...face} size="3xl" className="[@media(max-height:860px)]:hidden" />
      <Avatar {...face} size="xl" className="hidden! [@media(max-height:860px)]:inline-flex!" />
      <div className="flex w-full min-w-0 flex-1 gap-8 [@media(max-height:860px)]:flex-wrap">
        <Button icon="dice" className="flex-1" onClick={() => onShuffle(shuffledLook(lookOf(userId, look)))}>
          Shuffle
        </Button>
        <IconButton icon="undo" aria-label="Undo shuffle" disabled={!onUndo} onClick={onUndo} />
        <Button icon="pencil" className="flex-1 [@media(max-height:860px)]:basis-full" onClick={onCustomize}>
          Customize
        </Button>
      </div>
    </div>
  );
}
