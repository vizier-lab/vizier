import { useEffect, useRef, useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";

/** How long a card that takes another's place can't be pressed. */
const SETTLE_MS = 400;

export type AnswerDockProps = {
  /** Which request this is. The next one takes its place without a press meant for this one reaching it. */
  id: string;
  /** What kind of answer it wants: a permission, a question, the settings. */
  icon: IconName;
  title: ReactNode;
  /** How many wait, this one included. */
  count?: number;
  /** One line, out of the way of what is behind it. It still says that something waits. */
  small?: boolean;
  onSmallChange: (small: boolean) => void;
  /** Goes to the conversation. */
  onView: () => void;
  /** What is asked, and its answers. */
  children: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "id" | "title">;

const ACTION = "shrink-0 rounded-xs px-6 py-2 type-small-medium text-muted transition-colors hover:bg-raised hover:text-fg";

/**
 * What waits for the person, above the message box, while the conversation is out of sight: answered
 * here, one at a time. It can be made small but not dismissed, because the agent stands still until then.
 */
export function AnswerDock({ id, icon, title, count = 1, small, onSmallChange, onView, children, className, ...rest }: AnswerDockProps) {
  const box = useRef<HTMLDivElement>(null);
  const [settled, setSettled] = useState(id);
  useEffect(() => {
    if (settled === id) return;
    // The answer given took its button away; the keyboard stays with what comes next.
    if (document.activeElement === document.body) box.current?.focus({ preventScroll: true });
    const timer = setTimeout(() => setSettled(id), SETTLE_MS);
    return () => clearTimeout(timer);
  }, [id, settled]);

  return (
    <div
      ref={box}
      role="group"
      aria-label="Needs your answer"
      tabIndex={-1}
      className={cx("flex flex-col border border-border-strong outline-none", small ? "h-32 justify-center rounded-md bg-surface pr-4 pl-10" : "gap-8 rounded-xl bg-panel p-12 shadow-lift", className)}
      {...rest}
    >
      <div className="flex min-w-0 items-center gap-8">
        <Icon name={icon} size={small ? 14 : 16} className="text-retrying" />
        <p role="status" className={cx("min-w-0 flex-1 text-fg", small ? "truncate type-small-medium" : "wrap-anywhere type-ui-strong")}>
          <span className="sr-only">Needs you: </span>
          {title}
        </p>
        {count > 1 && <span className="shrink-0 type-small text-muted">{small ? `+${count - 1} more` : `1 of ${count}`}</span>}
        {small ? (
          <button type="button" onClick={() => onSmallChange(false)} className={ACTION}>
            Answer
          </button>
        ) : (
          <>
            <button type="button" onClick={onView} className={ACTION}>
              View in Chat <span aria-hidden>→</span>
            </button>
            <IconButton variant="ghost" size="sm" icon="chevron-down" aria-label="Make smaller" title="Make smaller" onClick={() => onSmallChange(true)} />
          </>
        )}
      </div>
      {/* Kept while small, with what was typed in it. The room around it is for focus rings, which scrolling would cut. */}
      <div key={id} hidden={small} inert={settled !== id} className="-m-4 max-h-320 overflow-y-auto p-4">
        {children}
      </div>
    </div>
  );
}
