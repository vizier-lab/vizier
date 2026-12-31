import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type ProseProps = {
  /** Reply: chat replies at reading size. Document: Core and the skill editor. */
  size?: "reply" | "document";
  /** Muted: prose on the trail (a thought, narration between rounds) reads quieter than a reply. */
  tone?: "default" | "muted";
} & HTMLAttributes<HTMLDivElement>;

// Rendered markdown, styled through its elements so any renderer's output fits. Colour comes from the
// accent and the palette hues: Vizier's own are greys, so it stays monochrome there.
const BASE = [
  "[&>*+*]:mt-12",
  // A word longer than the line (a URL, a hash) breaks rather than leaving the column. Not inside a
  // table: there `anywhere` would let a long cell squeeze its neighbours down to single letters.
  "[overflow-wrap:anywhere] [&_table]:[overflow-wrap:break-word]",
  // Headings take the root's colour, so a muted Prose mutes them too.
  "[&_h1]:type-title [&_h2]:type-bar [&_h3]:type-heading [&_h4]:type-body-strong [&_:is(h5,h6)]:type-ui-strong [&_h6]:text-muted",
  // A heading stands closer to its own text than to what came before.
  "[&>*+:is(h1,h2,h3,h4,h5,h6)]:mt-24 [&_:is(h1,h2,h3,h4,h5,h6)+*]:mt-8 [&>:is(h1,h2,h3)+:is(h2,h3,h4)]:mt-12",
  "[&_ul]:list-disc [&_ul_ul]:list-[circle] [&_ol]:list-decimal [&_:is(ul,ol)]:pl-20 [&_li+li]:mt-4",
  // The browser sets list numbers in tabular figures, which leaves a gap before the full stop.
  "[&_li]:marker:text-accent/70 [&_ol>li]:marker:type-mono-sm [&_ol>li]:marker:[font-variant-numeric:normal]",
  // A task's box stands where the bullet would; what is done steps back.
  "[&_.task-list-item]:list-none [&_[data-task]]:-ml-20 [&_[data-task]]:align-text-bottom",
  "[&_.task-list-item:has(>[data-task=done],>p>[data-task=done])]:text-muted [&_.task-list-item:has(>[data-task=open],>p>[data-task=open])]:text-fg",
  "[&_a:not([data-entity-key])]:text-accent [&_a:not([data-entity-key])]:underline [&_a:not([data-entity-key])]:decoration-accent/45 [&_a:not([data-entity-key])]:underline-offset-3 [&_a:not([data-entity-key]):hover]:decoration-accent",
  "[&_strong]:font-semibold",
  "[&_:is(u,ins)]:underline-offset-2 [&_mark]:rounded-xs [&_mark]:bg-hue-4/30 [&_mark]:px-2 [&_mark]:box-decoration-clone [&_mark]:text-fg",
  "[&_blockquote]:dotted-side [&_blockquote]:pl-14 [&_blockquote]:text-soft [&_blockquote>*+*]:mt-8 [&_blockquote_blockquote]:text-muted",
  "[&_:not(pre)>code]:rounded-xs [&_:not(pre)>code]:bg-accent/9 [&_:not(pre)>code]:px-4 [&_:not(pre)>code]:type-code [&_:not(pre)>code]:text-soft",
  // A fenced block is drawn by `CodeBlock`, which owns its frame, padding and wrapping. Styling
  // `pre` here would draw a second frame inside the first and put the horizontal scroll back.
  // A table sits in a rounded frame. Where the renderer wraps it in `ProseTable`, that is the frame,
  // so a wide table scrolls inside it.
  "[&_table]:w-full [&_table]:border-separate [&_table]:border-spacing-0 [&_table]:overflow-hidden [&_table]:rounded-lg [&_table]:border [&_table]:border-border",
  "[&_[data-table-frame]>table]:rounded-none [&_[data-table-frame]>table]:border-0",
  "[&_th]:bg-surface [&_th]:px-14 [&_th]:py-8 [&_th]:text-left [&_th]:type-small-medium [&_th]:text-muted",
  "[&_td]:border-t [&_td]:border-border [&_td]:px-14 [&_td]:py-10 [&_td]:type-ui [&_td]:text-fg [&_td:first-child]:type-ui-medium",
  // A column set to the right holds figures: mono, so their digits line up.
  "[&_td[style*=right]]:type-code",
  "[&_hr]:h-4 [&_hr]:border-0 [&_hr]:dotted-rule [&>hr]:my-24",
  // Footnotes: a small number in the text, and the notes under a dotted rule.
  "[&_[data-footnote-ref]]:rounded-xs [&_[data-footnote-ref]]:bg-accent/9 [&_[data-footnote-ref]]:px-4 [&_[data-footnote-ref]]:type-mono-xs-medium [&_a[data-footnote-ref]:not([data-entity-key])]:no-underline",
  "[&>[data-footnotes]]:mt-24 [&_[data-footnotes]]:dotted-top [&_[data-footnotes]]:pt-16 [&_[data-footnotes]]:type-small-para [&_[data-footnotes]]:text-muted [&_a[data-footnote-backref]:not([data-entity-key])]:no-underline",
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

/** The frame of a table in Prose. A table wider than the column scrolls inside it. */
export function ProseTable({ className, ...rest }: HTMLAttributes<HTMLDivElement>) {
  return <div data-table-frame className={cx("max-w-full overflow-x-auto rounded-lg border border-border", className)} {...rest} />;
}
