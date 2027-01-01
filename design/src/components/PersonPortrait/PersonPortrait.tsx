import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import { drawFace, lookOf, type Look } from "../../lib/face";

/** An agent both people may use, as its face on the card. */
export type PersonPortraitAgent = { id: string; name: string; imageSrc?: string };

export type PersonPortraitProps = {
  userId: string;
  /** What they are called; their username when they chose nothing. */
  name: string;
  username: string;
  role?: ReactNode;
  bio?: string;
  /** The face they saved; without one, the account's own. */
  look?: Look | null;
  photoSrc?: string;
  /** The agents you both may use, the ones you talked to last first: four are drawn. */
  agents?: readonly PersonPortraitAgent[];
  /** How many there are in all; the length of `agents` when left out. */
  agentCount?: number;
} & Omit<HTMLAttributes<HTMLDivElement>, "role">;

/** Agents drawn on a card; the number beside them counts them all. */
const FACES = 4;

/**
 * Who a person is, as a card: an agent's portrait with a person in it, with the same size, glass and
 * order of lines. The name keeps the text color, which is how a person's card differs from an
 * agent's. It is only read, never pressed; `AgentPortraits` shows it beside a small face or a name.
 */
export function PersonPortrait({ userId, name, username, role, bio, look, photoSrc, agents = [], agentCount = agents.length, className, ...rest }: PersonPortraitProps) {
  const [broken, setBroken] = useState<string>();
  const src = photoSrc && photoSrc !== broken ? photoSrc : drawFace(lookOf(userId, look), { wide: true });
  const face = <img src={src} alt="" draggable={false} onError={() => setBroken(src)} className="size-full object-cover" />;
  return (
    <div className={cx("relative h-336 w-240 shrink-0 overflow-hidden rounded-2xl surface-glass", className)} {...rest}>
      <span aria-hidden className="absolute -inset-20 portrait-glow">
        {face}
      </span>
      <span aria-hidden className="absolute inset-0 portrait-shade" />
      <span aria-hidden className="absolute inset-0 portrait-dots" />
      <div className="absolute inset-x-0 top-0 h-240 portrait-melt">{face}</div>
      <div className="absolute inset-x-0 bottom-0 flex min-w-0 flex-col px-16 pb-14">
        <span className="min-w-0 truncate type-title text-fg">{name}</span>
        <div className="mt-2 flex min-w-0 items-baseline gap-6">
          <span className="min-w-0 truncate type-mono-xs text-muted">@{username}</span>
          {role && (
            <>
              <span aria-hidden className="shrink-0 type-mono-xs text-faint">
                ·
              </span>
              <span className="max-w-[50%] shrink-0 truncate type-small text-muted">{role}</span>
            </>
          )}
        </div>
        {bio && <p className="mt-4 line-clamp-4 type-small-para wrap-anywhere text-soft">{bio}</p>}
        {agentCount > 0 && (
          <>
            <span aria-hidden className="dotted-rule mt-8 mb-6 h-4 flex-none" />
            <div className="flex items-center gap-6">
              {agents.slice(0, FACES).map((agent) => (
                <Sigil key={agent.id} agentId={agent.id} image={agent.imageSrc} label={agent.name} size="sm" />
              ))}
              <span className="type-small text-muted">{agentCount === 1 ? "1 agent" : `${agentCount.toLocaleString("en")} agents`}</span>
            </div>
          </>
        )}
      </div>
      {/* The glass's bright edge, over the face too. */}
      <span aria-hidden className="pointer-events-none absolute inset-0 rounded-2xl portrait-edge" />
    </div>
  );
}
