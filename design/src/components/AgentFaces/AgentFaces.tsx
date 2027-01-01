import type { ButtonHTMLAttributes, ReactNode, Ref } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Skeleton } from "../Skeleton/Skeleton";

export type Face = {
  agentId: string;
  name: string;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
  /** Shown as a dot before the name, and said to assistive tech. */
  state?: "working" | "waiting" | "failed";
};

export type AgentFacesProps = {
  /** Names the group for assistive tech. */
  label: string;
  faces: Face[];
  /** Who is chosen: ringed. */
  selected?: string;
  onSelect: (agentId: string) => void;
  /** Placeholders in place of the faces. */
  loading?: boolean;
  /** Tiles after the faces: "All 48", "New agent". */
  children?: ReactNode;
  className?: string;
};

const STATES = {
  working: { dot: "bg-live", says: ", working" },
  waiting: { dot: "bg-retrying", says: ", waiting for you" },
  failed: { dot: "bg-failed", says: ", failed" },
} as const;
const ROW = "flex flex-wrap items-start justify-center gap-x-12 gap-y-12 max-sm:gap-x-4";
const TILE = "flex w-58 flex-col items-center gap-8 type-small max-sm:w-52";

/** A row of agent faces to pick one from. */
export function AgentFaces({ label, faces, selected, onSelect, loading, children, className }: AgentFacesProps) {
  if (loading)
    return (
      <div aria-hidden className={cx(ROW, className)}>
        {[0, 1, 2, 3, 4].map((i) => (
          <span key={i} className={TILE}>
            <Skeleton className="size-44" />
            <Skeleton className="h-12 w-32" />
          </span>
        ))}
      </div>
    );
  return (
    <div role="group" aria-label={label} className={cx(ROW, className)}>
      {faces.map((f) => {
        const chosen = f.agentId === selected;
        return (
          <button
            key={f.agentId}
            type="button"
            aria-pressed={chosen}
            onClick={() => onSelect(f.agentId)}
            className={cx(TILE, "group rounded-lg focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-live", chosen ? "text-fg" : "text-muted hover:text-fg")}
          >
            <span className={cx("inline-flex rounded-lg outline-2 outline-offset-2", chosen ? "outline-ink" : "outline-transparent group-hover:outline-border-strong")}>
              <Sigil agentId={f.agentId} size="tile" image={f.imageSrc} live={f.state === "working"} working={f.state === "working"} />
            </span>
            <span className="flex max-w-full items-center gap-4">
              {f.state && <span aria-hidden className={cx("size-6 shrink-0 rounded-pill", STATES[f.state].dot)} />}
              <span data-agent={f.agentId} className="truncate">{f.name}</span>
              {f.state && <span className="sr-only">{STATES[f.state].says}</span>}
            </span>
          </button>
        );
      })}
      {children}
    </div>
  );
}

export type FaceTileProps = {
  /** Under the tile. */
  label: string;
  /** In the tile: a count such as "+42". Left out, a plus. */
  mark?: ReactNode;
  /** A tile that adds something has a dashed edge; without a `mark` it always does. */
  dashed?: boolean;
  ref?: Ref<HTMLButtonElement>;
} & ButtonHTMLAttributes<HTMLButtonElement>;

/** A tile beside the faces that is not an agent: the rest of them, or a new one. */
export function FaceTile({ label, mark, dashed = mark === undefined, className, ...rest }: FaceTileProps) {
  return (
    <button type="button" className={cx(TILE, "rounded-lg text-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-live", className)} {...rest}>
      <span className={cx("grid size-44 place-items-center rounded-lg border border-border-strong type-ui", dashed && "border-dashed")}>
        {mark ?? <Icon name="plus" size={15} />}
      </span>
      <span className="max-w-full truncate">{label}</span>
    </button>
  );
}
