import { useId, useRef, type HTMLAttributes, type ReactNode, type RefObject } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { fieldBox } from "../TextField/Field";
import { TextLink } from "../TextLink/TextLink";

export type KeyValuePair = { key: string; value: string };

export type KeyValueRow = {
  pair: KeyValuePair;
  /** The row's value field, for a control that types into it. */
  input: RefObject<HTMLInputElement | null>;
  setValue: (value: string) => void;
};

export type KeyValueEditorProps = {
  label: ReactNode;
  value: KeyValuePair[];
  onChange: (value: KeyValuePair[]) => void;
  /** Mask values (environment secrets). */
  secret?: boolean;
  /** With `secret`: a value that isn't one itself, such as a reference to it, shown as typed. */
  isPlain?: (value: string) => boolean;
  /** A control at the end of a row's value field. */
  action?: (row: KeyValueRow) => ReactNode;
  /** A line under a row. */
  note?: (pair: KeyValuePair) => ReactNode;
  /** Nothing can be typed or added. */
  readOnly?: boolean;
  /** With `readOnly`: the rows that can still be removed. None by default. */
  canRemove?: (pair: KeyValuePair) => boolean;
  addLabel?: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

/** Rows of key and value, with "+ Add variable" (X20). On a phone the name sits above its value. */
export function KeyValueEditor({ label, value, onChange, secret = true, isPlain, action, note, readOnly, canRemove, addLabel = "+ Add variable", className, ...rest }: KeyValueEditorProps) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} className={cx("@container flex flex-col gap-6", className)} {...rest}>
      <span id={id} className="type-ui-medium text-soft">
        {label}
      </span>
      {value.map((pair, i) => (
        <Row
          key={i}
          index={i}
          pair={pair}
          masked={secret && !isPlain?.(pair.value)}
          readOnly={readOnly}
          action={action}
          note={note?.(pair)}
          onChange={(next) => onChange(value.map((p, j) => (j === i ? next : p)))}
          onRemove={!readOnly || canRemove?.(pair) ? () => onChange(value.filter((_, j) => j !== i)) : undefined}
        />
      ))}
      {!readOnly && (
        <div>
          <TextLink onClick={() => onChange([...value, { key: "", value: "" }])}>{addLabel}</TextLink>
        </div>
      )}
    </div>
  );
}

type RowProps = {
  index: number;
  pair: KeyValuePair;
  masked: boolean;
  readOnly?: boolean;
  action?: KeyValueEditorProps["action"];
  note?: ReactNode;
  onChange: (pair: KeyValuePair) => void;
  onRemove?: () => void;
};

function Row({ index, pair, masked, readOnly, action, note, onChange, onRemove }: RowProps) {
  const input = useRef<HTMLInputElement>(null);
  const noteId = useId();
  const setValue = (value: string) => onChange({ ...pair, value });
  const end = !readOnly && action?.({ pair, input, setValue });
  const box = fieldBox({ readOnly });
  return (
    <div className="flex flex-col gap-4 not-last:pb-4 @min-[400px]:not-last:pb-0">
      <div className="grid grid-cols-[1fr_auto] items-center gap-x-8 gap-y-6 @min-[400px]:grid-cols-[2fr_3fr_auto]">
        <input
          aria-label={`Name ${index + 1}`}
          value={pair.key}
          placeholder="NAME"
          readOnly={readOnly}
          onChange={(e) => onChange({ ...pair, key: e.target.value })}
          className={cx(box, "h-38 min-w-0 px-12 type-code outline-none placeholder:text-faint", !readOnly && "focus:border-live")}
        />
        <div className={cx(box, "order-last col-span-2 h-38 min-w-0 @min-[400px]:order-none @min-[400px]:col-span-1", end ? "pr-4" : "pr-12")}>
          <input
            ref={input}
            aria-label={`Value ${index + 1}`}
            aria-describedby={note ? noteId : undefined}
            type={masked ? "password" : "text"}
            autoComplete="off"
            spellCheck={false}
            value={pair.value}
            placeholder="value"
            readOnly={readOnly}
            onChange={(e) => setValue(e.target.value)}
            className="h-full min-w-0 flex-1 bg-transparent pl-12 type-code text-inherit outline-none placeholder:text-faint"
          />
          {end}
        </div>
        {onRemove ? (
          <button
            type="button"
            aria-label={`Remove ${pair.key || `row ${index + 1}`}`}
            onClick={onRemove}
            className="flex size-26 items-center justify-center rounded-sm text-muted hover:bg-raised hover:text-fg"
          >
            <Icon name="close" size={13} />
          </button>
        ) : (
          // Keeps the rows in line where only some can be removed.
          <span className="size-26" />
        )}
      </div>
      {note && (
        <p id={noteId} className="type-small text-faint">
          {note}
        </p>
      )}
    </div>
  );
}
