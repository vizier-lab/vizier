import { forwardRef, type ButtonHTMLAttributes, type CSSProperties, type HTMLAttributes, type ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { AgentName, useAgentNameColor } from "../AgentName/AgentName";
import { Button } from "../Button/Button";
import { compact, Ring } from "../ContextRing/ContextRing";
import { TextLink } from "../TextLink/TextLink";
import { SendNowFailed, WaitingNote } from "../SendNow/SendNow";

/** An agent as the island draws it. */
export type IslandAgent = { agentId: string; name: string; imageSrc?: string };

export type IslandProps = {
  /** The island is a window of its own, which has the shadow and the outer corners. */
  windowed?: boolean;
  /** Whose chat: the edge takes its color while the message is being written. */
  agentId?: string;
} & HTMLAttributes<HTMLDivElement>;

/**
 * Companion mode's window on top of the screen: the message box of a chat, with what the agent can
 * see, does and asks inside the same box.
 */
export const Island = forwardRef<HTMLDivElement, IslandProps>(function Island({ windowed, agentId, className, style, ...rest }, ref) {
  const color = useAgentNameColor(agentId ?? "");
  return (
    <div
      ref={ref}
      role="region"
      aria-label="Companion"
      className={cx(
        "relative flex w-540 flex-col gap-10 border border-border-strong px-14 pt-14 pb-12 surface-lifted text-fg has-[textarea:focus]:border-(--island-edge)",
        windowed ? "rounded-md" : "max-w-full rounded-xl shadow-lift",
        className,
      )}
      style={{ "--island-edge": color ?? "var(--vz-live)", ...style } as CSSProperties}
      {...rest}
    />
  );
});

/** A 28px button of the island: hide, close, new chat. Its label is the system's own tooltip: the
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
  /** After the name: the conversation's title. */
  about?: ReactNode;
  /** Opens the list of conversations; without it the title is only a title. */
  onAbout?: () => void;
  aboutOpen?: boolean;
  /** Opens the choice of agent; without it the name is only a name. */
  onPick?: () => void;
  picking?: boolean;
  /** IslandTools at the end. */
  children?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** The island's first line. The host makes it the handle that moves the window. */
export function IslandHead({ agent, live, title, waiting, about, onAbout, aboutOpen, onPick, picking, children, className, ...rest }: IslandHeadProps) {
  const face = <Sigil agentId={agent.agentId} image={agent.imageSrc} size="sm" live={live} working={live} className="pointer-events-none" />;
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
      {about && onAbout ? (
        <button
          type="button"
          aria-haspopup="menu"
          aria-expanded={aboutOpen ?? false}
          title="Switch conversation"
          onClick={onAbout}
          className="-ml-4 flex h-28 min-w-0 items-center gap-6 rounded-sm px-4 type-ui text-muted hover:bg-raised hover:text-fg aria-expanded:bg-raised aria-expanded:text-fg"
        >
          <span className="min-w-0 truncate">{about}</span>
          <Icon name="chevron-down" size={14} tone="muted" />
        </button>
      ) : (
        about && <span className="pointer-events-none min-w-0 truncate type-ui text-muted">{about}</span>
      )}
      <span className="pointer-events-none flex-1" />
      {waiting && (
        <span className="pointer-events-none flex shrink-0 items-center gap-6 type-small text-faint">
          <span aria-hidden className="size-7 rounded-pill bg-retrying" />
          {waiting}
        </span>
      )}
      {children && <span className="flex shrink-0 items-center gap-4">{children}</span>}
    </div>
  );
}

/** Under the activity trail while the agent has the person's mouse and keyboard: how to take them back. */
export function IslandBorrowed() {
  return (
    <div role="status" className="flex min-w-0 items-center gap-8">
      <span aria-hidden className="size-7 shrink-0 rounded-pill bg-retrying" />
      <span className="min-w-0 type-small text-fg">Using your mouse and keyboard. Move the mouse or press a key to take over.</span>
    </div>
  );
}

/** What the person said, above the answer to it. `waiting`: sent while the agent works and not read yet, as on a chat's `UserMessage`. */
export function IslandSaid({ waiting, children }: { waiting?: { onSendNow?: () => void; sending?: boolean; failed?: boolean }; children: ReactNode }) {
  return (
    <div className="flex max-w-[80%] shrink-0 flex-col items-end gap-4 self-end">
      {waiting && <WaitingNote onSendNow={waiting.onSendNow} sending={waiting.sending} labelClassName="type-small text-faint" buttonClassName="-mr-8" />}
      <p
        className={cx(
          "line-clamp-3 max-w-full rounded-lg rounded-tr-none border border-border-strong px-10 py-6 type-ui-para whitespace-pre-wrap [overflow-wrap:anywhere]",
          waiting ? "border-dashed text-muted" : "bg-raised text-fg",
        )}
      >
        {children}
      </p>
      {waiting?.failed && <SendNowFailed />}
    </div>
  );
}

/** Between the answer and the message box, from edge to edge. */
export function IslandRule() {
  return <hr className="-mx-14 mt-2 border-0 border-t border-border" />;
}

/** A list in the message box's place: conversations. As wide as the island, so its words line up with the rest. */
export function IslandList({ children }: { children: ReactNode }) {
  return <div className="-mx-14 -mb-12 flex max-h-340 flex-col overflow-hidden rounded-b-md">{children}</div>;
}

export type SharedToolProps = {
  /** The first thing shared. */
  name: string;
  /** How many others there are. */
  more?: number;
  /** The entire screen rather than windows. */
  screen?: boolean;
  onClick: () => void;
};

/** At the start of the tool row: what the agent can see. Pressing it changes that. */
export function SharedTool({ name, more = 0, screen, onClick }: SharedToolProps) {
  return (
    <>
      <button
        type="button"
        title="Change what is shared"
        aria-label={`Shared: ${name}${more ? ` and ${more} more` : ""}. Change`}
        onClick={onClick}
        className="-ml-8 flex h-28 max-w-[150px] min-w-64 items-center gap-6 rounded-sm px-8 type-small-medium text-fg hover:bg-raised"
      >
        <Icon name={screen ? "monitor" : "app-window"} size={14} tone="muted" />
        <span className="min-w-0 truncate">{name}</span>
        {more > 0 && <span className="shrink-0 type-small text-faint">+{more}</span>}
      </button>
      <span aria-hidden className="mx-4 h-16 w-px shrink-0 bg-border" />
    </>
  );
}

export type IslandModelProps = {
  name: string;
  /** How hard it thinks: "High". */
  level?: string;
  /** How full its context is. Left out until it is known: the ring is empty. */
  context?: { used: number; window: number };
  unavailable?: boolean;
  disabled?: boolean;
  open?: boolean;
  onClick: () => void;
};

/** Before Send: the context ring and the model of this conversation, which open the list of models. */
export function IslandModel({ name, level, context, unavailable, disabled, open, onClick }: IslandModelProps) {
  const used = context && `${compact(context.used)} of ${compact(context.window)} tokens used`;
  return (
    <button
      type="button"
      title={["Model for this chat", name, used].filter(Boolean).join(" · ")}
      aria-label={[`Model: ${name}`, level && `${level} thinking effort`, unavailable ? "unavailable" : used].filter(Boolean).join(", ") + ". Change"}
      aria-expanded={open ?? false}
      disabled={disabled}
      onClick={onClick}
      className="mr-6 flex h-28 max-w-[220px] min-w-0 items-center gap-6 rounded-md px-8 type-small text-muted hover:bg-raised hover:text-fg disabled:pointer-events-none aria-expanded:bg-raised aria-expanded:text-fg"
    >
      <Ring used={context?.used ?? 0} window={context?.window ?? 0} warn={unavailable} />
      <span className="min-w-0 truncate text-fg">{name}</span>
      {level && <span className="shrink-0">· {level}</span>}
      {unavailable && <span className="shrink-0 text-retrying">unavailable</span>}
      <Icon name="chevron-down" size={12} className="shrink-0" />
    </button>
  );
}

/** The list of models under the message box. Several providers keep it one height, so the window doesn't jump between them. */
export function IslandModels({ several, children }: { several?: boolean; children: ReactNode }) {
  return <div className={cx("flex min-h-0 flex-col", several && "h-336")}>{children}</div>;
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

function Tick({ className }: { className?: string }) {
  return (
    <span aria-hidden className={cx("flex size-18 shrink-0 items-center justify-center rounded-pill bg-ink text-ground", className)}>
      <Icon name="check" size={11} />
    </span>
  );
}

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
        "relative flex min-w-0 flex-col gap-6 rounded-lg border p-6 text-left",
        chosen ? "border-ink bg-raised" : "border-border hover:bg-surface",
      )}
    >
      <span className="flex h-72 w-full items-center justify-center overflow-hidden rounded-sm bg-raised text-faint">
        {picture ? <img src={picture} alt="" className="size-full object-cover object-top" /> : picture === null && <Icon name="app-window" size={18} />}
      </span>
      <span className="flex min-h-18 w-full items-center gap-6">
        <span className="min-w-0 flex-1 truncate type-small-medium text-fg">{name}</span>
      </span>
      {chosen && <Tick className="absolute top-12 right-12" />}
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
      {chosen && <Tick />}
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

export type IslandOffProps = {
  onTurnOn: () => void;
  busy?: boolean;
  /** Why it could not be turned on. */
  error?: ReactNode;
  onSettings: () => void;
  onClose: () => void;
};

/** What the island shows while Companion is switched off: it can be turned on right there. */
export function IslandOff({ onTurnOn, busy, error, onSettings, onClose }: IslandOffProps) {
  return (
    <>
      <div className="flex min-h-28 items-center gap-10 select-none" data-tauri-drag-region>
        <Icon name="companion" tone="muted" className="pointer-events-none" />
        <h2 className="pointer-events-none min-w-0 flex-1 truncate type-body-strong">Companion is off</h2>
        <IslandTool icon="close" label="Close (Esc)" onClick={onClose} />
      </div>
      <p className="max-w-[62ch] type-ui-para text-muted">Turn it on to have an agent help you here. It sees only the windows you share, and asks before it clicks or types.</p>
      {error && (
        <p role="alert" className="type-small text-failed-text">
          {error}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-14 pt-4">
        <Button size="sm" variant="primary" loading={busy} onClick={onTurnOn}>
          Turn on
        </Button>
        <TextLink onClick={onSettings}>Agent access settings</TextLink>
      </div>
    </>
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
