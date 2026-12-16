import type { ReactNode, Ref } from "react";
import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { PageBar } from "../PageBar/PageBar";
import { IconButton } from "../IconButton/IconButton";

export type AppHeaderProps = {
  name: string;
  /** An icon of the set, by name; unknown or missing shows the name's first letter. */
  icon?: string | null;
  /** No version yet: a dashed monogram. */
  draft?: boolean;
  /** Under the name: "v4 · edited 2m ago", "draft · nothing built yet", "v4 · locked". */
  subline: ReactNode;
  /** Locking the app against its driver's changes; left out for a draft. */
  lock?: { locked: boolean; onToggle: () => void; title?: string };
  /** The version history button; its popup hangs from `historyRef`. */
  history?: { open: boolean; onToggle: () => void };
  historyRef?: Ref<HTMLSpanElement>;
  /** The "⋯" button's wrapper: the host draws its menu. */
  menu?: ReactNode;
  /** Anything before the buttons, e.g. the notifications bell on a phone. */
  actions?: ReactNode;
  className?: string;
};

/** The head of an app's panel: its icon, name and version, and what its owner may do with it. */
export function AppHeader({ name, icon, draft, subline, lock, history, historyRef, menu, actions, className }: AppHeaderProps) {
  const known = iconNames.includes(icon as IconName);
  return (
    <header className={cx("shrink-0", className)}>
      <PageBar
        actions={
          <>
            {actions}
            {lock && (
              <IconButton
                variant="ghost"
                icon="lock"
                aria-label={lock.locked ? "Unlock app" : "Lock app"}
                title={lock.title ?? (lock.locked ? "Locked: the driver can use the app, not change it" : "Lock the app against changes")}
                selected={lock.locked}
                onClick={lock.onToggle}
              />
            )}
            {history && (
              <span ref={historyRef} className="inline-flex">
                <IconButton variant="ghost" icon="history" aria-label="Versions" aria-haspopup="dialog" selected={history.open} onClick={history.onToggle} />
              </span>
            )}
            {menu}
          </>
        }
      >
        <span
          aria-hidden
          className={cx(
            "grid size-32 shrink-0 place-items-center rounded-md",
            draft ? "border border-dashed border-border-strong text-muted" : "bg-surface text-fg",
          )}
        >
          {known ? <Icon name={icon as IconName} size={16} /> : <span className="type-ui-medium uppercase">{Array.from(name.trim())[0] ?? "?"}</span>}
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <h1 className="m-0 truncate type-heading text-fg">{name}</h1>
          <span className="truncate type-mono-xs text-faint">{subline}</span>
        </div>
      </PageBar>
    </header>
  );
}
