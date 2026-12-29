import type { HTMLAttributes } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import { useSigilProfile } from "../../lib/SigilProfiles";
import { useAgentNameColor } from "../AgentName/AgentName";

export type AgentPortraitProps = {
  agentId: string;
  name: string;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
  description?: string;
  /** The agent's own model. */
  model?: string;
  /** Who shared it, when it is someone else's. */
  sharedBy?: string;
} & HTMLAttributes<HTMLDivElement>;

/**
 * Who an agent is, as a card to look at: its face from edge to edge, melting into glass that blurs
 * what is behind the card and is lit by the face, and on it the name in its color, what it is for and
 * its model. Always the size of a trading card (5:7), whatever it says, and a sheen crosses it once as
 * it appears. It is only read, never pressed; `AgentPortraits` shows it beside a small face or a name.
 */
export function AgentPortrait({ agentId, name, imageSrc, description, model, sharedBy, className, ...rest }: AgentPortraitProps) {
  const color = useAgentNameColor(agentId);
  const style = useSigilProfile(agentId)?.style ?? "sigil";
  const dots = !imageSrc && style === "sigil";
  const face = (
    <Sigil
      size="portrait"
      agentId={agentId}
      image={imageSrc}
      className={cx("border-0", dots && "pb-32")}
      // A plain face is only its dots: the glass is its ground.
      style={{ width: "100%", height: "100%", ...(dots && !color ? { backgroundColor: "transparent" } : null) }}
    />
  );
  return (
    <div className={cx("relative h-336 w-240 overflow-hidden rounded-2xl surface-glass", className)} {...rest}>
      <span aria-hidden className="absolute -inset-20 portrait-glow">
        {face}
      </span>
      <span aria-hidden className="absolute inset-0 portrait-dots" />
      <div className="absolute inset-x-0 top-0 h-240 portrait-melt">{face}</div>
      <div className="absolute inset-x-0 bottom-0 flex min-w-0 flex-col px-16 pb-14">
        {/* Its own color, taken towards the text's: over its own light the plain shade can't be read. */}
        <span className="truncate type-title text-fg" style={color ? { color: `color-mix(in oklab, ${color} var(--vz-glass-name), var(--vz-glass-name-end))` } : undefined}>
          {name}
        </span>
        {description && <p className="line-clamp-2 type-small-para wrap-anywhere text-soft">{description}</p>}
        {(model || sharedBy) && (
          <div className="flex items-baseline justify-between gap-12 pt-4 text-soft">
            <span className="min-w-0 truncate type-mono-xs">{model}</span>
            {sharedBy && <span className="max-w-[50%] shrink-0 truncate type-small">from {sharedBy}</span>}
          </div>
        )}
      </div>
      <span aria-hidden className="pointer-events-none absolute inset-0 animate-foil portrait-foil motion-reduce:hidden" />
      {/* The glass's bright edge, over the face too. */}
      <span aria-hidden className="pointer-events-none absolute inset-0 rounded-2xl portrait-edge" />
    </div>
  );
}
