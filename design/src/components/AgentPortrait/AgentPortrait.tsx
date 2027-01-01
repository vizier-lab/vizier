import type { HTMLAttributes } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { useSigilProfile } from "../../lib/SigilProfiles";
import { AgentName, useAgentNameColor } from "../AgentName/AgentName";

/** What an agent can do, in the order a portrait lists them. */
export const AGENT_CAPABILITIES = ["memory", "skills", "schedule", "web", "docs", "voice", "draws", "learns", "dreams", "reads", "commands", "self"] as const;
export type AgentCapability = (typeof AGENT_CAPABILITIES)[number];

/** Each capability's glyph and the words its tooltip says. */
const CAPABILITY: Record<AgentCapability, { icon: IconName; label: string }> = {
  memory: { icon: "memory", label: "Memory" },
  skills: { icon: "skills", label: "Skills" },
  schedule: { icon: "calendar", label: "Schedule" },
  web: { icon: "globe", label: "Reads the web" },
  docs: { icon: "file-text", label: "Works with documents" },
  voice: { icon: "mic", label: "Listens and speaks" },
  draws: { icon: "image", label: "Draws pictures" },
  learns: { icon: "notebook-pen", label: "Learns from each chat" },
  dreams: { icon: "dreams", label: "Dreams" },
  reads: { icon: "eye", label: "Reads pictures" },
  commands: { icon: "square-terminal", label: "Runs commands" },
  self: { icon: "sliders", label: "Changes its own connections" },
};

export type AgentPortraitProps = {
  agentId: string;
  name: string;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
  description?: string;
  /** The agent's own model. */
  model?: string;
  /** The person who owns the agent, without the @; shown as "@rani" under its name. */
  owner?: string;
  /** What the owner is called, shown in place of the username. */
  ownerName?: string;
  /** What it can do, as a row of icons below the rule. */
  capabilities?: readonly AgentCapability[];
  /** Metavizier: it looks after other agents, and a crown in the live colour sits beside its name. */
  managesAgents?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/**
 * Who an agent is, as a card to look at: its face from edge to edge, melting into glass that blurs
 * what is behind the card and is lit by the face. On it the name in its color (with a live-colored
 * crown when it has Metavizier), its id and owner in one line, what it is for, its capabilities as
 * icons and its model. Always the size of a trading card (5:7), whatever it says.
 * It is only read, never pressed; `AgentPortraits` shows it beside a small face or a name.
 */
export function AgentPortrait({ agentId, name, imageSrc, description, model, owner, ownerName, capabilities, managesAgents, className, ...rest }: AgentPortraitProps) {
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
  const caps = capabilities ?? [];
  // All twelve stay on one row: the gap tightens at eleven, and the glyphs step down 2px at twelve.
  const fit = caps.length > 11 ? { size: 13, gap: "gap-4" } : caps.length > 10 ? { size: 15, gap: "gap-4" } : { size: 15, gap: "gap-6" };
  return (
    <div className={cx("relative h-336 w-240 overflow-hidden rounded-2xl surface-glass", className)} {...rest}>
      <span aria-hidden className="absolute -inset-20 portrait-glow">
        {face}
      </span>
      {/* The name is in the color of the light behind it, so the light is held back under the words. */}
      <span aria-hidden className="absolute inset-0 portrait-shade" />
      <span aria-hidden className="absolute inset-0 portrait-dots" />
      <div className="absolute inset-x-0 top-0 h-240 portrait-melt">{face}</div>
      <div className="absolute inset-x-0 bottom-0 flex min-w-0 flex-col px-16 pb-14">
        <div className="flex min-w-0 items-center gap-8">
          <AgentName agentId={agentId} className="min-w-0 truncate type-title text-fg">
            {name}
          </AgentName>
          {managesAgents && <Icon name="crown" size={16} tone="live" title="Metavizier — looks after other agents" />}
        </div>
        <div className="mt-2 flex min-w-0 items-baseline gap-6">
          <span className="max-w-[60%] shrink-0 truncate type-mono-xs text-faint">{agentId}</span>
          {owner && (
            <>
              <span aria-hidden className="shrink-0 type-mono-xs text-faint">
                ·
              </span>
              <span className="min-w-0 flex-1 truncate type-small text-muted">{ownerName ?? `@${owner}`}</span>
            </>
          )}
        </div>
        {description && <p className="mt-4 line-clamp-2 type-small-para wrap-anywhere text-soft">{description}</p>}
        {(caps.length > 0 || model) && (
          <>
            <span aria-hidden className="dotted-rule mt-8 mb-6 h-4 flex-none" />
            {caps.length > 0 && (
              <div className={cx("flex flex-wrap items-center", fit.gap)}>
                {caps.map((capability) => {
                  const glyph = CAPABILITY[capability];
                  return <Icon key={capability} name={glyph.icon} size={fit.size} tone="muted" title={glyph.label} />;
                })}
              </div>
            )}
            {model && <span className="mt-4 block truncate type-mono-xs text-faint">{model}</span>}
          </>
        )}
      </div>
      {/* The glass's bright edge, over the face too. */}
      <span aria-hidden className="pointer-events-none absolute inset-0 rounded-2xl portrait-edge" />
    </div>
  );
}
