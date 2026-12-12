import type { AnchorHTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";

export type HomeRowProps = {
  agentId: string;
  /** The agent's name, read with the row: "Trip to Kyoto, with Talos". */
  agentName: string;
  title: ReactNode;
  /** Right of the title: a time, "2 questions", or what went wrong. */
  meta?: ReactNode;
  /** Bold: something new from the agent since the person last looked. */
  unread?: boolean;
  /** A turn is running: "Working" in place of the meta. */
  working?: boolean;
  /** The meta reads as a failure (an agent that stopped). */
  failed?: boolean;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
} & Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "title">;

/** One line on Home, for something waiting or a recent conversation: face, title, a quiet meta. */
export function HomeRow({ agentId, agentName, title, meta, unread, working, failed, imageSrc, className, ...rest }: HomeRowProps) {
  return (
    <li className="list-none">
      <a
        className={cx(
          "flex min-h-36 w-full items-center gap-12 rounded-md px-10 py-6 transition-colors hover:bg-raised focus-visible:outline-2 focus-visible:outline-live",
          className,
        )}
        {...rest}
      >
        <Sigil agentId={agentId} size="sm" image={imageSrc} live={working} />
        <span className={cx("min-w-0 flex-1 truncate type-body text-fg", unread && "font-semibold")}>
          {title}
          <span className="sr-only">{`, with ${agentName}${unread ? ", unread" : ""}`}</span>
        </span>
        {working ? (
          <span className="inline-flex shrink-0 items-center gap-6 type-small text-live">
            <span aria-hidden className="size-6 animate-pulse rounded-pill bg-live" />
            Working
          </span>
        ) : (
          meta && <span className={cx("shrink-0 type-small", failed ? "text-failed-text" : "text-faint")}>{meta}</span>
        )}
      </a>
    </li>
  );
}

export type HomeSectionProps = {
  title: string;
  children: ReactNode;
  /** Under the list: "2 more", "All 8 agents". */
  footer?: ReactNode;
  busy?: boolean;
  className?: string;
};

/** A titled list on Home: a quiet heading, then rows that line up with the text around them. */
export function HomeSection({ title, children, footer, busy, className }: HomeSectionProps) {
  const id = `home-${title.toLowerCase().replace(/[^a-z]+/g, "-")}`;
  return (
    <section aria-labelledby={id} aria-busy={busy || undefined} className={cx("flex flex-col", className)}>
      <h2 id={id} className="mb-6 type-small-medium text-faint">
        {title}
      </h2>
      <ul className="-mx-10 flex flex-col">{children}</ul>
      {footer}
    </section>
  );
}
