import { Children, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import type { Look } from "../../lib/face";
import { Avatar } from "../Avatar/Avatar";
import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { SendNowFailed, WaitingNote } from "../SendNow/SendNow";
import { SkillChip } from "../SkillChip/SkillChip";

export type UserMessageProps = {
  /** Who sent it: "You", or a platform name. */
  name?: string;
  /** Their account, when it is known: their own face, and their card on hover. */
  userId?: string;
  /** The face they saved. */
  look?: Look | null;
  /** Without an account, what the avatar's face is drawn from (the username); the name when absent. */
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
  from?: { name: string; icon?: string | null; picture?: string | null };
  /** What it is about, over the text: `ReferenceLine`s. */
  references?: ReactNode;
  /** Under the bubble, on its side: a Delivery, an AudioPlayer. With no words there is no bubble. */
  attachments?: ReactNode;
  /**
   * Sent while the agent works: outlined until it is read. `onSendNow` has the agent read it at
   * once, `sending` is after that press, and `failed` says it did not work.
   */
  queued?: { onSendNow?: () => void; sending?: boolean; failed?: boolean };
  /** Right is the signed-in person (the default). Left is someone else in a Workspace, with the avatar first. */
  side?: "right" | "left";
  /** It names the signed-in person: a lapis edge on the bubble. */
  mentioned?: boolean;
  /**
   * `ReactionMark`s: over the bubble's bottom corner, on the side away from the face. With no
   * words there is no bubble, and they sit under the attachments.
   */
  reactions?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/**
 * A person's message, right-aligned: a meta row (time, name, avatar), the words in a flat bubble
 * whose square corner is under the face, then what came with them.
 */
export function UserMessage({ name = "You", userId, look, seed, sender, time, avatarSrc, skill, from, references, attachments, queued, side = "right", mentioned, reactions, className, children, ...rest }: UserMessageProps) {
  const left = side === "left";
  const words = Children.toArray(children).length > 0;
  const about = !!references || !!skill;
  const bubble = words || about;
  const reacted = Children.toArray(reactions).length > 0;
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
      <div data-meta className="flex items-center gap-8">
        {left && <Avatar name={seed ?? name} userId={userId} look={look} src={avatarSrc} size="xs" square />}
        {left ? (
          <>
            <span data-person={userId} className="type-body-strong text-fg">{name}</span>
            {tag}
            <span className="type-mono-xs text-faint">{time}</span>
          </>
        ) : (
          <>
            {queued ? (
              <WaitingNote onSendNow={queued.onSendNow} sending={queued.sending} labelClassName="type-mono-xs text-faint" buttonClassName="-mr-6" />
            ) : (
              <span className="type-mono-xs text-faint">{time}</span>
            )}
            {tag}
            <span data-person={userId} className="type-body-strong text-fg">{name}</span>
          </>
        )}
        {!left && <Avatar name={seed ?? name} userId={userId} look={look} src={avatarSrc} size="xs" square />}
      </div>
      {bubble && (
        <div
          data-bubble
          className={cx(
            "flex max-w-480 min-w-0 flex-col items-start gap-6 rounded-lg border border-border-strong px-14 py-10 [overflow-wrap:anywhere]",
            left ? "rounded-tl-none" : "rounded-tr-none",
            queued ? "border-dashed" : "bg-surface in-data-backdrop:surface-lifted",
            mentioned && "border-l-2 border-l-rank",
            reacted && "relative mb-14",
          )}
        >
          {references}
          {skill && <SkillChip skill={skill} />}
          {words && (
            <div data-words className={cx("type-prose min-w-0 max-w-full", queued ? "text-muted" : "text-fg")}>
              {children}
            </div>
          )}
          {reacted && (
            <div data-reactions className={cx("absolute -bottom-13 flex w-max items-center gap-4", left ? "right-8" : "left-8")}>
              {reactions}
            </div>
          )}
        </div>
      )}
      {attachments && (
        <div data-attachments className={cx("flex w-full max-w-480 min-w-0 flex-col gap-8", left ? "items-start" : "items-end")}>
          {attachments}
        </div>
      )}
      {reacted && !bubble && (
        <div data-reactions className="flex items-center gap-4">
          {reactions}
        </div>
      )}
      {queued?.failed && <SendNowFailed />}
      {from && (
        <span className="flex max-w-full items-center gap-6 type-mono-xs text-rank-text">
          {from.picture ? (
            <img src={from.picture} alt="" className="size-12 rounded-xs object-cover" />
          ) : (
            <Icon name={iconNames.includes(from.icon as IconName) ? (from.icon as IconName) : "app-window"} size={11} />
          )}
          <span className="truncate">from {from.name}</span>
        </span>
      )}
    </div>
  );
}
