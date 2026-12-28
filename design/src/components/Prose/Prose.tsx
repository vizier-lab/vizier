import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type ProseProps = {
  /** Reply: chat replies at reading size. Document: Core and the skill editor. */
  size?: "reply" | "document";
  /** Muted: prose on the trail (a thought, narration between rounds) reads quieter than a reply. */
  tone?: "default" | "muted";
} & HTMLAttributes<HTMLDivElement>;

// Rendered markdown, styled through its elements so any renderer's output fits.
const BASE = [
  "[&>*+*]:mt-12",
  // A word longer than the line (a URL, a hash) breaks rather than leaving the column. Not inside a
  // table: there `anywhere` would let a long cell squeeze its neighbours down to single letters.
  "[overflow-wrap:anywhere] [&_table]:[overflow-wrap:break-word]",
  // Headings take the root's colour, so a muted Prose mutes them too.
  "[&_h1]:type-title [&_h2]:type-heading [&_h3]:type-body-strong [&_h4]:type-ui-strong [&_:is(h5,h6)]:type-small-strong",
  "[&_:is(h1,h2,h3,h4,h5,h6)+*]:mt-8",
  "[&_ul]:list-disc [&_ol]:list-decimal [&_:is(ul,ol)]:pl-20 [&_li+li]:mt-4",
  // The browser sets list numbers in tabular figures, which leaves a gap before the full stop.
  "[&_li]:marker:[font-variant-numeric:normal]",
  // A task's box stands where the bullet would.
  "[&_.task-list-item]:list-none [&_:is(.task-list-item,.task-list-item>p)>[aria-hidden]:first-child]:-ml-20 [&_:is(.task-list-item,.task-list-item>p)>[aria-hidden]:first-child]:align-text-bottom",
  "[&_a]:text-accent [&_a]:underline [&_a]:underline-offset-2",
  "[&_strong]:font-semibold",
  "[&_:is(u,ins)]:underline-offset-2 [&_mark]:rounded-xs [&_mark]:bg-pressed [&_mark]:px-2 [&_mark]:text-fg",
  "[&_blockquote]:border-l-2 [&_blockquote]:border-border-strong [&_blockquote]:pl-12 [&_blockquote]:text-muted",
  "[&_:not(pre)>code]:rounded-xs [&_:not(pre)>code]:bg-raised [&_:not(pre)>code]:px-4 [&_:not(pre)>code]:type-code [&_:not(pre)>code]:text-soft",
  // A fenced block is drawn by `CodeBlock`, which owns its frame, padding and wrapping. Styling
  // `pre` here would draw a second frame inside the first and put the horizontal scroll back.
  // Tables sit in a rounded frame, as in replies.
  "[&_table]:w-full [&_table]:border-separate [&_table]:border-spacing-0 [&_table]:overflow-hidden [&_table]:rounded-md [&_table]:border [&_table]:border-border",
  "[&_th]:bg-surface [&_th]:px-14 [&_th]:py-8 [&_th]:text-left [&_th]:type-small [&_th]:text-muted",
  "[&_td]:border-t [&_td]:border-border [&_td]:px-14 [&_td]:py-8 [&_td]:type-ui [&_td]:text-fg",
  "[&_hr]:border-border",
].join(" ");

/** Rendered markdown (X49): headings, paragraphs, lists, tables, code, quotes. */
export function Prose({ size = "reply", tone = "default", className, ...rest }: ProseProps) {
  return (
    <div
      className={cx(BASE, size === "reply" ? "type-prose" : "type-body-para", tone === "muted" ? "text-muted" : "text-fg", className)}
      {...rest}
    />
  );
}
