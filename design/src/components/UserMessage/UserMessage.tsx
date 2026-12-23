import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Avatar } from "../Avatar/Avatar";
import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { SendNowFailed, WaitingNote } from "../SendNow/SendNow";
import { SkillChip } from "../SkillChip/SkillChip";

export type UserMessageProps = {
  /** Who sent it: "You", or a platform name. */
  name?: string;
  /** What the avatar's face is drawn from (the username); the name when absent. */
  seed?: string;
  /**
   * In a Discord or Telegram conversation: whether the sender's account is connected to a Vizier
   * user (the name is then theirs) or not (the name is the platform's, which proves nothing).
   */
  sender?: "connected" | "unregistered";
  /** "14:02". */
  time?: ReactNode;
  /** A photo for the avatar. */
  avatarSrc?: string;
  /** The skill it invoked: shown as a chip above the text. */
  skill?: string;
  /** An app's page sent it for the person: "from <app>" under the bubble. */
  from?: { name: string; icon?: string | null };
  /** Files under the text: an AttachmentStrip with `onSurface`. */
  attachments?: ReactNode;
  /**
   * Sent while the agent works: outlined until it is read. `steer` (the default) goes into the
   * turn in progress at its next step, and says so; `queue` runs as a new turn after it, unless
   * `onSendNow` moves it into this one. `failed` says that did not work.
   */
  queued?: { mode?: "steer" | "queue"; onSendNow?: () => void; failed?: boolean };
  /** Right is the signed-in person (the default). Left is someone else in a Workspace, with the avatar first. */
  side?: "right" | "left";
  /** It names the signed-in person: a lapis edge on the bubble. */
  mentioned?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/** A person's message, right-aligned: a meta row (time, name, avatar) above its container. */
export function UserMessage({ name = "You", seed, sender, time, avatarSrc, skill, from, attachments, queued, side = "right", mentioned, className, children, ...rest }: UserMessageProps) {
  const left = side === "left";
  const tag = sender === "connected" ? (
    <span className="flex items-center gap-4 type-mono-xs text-live-text">
      <Icon name="check" size={11} />
      connected
    </span>
  ) : sender === "unregistered" ? (
    <span className="type-mono-xs text-faint">unregistered</span>
  ) : null;
  return (
    <div className={cx("flex flex-col gap-10", left ? "items-start" : "items-end", className)} {...rest}>
      <div className="flex items-center gap-8">
        {left && <Avatar name={seed ?? name} src={avatarSrc} size="xs" square />}
        {left ? (
          <>
            <span className="type-body-strong text-fg">{name}</span>
            {tag}
            <span className="type-mono-xs text-faint">{time}</span>
          </>
        ) : (
          <>
            {queued ? (
              <WaitingNote mode={queued.mode} onSendNow={queued.onSendNow} labelClassName="type-mono-xs text-faint" buttonClassName="-mr-6" />
            ) : (
              <span className="type-mono-xs text-faint">{time}</span>
            )}
            {tag}
            <span className="type-body-strong text-fg">{name}</span>
          </>
        )}
        {!left && <Avatar name={seed ?? name} src={avatarSrc} size="xs" square />}
      </div>
      <div
        className={cx(
          "flex max-w-480 min-w-0 flex-col items-start gap-6 rounded-lg px-14 py-10 [overflow-wrap:anywhere]",
          queued ? "border border-dashed border-border-strong" : "bg-surface",
          mentioned && "border-l-2 border-l-rank",
        )}
      >
        {skill && <SkillChip skill={skill} />}
        <div className={cx("type-prose min-w-0 max-w-full", queued ? "text-muted" : "text-fg")}>{children}</div>
        {attachments && <div className="mt-2 flex max-w-full min-w-0 flex-col gap-6">{attachments}</div>}
      </div>
      {queued?.failed && <SendNowFailed />}
      {from && (
        <span className="flex max-w-full items-center gap-6 type-mono-xs text-rank-text">
          <Icon name={iconNames.includes(from.icon as IconName) ? (from.icon as IconName) : "app-window"} size={11} />
          <span className="truncate">from {from.name}</span>
        </span>
      )}
    </div>
  );
}
