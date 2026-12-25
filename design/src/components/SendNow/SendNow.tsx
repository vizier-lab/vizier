import type { ButtonHTMLAttributes } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Presence } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";

/**
 * On a waiting message, where a sent one has its time: the agent cuts off the step it is on and
 * reads it. As quiet as the time it stands for until it is pointed at.
 */
export function SendNow({ className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      title="Stops the current step so the agent reads this now"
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
  /** Offered on a message that can join the turn in progress. */
  onSendNow?: () => void;
  /** Pressed, and not read yet. */
  sending?: boolean;
  /** The type of "Sending…", which is the time's beside it. */
  labelClassName: string;
  buttonClassName?: string;
};

/**
 * What a waiting message says about itself beside its dashed outline: Send now, then "Sending…"
 * until the agent reads it. One that can only wait says nothing.
 */
export function WaitingNote({ onSendNow, sending, labelClassName, buttonClassName }: WaitingNoteProps) {
  return (
    <Presence mode="wait">
      {sending ? (
        <motion.span
          key="sending"
          role="status"
          className={labelClassName}
          initial={{ opacity: 0, filter: "blur(6px)" }}
          animate={{ opacity: 1, filter: "blur(0px)", transition: { duration: motionDurations.slow, ease: motionEases.arrive } }}
        >
          Sending…
        </motion.span>
      ) : onSendNow ? (
        <motion.span key="send" className="flex" exit={{ opacity: 0, transition: { duration: motionDurations.fast, ease: motionEases.standard } }}>
          <SendNow className={buttonClassName} onClick={onSendNow} />
        </motion.span>
      ) : null}
    </Presence>
  );
}

/** Under a message that could not be sent now. It is still waiting, and can be tried again. */
export function SendNowFailed() {
  return (
    <span role="alert" className="type-small text-failed">
      Couldn’t send it now. It is still waiting.
    </span>
  );
}
