import { Fragment, useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { IconButton } from "../IconButton/IconButton";

export type ReplyCostRow = {
  label: string;
  /** "6.3M", "×1". */
  amount: string;
  /** "$0.024", "unpriced"; left out when nothing in the reply has a price. */
  cost?: string;
};

export type ReplyCostSection = { title: string; rows: ReplyCostRow[] };

export type ReplyCostProps = {
  /** The words on the reply's footer line: "~$0.07". */
  label: string;
  sections: ReplyCostSection[];
  total?: { label: string; cost: string };
  /** Who answered, how long it took, what the figures are. */
  note?: ReactNode;
};

const OPEN_MS = 120;
const CLOSE_MS = 150;

/**
 * A reply's cost on its footer line. Pointing at it or focusing it shows where it went; a press
 * (or a tap, where there is no hover) keeps that open and adds the close.
 */
export function ReplyCost({ label, sections, total, note }: ReplyCostProps) {
  const [shown, setShown] = useState<"closed" | "peek" | "pinned">("closed");
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const open = shown !== "closed";

  const stop = () => clearTimeout(timer.current);
  const close = () => {
    stop();
    setShown("closed");
  };
  useEffect(() => stop, []);
  useDismiss(open, close, panel, trigger);

  const enter = (e: PointerEvent) => {
    if (e.pointerType === "touch") return;
    stop();
    timer.current = setTimeout(() => setShown((s) => (s === "closed" ? "peek" : s)), OPEN_MS);
  };
  // The delay lets the pointer cross the gap onto the panel.
  const leave = (e: PointerEvent) => {
    if (e.pointerType === "touch") return;
    stop();
    timer.current = setTimeout(() => setShown((s) => (s === "peek" ? "closed" : s)), CLOSE_MS);
  };

  return (
    <>
      <button
        ref={trigger}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={`Cost of this reply: ${label}`}
        onPointerEnter={enter}
        onPointerLeave={leave}
        onFocus={(e) => e.currentTarget.matches(":focus-visible") && setShown((s) => (s === "closed" ? "peek" : s))}
        onBlur={() => setShown((s) => (s === "peek" ? "closed" : s))}
        onClick={() => {
          stop();
          setShown(shown === "pinned" ? "closed" : "pinned");
        }}
        className={cx(
          "-mx-6 flex-none rounded-xs px-6 py-4 type-mono-xs whitespace-nowrap text-faint transition-colors hover:bg-raised hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live",
          open && "bg-raised text-fg",
        )}
      >
        {label}
      </button>
      {open && (
        <Floating anchor={trigger} width={320}>
          <div
            ref={panel}
            role="dialog"
            aria-label="Cost of this reply"
            onPointerEnter={stop}
            onPointerLeave={leave}
            className="flex flex-col gap-8 overflow-y-auto rounded-lg border border-border-strong surface-float p-12 whitespace-normal shadow-popover"
          >
            <div className="flex min-h-28 items-center gap-8">
              <h3 className="min-w-0 flex-1 type-ui text-fg">Cost of this reply</h3>
              {shown === "pinned" && <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={close} />}
            </div>
            <table className="w-full border-collapse">
              <tbody>
                {sections.map((section) => (
                  <Fragment key={section.title}>
                    <tr>
                      <th colSpan={3} scope="colgroup" className="pt-6 text-left type-label text-faint">
                        {section.title}
                      </th>
                    </tr>
                    {section.rows.map((row, i) => (
                      <tr key={`${row.label}-${i}`} className="align-baseline">
                        <td className="py-2 pr-12 type-small text-muted wrap-anywhere">{row.label}</td>
                        <td className="py-2 pr-16 text-right type-mono-sm whitespace-nowrap text-muted tabular-nums">{row.amount}</td>
                        <td className="w-1 py-2 text-right type-mono-sm whitespace-nowrap text-muted tabular-nums">{row.cost}</td>
                      </tr>
                    ))}
                  </Fragment>
                ))}
                {total && (
                  <tr className="border-t border-border align-baseline">
                    <th colSpan={2} scope="row" className="pt-8 text-left type-small text-fg">
                      {total.label}
                    </th>
                    <td className="pt-8 text-right type-mono-sm whitespace-nowrap text-fg tabular-nums">{total.cost}</td>
                  </tr>
                )}
              </tbody>
            </table>
            {note && <p className="type-small text-faint wrap-anywhere">{note}</p>}
          </div>
        </Floating>
      )}
    </>
  );
}
