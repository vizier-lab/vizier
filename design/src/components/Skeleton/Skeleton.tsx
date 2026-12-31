import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type SkeletonProps = {
  /**
   * The shape of what is coming. Block: one box, sized by `className`. Lines: bare text. Rows: an
   * entry list. Sections: named sections of rows. Prose: a document. Form: labelled fields. Chat:
   * the turns of a conversation.
   */
  variant?: "block" | "lines" | "rows" | "sections" | "prose" | "form" | "chat";
  /** How many: text lines, rows, sections or fields. */
  lines?: number;
} & HTMLAttributes<HTMLDivElement>;

// Lengths cycle so a placeholder reads as content, not a bar chart.
const WIDTHS = ["w-full", "w-5/6", "w-11/12", "w-2/3"];
const ROWS = [
  ["w-1/5", "w-1/3"],
  ["w-1/3", "w-1/4"],
  ["w-1/6", "w-2/5"],
  ["w-1/4", "w-1/5"],
];

// A line of content as rows of dots. A `block` stays solid: it stands for a picture or a control.
const bar = (className: string, key?: number) => <div key={key} className={cx("shrink-0 text-unlit dot-cells", className)} />;
const times = <T,>(n: number, of: (i: number) => T) => Array.from({ length: n }, (_, i) => of(i));
const text = (n: number, from = 0) => times(n, (i) => bar(cx("h-8", WIDTHS[(i + from) % WIDTHS.length]), i));

// The same box as an EntryList and its 42px rows, so nothing moves when they arrive.
const rows = (n: number, from = 0) => (
  <div className="-mx-8 -my-10 flex min-w-0 flex-col">
    {times(n, (i) => {
      const [name, detail] = ROWS[(i + from) % ROWS.length];
      return (
        <div key={i} className="flex h-42 items-center gap-12 px-8">
          {bar(cx("h-8", name))}
          {bar(cx("h-8 opacity-60", detail))}
          {bar("ml-auto h-8 w-42 opacity-60")}
        </div>
      );
    })}
  </div>
);

const who = (
  <div className="flex items-center gap-8">
    {bar("size-20")}
    {bar("h-8 w-64")}
  </div>
);

const you = (width: string, n: number) => (
  <div className="flex flex-col items-end gap-10">
    <div className="flex items-center gap-8">
      {bar("h-8 w-32")}
      {bar("size-20")}
    </div>
    <div className={cx("flex max-w-480 flex-col gap-10 rounded-lg bg-surface px-14 py-14", width)}>{text(n)}</div>
  </div>
);

const reply = (n: number, from: number) => (
  <div className="flex flex-col gap-12">
    {who}
    {text(n, from)}
  </div>
);

function shape(variant: NonNullable<SkeletonProps["variant"]>, lines?: number) {
  switch (variant) {
    case "block":
      return null;
    case "lines":
      return text(lines ?? 3);
    case "rows":
      return rows(lines ?? 4);
    case "sections":
      return times(lines ?? 3, (i) => (
        <div key={i} className="border-b border-border py-24 first:pt-8 last:border-b-0">
          <div className="grid grid-cols-1 gap-14 @min-[620px]:grid-cols-[148px_minmax(0,1fr)] @min-[620px]:gap-x-32">
            <div className="flex flex-col gap-8">
              {bar("h-8 w-80")}
              {bar("h-8 w-120 opacity-60")}
            </div>
            {rows([2, 3, 2][i % 3], i)}
          </div>
        </div>
      ));
    case "prose":
      return (
        <div className="flex max-w-[72ch] flex-col gap-12">
          {bar("mb-8 h-16 w-1/2")}
          {text(lines ?? 4)}
          {bar("mt-12 h-12 w-1/3")}
          {text(3, 2)}
        </div>
      );
    case "form":
      return times(lines ?? 3, (i) => (
        <div key={i} className="flex flex-col gap-8">
          {bar("h-8 w-80")}
          <div className={cx("rounded-md border border-border", i === (lines ?? 3) - 1 ? "h-120" : "h-40")} />
        </div>
      ));
    case "chat":
      return (
        <>
          {you("w-3/5", 2)}
          {reply(3, 0)}
          {you("w-2/5", 1)}
          {reply(4, 1)}
        </>
      );
  }
}

const LAYOUT: Record<NonNullable<SkeletonProps["variant"]>, string> = {
  block: "rounded-md bg-raised",
  lines: "flex flex-col gap-12",
  rows: "flex flex-col",
  sections: "@container flex min-w-0 flex-col",
  prose: "flex flex-col",
  form: "flex flex-col gap-24",
  chat: "flex flex-col gap-20",
};

/** A loading placeholder in the shape of what it stands for. Announced once as "Loading". */
export function Skeleton({ variant = "block", lines, className, ...rest }: SkeletonProps) {
  return (
    <div role="status" aria-label="Loading" className={cx("animate-shimmer motion-reduce:animate-none", LAYOUT[variant], className)} {...rest}>
      {shape(variant, lines)}
    </div>
  );
}
