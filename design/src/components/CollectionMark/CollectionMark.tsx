import { cx } from "../../lib/cx";

export type CollectionMarkProps = {
  name: string;
  /** sm 18 (rows and selects, the size of a provider's logo there), md 34 (tiles). */
  size?: "sm" | "md";
  className?: string;
};

/** A collection's letter tile: its first letter, where a provider has its logo. */
export function CollectionMark({ name, size = "sm", className }: CollectionMarkProps) {
  return (
    <span
      aria-hidden
      className={cx(
        "inline-flex shrink-0 items-center justify-center bg-unlit text-fg select-none",
        size === "sm" ? "size-18 rounded-xs type-small-strong" : "size-34 rounded-md type-ui-strong",
        className,
      )}
    >
      {(Array.from(name.trim())[0] ?? "?").toUpperCase()}
    </span>
  );
}
