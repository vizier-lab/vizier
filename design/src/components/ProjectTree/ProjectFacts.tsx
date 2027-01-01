import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type ProjectFact = { key: string; label: string; title?: string; /** It waits for the person. */ warn?: boolean; onSelect: () => void };

/** What steers the agent in a project: the preset it works under, and the files that instruct it. Each opens its file. */
export function ProjectFacts({ facts, className, ...rest }: { facts: ProjectFact[] } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div role="group" aria-label="What steers the agent here" className={cx("flex flex-wrap gap-4", className)} {...rest}>
      {facts.map((f) => (
        <button
          key={f.key}
          type="button"
          title={f.title}
          onClick={f.onSelect}
          className={cx("h-20 max-w-full truncate rounded-xs border px-6 type-mono-xs transition-colors hover:bg-surface hover:text-fg", f.warn ? "border-retrying-line text-retrying" : "border-border text-muted")}
        >
          {f.label}
        </button>
      ))}
    </div>
  );
}
