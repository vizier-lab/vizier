import type { CSSProperties, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type EffortLevel = {
  value: string;
  /** "Low", "XHigh". */
  label: string;
};

export type EffortControlProps = {
  /** The levels this model has, lowest first. Empty: it has no such setting. */
  levels: EffortLevel[];
  /** The level in force. Left out: the model decides, and the slider has no handle. */
  value?: string;
  onChange: (value: string) => void;
  /** Shows Reset, which goes back to what the agent uses. */
  onReset?: () => void;
  /** What Reset goes back to, for its tooltip. */
  resetTitle?: string;
  /** Under the slider, in amber: the chosen level isn't on this model. */
  note?: ReactNode;
  /** Each level a button, for a finger, in place of the slider. */
  segmented?: boolean;
  className?: string;
};

/** The centre of dot `i`, so that the 14px handle never leaves the track. */
const at = (i: number, count: number) => `calc(7px + (100% - 14px) * ${count > 1 ? i / (count - 1) : 0})`;

/** How hard the model thinks: the level's name and a thin slider with one dot per level. */
export function EffortControl({ levels, value, onChange, onReset, resetTitle, note, segmented, className }: EffortControlProps) {
  const index = levels.findIndex((level) => level.value === value);
  const current = levels[index];
  const pick = (i: number) => levels[i] && onChange(levels[i].value);
  const glide = "transition-[left,width] ease-arrive motion-reduce:transition-none";
  const reset = onReset && (
    <button
      type="button"
      title={resetTitle}
      onClick={onReset}
      className="-mr-8 h-28 shrink-0 rounded-sm px-8 type-small-medium text-muted hover:bg-raised hover:text-fg max-lg:h-44"
    >
      Reset
    </button>
  );
  const none = <span className="min-w-0 flex-1 type-ui text-faint">No thinking effort on this model</span>;
  if (segmented) {
    return (
      <div className={cx("flex w-full flex-col pb-8", className)}>
        <div className="flex min-h-44 items-center gap-12">
          {levels.length === 0 ? none : <span className="min-w-0 flex-1 type-ui-medium text-fg">Thinking effort</span>}
          {reset}
        </div>
        {levels.length > 0 && (
          <div role="group" aria-label="Thinking effort" className="flex flex-wrap gap-4">
            {levels.map((level) => (
              <button
                key={level.value}
                type="button"
                aria-pressed={level.value === value}
                onClick={() => onChange(level.value)}
                className="h-44 min-w-56 flex-1 rounded-md px-8 type-ui text-muted inset-ring inset-ring-border-strong aria-pressed:bg-pressed aria-pressed:text-fg"
              >
                {level.label}
              </button>
            ))}
          </div>
        )}
        {note && <p className="pt-8 type-small text-retrying">{note}</p>}
      </div>
    );
  }
  return (
    <div className={cx("flex w-full flex-col", className)}>
      <div className="flex h-44 items-center gap-12 max-lg:h-52">
        {levels.length === 0 ? (
          none
        ) : (
          <>
            <span aria-hidden className={cx("w-56 shrink-0", current ? "type-ui-medium text-fg" : "type-ui text-faint")}>
              {current?.label ?? "Default"}
            </span>
            <span className="relative h-14 min-w-0 flex-1 rounded-pill has-focus-visible:outline-2 has-focus-visible:outline-offset-4 has-focus-visible:outline-live">
              <span aria-hidden className="absolute inset-x-4 top-1/2 h-3 -translate-y-1/2 rounded-pill bg-border-strong" />
              {current && index > 0 && (
                <span
                  aria-hidden
                  className={cx("absolute left-4 top-1/2 h-3 -translate-y-1/2 rounded-pill bg-fg", glide)}
                  style={{ width: at(index, levels.length) } as CSSProperties}
                />
              )}
              {levels.map((level, i) => (
                <span
                  key={level.value}
                  aria-hidden
                  className={cx(
                    "absolute top-1/2 size-6 -translate-x-1/2 -translate-y-1/2 rounded-pill",
                    current && i < index ? "bg-fg" : "bg-border-strong",
                  )}
                  style={{ left: at(i, levels.length) }}
                />
              ))}
              {current && (
                <span
                  aria-hidden
                  className={cx("absolute top-0 size-14 -translate-x-1/2 rounded-pill bg-fg", glide)}
                  style={{ left: at(index, levels.length) }}
                />
              )}
              <input
                type="range"
                min={0}
                max={levels.length - 1}
                step={1}
                value={Math.max(index, 0)}
                aria-label="Thinking effort"
                aria-valuetext={current?.label ?? "Default"}
                onChange={(e) => pick(Number(e.target.value))}
                // With no level in force the handle is on the lowest one unseen, so choosing that
                // one changes nothing the browser reports.
                onClick={(e) => !current && pick(Number(e.currentTarget.value))}
                onKeyDown={(e) => {
                  if (current || !["ArrowLeft", "ArrowDown", "Home", "Enter", " "].includes(e.key)) return;
                  e.preventDefault();
                  pick(0);
                }}
                // Taller than what is drawn, so that it is easy to grab.
                className="absolute inset-x-0 -top-15 m-0 h-44 w-full cursor-pointer opacity-0"
              />
            </span>
          </>
        )}
        {reset}
      </div>
      {note && <p className="-mt-4 pb-12 type-small text-retrying">{note}</p>}
    </div>
  );
}
