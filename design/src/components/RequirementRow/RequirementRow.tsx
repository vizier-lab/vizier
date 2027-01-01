import { useId, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { Braille } from "../Braille/Braille";

/** Where a requirement stands. Worked out from recorded runs and the person's answers, never said by an agent. */
export type RequirementStatus = "draft" | "agreed" | "building" | "proven" | "waiting" | "broken";

/** Each status: its words, its icon (none is the spinner of running work) and their colour. A healthy one stays quiet. */
const STATUS: Record<RequirementStatus, { words: string; icon?: IconName; text: string }> = {
  draft: { words: "Draft", icon: "circle-dashed", text: "text-faint" },
  agreed: { words: "Agreed", icon: "circle", text: "text-faint" },
  building: { words: "Building", text: "text-live-text" },
  proven: { words: "Proven", icon: "circle-check", text: "text-faint" },
  waiting: { words: "Needs you", icon: "hand", text: "text-retrying" },
  broken: { words: "Not true now", icon: "circle-x", text: "text-failed-text" },
};

export const requirementWords = (status: RequirementStatus) => STATUS[status].words;

/** Just the icon, in a box of 14px whatever it holds. The words are its owner's to say. */
export function RequirementIcon({ status, className }: { status: RequirementStatus; className?: string }) {
  const { icon, text } = STATUS[status];
  return (
    <span aria-hidden className={cx("flex size-14 shrink-0 items-center justify-center", text, className)}>
      {icon ? <Icon name={icon} size={14} /> : <Braille className="type-code" />}
    </span>
  );
}

/** One case it holds in, proven on its own. */
export type RequirementScenario = {
  id: string;
  text: ReactNode;
  status: RequirementStatus;
  /** In a few words what its status rests on. */
  why: ReactNode;
  action?: ReactNode;
};

export type RequirementRowProps = {
  /** "R1", "FR-003". */
  id: string;
  /** What must be true. */
  children: ReactNode;
  status: RequirementStatus;
  /** How we will know: the command, or the words a person confirms. */
  check?: { text: string; command: boolean };
  /** What the status rests on: the run, the person's answer, the files that changed. */
  why: ReactNode;
  files?: string[];
  onOpenFile?: (path: string) => void;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The cases it holds in. They take the place of the check, which a product's reader has no use for. */
  scenarios?: RequirementScenario[];
  /** Goes to where the checks are written, for a spec that keeps them out of its own words. */
  onHowChecked?: () => void;
  /** A way to answer it: confirm it, or go to the question. */
  action?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "id">;

const base = (path: string) => path.slice(path.lastIndexOf("/") + 1);

/** One requirement of a spec. Opened, it says how it is checked and what its status rests on. */
export function RequirementRow({ id, children, status, check, why, files = [], onOpenFile, scenarios = [], onHowChecked, open, onOpenChange, action, className, ...rest }: RequirementRowProps) {
  const body = useId();
  const s = STATUS[status];
  const proven = scenarios.filter((c) => c.status === "proven").length;
  const words = status === "building" && scenarios.length > 1 && proven > 0 ? `${proven}/${scenarios.length} scenarios` : s.words;
  const plain = scenarios.length > 0 || !!onHowChecked;
  const how = onHowChecked && (
    <button type="button" onClick={onHowChecked} className="rounded-xs underline underline-offset-2 hover:text-fg">
      How it’s checked
    </button>
  );
  return (
    <div data-requirement={id} className={cx("-mx-8 rounded-md", className)} {...rest}>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? body : undefined}
        onClick={() => onOpenChange(!open)}
        className="grid w-full grid-cols-[14px_48px_minmax(0,1fr)_auto] items-baseline gap-x-10 rounded-md p-8 text-left transition-colors hover:bg-surface"
      >
        <RequirementIcon status={status} className="self-center" />
        <span className="type-mono-sm text-faint">{id}</span>
        <span className="type-ui-para text-fg">{children}</span>
        <span className={cx("type-mono-xs", s.text)}>{words}</span>
      </button>
      {open && plain && (
        <div id={body} className="px-8 pt-4 pb-14 sm:grid sm:grid-cols-[14px_48px_minmax(0,1fr)] sm:gap-x-10">
        <div className="flex flex-col gap-12 sm:col-start-3">
          {scenarios.length === 0 && (
            <p className="type-small-para text-muted">
              {why}
              {how && <> · {how}</>}
            </p>
          )}
          {/* Something is asked about the whole of it, and not about one case. */}
          {scenarios.length > 0 && status === "waiting" && !scenarios.some((c) => c.status === "waiting") && <p className="type-small-para text-retrying">{why}</p>}
          {scenarios.length > 0 && (
            <ul className="flex flex-col gap-12">
              {scenarios.map((c) => (
                <li key={c.id} data-requirement={c.id} className="grid grid-cols-[14px_minmax(0,1fr)] gap-x-10">
                  <RequirementIcon status={c.status} className="mt-2" />
                  <div className="flex flex-col items-start gap-2">
                    <p className="type-ui-para text-fg">
                      <span className="sr-only">{STATUS[c.status].words}: </span>
                      {c.text}
                    </p>
                    <p className="type-small-para text-faint">
                      {c.why}
                      {how && <> · {how}</>}
                    </p>
                    {c.action && <div className="flex flex-wrap gap-8 pt-6">{c.action}</div>}
                  </div>
                </li>
              ))}
            </ul>
          )}
          {action && <div className="flex flex-wrap gap-8">{action}</div>}
        </div>
        </div>
      )}
      {open && !plain && (
        <div id={body} className="grid grid-cols-[14px_48px_minmax(0,1fr)] gap-x-10 px-8 pt-4 pb-14">
        <dl className="col-start-3 m-0 flex flex-col gap-12">
          <div>
            <dt className="type-small-medium text-soft">How we will know</dt>
            <dd className={cx("m-0 wrap-anywhere text-muted", check?.command ? "type-code" : "type-small-para")}>{check?.text ?? "No check written"}</dd>
          </div>
          <div>
            <dt className="type-small-medium text-soft">Why {s.words}</dt>
            <dd className="m-0 type-small-para text-muted">{why}</dd>
          </div>
          {files.length > 0 && (
            <div>
              <dt className="sr-only">Files</dt>
              <dd className="m-0 flex flex-wrap gap-6">
                {files.map((path) => (
                  <button
                    key={path}
                    type="button"
                    title={path}
                    disabled={!onOpenFile}
                    onClick={() => onOpenFile?.(path)}
                    className="key rounded-xs border border-border-strong px-6 type-mono-sm text-fg shadow-key enabled:hover:bg-raised enabled:active:translate-y-1 enabled:active:shadow-none"
                  >
                    {base(path)}
                  </button>
                ))}
              </dd>
            </div>
          )}
          </dl>
        {action && <div className="col-start-3 flex flex-wrap gap-8 pt-12">{action}</div>}
        </div>
      )}
    </div>
  );
}
