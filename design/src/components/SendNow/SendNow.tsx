import type { ButtonHTMLAttributes } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Presence } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";

/**
 * On a queued message, where a sent one has its time: the agent reads it at its next step instead
 * of after the turn. As quiet as the time it stands for until it is pointed at.
 */
export function SendNow({ className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      title="Runs after this turn unless you send it now"
      className={cx(
        "relative -my-4 inline-flex h-28 items-center gap-6 rounded-sm px-8 whitespace-nowrap type-small text-muted transition-colors hover:bg-raised hover:text-fg active:bg-pressed active:text-fg",
        // 44px to touch, without taking the room.
        "after:absolute after:-inset-x-4 after:-inset-y-8",
        className,
      )}
      {...rest}
    >
      <Icon name="arrow-up" size={13} />
      Send now
    </button>
  );
}

export type WaitingNoteProps = {
  /** Offered on a message queued behind the turn; absent on one that can only run after it. */
  onSendNow?: () => void;
  mode?: "steer" | "queue";
  /** The label's type, which is the time's beside it. */
  labelClassName: string;
  buttonClassName?: string;
};

/**
 * What a waiting message says about itself. One queued behind the turn has only its dashed outline
 * and Send now; pressed, the button gives way to the words of a message the agent reads next.
 */
export function WaitingNote({ onSendNow, mode = "steer", labelClassName, buttonClassName }: WaitingNoteProps) {
  return (
    <Presence mode="wait">
      {mode === "steer" ? (
        <motion.span
          key="steer"
          role="status"
          className={labelClassName}
          initial={{ opacity: 0, filter: "blur(6px)" }}
          animate={{ opacity: 1, filter: "blur(0px)", transition: { duration: motionDurations.slow, ease: motionEases.arrive } }}
        >
          Waiting for the agent
        </motion.span>
      ) : onSendNow ? (
        <motion.span key="queue" className="flex" exit={{ opacity: 0, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}>
          <SendNow className={buttonClassName} onClick={onSendNow} />
        </motion.span>
      ) : null}
    </Presence>
  );
}

/** Under a message that could not be sent now. It is still queued, and can be tried again. */
export function SendNowFailed() {
  return (
    <span role="alert" className="type-small text-failed">
      Couldn’t send it now. It still runs after this turn.
    </span>
  );
}
