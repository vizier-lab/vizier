import { useRef, useState, type HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import type { Look } from "../../lib/face";
import { Avatar } from "../Avatar/Avatar";
import { Badge } from "../Badge/Badge";
import { Button } from "../Button/Button";
import { Floating } from "../Floating/Floating";
import { Menu, MenuDivider } from "../Menu/Menu";
import { MenuItem } from "../MenuItem/MenuItem";

/** How much of an agent a person it is shared with may use. */
export type SharePreset = "chat" | "collaborator" | "full";

export const SHARE_PRESETS: { value: SharePreset; label: string; description: string }[] = [
  { value: "chat", label: "Chat", description: "Talk to the agent. Nothing else." },
  { value: "collaborator", label: "Collaborator", description: "Chat, and read its memory, files and tasks." },
  {
    value: "full",
    label: "Full",
    description: "Also change memory, files and tasks, read its Discord, Telegram and WhatsApp chats, share conversations and choose a model.",
  },
];

const labelOf = (preset: SharePreset | "custom" | undefined) =>
  preset === "custom" ? "Custom" : (SHARE_PRESETS.find((p) => p.value === preset)?.label ?? "Chat");

export type SharePerson = {
  /** Their username, which changes to the list name them by. */
  name: string;
  /** What they are called, when it isn't the username. */
  displayName?: string;
  userId?: string;
  look?: Look | null;
  photoSrc?: string;
  owner?: boolean;
  /** Shown instead of a level when the list has no preset menu. */
  permission?: string;
  /** The share's level; `custom` when its grants match no preset. */
  preset?: SharePreset | "custom";
  /** One line under the name, e.g. what their role makes ineffective. */
  note?: string;
};

export type ShareListProps = {
  people: SharePerson[];
  onRemove: (name: string) => void;
  onShare: (username: string, preset: SharePreset) => void;
  /** Given, each person gets a level menu and new shares pick a level beside Share. */
  onPresetChange?: (name: string, preset: SharePreset) => void;
} & HTMLAttributes<HTMLDivElement>;

/** Who may use an agent (X21): people, their level, and a field to add someone. */
export function ShareList({ people, onRemove, onShare, onPresetChange, className, ...rest }: ShareListProps) {
  const [name, setName] = useState("");
  const [preset, setPreset] = useState<SharePreset>("chat");
  return (
    <div className={cx("flex flex-col gap-12", className)} {...rest}>
      <ul className="flex flex-col gap-10">
        {people.map((p) => (
          <li key={p.name} className="flex items-center gap-10">
            <Avatar name={p.name} userId={p.userId} look={p.look} src={p.photoSrc} size="sm" square />
            <span className="flex min-w-0 flex-1 flex-col">
              <span data-person={p.userId} className="max-w-full self-start truncate type-ui text-fg">
                {p.displayName || p.name}
                {p.displayName && p.displayName !== p.name && <span className="type-mono-xs text-faint"> @{p.name}</span>}
              </span>
              {p.note && <span className="type-small text-faint">{p.note}</span>}
            </span>
            {p.owner ? (
              <Badge tone="rank">Owner</Badge>
            ) : (
              <>
                {onPresetChange ? (
                  <PresetMenu
                    label={`Level for ${p.name}`}
                    value={p.preset}
                    onPick={(v) => onPresetChange(p.name, v)}
                    onRemove={() => onRemove(p.name)}
                  />
                ) : (
                  <span className="type-small text-faint">{p.permission ?? "can chat"}</span>
                )}
                <button type="button" aria-label={`Stop sharing with ${p.name}`} onClick={() => onRemove(p.name)} className="flex size-18 items-center justify-center rounded-xs text-faint hover:text-fg">
                  <Icon name="close" size={13} />
                </button>
              </>
            )}
          </li>
        ))}
      </ul>
      <form
        className="flex items-center gap-8"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) onShare(name.trim(), preset);
          setName("");
        }}
      >
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Enter username"
          aria-label="Username to share with"
          className="h-34 min-w-0 flex-1 rounded-md border border-border well px-12 shadow-well type-ui text-fg outline-none placeholder:text-faint hover:border-border-hover focus:border-live"
        />
        {onPresetChange && <PresetMenu label="Level for new shares" value={preset} onPick={setPreset} />}
        <Button type="submit" disabled={!name.trim()}>Share</Button>
      </form>
    </div>
  );
}

/** The level as text with a ▾, opening Chat / Collaborator / Full and, for a person, Stop sharing. */
function PresetMenu({ label, value, onPick, onRemove }: { label: string; value?: SharePreset | "custom"; onPick: (v: SharePreset) => void; onRemove?: () => void }) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), menu, trigger);
  const done = () => {
    setOpen(false);
    trigger.current?.focus();
  };
  return (
    <>
      <button
        ref={trigger}
        type="button"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="inline-flex shrink-0 items-center gap-4 rounded-xs type-small text-muted transition-colors hover:text-fg"
      >
        {labelOf(value)}
        <Icon name="chevron-down" size={13} className="text-faint" />
      </button>
      {open && (
        <Floating ref={menu} anchor={trigger} align="end">
          <Menu aria-label={label} className="w-300!">
            {SHARE_PRESETS.map((p, i) => (
              <MenuItem
                key={p.value}
                autoFocus={value ? p.value === value : i === 0}
                role="menuitemradio"
                selected={p.value === value}
                className="h-auto! items-start py-6"
                label={
                  <span className="flex flex-col">
                    <span>{p.label}</span>
                    <span className="type-small text-muted whitespace-normal">{p.description}</span>
                  </span>
                }
                onClick={() => {
                  onPick(p.value);
                  done();
                }}
              />
            ))}
            {onRemove && (
              <>
                <MenuDivider />
                <MenuItem
                  tone="danger"
                  label="Stop sharing"
                  onClick={() => {
                    setOpen(false);
                    onRemove();
                  }}
                />
              </>
            )}
          </Menu>
        </Floating>
      )}
    </>
  );
}
