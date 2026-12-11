import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type SetupChoiceOption<K extends string> = { key: K; title: string; description: string };

export type SetupChoiceProps<K extends string> = {
  options: SetupChoiceOption<K>[];
  onChoose: (key: K) => void;
  /** Names the group: "How do you want to set it up?". */
  label: string;
  className?: string;
};

/** Two or three ways to do one thing, each a full-width row that goes on at once. */
export function SetupChoice<K extends string>({ options, onChoose, label, className }: SetupChoiceProps<K>) {
  return (
    <div role="group" aria-label={label} className={cx("overflow-hidden rounded-lg border border-border-strong", className)}>
      {options.map((o, i) => (
        <button
          key={o.key}
          type="button"
          onClick={() => onChoose(o.key)}
          className={cx(
            "relative flex w-full flex-col gap-2 py-12 pr-48 pl-14 text-left hover:bg-surface focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live",
            i > 0 && "border-t border-border",
          )}
        >
          <span className="type-ui-strong text-fg">{o.title}</span>
          <span className="type-small text-muted">{o.description}</span>
          <Icon name="chevron-right" size={15} tone="muted" className="absolute top-1/2 right-14 -translate-y-1/2" />
        </button>
      ))}
    </div>
  );
}
