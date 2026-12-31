import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { IconButton } from "../IconButton/IconButton";

export type UsingAgent = {
  agentId: string;
  name: string;
  /** The agent's own page; left out for one the person may not open. */
  href?: string;
};

export type UsagePopoverProps = {
  agents: UsingAgent[];
  /** The button's words: "3 agents", "Stopped on 3 agents". */
  label: ReactNode;
  /** The list's heading: "3 agents with Shell". */
  title: string;
  className?: string;
};

/**
 * A count that opens the list of agents behind it (X108), each a way to its own page. Names only
 * for agents the person may not open.
 */
export function UsagePopover({ agents, label, title, className }: UsagePopoverProps) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const id = useId();
  const close = () => {
    setOpen(false);
    trigger.current?.focus();
  };
  // A press elsewhere already chose where to go, so only Escape and the × give the focus back.
  useDismiss(open, () => setOpen(false), panel, trigger, close);
  useEffect(() => {
    if (open) panel.current?.querySelector<HTMLElement>("a, button")?.focus({ preventScroll: true });
  }, [open]);

  return (
    <>
      <button
        ref={trigger}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={cx(
          "-mx-6 rounded-xs px-6 py-2 type-ui whitespace-nowrap text-muted transition-colors hover:bg-raised hover:text-fg",
          open && "bg-raised text-fg",
          className,
        )}
      >
        {label}
      </button>
      {open && (
        <Floating anchor={trigger} align="end" width={264}>
          <div
            ref={panel}
            role="dialog"
            aria-labelledby={id}
            className="flex max-h-360 flex-col rounded-lg border border-border-strong surface-float shadow-popover"
            onBlur={(e) => {
              // Tabbing past the last agent leaves the list.
              if (e.relatedTarget && !e.currentTarget.contains(e.relatedTarget) && e.relatedTarget !== trigger.current) setOpen(false);
            }}
          >
            <div className="flex items-center gap-8 border-b border-border py-6 pr-6 pl-12">
              <h3 id={id} className="min-w-0 flex-1 type-small text-muted wrap-anywhere">
                {title}
              </h3>
              <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={close} />
            </div>
            <ul className="flex min-h-0 flex-col overflow-y-auto p-6" tabIndex={-1}>
              {agents.map((agent) => {
                const inner = (
                  <>
                    <Sigil agentId={agent.agentId} size="sm" />
                    <span data-agent={agent.agentId} className="min-w-0 flex-1 truncate">{agent.name}</span>
                  </>
                );
                const row = "flex items-center gap-10 rounded-md px-8 py-6 type-ui";
                return (
                  <li key={agent.agentId}>
                    {agent.href ? (
                      <a href={agent.href} className={cx(row, "text-fg transition-colors hover:bg-raised")}>
                        {inner}
                      </a>
                    ) : (
                      <span className={cx(row, "text-muted")}>{inner}</span>
                    )}
                  </li>
                );
              })}
            </ul>
          </div>
        </Floating>
      )}
    </>
  );
}
