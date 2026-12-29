import { cx } from "../../lib/cx";

export type CollectionMarkProps = {
  name: string;
  size?: "sm" | "md" | "lg";
  className?: string;
};

/** The letter tile a collection carries: its first letter, in a quiet rounded square. */
export function CollectionMark({ name, size = "md", className }: CollectionMarkProps) {
  const side = size === "sm" ? "h-24 w-24 type-small" : size === "lg" ? "h-40 w-40 type-ui" : "h-30 w-30 type-small";
  return (
    <span
      aria-hidden
      className={cx("inline-flex shrink-0 items-center justify-center rounded-8 bg-sunk type-mono-xs font-semibold text-faint", side, className)}
    >
      {(name.trim()[0] ?? "?").toUpperCase()}
    </span>
  );
}
