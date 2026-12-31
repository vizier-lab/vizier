import type { AnchorHTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";

/** What a link into Vizier opens. */
export type EntityKeyKind = "memory" | "artifact" | "function" | "task" | "skill";

// Each kind keeps one of the theme's palette hues, so it is the same colour in every reply.
const LOOK: Record<EntityKeyKind, { icon: IconName; hue: string }> = {
  memory: { icon: "memory", hue: "text-hue-1" },
  artifact: { icon: "file-text", hue: "text-hue-2" },
  function: { icon: "functions", hue: "text-hue-3" },
  task: { icon: "calendar", hue: "text-hue-4" },
  skill: { icon: "skills", hue: "text-hue-5" },
};

export type EntityKeyProps = { kind: EntityKeyKind } & AnchorHTMLAttributes<HTMLAnchorElement>;

/**
 * A link in running text that opens something in Vizier: a memory, an artifact, a task. It is a key,
 * so it isn't taken for a website, and it is shorter than a line, so it pushes no lines apart.
 */
export function EntityKey({ kind, className, children, ...rest }: EntityKeyProps) {
  const { icon, hue } = LOOK[kind];
  return (
    <a
      data-entity-key={kind}
      className={cx(
        "relative -top-px mx-px inline-flex h-20 max-w-full items-center gap-4 rounded-sm border border-border-strong key px-6 align-middle type-ui-medium text-fg shadow-key",
        "transition-colors hover:border-border-hover hover:bg-raised active:translate-y-1 active:shadow-none",
        className,
      )}
      {...rest}
    >
      <Icon name={icon} size={13} className={hue} />
      <span className="min-w-0 truncate">{children}</span>
    </a>
  );
}
