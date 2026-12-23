import { Children, forwardRef, type ButtonHTMLAttributes, type HTMLAttributes, type ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { AgentName } from "../AgentName/AgentName";
import { Button } from "../Button/Button";

/** An agent as the island draws it. */
export type IslandAgent = { agentId: string; name: string; imageSrc?: string };

export type IslandProps = {
  /** One line, while the agent works. */
  mini?: boolean;
  /** The island is a window of its own, which has the shadow and the outer corners. */
  windowed?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/**
 * Companion mode's window on top of the screen: the message box of a chat, with what the agent can
 * see, does and asks inside the same box. While the agent works it folds to one line.
 */
export const Island = forwardRef<HTMLDivElement, IslandProps>(function Island({ mini, windowed, className, ...rest }, ref) {
  return (
    <div
      ref={ref}
      role="region"
      aria-label="Companion"
      className={cx(
        "relative flex border border-border-strong surface-lifted text-fg has-[textarea:focus]:border-live",
        windowed ? "rounded-md" : "max-w-full rounded-xl shadow-lift",
        mini ? "w-440 items-center gap-8 py-8 pr-8 pl-14" : "w-540 flex-col gap-10 px-14 pt-14 pb-12",
        className,
      )}
      {...rest}
    />
  );
});

/** A 28px button of the island: hide, close, unfold. Its label is the system's own tooltip: the
 * island's window is only as large as the island, so one drawn on the page would cover it. */
export function IslandTool({
  icon,
  label,
  live,
  className,
  ...rest
}: { icon: IconName; label: string; live?: boolean } & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "aria-label" | "children">) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        "flex size-28 shrink-0 items-center justify-center rounded-sm hover:bg-raised disabled:pointer-events-none disabled:opacity-40",
        live ? "text-live" : "text-muted hover:text-fg",
        className,
      )}
      {...rest}
    >
      <Icon name={icon} />
    </button>
  );
}

export type IslandHeadProps = {
  agent: IslandAgent;
  live?: boolean;
  /** In place of the agent's name: "What can linus see?". */
  title?: ReactNode;
  /** The person has to do something: "waiting for you". */
  waiting?: ReactNode;
  /** After the name, faint: the conversation's title. */
  about?: ReactNode;
  /** Opens the choice of agent; without it the name is only a name. */
  onPick?: () => void;
  picking?: boolean;
  /** IslandTools at the end. */
  children?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** The island's first line. The host makes it the handle that moves the window. */
export function IslandHead({ agent, live, title, waiting, about, onPick, picking, children, className, ...rest }: IslandHeadProps) {
  const face = <Sigil agentId={agent.agentId} image={agent.imageSrc} size="sm" live={live} className="pointer-events-none" />;
  const name = <AgentName agentId={agent.agentId}>{agent.name}</AgentName>;
  return (
    <div className={cx("flex min-h-28 items-center gap-10 select-none", className)} {...rest}>
      {onPick ? (
        <button
          type="button"
          aria-haspopup="menu"
          aria-expanded={picking ?? false}
          onClick={onPick}
          className="-ml-4 flex h-28 min-w-0 shrink-0 items-center gap-8 rounded-sm px-4 type-body-strong hover:bg-raised aria-expanded:bg-raised"
        >
          {face}
          {name}
          <Icon name="chevron-down" size={14} tone="muted" />
        </button>
      ) : (
        <>
          {face}
          <span className="pointer-events-none min-w-0 truncate type-body-strong">{title ?? name}</span>
        </>
      )}
      <span className="pointer-events-none min-w-0 flex-1 truncate type-small text-faint">{about}</span>
      {waiting && (
        <span className="pointer-events-none flex shrink-0 items-center gap-6 type-small text-faint">
          <span aria-hidden className="size-7 rounded-pill bg-retrying" />
          {waiting}
        </span>
      )}
      {children}
    </div>
  );
}

/** What the agent is doing, in words that shine while it does it. Amber when it has the person's mouse. */
export function IslandActivity({ borrowed, className, children, ...rest }: { borrowed?: boolean } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div role="status" className={cx("flex min-w-0 flex-1 items-center gap-8", className)} {...rest}>
      {borrowed && <span aria-hidden className="size-7 shrink-0 rounded-pill bg-retrying" />}
      <span className={cx("min-w-0 truncate type-ui", borrowed ? "text-fg" : "text-sweep")}>{children}</span>
    </div>
  );
}

/** Stop, as in the composer; smaller on the one line. */
export function IslandStop({ onClick, mini = true }: { onClick: () => void; mini?: boolean }) {
  return (
    <button
      type="button"
      aria-label="Stop"
      onClick={onClick}
      className={cx(
        "flex shrink-0 items-center justify-center rounded-pill bg-ink text-ground hover:bg-ink-hover active:bg-ink-pressed",
        mini ? "size-28" : "size-34",
      )}
    >
      <span aria-hidden className="size-10 rounded-xs bg-ground" />
    </button>
  );
}

export type SharedItemProps = {
  name: string;
  /** The entire screen rather than one window. */
  screen?: boolean;
  onStop?: () => void;
};

/** Something the agent can see, with the way to take it back. */
export function SharedItem({ name, screen, onStop }: SharedItemProps) {
  return (
    <span className="inline-flex h-23 max-w-full items-center gap-6 rounded-sm bg-raised px-6">
      <Icon name={screen ? "monitor" : "app-window"} size={13} tone="muted" />
      <span className="min-w-0 truncate type-small-medium text-fg">{name}</span>
      <span className="shrink-0 type-mono-xs text-faint">{screen ? "everything on it" : "shared"}</span>
      {onStop && (
        <button
          type="button"
          aria-label={`Stop sharing ${name}`}
          onClick={onStop}
          className="flex size-16 shrink-0 items-center justify-center rounded-xs text-muted hover:text-fg"
        >
          <Icon name="close" size={12} />
        </button>
      )}
    </span>
  );
}

/** What is shared, or that nothing is. */
export function SharedItems({ children }: { children?: ReactNode }) {
  return (
    <div className="flex min-h-23 flex-wrap items-center gap-6">
      {Children.count(children) ? children : <span className="type-small text-faint">Nothing shared yet</span>}
    </div>
  );
}

export type ShareChoiceProps = {
  name: string;
  /** The program it belongs to, when the name doesn't say it. */
  detail?: string;
  /** A small picture. Undefined while it is made, null when there is none. */
  picture?: string | null;
  chosen: boolean;
  onChosenChange: (chosen: boolean) => void;
};

/** One window to share, by its picture and name. */
export function ShareChoice({ name, detail, picture, chosen, onChosenChange }: ShareChoiceProps) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={chosen}
      title={detail ? `${name} · ${detail}` : name}
      onClick={() => onChosenChange(!chosen)}
      className={cx(
        "flex min-w-0 flex-col gap-6 rounded-lg border p-6 text-left",
        chosen ? "border-ink bg-raised" : "border-border hover:bg-surface",
      )}
    >
      <span className="flex h-72 w-full items-center justify-center overflow-hidden rounded-sm bg-raised text-faint">
        {picture ? <img src={picture} alt="" className="size-full object-cover object-top" /> : picture === null && <Icon name="app-window" size={18} />}
      </span>
      <span className="flex min-h-18 w-full items-center gap-6">
        <span className="min-w-0 flex-1 truncate type-small-medium text-fg">{name}</span>
        {chosen && <Icon name="check" size={13} />}
      </span>
    </button>
  );
}

/** Everything on the screen, set apart from the windows because it shows more than one may think. */
export function ShareScreenChoice({ chosen, onChosenChange }: Pick<ShareChoiceProps, "chosen" | "onChosenChange">) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={chosen}
      onClick={() => onChosenChange(!chosen)}
      className={cx(
        "flex items-center gap-10 rounded-lg border px-10 py-8 text-left",
        chosen ? "border-ink bg-raised" : "border-border hover:bg-surface",
      )}
    >
      <Icon name="monitor" tone="muted" />
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="type-small-medium text-fg">Entire screen</span>
        <span className="type-small text-faint">Includes notifications and anything you open later</span>
      </span>
      {chosen && <Icon name="check" size={13} />}
    </button>
  );
}

/** The windows, three in a row, scrolling past three rows. */
export function ShareChoices(props: HTMLAttributes<HTMLDivElement>) {
  return <div role="group" aria-label="Windows" className="grid max-h-340 grid-cols-3 gap-8 overflow-y-auto" {...props} />;
}

export type IslandAskProps = {
  title: ReactNode;
  children?: ReactNode;
  yes?: { label: string; danger?: boolean; onClick: () => void };
  no?: { label: string; onClick: () => void };
  /** Quieter than the two answers: Stop. */
  other?: { label: string; onClick: () => void };
};

/** One question of the agent, or something the person has to settle first. */
export function IslandAsk({ title, children, yes, no, other }: IslandAskProps) {
  return (
    <div role="group" className="flex flex-col gap-12">
      <div className="flex flex-col gap-2">
        <h2 className="type-heading [overflow-wrap:anywhere] text-fg">{title}</h2>
        {children && <div className="type-small [overflow-wrap:anywhere] text-faint">{children}</div>}
      </div>
      {(yes || no || other) && (
        <div className="flex items-center gap-8">
          {yes && (
            <Button variant={yes.danger ? "destructive" : "primary"} onClick={yes.onClick}>
              {yes.label}
            </Button>
          )}
          {no && <Button onClick={no.onClick}>{no.label}</Button>}
          {other && (
            <Button variant="ghost" onClick={other.onClick}>
              {other.label}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

export type WindowRequestProps = {
  agent: IslandAgent;
  /** The agent's words. */
  reason: string;
  /** How the person answered: "Not shared.". Absent while it waits. */
  outcome?: ReactNode;
  /** Absent where windows can't be shared: another device, or a browser. */
  onChoose?: () => void;
  onDecline?: () => void;
};

/** In a chat: the agent asks to see a window, and the person chooses one or doesn't. */
export function WindowRequest({ agent, reason, outcome, onChoose, onDecline }: WindowRequestProps) {
  return (
    <div className="flex flex-col gap-12 rounded-lg border border-border bg-surface p-14">
      <div className="flex items-start gap-10">
        <Icon name="companion" tone="muted" className="mt-2 shrink-0" />
        <div className="flex min-w-0 flex-col gap-2">
          <p className="type-body-strong text-fg">
            <AgentName agentId={agent.agentId}>{agent.name}</AgentName> wants to see a window
          </p>
          <p className="type-ui-para [overflow-wrap:anywhere] text-muted">{reason}</p>
          {outcome && <p className="type-small text-faint">{outcome}</p>}
        </div>
      </div>
      {!outcome && (onChoose || onDecline) && (
        <div className="flex items-center gap-8 pl-24">
          {onChoose && (
            <Button size="sm" variant="primary" onClick={onChoose}>
              Choose window
            </Button>
          )}
          {onDecline && (
            <Button size="sm" variant="ghost" onClick={onDecline}>
              Not now
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

export type SystemPermissionProps = { name: string; detail: string; allowed: boolean; onOpen: () => void };

/** A permission the operating system asks for. */
export function SystemPermission({ name, detail, allowed, onOpen }: SystemPermissionProps) {
  return (
    <div className="flex items-center gap-12">
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="type-ui-medium text-fg">{name}</span>
        <span className="type-small text-faint">{detail}</span>
      </span>
      {allowed ? (
        <span className="flex items-center gap-6 type-small text-faint">
          <Icon name="check" size={13} tone="live" />
          Allowed
        </span>
      ) : (
        <Button size="sm" onClick={onOpen}>
          Open settings
        </Button>
      )}
    </div>
  );
}
