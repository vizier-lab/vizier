import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { useAgentNameColor } from "../AgentName/AgentName";

export type DotFieldProps = {
  /** The agent making what will be here: the dots and a still glow take its color. Left out, they are grey. */
  agentId?: string;
  /** Accessible name. Decorative when omitted. */
  label?: string;
} & HTMLAttributes<HTMLSpanElement>;

function Field({ color, label, className, style, ...rest }: Omit<DotFieldProps, "agentId"> & { color?: string }) {
  return (
    <span
      role={label ? "status" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      className={cx("block size-full bg-surface text-faint", className)}
      style={color ? { ...style, color } : style}
      {...rest}
    >
      <span className="relative block size-full">
        {color && <span className="absolute inset-0 dot-field-glow" />}
        <span className="absolute inset-0 dot-field opacity-25" />
        <span className="absolute inset-0 animate-dot-ring dot-field dot-field-lit motion-reduce:animate-none" />
      </span>
    </span>
  );
}

function AgentField({ agentId, ...rest }: DotFieldProps & { agentId: string }) {
  return <Field color={useAgentNameColor(agentId) ?? "var(--vz-text)"} {...rest} />;
}

/** Where a picture is going to be (X143): dots that light in a ripple from the middle, filling whatever box they are in. */
export function DotField({ agentId, ...rest }: DotFieldProps) {
  return agentId ? <AgentField agentId={agentId} {...rest} /> : <Field {...rest} />;
}
