import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

/** The box of a task in a reply. It says how things stand and can't be pressed, so it is flat, unlike a `Checkbox`. */
export function TaskMark({ done }: { done: boolean }) {
  return (
    <>
      <span
        aria-hidden
        data-task={done ? "done" : "open"}
        className={cx("inline-flex size-16 items-center justify-center rounded-xs", done ? "bg-accent/9 text-accent" : "border border-border-hover")}
      >
        {done && <Icon name="check" size={12} />}
      </span>
      <span className="sr-only">{done ? "Done:" : "To do:"}</span>
    </>
  );
}
