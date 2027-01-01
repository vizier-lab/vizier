import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";

export type SettingsBodyProps = {
  /** What it would widen, one line each: "Allows shell:cargo *". */
  changes?: string[];
  /** What holds until then, and what accepting can't promise. */
  children?: ReactNode;
  /** Shows the file. */
  onReview?: () => void;
  /** Accepts exactly what is on disk now. Left out when there is nothing to accept: the file can't be read. */
  onAccept?: () => void;
  acceptLabel?: string;
  busy?: boolean;
};

export type SettingsCardProps = {
  /** What happened: ".vizier/settings.json changed". */
  title: ReactNode;
} & SettingsBodyProps &
  Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** What the change means, and the answers to it, for a card or a dock that has its title. */
export function SettingsBody({ changes = [], children, onReview, onAccept, acceptLabel = "Accept", busy }: SettingsBodyProps) {
  return (
    <div className="flex flex-wrap items-center gap-x-12 gap-y-8">
      <div className="flex min-w-240 flex-1 flex-col gap-2">
        {changes.length > 0 && (
          <ul className="m-0 flex list-none flex-col p-0">
            {changes.map((change) => (
              <li key={change} className="type-small-para text-fg">
                {change}
              </li>
            ))}
          </ul>
        )}
        {children && <p className="type-small-para text-muted">{children}</p>}
      </div>
      <div className="ml-auto flex shrink-0 gap-8">
        {onReview && (
          <Button size="sm" onClick={onReview}>
            Review file
          </Button>
        )}
        {onAccept && (
          <Button size="sm" variant="primary" loading={busy} onClick={onAccept}>
            {acceptLabel}
          </Button>
        )}
      </div>
    </div>
  );
}

/** The project's settings ask for more than the person has accepted, or can't be used: said in the conversation. */
export function SettingsCard({ title, changes, children, onReview, onAccept, acceptLabel, busy, className, ...rest }: SettingsCardProps) {
  return (
    <div role="group" aria-label="Project settings" className={cx("flex flex-col gap-6 rounded-xl border border-border-strong bg-panel px-16 py-12", className)} {...rest}>
      <div className="flex items-center gap-8">
        <Icon name="sliders" size={16} className="text-retrying" />
        <h3 className="min-w-0 flex-1 type-ui-strong text-fg">{title}</h3>
      </div>
      <SettingsBody changes={changes} onReview={onReview} onAccept={onAccept} acceptLabel={acceptLabel} busy={busy}>
        {children}
      </SettingsBody>
    </div>
  );
}
